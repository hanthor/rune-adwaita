//! Privacy & Security.

use adw::prelude::*;

use crate::Tuna;
use crate::art::placeholder;
use crate::bus::{Call, HOUSEKEEPING, PROBLEMS, USB_PROTECTION};
use crate::keys::*;
use crate::panels::{duration, group, id, open, spin, switch, time};
use crate::{apps, displays};

/// What is about to be deleted.
#[derive(Clone, Copy, PartialEq)]
pub enum Clear {
    History,
    Trash,
    Temporary,
}

pub fn panel(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let s = &t.settings;
    let part = |id: &'static str, icon: &str, about: &str| {
        open(id)
            .icon(format!("org.gnome.Settings-{icon}-symbolic"))
            .subtitle(about)
    };
    page.group(
        group("System")
            .row(part("screen-lock", "screen-lock", "Automatic screen lock"))
            .row(
                open("encryption")
                    .icon("channel-secure-symbolic")
                    .subtitle("Unlocking the disk, recovery key and Secure Boot"),
            )
            .row(part(
                "location",
                "location-access",
                "Control access to your location",
            ))
            .row(part(
                "file-history",
                "trash-file-history",
                "Remove saved data and files",
            ))
            .row(
                open("clipboard")
                    .icon("edit-paste-symbolic")
                    .subtitle("Pick something you copied before")
                    .visible(s.has(clipboard::ENABLED)),
            )
            .row(
                part(
                    "diagnostics",
                    "device-diagnostics",
                    "Automatic problem reporting",
                )
                .visible(t.bus.runs(PROBLEMS)),
            ),
    )
    .group(
        group("Devices")
            .row(part("cameras", "camera-access", "Control camera access"))
            .row(
                open("app-access")
                    .icon("focus-windows-symbolic")
                    .subtitle("Apps that see windows or the clipboard history")
                    .visible(s.has(launcher::WINDOWS_YES)),
            )
            .row(
                part("thunderbolt", "thunderbolt-access", "Manage device access")
                    .visible(t.bus.runs(crate::bus::BOLT)),
            )
            .row(part(
                "device-security",
                "device-security",
                "Hardware security status and information",
            )),
    )
}

pub fn screen_lock(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let guarded = t.bus.objects(USB_PROTECTION, USB_PROTECTION.name).next();
    let guarded = guarded.is_some_and(|o| o.bool("Available"));
    let usb = switch(t, privacy::USB, "Forbid New USB Devices")
        .subtitle(
            "Prevent new USB devices from interacting with the system when the screen is locked",
        )
        .visible(guarded);
    let page = page
        .description(
            "Automatically locking the screen prevents others from accessing the device while \
             you're away",
        )
        .group(
            PreferencesGroup::new()
                .row(
                    time(
                        t,
                        session::IDLE_DELAY,
                        "Blank Screen Delay",
                        &[
                            60.0, 120.0, 180.0, 240.0, 300.0, 480.0, 600.0, 720.0, 900.0, 0.0,
                        ],
                        Some("Never"),
                    )
                    .subtitle("Period of inactivity until screen blanks"),
                )
                .row(
                    switch(t, screensaver::LOCK, "Automatic Screen Lock")
                        .subtitle("Locks the screen after it blanks"),
                )
                .row(
                    time(
                        t,
                        screensaver::LOCK_DELAY,
                        "Automatic Screen Lock Delay",
                        &[0.0, 30.0, 60.0, 120.0, 180.0, 300.0, 1800.0, 3600.0],
                        Some("Screen Turns Off"),
                    )
                    .subtitle("Time from screen blank to screen lock"),
                )
                .row(switch(
                    t,
                    notifications::LOCK_SCREEN,
                    "Lock Screen Notifications",
                ))
                .row(usb),
        );
    match displays::privacy_screen(t) {
        Some(free) => {
            let row = switch(t, privacy::SCREEN, "Restrict Viewing Angle").enabled(free);
            page.group(group("Screen Privacy").row(row))
        }
        None => page,
    }
}

pub fn location(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let on = t.settings.bool(location::ENABLED);
    page.group(
        PreferencesGroup::new().row(
            switch(t, location::ENABLED, "Automatic Device Location")
                .subtitle("Use sources like GPS and cellular to determine device location"),
        ),
    )
    .group(permitted(
        t,
        ("location", "location"),
        on,
        "The following sandboxed apps have been given access to location data. Apps that are not \
         sandboxed can access location data without asking for permission.",
        "No sandboxed apps have asked for location access",
    ))
}

pub fn cameras(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let on = !t.settings.bool(privacy::NO_CAMERA);
    page.group(
        PreferencesGroup::new().row(
            SwitchRow::new(id(privacy::NO_CAMERA), "Camera Access")
                .subtitle("Allow permitted apps to use cameras")
                .bind_inverted(&t.settings, privacy::NO_CAMERA),
        ),
    )
    .group(permitted(
        t,
        ("devices", "camera"),
        on,
        "The following sandboxed apps have been given permission to use cameras. Apps that are \
         not sandboxed can use cameras without asking for permission.",
        "No sandboxed apps have asked for camera access",
    ))
}

fn permitted(
    t: &Tuna,
    table: (&'static str, &'static str),
    on: bool,
    about: &str,
    empty: &str,
) -> PreferencesGroup<Tuna> {
    let rows = apps::permitted(t, table, on);
    let list = group("Permitted Apps").description(about);
    if rows.is_empty() {
        list.row(placeholder("nobody-asked", empty))
    } else {
        list.rows(rows)
    }
}

pub fn file_history(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let s = &t.settings;
    let days = |key: Key, title: &str, days: &[f64], special: (f64, &str)| {
        let now = s.number(key);
        let mut days = days.to_vec();
        if s.has(key) && now > 0.0 && !days.contains(&now) {
            days.push(now);
            days.sort_by(f64::total_cmp);
        }
        let all = days
            .into_iter()
            .map(|d| Choice::new(d.to_string(), duration(d * 86400.0)));
        let mut all: Vec<_> = all.collect();
        let other = Choice::new(special.0.to_string(), special.1);
        if special.0 < 0.0 {
            all.push(other);
        } else {
            all.insert(0, other);
        }
        ComboRow::new(id(key), title, all).bind_number(s, key)
    };
    let ask = |key: &str, title: &str, what: Clear| {
        ButtonRow::new(key, title)
            .destructive()
            .on_activated(move |t: &mut Tuna, _| t.clearing = Some(what))
    };
    let age = days(
        privacy::RECENT_AGE,
        "File History Duration",
        &[1.0, 7.0, 30.0],
        (-1.0, "Forever"),
    )
    .enabled(s.bool(privacy::RECENT));
    page.group(
        group("File History")
            .description(
                "File history keeps a record of files that you have used. This information is \
                 shared between apps, and makes it easier to find files that you might want to \
                 use.",
            )
            .row(switch(t, privacy::RECENT, "File History"))
            .row(age),
    )
    .group(PreferencesGroup::new().row(ask("clear-history", "Clear History…", Clear::History)))
    .group(
        group("Trash & Temporary Files")
            .description(
                "Trash and temporary files can sometimes include personal or sensitive \
                 information. Automatically deleting them can help to protect privacy.",
            )
            .row(switch(t, privacy::EMPTY_TRASH, "Automatically Empty Trash"))
            .row(switch(
                t,
                privacy::EMPTY_TEMP,
                "Automatically Delete Temporary Files",
            ))
            .row(days(
                privacy::OLD_AGE,
                "Automatic Deletion Period",
                &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 14.0, 30.0],
                (0.0, "1 hour"),
            )),
    )
    .group(
        PreferencesGroup::new()
            .separate_rows()
            .row(ask("empty-trash", "Empty Trash…", Clear::Trash))
            .row(ask(
                "delete-temporary",
                "Delete Temporary Files…",
                Clear::Temporary,
            )),
    )
}

pub fn question(t: &Tuna) -> Option<AlertDialog<Tuna>> {
    let what = t.clearing?;
    let (heading, body, yes) = match what {
        Clear::History => (
            "Clear File History?",
            "After clearing, lists of recently used files will appear empty.",
            "Clear History",
        ),
        Clear::Trash => (
            "Empty all items from Trash?",
            "All items in the Trash will be permanently deleted.",
            "Empty Trash",
        ),
        Clear::Temporary => (
            "Delete all the temporary files?",
            "All the temporary files will be permanently deleted.",
            "Purge Temporary Files",
        ),
    };
    Some(
        AlertDialog::new(heading, body)
            .response("cancel", "Cancel", ResponseStyle::Default)
            .response("clear", yes, ResponseStyle::Destructive)
            .on_response(move |t: &mut Tuna, answer, ev| {
                t.clearing = None;
                if answer != "clear" {
                    return;
                }
                let method = match what {
                    Clear::History => return clear_history(ev),
                    Clear::Trash => "EmptyTrash",
                    Clear::Temporary => "RemoveTempFiles",
                };
                let call = Call::new(
                    HOUSEKEEPING,
                    "/org/gnome/SettingsDaemon/Housekeeping",
                    HOUSEKEEPING.name,
                    method,
                );
                t.bus.tell(call, "Couldn’t delete the files");
            }),
    )
}

/// Writes an empty list of recent files, as GTK does.
fn clear_history(ev: &mut Event<'_>) {
    let list = gio::glib::user_data_dir().join("recently-used.xbel");
    let empty = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<xbel version=\"1.0\"\n      \
                 xmlns:bookmark=\"http://www.freedesktop.org/standards/desktop-bookmarks\"\n      \
                 xmlns:mime=\"http://www.freedesktop.org/standards/shared-mime-info\"\n></xbel>";
    if list.exists() && std::fs::write(list, empty).is_err() {
        ev.toast("Couldn’t clear the history");
    }
}

pub fn clipboard(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let on = t.settings.bool(clipboard::ENABLED);
    page.group(
        PreferencesGroup::new().row(
            switch(t, clipboard::ENABLED, "Clipboard History")
                .subtitle("Press Super+Shift+V to pick something you copied"),
        ),
    )
    .group(
        PreferencesGroup::new()
            .enabled(on)
            .row(spin(t, clipboard::MAX_ITEMS, "Items to Keep", (1.0, 100.0)))
            .row(
                spin(t, clipboard::MAX_AGE, "Forget After", (0.0, 1440.0))
                    .subtitle("Minutes; 0 keeps items until logout"),
            )
            .row(
                spin(
                    t,
                    clipboard::SENSITIVE_AGE,
                    "Forget Passwords After",
                    (1.0, 60.0),
                )
                .subtitle("Minutes"),
            ),
    )
}

pub fn diagnostics(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    page.group(group("Problem Reporting").row(switch(
        t,
        privacy::TECHNICAL_REPORTS,
        "Automatic Problem Reporting",
    )))
}
