//! Thunderbolt devices, through bolt, and how well the hardware is protected, through fwupd.

use std::collections::HashMap;

use adw::prelude::*;
use gio::glib::{self, Variant};

use crate::Tuna;
use crate::bus::{BOLT, Call, FWUPD};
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
}

pub fn thunderbolt(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let Some(manager) = t.bus.object(BOLT, BOLT_ROOT, BOLT_MANAGER) else {
        let status = StatusPage::new("thunderbolt-symbolic", "No Thunderbolt");
        return Page::status(
            "Thunderbolt",
            status.description("This computer has no Thunderbolt ports, or bolt isn’t installed."),
        );
    };
    let access = manager.string("AuthMode") == "enabled";
    let level = manager.string("SecurityLevel");
    let about = match level.as_str() {
        "none" => "This computer’s firmware lets every device in.",
        "dponly" | "usbonly" => "This computer’s firmware lets only screens and USB devices in.",
        _ => "",
    };
    let page = page.group(
        PreferencesGroup::new().description(about).row(
            SwitchRow::new("bolt-access", "Direct Access")
                .subtitle(
                    "For docks, external graphics and others that reach the computer’s memory",
                )
                .active(access)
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
        return page
            .group(group("Devices").description("Devices show up here when they are plugged in."));
    }
    let rows = devices.iter().map(|d| {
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
    });
    page.group(group("Devices").rows(rows))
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
        when: number("Created")
            .and_then(|n| i64::try_from(n).ok())
            .unwrap_or(0),
    }
}

fn result(result: u32) -> &'static str {
    match result {
        1 => "On",
        2 => "Off",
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

pub fn security(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let status = |icon: &str, title: &str, about: &str| {
        Page::status(
            "Device Security",
            StatusPage::new(icon, title).description(about),
        )
    };
    let checks = match &t.hardware.checks {
        None => {
            return status(
                "security-high-symbolic",
                "Checking…",
                "Looking at how well this computer’s hardware is protected.",
            );
        }
        Some(checks) if checks.is_empty() => {
            return status(
                "dialog-question-symbolic",
                "Security Checks Unavailable",
                "They need fwupd, and don’t work in virtual machines.",
            );
        }
        Some(checks) => checks,
    };
    let known = t
        .bus
        .object(FWUPD, "/", FIRMWARE)
        .and_then(|f| level(&f.string("HostSecurityId")));
    let (title, about) = match known {
        None => (
            "Unknown",
            "How well this hardware is protected isn’t known.",
        ),
        Some(0) => ("Checks Failed", "The hardware fails basic security checks."),
        Some(1) => ("Basic", "The hardware passes the basic security checks."),
        Some(_) => ("Protected", "The hardware is well protected."),
    };
    let boot = checks.iter().find(|c| c.id == SECURE_BOOT);
    let page = page.group(
        PreferencesGroup::new()
            .row(
                ActionRow::new("hsi", "Hardware Protection")
                    .subtitle(about)
                    .value(title),
            )
            .row(
                ActionRow::new("secure-boot", "Secure Boot")
                    .subtitle("Lets only trusted systems start")
                    .value(if boot.is_some_and(|b| b.passed) {
                        "On"
                    } else {
                        "Off"
                    })
                    .visible(boot.is_some()),
            ),
    );
    let row = |key: String, c: &Check, subtitle: String| {
        let icon = if c.passed {
            "object-select-symbolic"
        } else {
            "dialog-warning-symbolic"
        };
        let row = ExpanderRow::new(key.clone(), c.title.clone())
            .icon(icon)
            .subtitle(subtitle);
        let about = if c.about.is_empty() {
            "fwupd says nothing more about this."
        } else {
            &c.about
        };
        row.row(ActionRow::new(format!("{key}-about"), about.trim()))
    };
    let mut page = page;
    for (n, name) in [
        (1, "Level 1: Basic"),
        (2, "Level 2: Good"),
        (3, "Level 3: Strong"),
        (4, "Level 4: Strongest"),
        (0, "While Running"),
    ] {
        let of = |c: &&Check| {
            !c.outdated
                && if n == 0 {
                    c.level == 0 || c.level > 4
                } else {
                    c.level == n
                }
        };
        let rows: Vec<_> = checks
            .iter()
            .filter(of)
            .map(|c| row(format!("check-{}", c.id), c, result(c.result).into()))
            .collect();
        if !rows.is_empty() {
            page = page.group(group(name).rows(rows));
        }
    }
    let events = t
        .hardware
        .events
        .iter()
        .filter(|e| e.result != 0 && e.before != 0)
        .take(30)
        .enumerate();
    let events: Vec<_> = events
        .map(|(i, e)| {
            let when = glib::DateTime::from_unix_local(e.when).and_then(|d| d.format("%x %H:%M"));
            let when = when.map(|w| format!("{w} · ")).unwrap_or_default();
            row(
                format!("event-{i}"),
                e,
                format!("{when}{} → {}", result(e.before), result(e.result)),
            )
        })
        .collect();
    let log = group("Changes");
    page.group(if events.is_empty() {
        log.description("Nothing has changed.")
    } else {
        log.rows(events)
    })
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
