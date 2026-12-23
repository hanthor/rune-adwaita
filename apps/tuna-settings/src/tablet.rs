//! Drawing tablets and their pens.

use std::path::Path;

use adw::prelude::*;
use gio::glib;

use crate::Tuna;
use crate::keys::kept;
use crate::panels::group;

const TABLET: &str = "org.gnome.desktop.peripherals.tablet";
const STYLUS: &str = "org.gnome.desktop.peripherals.tablet.stylus";
const PAD: &str = "org.gnome.desktop.peripherals.tablet.pad-button";

#[derive(Default)]
pub struct State {
    tablets: Vec<Tablet>,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Tablet {
    name: String,
    /// `vendor:product`, as its settings are filed.
    id: String,
    /// Can be turned around for left-handed people.
    turns: bool,
    /// Draws on a screen of its own.
    screen: bool,
    /// How many buttons it has.
    buttons: u8,
    /// Serial numbers of the pens used with it, as far as GNOME Settings noted them.
    pens: Vec<String>,
}

impl Tablet {
    fn key(&self, name: &'static str) -> Key {
        let path = format!("/org/gnome/desktop/peripherals/tablets/{}/", self.id);
        Key {
            schema: TABLET,
            path: Some(kept(&path)),
            name,
        }
    }

    fn button(&self, n: u8, name: &'static str) -> Key {
        let letter = char::from(b'A' + n);
        let path = format!(
            "/org/gnome/desktop/peripherals/tablets/{}/button{letter}/",
            self.id
        );
        Key {
            schema: PAD,
            path: Some(kept(&path)),
            name,
        }
    }
}

/// Looks for the tablets there are.
pub fn enter(t: &mut Tuna) {
    let cache = glib::user_cache_dir().join("gnome-control-center/wacom/devices");
    t.bus.background(
        move || {
            let devices = std::fs::read_to_string("/proc/bus/input/devices").unwrap_or_default();
            let mut all = plugged(&devices, is_tablet);
            let pens = glib::KeyFile::new();
            // It isn't there before a pen was used in GNOME Settings.
            let noted = pens.load_from_file(cache, glib::KeyFileFlags::NONE).is_ok();
            for tablet in &mut all {
                describe(tablet, Path::new("/usr/share/libwacom"));
                if noted && let Ok(list) = pens.string_list(&tablet.id, "Styli") {
                    tablet.pens = list.iter().map(ToString::to_string).collect();
                }
            }
            all
        },
        |t, all, _| t.tablet.tablets = all,
    );
}

/// Whether udev says that this input device (`event3`) is a tablet.
fn is_tablet(event: &str) -> bool {
    let number = std::fs::read_to_string(format!("/sys/class/input/{event}/dev"));
    let about =
        number.and_then(|n| std::fs::read_to_string(format!("/run/udev/data/c{}", n.trim())));
    about.is_ok_and(|a| a.lines().any(|l| l == "E:ID_INPUT_TABLET=1"))
}

/// The tablets in the kernel's list of input devices, each once.
fn plugged(devices: &str, is_tablet: impl Fn(&str) -> bool) -> Vec<Tablet> {
    let mut all: Vec<Tablet> = Vec::new();
    for device in devices.split("\n\n") {
        let line = |start: &str| {
            device
                .lines()
                .find_map(|l| l.strip_prefix(start))
                .unwrap_or_default()
        };
        let part = |name: &str| {
            let ids = line("I: ").split_whitespace();
            ids.filter_map(|w| w.strip_prefix(name))
                .next()
                .unwrap_or_default()
                .to_lowercase()
        };
        let id = format!("{}:{}", part("Vendor="), part("Product="));
        let mut events = line("H: Handlers=")
            .split_whitespace()
            .filter(|h| h.starts_with("event"));
        if events.any(&is_tablet) && !all.iter().any(|t| t.id == id) {
            let name = line("N: Name=").trim_matches('"');
            let name = name.strip_suffix(" Pen").unwrap_or(name).to_owned();
            all.push(Tablet {
                name,
                id,
                ..Tablet::default()
            });
        }
    }
    all
}

/// Adds what libwacom's files know about a tablet.
fn describe(tablet: &mut Tablet, dir: &Path) {
    let files = std::fs::read_dir(dir).into_iter().flatten().flatten();
    for file in files
        .map(|f| f.path())
        .filter(|p| p.extension().is_some_and(|e| e == "tablet"))
    {
        let text = std::fs::read_to_string(file).unwrap_or_default();
        if learn(tablet, &text) {
            return;
        }
    }
}

fn learn(tablet: &mut Tablet, text: &str) -> bool {
    let value = |key: &str| {
        text.lines()
            .find_map(|l| l.strip_prefix(key)?.trim_start().strip_prefix('='))
            .unwrap_or_default()
            .trim()
    };
    let fits = |m: &str| {
        let mut parts = m.trim().split(':');
        let _bus = parts.next();
        let id = [parts.next(), parts.next()]
            .map(|p| p.unwrap_or_default().to_lowercase())
            .join(":");
        id == tablet.id
    };
    if !value("DeviceMatch").split([';', '|']).any(fits) {
        return false;
    }
    tablet.name = value("Name").to_owned();
    tablet.turns = value("Reversible") == "true";
    tablet.screen = value("IntegratedIn")
        .split(';')
        .any(|i| matches!(i, "Display" | "System"));
    let sides = ["Left", "Right", "Top", "Bottom"]
        .iter()
        .flat_map(|s| value(s).split(';'));
    let count = sides.filter(|b| b.len() == 1).count();
    tablet.buttons = u8::try_from(count).unwrap_or(0).min(26);
    true
}

pub fn panel(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    if t.tablet.tablets.is_empty() {
        let status = StatusPage::new("input-tablet-symbolic", "No Drawing Tablet");
        return Page::status(
            "Drawing Tablet",
            status.description("Plug in or turn on a drawing tablet to set it up."),
        );
    }
    t.tablet
        .tablets
        .iter()
        .fold(page, |page, tablet| one(t, page, tablet))
}

fn one(t: &Tuna, page: Page<Tuna>, tablet: &Tablet) -> Page<Tuna> {
    let s = &t.settings;
    let at = &tablet.id;
    let (mapping, keep, left, output) = (
        tablet.key("mapping"),
        tablet.key("keep-aspect"),
        tablet.key("left-handed"),
        tablet.key("output"),
    );
    let screens = crate::displays::screens(&t.bus);
    let now = s.strings(output);
    let chosen = |spec: &[String]| {
        now.len() >= 3
            && spec[..3] == now[..3]
            && now.get(3).is_none_or(|c| c.is_empty() || *c == spec[3])
    };
    let selected = screens.iter().position(|(spec, _)| chosen(spec));
    let mut choices = vec![Choice::new(
        "",
        if tablet.screen {
            "Automatic"
        } else {
            "All Screens"
        },
    )];
    choices.extend(
        screens
            .iter()
            .enumerate()
            .map(|(i, (_, name))| Choice::new(i.to_string(), name.clone())),
    );
    let specs: Vec<Vec<String>> = screens.into_iter().map(|s| s.0).collect();
    let page = page.group(
        group(&tablet.name)
            .row(
                SwitchRow::new(format!("tablet-absolute-{at}"), "Tablet Mode")
                    .subtitle("Each place on the tablet is a place on the screen. Otherwise the pen moves the pointer like a mouse.")
                    .visible(!tablet.screen)
                    .active(s.string(mapping) != "relative")
                    .enabled(s.is_writable(mapping))
                    .on_toggle(move |t: &mut Tuna, on, ev| {
                        t.set(ev, |s| s.set_string(mapping, if on { "absolute" } else { "relative" }));
                    }),
            )
            .row(
                ComboRow::new(format!("tablet-output-{at}"), "Screen", choices)
                    .selected(selected.map(|i| i.to_string()).unwrap_or_default())
                    .enabled(s.is_writable(output))
                    .on_select(move |t: &mut Tuna, id, ev| {
                        let spec = id.parse::<usize>().ok().and_then(|i| specs.get(i).cloned());
                        let spec = spec.unwrap_or_else(|| vec![String::new(); 4]);
                        t.set(ev, |s| s.set_strings(output, &spec));
                    }),
            )
            .row(
                SwitchRow::new(format!("tablet-keep-{at}"), "Keep Aspect Ratio")
                    .subtitle("Uses only the part of the tablet that has the screen’s shape")
                    .visible(!tablet.screen)
                    .bind(s, keep),
            )
            .row(
                SwitchRow::new(format!("tablet-left-{at}"), "Left-Handed")
                    .subtitle("Turn the tablet around, with its buttons on the right")
                    .visible(tablet.turns)
                    .bind(s, left),
            ),
    );
    let does = [
        ("none", "Nothing"),
        ("help", "Show Help"),
        ("switch-monitor", "Switch Screen"),
        ("keybinding", "Send Keys"),
    ];
    let page = if tablet.buttons == 0 {
        page
    } else {
        page.group(
            (0..tablet.buttons).fold(group("Tablet Buttons"), |rows, n| {
                let title = format!("Button {}", char::from(b'A' + n));
                let (what, keys) = action(
                    t,
                    title,
                    tablet.button(n, "action"),
                    tablet.button(n, "keybinding"),
                    &does,
                );
                rows.row(what).row(keys)
            }),
        )
    };
    // The pens without a serial number share one group of settings.
    let shared = (format!("default-{at}"), "Pen".to_owned());
    let own = tablet
        .pens
        .iter()
        .map(|p| (p.clone(), format!("Pen {}", p.to_uppercase())));
    std::iter::once(shared)
        .chain(own)
        .fold(page, |page, (id, name)| page.group(pen(t, &name, &id)))
}

/// What a button does, and the keys it sends.
fn action(
    t: &Tuna,
    title: String,
    action: Key,
    keys: Key,
    does: &[(&'static str, &'static str)],
) -> (ComboRow<Tuna>, ActionRow<Tuna>) {
    let s = &t.settings;
    let place = action.path.unwrap_or_default();
    let sends = title.clone();
    let combo = ComboRow::new(
        format!("{place}{}", action.name),
        title.clone(),
        does.iter().copied(),
    )
    .bind(s, action);
    let row = ActionRow::new(format!("{place}{}", keys.name), format!("Keys of {title}"))
        .visible(s.string(action) == "keybinding")
        .shortcut(s.string(keys))
        .on_activated(move |t: &mut Tuna, ev| crate::typing::choose_keys(t, keys, &sends, ev));
    (combo, row)
}

/// How soft or firm a pen is: the curve that turns its pressure into a line.
fn curve(firmness: f64) -> [i32; 4] {
    let f = firmness.clamp(-100.0, 100.0).round() as i32;
    if f >= 0 {
        [f, 0, 100, 100 - f]
    } else {
        [0, -f, 100 + f, 100]
    }
}

fn firmness(curve: &[i32]) -> f64 {
    match curve {
        [x, 0, ..] => f64::from(*x),
        [0, y, ..] => f64::from(-y),
        _ => 0.0,
    }
}

fn pen(t: &Tuna, name: &str, id: &str) -> PreferencesGroup<Tuna> {
    let s = &t.settings;
    let path = kept(&format!("/org/gnome/desktop/peripherals/stylus/{id}/"));
    let key = |name| Key {
        schema: STYLUS,
        path: Some(path),
        name,
    };
    let pressure = |of: Key, title: &str| {
        let now: Vec<i32> = s.variant(of).and_then(|v| v.get()).unwrap_or_default();
        SliderRow::new(format!("{path}{}", of.name), title, -100.0, 100.0)
            .step(1.0)
            .ends("Soft", "Firm")
            .value(firmness(&now))
            .enabled(s.is_writable(of))
            .on_change(move |t: &mut Tuna, to, ev| {
                t.set(ev, |s| {
                    s.set_variant(
                        of,
                        &glib::prelude::ToVariant::to_variant(&curve(to).to_vec()),
                    )
                });
            })
    };
    let does = [
        ("default", "Default"),
        ("middle", "Middle Click"),
        ("right", "Right Click"),
        ("back", "Back"),
        ("forward", "Forward"),
        ("switch-monitor", "Switch Screen"),
        ("keybinding", "Send Keys"),
    ];
    let rows = group(name)
        .row(pressure(key("pressure-curve"), "Tip Pressure"))
        .row(pressure(key("eraser-pressure-curve"), "Eraser Pressure"));
    let buttons = [
        ("Lower Button", "button-action", "button-keybinding"),
        (
            "Upper Button",
            "secondary-button-action",
            "secondary-button-keybinding",
        ),
        (
            "Third Button",
            "tertiary-button-action",
            "tertiary-button-keybinding",
        ),
    ];
    buttons.into_iter().fold(rows, |rows, (title, what, keys)| {
        let (what, keys) = action(t, title.to_owned(), key(what), key(keys), &does);
        rows.row(what).row(keys)
    })
}

#[cfg(test)]
pub fn sample(t: &mut Tuna) {
    let mut tablet = Tablet {
        id: "056a:0375".into(),
        ..Tablet::default()
    };
    assert!(learn(&mut tablet, tests::INTUOS));
    t.tablet.tablets = vec![tablet];
}

#[cfg(test)]
mod tests {
    use super::*;

    pub const INTUOS: &str = "[Device]\nName=Wacom Intuos M\nDeviceMatch=usb:056a:0374;usb:056A:0375\n[Features]\nReversible=true\n[Buttons]\nTop=A;B;C;D\n";

    #[test]
    fn tablets_are_found_once() {
        let list = "I: Bus=0003 Vendor=056a Product=0375 Version=0110\nN: Name=\"Wacom Intuos M Pen\"\nH: Handlers=mouse0 event3 \n\n\
                    I: Bus=0003 Vendor=056a Product=0375 Version=0110\nN: Name=\"Wacom Intuos M Pad\"\nH: Handlers=event4 js0 \n\n\
                    I: Bus=0011 Vendor=0001 Product=0001 Version=ab41\nN: Name=\"Keyboard\"\nH: Handlers=sysrq kbd event0 \n";
        let mut found = plugged(list, |e| e != "event0");
        assert_eq!(found.len(), 1);
        assert!(learn(&mut found[0], INTUOS));
        assert_eq!(
            (found[0].name.as_str(), found[0].buttons, found[0].turns),
            ("Wacom Intuos M", 4, true)
        );
    }

    #[test]
    fn pressure_goes_both_ways() {
        for f in [-100.0, -40.0, 0.0, 25.0, 100.0] {
            assert_eq!(firmness(&curve(f)), f);
        }
        assert_eq!(curve(0.0), [0, 0, 100, 100]);
    }
}
