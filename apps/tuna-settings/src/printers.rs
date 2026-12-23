//! Printers, through CUPS.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use adw::prelude::*;
use gio::glib::prelude::*;

use crate::Tuna;
use crate::bus::{CUPS, Call};
use crate::ipp::{Attributes, GET_DRIVERS, GET_JOBS, GET_PRINTERS, Request};
use crate::panels::group;
use crate::picker::{Item, Picker};

const HELPER: &str = "org.opensuse.CupsPkHelper.Mechanism";
/// Bits of `printer-type`.
const DEFAULT: i32 = 0x20000;
const FOUND: i32 = 0x0100_0000;
const STOPPED: i32 = 5;

/// What the panel remembers between frames.
#[derive(Default)]
pub struct State {
    /// None while there is no answer from CUPS.
    all: Option<Queues>,
    asked: bool,
    /// Tells the thread that keeps asking to stop.
    watching: Option<Arc<AtomicBool>>,
    /// The printer whose page is open.
    open: String,
    removing: Option<String>,
    devices: Vec<Device>,
    /// Looking for printers.
    looking: bool,
    /// One is being added.
    adding: bool,
    address: String,
}

/// The printers and what they have to print.
#[derive(Clone, Default, PartialEq)]
struct Queues {
    printers: Vec<Attributes>,
    jobs: Vec<Attributes>,
}

/// A printer that could be added.
#[derive(Clone, Debug, Default, PartialEq)]
struct Device {
    uri: String,
    name: String,
    model: String,
    id: String,
    location: String,
}

fn queues() -> Option<Queues> {
    let mut printers = Request::new(GET_PRINTERS)
        .keywords("requested-attributes", &["all"])
        .send()?;
    printers.sort_by_key(|p| title(p).to_lowercase());
    let about = [
        "job-id",
        "job-name",
        "job-state",
        "job-printer-uri",
        "job-originating-user-name",
    ];
    let jobs = Request::new(GET_JOBS)
        .uri("printer-uri", "ipp://localhost/")
        .user(&gio::glib::user_name().to_string_lossy())
        .keywords("requested-attributes", &about)
        .send();
    Some(Queues {
        printers,
        jobs: jobs.unwrap_or_default(),
    })
}

/// Asks CUPS every few seconds while one of the panels is open.
pub fn enter(t: &mut Tuna) {
    let Some(handle) = t.bus.handle() else { return };
    leave(t);
    let stop = Arc::new(AtomicBool::new(false));
    t.printers.watching = Some(stop.clone());
    std::thread::spawn(move || {
        let mut last = None;
        while !stop.load(Ordering::Relaxed) {
            let now = queues();
            if last.as_ref() != Some(&now) {
                last = Some(now.clone());
                handle.update(move |t, _| {
                    t.printers.all = now;
                    t.printers.asked = true;
                });
            }
            std::thread::sleep(Duration::from_secs(2));
        }
    });
}

pub fn leave(t: &mut Tuna) {
    if let Some(stop) = t.printers.watching.take() {
        stop.store(true, Ordering::Relaxed);
    }
}

fn title(printer: &Attributes) -> String {
    let info = printer.text("printer-info");
    if info.is_empty() {
        printer.text("printer-name")
    } else {
        info
    }
}

fn is_default(printer: &Attributes) -> bool {
    printer.number("printer-type").unwrap_or(0) & DEFAULT != 0
}

fn jobs_of<'a>(all: &'a Queues, name: &'a str) -> impl Iterator<Item = &'a Attributes> {
    let mine = move |j: &&Attributes| j.text("job-printer-uri").rsplit('/').next() == Some(name);
    all.jobs.iter().filter(mine)
}

/// The most important thing to know about a printer.
fn status(printer: &Attributes, jobs: usize) -> String {
    let reasons = printer.texts("printer-state-reasons");
    let known = [
        ("media-jam", "Paper jam"),
        ("media-empty", "Out of paper"),
        ("media-needed", "Out of paper"),
        ("toner-empty", "Out of toner"),
        ("marker-supply-empty", "Out of ink"),
        ("cover-open", "A cover is open"),
        ("door-open", "A door is open"),
        ("offline", "Not connected"),
        ("connecting-to-device", "Connecting"),
        ("toner-low", "Low on toner"),
        ("marker-supply-low", "Low on ink"),
        ("media-low", "Low on paper"),
    ];
    let reason = known
        .iter()
        .find(|(id, _)| reasons.iter().any(|r| r.starts_with(id)));
    let state = match printer.number("printer-state") {
        Some(4) => "Printing",
        Some(STOPPED) => "Paused",
        _ => "Ready",
    };
    let status = reason.map_or(state, |r| r.1);
    match jobs {
        0 => status.into(),
        1 => format!("{status} · 1 job"),
        n => format!("{status} · {n} jobs"),
    }
}

/// Calls the helper, whose answer says what went wrong.
fn ask(
    t: &Tuna,
    method: &'static str,
    args: impl ToVariant,
    then: impl FnOnce(&mut Tuna, bool, &mut Event<'_>) + Send + 'static,
) {
    let call = Call::new(CUPS, "/", HELPER, method).args(args);
    t.bus.call(call, move |t, answer, ev| {
        let problem = match &answer {
            Ok(answer) => answer.child_value(0).get::<String>().unwrap_or_default(),
            Err(why) => why.clone(),
        };
        if !problem.is_empty() {
            eprintln!("tuna-settings: {method}: {problem}");
            ev.toast("Couldn’t change the printers");
        }
        then(t, problem.is_empty(), ev);
        // Shows the change at once.
        t.bus.background(queues, |t, all, _| t.printers.all = all);
    });
}

fn tell(t: &Tuna, method: &'static str, args: impl ToVariant) {
    ask(t, method, args, |_, _, _| {});
}

pub fn panel(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let Some(all) = &t.printers.all else {
        if !t.printers.asked {
            return page;
        }
        let about = "The print service, CUPS, isn’t running.";
        let status =
            StatusPage::new("printer-error-symbolic", "No Print Service").description(about);
        return Page::status("Printers", status);
    };
    let add = || {
        Button::new("printer-add", "Add Printer…")
            .on_press(|t: &mut Tuna, ev| t.open("add-printer", ev))
    };
    if all.printers.is_empty() {
        let about = "Printers on the network that need no driver are found by themselves.";
        let status = StatusPage::new("printer-symbolic", "No Printers")
            .description(about)
            .button(add().pill().style(ButtonStyle::Suggested));
        return Page::status("Printers", status);
    }
    let rows = all.printers.iter().map(|p| {
        let name = p.text("printer-name");
        let status = status(p, jobs_of(all, &name).count());
        NavigationRow::new(format!("printer-{name}"), title(p))
            .subtitle(status)
            .icon("printer-symbolic")
            .value(if is_default(p) { "Default" } else { "" })
            .on_activated(move |t: &mut Tuna, ev| {
                t.printers.open = name.clone();
                t.open("printer", ev);
            })
    });
    page.group(PreferencesGroup::new().rows(rows)).group(
        PreferencesGroup::new().row(
            ButtonRow::new("printer-add", "Add Printer…")
                .on_activated(|t: &mut Tuna, ev| t.open("add-printer", ev)),
        ),
    )
}

/// What CUPS calls a way to print, in words.
fn word(option: &str, value: &str) -> String {
    let known = [
        ("one-sided", "One Side"),
        ("two-sided-long-edge", "Both Sides"),
        ("two-sided-short-edge", "Both Sides, Flipped Up"),
        ("auto", "Automatic"),
        ("color", "Color"),
        ("monochrome", "Black and White"),
    ];
    if let Some((_, word)) = known.iter().find(|k| k.0 == value) {
        return (*word).into();
    }
    match (option, value) {
        ("print-quality", "3") => return "Draft".into(),
        ("print-quality", "4") => return "Normal".into(),
        ("print-quality", "5") => return "High".into(),
        _ => {}
    }
    // Sizes of paper: "iso_a4_210x297mm", "na_letter_8.5x11in".
    let mut parts: Vec<_> = value.split('_').collect();
    if parts.len() > 2 && parts.last().is_some_and(|p| p.contains('x')) {
        let size = parts.pop().unwrap_or_default().replace('x', " × ");
        let size = size.replace("mm", " mm").replace("in", " in");
        let name = parts[1..].join(" ").replace('-', " ");
        return format!("{} ({size})", capital(&name));
    }
    capital(&value.replace(['-', '_'], " "))
}

fn capital(text: &str) -> String {
    let mut all = text.chars();
    all.next()
        .map_or_else(String::new, |c| c.to_uppercase().chain(all).collect())
}

/// The page of one printer.
pub fn printer(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let Some(all) = &t.printers.all else {
        return panel(t, page);
    };
    let name = &t.printers.open;
    let Some(p) = all
        .printers
        .iter()
        .find(|p| p.text("printer-name") == *name)
    else {
        return panel(t, page);
    };
    let jobs: Vec<_> = jobs_of(all, name).collect();
    let stopped = p.number("printer-state") == Some(STOPPED);
    let used = name.clone();
    let mut first = group(&title(p)).description(status(p, 0)).row(
        SwitchRow::new("printer-default", "Default Printer")
            .active(is_default(p))
            .enabled(!is_default(p))
            .on_toggle(move |t: &mut Tuna, on, _| {
                if on {
                    tell(t, "PrinterSetDefault", (used.as_str(),));
                }
            }),
    );
    let used = name.clone();
    first = first.row(
        SwitchRow::new("printer-on", "Print")
            .subtitle("New jobs wait while this is off")
            .active(!stopped)
            .on_toggle(move |t: &mut Tuna, on, _| {
                tell(t, "PrinterSetEnabled", (used.as_str(), on))
            }),
    );
    let used = name.clone();
    first = first.row(
        EntryRow::new("printer-info", "Name")
            .text(title(p))
            .on_apply(move |t: &mut Tuna, text, _| {
                tell(t, "PrinterSetInfo", (used.as_str(), text.trim()));
            }),
    );
    let used = name.clone();
    first = first.row(
        EntryRow::new("printer-location", "Location")
            .text(p.text("printer-location"))
            .on_apply(move |t: &mut Tuna, text, _| {
                tell(t, "PrinterSetLocation", (used.as_str(), text.trim()))
            }),
    );
    let options = [
        ("media", "Paper"),
        ("sides", "Two-Sided"),
        ("print-color-mode", "Color"),
        ("print-quality", "Quality"),
    ];
    let options = options.into_iter().filter_map(|(option, title)| {
        let all = p.texts(&format!("{option}-supported"));
        let now = p.text(&format!("{option}-default"));
        if all.len() < 2 {
            return None;
        }
        let used = name.clone();
        let choices = all.iter().map(|v| Choice::new(v.clone(), word(option, v)));
        Some(
            ComboRow::new(format!("printer-{option}"), title, choices)
                .selected(now)
                .on_select(move |t: &mut Tuna, value, _| {
                    tell(
                        t,
                        "PrinterAddOptionDefault",
                        (used.as_str(), option, vec![value]),
                    );
                }),
        )
    });
    let options = group("Printing Options").rows(options);
    let levels = p
        .texts("marker-names")
        .into_iter()
        .zip(p.numbers("marker-levels"));
    // Below zero, the printer doesn't know.
    let levels = levels
        .filter(|(_, level)| (0..=100).contains(level))
        .enumerate()
        .map(|(i, (name, level))| {
            ActionRow::new(format!("supply-{i}"), name).value(format!("{level}%"))
        });
    let job_rows = jobs.iter().map(|job| {
        let id = job.number("job-id").unwrap_or(0);
        let state = match job.number("job-state") {
            Some(4) => "Waiting for you",
            Some(5) => "Printing",
            Some(6) => "Paused",
            _ => "Waiting",
        };
        let cancel = Button::icon(
            format!("job-cancel-{id}"),
            "window-close-symbolic",
            "Cancel",
        )
        .style(ButtonStyle::Flat)
        .on_press(move |t: &mut Tuna, _| tell(t, "JobCancelPurge", (id, false)));
        let name = job.text("job-name");
        let name = if name.is_empty() {
            format!("Job {id}")
        } else {
            name
        };
        let who = job.text("job-originating-user-name");
        let about = if who.is_empty() {
            state.into()
        } else {
            format!("{state} · {who}")
        };
        ActionRow::new(format!("job-{id}"), name)
            .subtitle(about)
            .button(cancel)
    });
    let nothing = if jobs.is_empty() {
        "Nothing is waiting to be printed."
    } else {
        ""
    };
    let used = name.clone();
    let jobs = group("Jobs").description(nothing).rows(job_rows).row(
        ButtonRow::new("printer-test", "Print Test Page").on_activated(move |t: &mut Tuna, _| {
            let used = used.clone();
            t.bus.background(
                move || test_page(&used),
                |_, sent, ev| {
                    ev.toast(if sent {
                        "Test page sent"
                    } else {
                        "Couldn’t print the test page"
                    });
                },
            );
        }),
    );
    let used = name.clone();
    let details = group("Details")
        .row(ActionRow::new("printer-model", "Model").value(p.text("printer-make-and-model")))
        .row(ActionRow::new("printer-uri", "Address").subtitle(p.text("device-uri")))
        .row(
            ButtonRow::new("printer-driver", "Change Driver…").on_activated(
                move |t: &mut Tuna, _| {
                    let used = used.clone();
                    pick_driver(t, move |t, driver| {
                        tell(
                            t,
                            "PrinterAdd",
                            (used.as_str(), "", driver.as_str(), "", ""),
                        )
                    });
                },
            ),
        )
        .row(
            ButtonRow::new("printer-remove", "Remove Printer…")
                .destructive()
                .on_activated(|t: &mut Tuna, _| {
                    t.printers.removing = Some(t.printers.open.clone());
                }),
        );
    let mut page = page.group(first).group(jobs).group(options);
    let levels: Vec<_> = levels.collect();
    if !levels.is_empty() {
        page = page.group(group("Supplies").rows(levels));
    }
    // Printers found on the network come and go by themselves.
    if p.number("printer-type").unwrap_or(0) & FOUND != 0 {
        return page.group(group("Details").row(
            ActionRow::new("printer-model", "Model").value(p.text("printer-make-and-model")),
        ));
    }
    page.group(details)
}

fn test_page(printer: &str) -> bool {
    let pages = ["default-testpage.pdf", "testprint"].map(|p| format!("/usr/share/cups/data/{p}"));
    let Some(page) = pages.iter().find(|p| std::path::Path::new(p).exists()) else {
        return false;
    };
    let mut lp = std::process::Command::new("lp");
    lp.args(["-d", printer, "-t", "Test Page", "--", page])
        .stdout(std::process::Stdio::null());
    lp.status().is_ok_and(|s| s.success())
}

pub fn question(t: &Tuna) -> Option<AlertDialog<Tuna>> {
    let name = t.printers.removing.clone()?;
    let all = t.printers.all.as_ref()?;
    let shown = all
        .printers
        .iter()
        .find(|p| p.text("printer-name") == name)
        .map(title)?;
    Some(
        AlertDialog::new(
            format!("Remove {shown}?"),
            "What is waiting to be printed on it is lost.",
        )
        .response("cancel", "Cancel", ResponseStyle::Default)
        .response("remove", "Remove", ResponseStyle::Destructive)
        .on_response(move |t: &mut Tuna, answer, ev| {
            t.printers.removing = None;
            if answer == "remove" {
                tell(t, "PrinterDelete", (name.as_str(),));
                t.open("printers", ev);
            }
        }),
    )
}

/// Looks for printers that could be added.
pub fn look(t: &mut Tuna) {
    enter(t);
    t.printers.looking = true;
    let none: Vec<String> = Vec::new();
    let call = Call::new(CUPS, "/", HELPER, "DevicesGet").args((0i32, 0i32, none.clone(), none));
    t.bus.call(call, |t, answer, ev| {
        t.printers.looking = false;
        match answer {
            Ok(answer) => {
                t.printers.devices = answer.child_value(1).get().map(devices).unwrap_or_default()
            }
            Err(why) => {
                eprintln!("tuna-settings: DevicesGet: {why}");
                ev.toast("Couldn’t look for printers");
            }
        }
    });
}

/// The helper answers with one flat list, such as `device-uri:0`.
fn devices(all: HashMap<String, String>) -> Vec<Device> {
    let get = |name: &str, n: usize| all.get(&format!("{name}:{n}")).cloned().unwrap_or_default();
    let mut found: Vec<Device> = Vec::new();
    for n in (0..).take_while(|n| all.contains_key(&format!("device-uri:{n}"))) {
        let device = Device {
            uri: get("device-uri", n),
            name: get("device-info", n),
            model: get("device-make-and-model", n),
            id: get("device-id", n),
            location: get("device-location", n),
        };
        // Ones without an address are only ways a printer could be connected.
        if device.uri.contains(':') && !found.iter().any(|d| d.uri == device.uri) {
            found.push(device);
        }
    }
    found
}

pub fn add(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let State {
        devices,
        looking,
        adding,
        address,
        ..
    } = &t.printers;
    let about = match (looking, devices.is_empty()) {
        (true, _) => "Looking for printers…",
        (false, true) => "No printers were found.",
        _ => "",
    };
    let rows = devices.iter().enumerate().map(|(i, device)| {
        let shown = if device.name.is_empty() {
            &device.model
        } else {
            &device.name
        };
        let about = if device.location.is_empty() {
            &device.uri
        } else {
            &device.location
        };
        let device = device.clone();
        ActionRow::new(format!("device-{i}"), shown.clone())
            .subtitle(about.clone())
            .enabled(!adding)
            .on_activated(move |t: &mut Tuna, _| add_device(t, device.clone()))
    });
    let known = Device {
        uri: full_address(address),
        name: String::new(),
        ..Default::default()
    };
    page.group(group("Printers Found").description(about).rows(rows))
        .group(
            group("By Address")
                .description(
                    "Such as printer.example.com, or a whole address like socket://10.0.0.5",
                )
                .row(
                    EntryRow::new("printer-address", "Address")
                        .text(address.clone())
                        .on_change(|t: &mut Tuna, text, _| {
                            t.printers.address = text;
                        }),
                )
                .row(
                    ButtonRow::new("printer-address-add", "Add")
                        .enabled(!adding && !address.trim().is_empty())
                        .on_activated(move |t: &mut Tuna, _| add_device(t, known.clone())),
                ),
        )
}

fn full_address(text: &str) -> String {
    let text = text.trim();
    if text.is_empty() || text.contains("://") {
        text.into()
    } else {
        format!("ipp://{text}/ipp/print")
    }
}

/// Such printers say themselves what they can do.
fn needs_no_driver(uri: &str) -> bool {
    uri.starts_with("ipp://")
        || uri.starts_with("ipps://")
        || (uri.starts_with("dnssd://") && uri.contains("_ipp"))
}

/// A name CUPS accepts, that no printer has yet.
fn free_name(t: &Tuna, device: &Device) -> String {
    let address = device.uri.split("://").nth(1).unwrap_or_default();
    let address = address.split('/').next().unwrap_or_default();
    let wanted = [&device.name, &device.model, address]
        .into_iter()
        .find(|n| !n.trim().is_empty());
    let plain = |c: char| if c.is_ascii_alphanumeric() { c } else { '-' };
    let name: String = wanted
        .map_or("Printer", |n| n.trim())
        .chars()
        .map(plain)
        .take(100)
        .collect();
    let taken = |name: &str| {
        let all = t.printers.all.iter().flat_map(|a| &a.printers);
        // Names differing only in case are the same.
        all.into_iter()
            .any(|p| p.text("printer-name").eq_ignore_ascii_case(name))
    };
    let mut names = std::iter::once(name.clone()).chain((2..).map(|n| format!("{name}-{n}")));
    names.find(|n| !taken(n)).unwrap_or(name)
}

fn add_device(t: &mut Tuna, device: Device) {
    if needs_no_driver(&device.uri) {
        return add_with(t, &device, "everywhere");
    }
    let id = device.id.clone();
    let best = move || {
        let request = Request::new(GET_DRIVERS).text("ppd-device-id", &id);
        let found = request
            .send()
            .filter(|_| !id.is_empty())
            .unwrap_or_default();
        found.first().map(|d| d.text("ppd-name"))
    };
    t.printers.adding = true;
    t.bus.background(best, move |t, driver, _| {
        t.printers.adding = false;
        match driver {
            Some(driver) => add_with(t, &device, &driver),
            None => pick_driver(t, move |t, driver| add_with(t, &device, &driver)),
        }
    });
}

fn add_with(t: &mut Tuna, device: &Device, driver: &str) {
    t.printers.adding = true;
    let name = free_name(t, device);
    let args = (
        name.as_str(),
        device.uri.as_str(),
        driver,
        device.name.as_str(),
        device.location.as_str(),
    );
    ask(t, "PrinterAdd", args, {
        let name = name.clone();
        move |t, added, ev| {
            t.printers.adding = false;
            if added {
                // New ones are off.
                tell(t, "PrinterSetEnabled", (name.as_str(), true));
                tell(t, "PrinterSetAcceptJobs", (name.as_str(), true, ""));
                t.printers.address.clear();
                t.open("printers", ev);
            }
        }
    });
}

/// Asks for one of the drivers CUPS has.
fn pick_driver(t: &mut Tuna, then: impl Fn(&mut Tuna, String) + Send + Sync + 'static) {
    let then = Arc::new(then);
    let all = || {
        Request::new(GET_DRIVERS)
            .keywords("requested-attributes", &["ppd-name", "ppd-make-and-model"])
            .send()
    };
    t.bus.background(all, move |t, drivers, ev| {
        let mut items: Vec<_> = drivers
            .into_iter()
            .flatten()
            .map(|d| Item::new(d.text("ppd-name"), d.text("ppd-make-and-model")))
            .collect();
        if items.is_empty() {
            return ev.toast("There are no drivers");
        }
        items.sort_by_key(|i| i.title.to_lowercase());
        t.picker = Some(Picker::new(
            "Choose a Driver",
            items,
            "",
            move |t, driver, _| then(t, driver),
        ));
    });
}

#[cfg(test)]
pub fn sample(t: &mut Tuna) {
    use crate::ipp::Value::{Number, Text};
    let text = |s: &str| vec![Text(s.into())];
    let printer = Attributes::from([
        ("printer-name", text("Office")),
        ("printer-info", text("Office Printer")),
        ("printer-state", vec![Number(3)]),
        ("printer-type", vec![Number(0)]),
        (
            "sides-supported",
            vec![Text("one-sided".into()), Text("two-sided-long-edge".into())],
        ),
        ("sides-default", text("one-sided")),
    ]);
    let job = Attributes::from([
        ("job-id", vec![Number(7)]),
        ("job-name", text("Letter")),
        ("job-printer-uri", text("ipp://localhost/printers/Office")),
    ]);
    t.printers.all = Some(Queues {
        printers: vec![printer],
        jobs: vec![job],
    });
    t.printers.open = "Office".into();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words() {
        assert_eq!(word("media", "iso_a4_210x297mm"), "A4 (210 × 297 mm)");
        assert_eq!(word("media", "na_letter_8.5x11in"), "Letter (8.5 × 11 in)");
        assert_eq!(word("print-quality", "5"), "High");
        assert_eq!(
            full_address("printer.local"),
            "ipp://printer.local/ipp/print"
        );
        assert_eq!(full_address("socket://10.0.0.5"), "socket://10.0.0.5");
    }

    #[test]
    fn devices_are_read() {
        let all = [
            ("device-uri:0", "lpd"),
            ("device-uri:1", "usb://A/B"),
            ("device-info:1", "A B"),
        ];
        let found = devices(all.map(|(k, v)| (k.into(), v.into())).into());
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "A B");
    }
}
