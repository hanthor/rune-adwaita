//! Thunderbolt devices, through bolt, and how well the hardware is protected, through fwupd.

use std::collections::HashMap;

use adw::Build;
use adw::prelude::*;
use gio::glib::{self, Variant};
use rune::{El, col, row, text};

use crate::Tuna;
use crate::bus::{BOLT, Call, FWUPD, Object};
use crate::panels::group;

pub const BOLT_ROOT: &str = "/org/freedesktop/bolt";
pub const BOLT_MANAGER: &str = "org.freedesktop.bolt1.Manager";
pub const BOLT_DEVICE: &str = "org.freedesktop.bolt1.Device";
pub const FIRMWARE: &str = "org.freedesktop.fwupd";

/// What fwupd answered.
#[derive(Default)]
pub struct State {
    checks: Option<Vec<Check>>,
    events: Vec<Check>,
    shown: Option<Shown>,
}

pub fn thunderbolt(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let none = |about: &str| {
        let icon = "org.gnome.Settings-thunderbolt-access-symbolic";
        let status = StatusPage::new(icon, "No Thunderbolt Support").description(about);
        Page::status("Thunderbolt", status)
    };
    let Some(manager) = t.bus.object(BOLT, BOLT_ROOT, BOLT_MANAGER) else {
        return none("The Thunderbolt service isn’t installed or doesn’t answer.");
    };
    let level = manager.string("SecurityLevel");
    if level.is_empty() || level == "unknown" {
        return none("Thunderbolt security level could not be determined.");
    }
    let access = manager.string("AuthMode") == "enabled";
    let fixed = match level.as_str() {
        "none" => Some("Direct access is always allowed by this computer’s firmware."),
        "dponly" | "usbonly" => Some("Only USB and DisplayPort devices can be attached."),
        _ => None,
    };
    let page = page.group(
        group("Direct Access").row(
            SwitchRow::new(
                "bolt-access",
                "Allow direct access to devices such as docks and external GPUs",
            )
            .subtitle(fixed.unwrap_or_default())
            .active(access)
            .enabled(fixed.is_none())
            .on_toggle(|t: &mut Tuna, on, _| {
                let mode = if on { "enabled" } else { "disabled" };
                let call = Call::set(BOLT, BOLT_ROOT, BOLT_MANAGER, "AuthMode", mode);
                t.bus.tell(call, "Couldn’t change direct access");
            }),
        ),
    );
    let mut devices: Vec<_> = t
        .bus
        .objects(BOLT, BOLT_DEVICE)
        .filter(|d| d.string("Type") != "host")
        .collect();
    devices.sort_by_key(|d| (d.string("Name"), d.path.to_owned()));
    if devices.is_empty() {
        return page.group(group("Devices").placeholder("No devices attached"));
    }
    let row = |d: &Object<'_>| {
        let (uid, stored) = (d.string("Uid"), d.bool("Stored"));
        let status = d.string("Status");
        let shown = match status.as_str() {
            "connected" => "Waiting to be allowed",
            "authorized" => "Connected",
            "connecting" | "authorizing" => "Connecting…",
            "auth-error" => "Couldn’t be connected",
            _ => "Not connected",
        };
        let label = d.string("Label");
        let name = match label.is_empty() {
            true => [d.string("Vendor"), d.string("Name")]
                .join(" ")
                .trim()
                .to_owned(),
            false => label,
        };
        let waiting = matches!(status.as_str(), "connected" | "auth-error");
        let (allow, forget, at) = (uid.clone(), uid.clone(), d.path.to_owned());
        ExpanderRow::new(format!("bolt-{uid}"), name)
            .subtitle(shown)
            .row(ActionRow::new(format!("bolt-id-{uid}"), "Identifier").subtitle(uid))
            .row(
                ButtonRow::new(format!("bolt-allow-{allow}"), "Allow and Connect")
                    .visible(waiting)
                    .enabled(access)
                    .on_activated(move |t: &mut Tuna, _| {
                        // One that is remembered needs no more than letting it in again.
                        let call = if stored {
                            Call::new(BOLT, at.as_str(), BOLT_DEVICE, "Authorize").args(("",))
                        } else {
                            Call::new(BOLT, BOLT_ROOT, BOLT_MANAGER, "EnrollDevice").args((
                                allow.as_str(),
                                "default",
                                "",
                            ))
                        };
                        t.bus.tell(call, "Couldn’t connect the device");
                    }),
            )
            .row(
                ButtonRow::new(format!("bolt-forget-{forget}"), "Forget Device")
                    .destructive()
                    .visible(stored)
                    .on_activated(move |t: &mut Tuna, _| {
                        let call = Call::new(BOLT, BOLT_ROOT, BOLT_MANAGER, "ForgetDevice")
                            .args((forget.as_str(),));
                        t.bus.tell(call, "Couldn’t forget the device");
                    }),
            )
    };
    let (known, new): (Vec<_>, Vec<_>) = devices.iter().partition(|d| d.bool("Stored"));
    let page = if new.is_empty() {
        page
    } else {
        page.group(group("Pending Devices").rows(new.into_iter().map(row)))
    };
    if known.is_empty() {
        return page;
    }
    page.group(group("Devices").rows(known.into_iter().map(row)))
}

/// One of the things fwupd checks, or a change of it.
#[derive(Clone, Debug, Default, PartialEq)]
struct Check {
    id: String,
    title: String,
    about: String,
    level: u32,
    passed: bool,
    outdated: bool,
    result: u32,
    before: u32,
    flags: u64,
    when: i64,
}

fn read(all: &Variant) -> Vec<Check> {
    let all: Vec<HashMap<String, Variant>> = all.child_value(0).get().unwrap_or_default();
    all.iter()
        .map(check)
        .filter(|c| !c.id.is_empty() && !c.title.is_empty())
        .collect()
}

fn check(from: &HashMap<String, Variant>) -> Check {
    let text = |key: &str| {
        from.get(key)
            .and_then(|v| v.get::<String>())
            .unwrap_or_default()
    };
    // Whole numbers of whatever size.
    let number = |key: &str| {
        let v = from.get(key)?;
        v.get::<u64>().or_else(|| v.get::<u32>().map(u64::from))
    };
    let flags = number("Flags").unwrap_or(0);
    let small = |key: &str| number(key).and_then(|n| u32::try_from(n).ok()).unwrap_or(0);
    let summary = text("Summary");
    Check {
        id: text("AppstreamId"),
        title: if summary.is_empty() {
            text("Name")
        } else {
            summary
        },
        about: text("Description"),
        level: small("HsiLevel"),
        passed: flags & 1 != 0,
        outdated: flags & 2 != 0,
        result: small("HsiResult"),
        before: small("HsiResultFallback"),
        flags,
        when: number("Created")
            .and_then(|n| i64::try_from(n).ok())
            .unwrap_or(0),
    }
}

fn result(result: u32) -> &'static str {
    match result {
        1 => "Enabled",
        2 => "Not Enabled",
        3 => "Valid",
        4 => "Not Valid",
        5 => "Locked",
        6 => "Not Locked",
        7 => "Encrypted",
        8 => "Not Encrypted",
        9 => "Tainted",
        10 => "Not Tainted",
        11 => "Found",
        12 => "Not Found",
        13 => "Supported",
        14 => "Not Supported",
        _ => "Unknown",
    }
}

/// Asks fwupd what it knows, when the page opens.
pub fn enter(t: &mut Tuna) {
    let ask = |method| Call::new(FWUPD, "/", FIRMWARE, method);
    t.bus.call(ask("GetHostSecurityAttrs"), |t, answer, _| {
        t.hardware.checks = Some(answer.map(|a| read(&a)).unwrap_or_default());
    });
    t.bus.call(
        ask("GetHostSecurityEvents").args((100u32,)),
        |t, answer, _| {
            t.hardware.events = answer.map(|a| read(&a)).unwrap_or_default();
        },
    );
}

/// The level in an id such as "HSI:2! (v1.9.5)"; none when it couldn't be found out.
fn level(id: &str) -> Option<u32> {
    let rest = id.strip_prefix("HSI:")?;
    let end = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    rest[..end].parse().ok()
}

const SECURE_BOOT: &str = "org.fwupd.hsi.Uefi.SecureBoot";

/// How good something is, for its color.
#[derive(Clone, Copy)]
enum Grade {
    Good,
    Fair,
    Bad,
    Unknown,
}

/// An icon in a tinted circle.
struct Badge(&'static str, Grade);

impl Widget<Tuna> for Badge {
    fn build(self: Box<Self>, b: &mut Build<'_, Tuna>) -> El {
        let s = b.style;
        let (fg, bg) = match self.1 {
            Grade::Good => (s.success, s.success.alpha(0.25)),
            Grade::Fair => (s.warning, s.warning.alpha(0.25)),
            Grade::Bad => (s.destructive, s.destructive.alpha(0.25)),
            Grade::Unknown => (s.tint(0.4), s.tint(0.4)),
        };
        let circle = row().size(64.0, 64.0).radius(32.0).center().fill(bg);
        circle
            .child(adw::icon::symbolic(self.0, 32.0, fg))
            .a11y_hidden()
    }
}

/// While fwupd is asked.
struct Busy;

impl Widget<Tuna> for Busy {
    fn build(self: Box<Self>, b: &mut Build<'_, Tuna>) -> El {
        let spinner = Box::new(Spinner::new(64.0));
        row().w_full().h(400.0).center().child(spinner.build(b))
    }
}

/// One of the things the page sums up, and what its dialog says.
struct Summary {
    icon: &'static str,
    grade: Grade,
    title: &'static str,
    about: &'static str,
    more: &'static str,
}

fn protection(level: Option<u32>) -> Summary {
    match level {
        Some(0) => Summary {
            icon: "dialog-warning-symbolic",
            grade: Grade::Bad,
            title: "Security Checks Failed",
            about: "Hardware does not pass basic security checks.",
            more: "Hardware does not pass checks. This means that you are not protected against \
                   common hardware security issues.\n\nIt may be possible to resolve hardware \
                   security issues by updating your firmware or changing device configuration \
                   options. However, failures can stem from the physical hardware itself and may \
                   not be fixable.",
        },
        Some(1) => Summary {
            icon: "channel-secure-symbolic",
            grade: Grade::Fair,
            title: "Basic Security Checks Passed",
            about: "Hardware has a basic level of protection.",
            more: "This device meets basic security requirements and has protection against some \
                   hardware security threats. However, it lacks other recommended protections.",
        },
        Some(_) => Summary {
            icon: "security-high-symbolic",
            grade: Grade::Good,
            title: "Protected",
            about: "Hardware has a strong level of protection.",
            more: "This device passes current security tests. It is protected against the \
                   majority of hardware security threats.",
        },
        None => Summary {
            icon: "dialog-question-symbolic",
            grade: Grade::Unknown,
            title: "Security Checks Unavailable",
            about: "Security levels are not available for this device.",
            more: "Device security checks are not available for this device. It is not possible \
                   to tell whether it meets hardware security requirements.",
        },
    }
}

fn secure_boot(checks: &[Check]) -> Summary {
    let passed = |id: &str| {
        let check = checks.iter().find(|c| c.id == id && c.level == 1);
        check.is_some_and(|c| c.passed)
    };
    match (passed(SECURE_BOOT), passed("org.fwupd.hsi.Uefi.Pk")) {
        (true, true) => Summary {
            icon: "channel-secure-symbolic",
            grade: Grade::Good,
            title: "Secure Boot is Active",
            about: "Protected against malicious software when the device starts.",
            more: "Secure boot prevents malicious software from being loaded when the device \
                   starts. It is currently turned on and is functioning correctly.",
        },
        (true, false) => Summary {
            icon: "channel-insecure-symbolic",
            grade: Grade::Bad,
            title: "Secure Boot has Problems",
            about: "Some protection when the device is started.",
            more: "Secure boot prevents malicious software from being loaded when the device \
                   starts. It is currently turned on, but will not work due to having an invalid \
                   key.\n\nSecure boot problems can often be resolved from your device's UEFI \
                   firmware settings (BIOS) and your hardware manufacturer may provide \
                   information on how to do this.\n\nFor help, contact your hardware \
                   manufacturer or IT support provider.",
        },
        _ => Summary {
            icon: "channel-insecure-symbolic",
            grade: Grade::Bad,
            title: "Secure Boot is Off",
            about: "No protection when the device is started.",
            more: "Secure boot prevents malicious software from being loaded when the device \
                   starts. It is currently turned off.\n\nSecure boot can often be turned on \
                   from your device's UEFI firmware settings (BIOS). For help, contact your \
                   hardware manufacturer or IT support provider.",
        },
    }
}

/// The two summaries, as buttons side by side.
struct Cards([(Shown, Summary); 2]);

impl Widget<Tuna> for Cards {
    fn build(self: Box<Self>, b: &mut Build<'_, Tuna>) -> El {
        let s = b.style;
        let cards = self.0.map(|(shown, sum)| {
            let words =
                |words: &str, font| text(words).font(font).wrap().align(rune::Align::Center);
            let title = words(sum.title, s.heading());
            let about = words(sum.about, s.label(LabelStyle::Caption));
            let card = col()
                .key(sum.title)
                .grow(1.0)
                .w(0.0)
                .items_center()
                .px(12.0)
                .py(24.0)
                .gap(6.0)
                .child(Box::new(Badge(sum.icon, sum.grade)).build(b).mb(6.0))
                .child(title)
                .child(about);
            s.card(card)
                .hover(s.tint(0.03))
                .press(s.tint(0.08))
                .role("button")
                .label(format!("{}: {}", sum.title, sum.about))
                .focusable(true)
                .on_press(b.press(move |t: &mut Tuna, _| t.hardware.shown = Some(shown)))
        });
        row().w_full().items_stretch().gap(24.0).children(cards)
    }
}

/// What a dialog tells more about.
#[derive(Clone, Copy, PartialEq)]
enum Shown {
    Protection,
    Boot,
    Help,
}

fn known(t: &Tuna) -> Option<u32> {
    let firmware = t.bus.object(FWUPD, "/", FIRMWARE)?;
    level(&firmware.string("HostSecurityId"))
}

pub fn security(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let page = page.header_end(
        Button::icon(
            "security-help",
            "help-about-symbolic",
            "About Device Security",
        )
        .on_press(|t: &mut Tuna, _| t.hardware.shown = Some(Shown::Help)),
    );
    let checks = match &t.hardware.checks {
        None => return page.group(PreferencesGroup::new().widget(Busy)),
        Some(checks) if checks.is_empty() => {
            let status = StatusPage::new("security-high-symbolic", "Device Security Unavailable");
            return Page::status(
                "Device Security",
                status.description(
                    "Device Security is only available on physical hardware. No physical hardware \
                     has been detected.",
                ),
            );
        }
        Some(checks) => checks,
    };
    let cards = Cards([
        (Shown::Protection, protection(known(t))),
        (Shown::Boot, secure_boot(checks)),
    ]);
    let events = &t.hardware.events;
    let events = events.iter().filter(|e| e.result != 0 && e.before != 0);
    let events: Vec<_> = events
        .enumerate()
        .map(|(i, e)| {
            let when = glib::DateTime::from_unix_local(e.when);
            let when = when.and_then(|d| d.format("%Y-%m-%d %H:%M:%S"));
            let mark = Mark(e.passed);
            let key = format!("event-{i}");
            let when = when.map(String::from).unwrap_or_default();
            if e.about.is_empty() {
                let row = ActionRow::new(key, e.title.clone());
                return Entry::Plain(row.subtitle(when).prefix(mark));
            }
            let about = format!(
                "{}\n\n{} → {}{}",
                e.about.trim(),
                result(e.before),
                result(e.result),
                e.reason()
            );
            Entry::More(
                ExpanderRow::new(key.clone(), e.title.clone())
                    .subtitle(when)
                    .prefix(mark)
                    .row(ActionRow::new(format!("{key}-about"), "").subtitle(about)),
            )
        })
        .collect();
    let log = group("Security Events");
    page.group(PreferencesGroup::new().widget(cards))
        .group(if events.is_empty() {
            let status = StatusPage::new("document-open-recent-symbolic", "No Events");
            log.row(crate::art::Tall(status.compact(), 240.0))
        } else {
            events
                .into_iter()
                .fold(log.separate_rows(), |log, e| match e {
                    Entry::Plain(row) => log.row(row),
                    Entry::More(row) => log.row(row),
                })
        })
}

enum Entry {
    Plain(ActionRow<Tuna>),
    More(ExpanderRow<Tuna>),
}

/// Whether a check passed.
struct Mark(bool);

impl Widget<Tuna> for Mark {
    fn build(self: Box<Self>, b: &mut Build<'_, Tuna>) -> El {
        let s = b.style;
        if self.0 {
            adw::icon::symbolic("check-plain-symbolic", 16.0, s.success)
        } else {
            adw::icon::symbolic("process-stop-symbolic", 16.0, s.destructive)
        }
    }
}

impl Check {
    /// What may have made it fail.
    fn reason(&self) -> &'static str {
        const FIRMWARE: u64 = 1 << 12;
        const MAKER: u64 = 1 << 11;
        const SYSTEM: u64 = 1 << 13;
        let has = |flag| self.flags & flag != 0;
        match () {
            () if self.passed => "",
            () if has(MAKER) && has(FIRMWARE) => {
                "\n\nThis issue could have been caused by a change in UEFI firmware settings, an \
                 operating system configuration change, or because of malicious software on this \
                 system."
            }
            () if has(FIRMWARE) => {
                "\n\nThis issue could have been caused by a change in the UEFI firmware settings, \
                 or because of malicious software on this system."
            }
            () if has(SYSTEM) => {
                "\n\nThis issue could have been caused by an operating system configuration \
                 change, or because of malicious software on this system."
            }
            () => "",
        }
    }
}

/// Everything fwupd found, as text to send to someone.
fn report(t: &Tuna) -> String {
    let mut all = "Device Security Report\n======================\n\n".to_owned();
    let mut line = |name: &str, value: &str| {
        all.push_str(&format!("  {:<37}{value}\n", format!("{name}:")));
    };
    let of = |name: &str| {
        let firmware = t.bus.object(FWUPD, "/", FIRMWARE);
        firmware.map(|f| f.string(name)).unwrap_or_default()
    };
    line("fwupd version", &of("DaemonVersion"));
    line(
        "Hardware model",
        &format!("{} {}", of("HostVendor"), of("HostProduct")),
    );
    line("Security level", &of("HostSecurityId"));
    let checks = t.hardware.checks.iter().flatten().filter(|c| !c.outdated);
    let checks: Vec<_> = checks.collect();
    let titles = [
        "HSI-1 Tests",
        "HSI-2 Tests",
        "HSI-3 Tests",
        "HSI-4 Tests",
        "Runtime Tests",
    ];
    let place = |c: &Check| {
        if (1..=4).contains(&c.level) {
            c.level
        } else {
            5
        }
    };
    let mut write = |title: &str, rows: Vec<&&Check>| {
        all.push_str(&format!("\n{title}\n"));
        for c in rows {
            let passed = if c.passed { "  Pass" } else { "! Fail" };
            let name = format!("{}:", c.title);
            all.push_str(&format!("  {name:<35}{passed} ({})\n", result(c.result)));
        }
    };
    for (n, title) in (1..).zip(titles) {
        write(title, checks.iter().filter(|c| place(c) == n).collect());
    }
    all.push_str(
        "\nFor information on the contents of this report, see https://fwupd.github.io/hsi.html",
    );
    all
}

pub fn dialog(t: &Tuna) -> Option<Dialog<Tuna>> {
    let close = |t: &mut Tuna, _: &mut Event<'_>| t.hardware.shown = None;
    let checks = t.hardware.checks.as_deref().unwrap_or_default();
    let sum = match t.hardware.shown? {
        Shown::Help => {
            let about = "Device security provides information about how protected your device is \
                         against security issues which target the hardware itself.\n\nAspects of \
                         hardware that affect security include:\n\n• security features that are \
                         built into a hardware itself;\n• how the hardware is configured to \
                         protect against security issues;\n• the security of the software runs \
                         directly on the hardware.\n\nSecurity threats which affect hardware \
                         include malware and viruses that target the software that runs directly \
                         on the hardware. It also includes physical tampering, such as physical \
                         connection to the hardware to read data and implant malware.\n\nDevice \
                         security is just one aspect of security, and does not reflect the overall \
                         security status of the system and applications.";
            let page = adw::vbox(0.0)
                .margin(18.0, 18.0)
                .child(Paragraph::new(about));
            return Some(
                Dialog::new("About Device Security", page)
                    .size(480.0, 0.0)
                    .on_close(close),
            );
        }
        Shown::Protection => protection(known(t)),
        Shown::Boot => secure_boot(checks),
    };
    let mut page = adw::vbox(24.0).margin(24.0, 24.0);
    page = page.child(Told(sum));
    if t.hardware.shown == Some(Shown::Protection) {
        let copy = Button::new("security-copy", "Copy Technical Report")
            .pill()
            .on_press(|t: &mut Tuna, ev| {
                ev.tx.copy(report(t));
                ev.toast("Report copied to clipboard");
            });
        page = page.child(Middle(copy));
    }
    Some(Dialog::new("", page).size(480.0, 0.0).on_close(close))
}

/// A summary with all it says.
struct Told(Summary);

impl Widget<Tuna> for Told {
    fn build(self: Box<Self>, b: &mut Build<'_, Tuna>) -> El {
        let sum = self.0;
        let badge = Box::new(Badge(sum.icon, sum.grade)).build(b);
        let s = b.style;
        let title = text(sum.title)
            .font(s.title_2())
            .wrap()
            .align(rune::Align::Center);
        let more = text(sum.more).font(s.body()).wrap().w_full();
        col()
            .w_full()
            .items_center()
            .gap(12.0)
            .child(badge)
            .child(title)
            .child(more)
    }
}

/// A button in the middle of the line.
struct Middle(Button<Tuna>);

impl Widget<Tuna> for Middle {
    fn build(self: Box<Self>, b: &mut Build<'_, Tuna>) -> El {
        row().w_full().center().child(Box::new(self.0).build(b))
    }
}

#[cfg(test)]
pub fn sample(t: &mut Tuna) {
    use gio::glib::prelude::*;
    let one = |id: &str, title: &str, level: u32, flags: u64| {
        HashMap::from([
            ("AppstreamId".to_owned(), id.to_variant()),
            ("Summary".to_owned(), title.to_variant()),
            ("HsiLevel".to_owned(), level.to_variant()),
            ("HsiResult".to_owned(), 1u32.to_variant()),
            ("Flags".to_owned(), flags.to_variant()),
        ])
    };
    let all = (vec![
        one(SECURE_BOOT, "UEFI secure boot", 1, 1),
        one("x.old", "Old check", 1, 3),
    ],);
    t.hardware.checks = Some(read(&all.to_variant()));
    t.bus.put(
        BOLT,
        BOLT_ROOT,
        BOLT_MANAGER,
        [
            ("AuthMode", "enabled".to_variant()),
            ("SecurityLevel", "user".to_variant()),
        ],
    );
    for (at, uid, status, stored) in [
        ("/b/1", "u1", "connected", false),
        ("/b/2", "u2", "authorized", true),
    ] {
        t.bus.put(
            BOLT,
            at,
            BOLT_DEVICE,
            [
                ("Uid", uid.to_variant()),
                ("Name", "Dock".to_variant()),
                ("Vendor", "Example".to_variant()),
                ("Type", "peripheral".to_variant()),
                ("Status", status.to_variant()),
                ("Stored", stored.to_variant()),
            ],
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels() {
        assert_eq!(level("HSI:2! (v1.9.5)"), Some(2));
        assert_eq!((level("HSI:INVALID:missing-data"), level("")), (None, None));
    }
}
