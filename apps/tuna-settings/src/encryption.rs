//! Disk Encryption: whether the disk is encrypted, how it unlocks, and Secure Boot.
//!
//! In place of Ohio's `ujust toggle-tpm2`, `reseal-tpm-unlock`, `secure-boot-status` and
//! `enroll-secure-boot-key`. The work that needs an administrator is in [`crate::disk`].

use adw::prelude::*;

use crate::Tuna;
use crate::disk::{self, Answer, Computer, Key, Request, Unlock};

#[derive(Default)]
pub struct State {
    pub computer: Option<Computer>,
    /// Known once an administrator agreed to look.
    unlock: Option<Unlock>,
    open: Option<Form>,
    /// A new recovery key, until it is written down.
    key: Option<String>,
    /// What went less than well, until it is read.
    warning: Option<String>,
    busy: bool,
}

/// What the open dialog asks for.
struct Form {
    what: What,
    secret: String,
    /// Ask for a PIN at startup.
    with_pin: bool,
    /// The new PIN or passphrase, and again.
    first: String,
    second: String,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum What {
    Automatic,
    Disable,
    Recovery,
    Passphrase,
    SecureBoot,
}

/// Reads how things are, away from the interface.
pub fn enter(t: &mut Tuna) {
    t.bus.background(Computer::read, |t, computer, _| {
        t.encryption.computer = Some(computer);
    });
}

/// Nothing typed stays when the page is left. A new recovery key stays until it is written down.
pub fn leave(t: &mut Tuna) {
    t.encryption.open = None;
}

fn secure_boot_is_on(t: &Tuna) -> bool {
    let computer = t.encryption.computer.as_ref();
    computer.is_some_and(|c| c.secure_boot == Some(true))
}

fn show(t: &mut Tuna, what: What) {
    // As the installer does: with Secure Boot off, a PIN is chosen to begin with.
    let asks = t.encryption.unlock.as_ref().and_then(|u| u.chip);
    let with_pin = asks == Some(true) || !secure_boot_is_on(t);
    t.encryption.open = Some(Form {
        what,
        secret: String::new(),
        with_pin,
        first: String::new(),
        second: String::new(),
    });
}

/// Asks the helper, and takes in what it says.
fn send(t: &mut Tuna, request: Request, done: &'static str) {
    t.encryption.busy = true;
    t.bus.background(
        move || disk::ask(&request),
        move |t, answer: Result<Answer, String>, ev| {
            t.encryption.busy = false;
            match answer {
                Ok(answer) => {
                    if answer.unlock.is_some() {
                        t.encryption.unlock = answer.unlock;
                    }
                    if answer.key.is_some() {
                        t.encryption.key = answer.key;
                    }
                    t.encryption.warning = answer.warning;
                    if !done.is_empty() {
                        ev.toast(done);
                    }
                }
                Err(why) => ev.toast(why),
            }
            enter(t);
        },
    );
}

pub fn panel(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let Some(computer) = &t.encryption.computer else {
        return page;
    };
    let encrypted = computer.device.is_some();
    let state = ActionRow::new("disk-state", "This Disk")
        .value(if encrypted {
            "Encrypted"
        } else {
            "Not encrypted"
        })
        .subtitle(if encrypted {
            "What is stored on it can only be read after it is unlocked."
        } else {
            "Anyone who takes this computer can read it. Encryption is chosen when the system is installed."
        });
    let mut page = page.group(PreferencesGroup::new().row(state));
    if encrypted {
        page = unlocking(t, computer, page);
    }
    startup(t, computer, page)
}

fn unlocking(t: &Tuna, computer: &Computer, page: Page<Tuna>) -> Page<Tuna> {
    if !computer.tools {
        let about =
            "Changing how the disk unlocks needs systemd-cryptenroll, cryptsetup and polkit.";
        return page.group(PreferencesGroup::new().description(about));
    }
    let idle = !t.encryption.busy;
    let Some(unlock) = &t.encryption.unlock else {
        return page.group(
            PreferencesGroup::new()
                .title("Unlocking")
                .description("Seeing and changing how the disk unlocks needs an administrator.")
                .row(
                    ButtonRow::new("disk-look", "Show Unlock Settings…")
                        .enabled(idle)
                        .on_activated(|t: &mut Tuna, _| send(t, Request::Status, "")),
                ),
        );
    };
    let secure = secure_boot_is_on(t);
    let (method, about) = match unlock.chip {
        None => ("Passphrase", "You type it each time the computer starts."),
        Some(true) => (
            "Security chip and PIN",
            "You type the PIN each time the computer starts.",
        ),
        Some(false) if secure => (
            "Automatic",
            "Other startup media signed with the same keys can likely unlock it too. A PIN prevents that.",
        ),
        Some(false) => (
            "Automatic",
            "Secure Boot is off, so anyone who has this computer can likely unlock it. Set a PIN, or turn automatic unlocking off.",
        ),
    };
    let chip = unlock.chip.is_some();
    let mut automatic = PreferencesGroup::new()
        .title("Unlocking")
        .row(
            ActionRow::new("disk-method", "At Startup")
                .value(method)
                .subtitle(about),
        )
        .row(
            ButtonRow::new(
                "disk-automatic",
                if chip {
                    "Set Up Automatic Unlock Again…"
                } else {
                    "Set Up Automatic Unlock…"
                },
            )
            .visible(computer.chip)
            .enabled(idle)
            .on_activated(|t: &mut Tuna, _| show(t, What::Automatic)),
        )
        .row(
            ButtonRow::new("disk-disable", "Turn Off Automatic Unlock…")
                .visible(chip)
                .enabled(idle)
                .on_activated(|t: &mut Tuna, _| show(t, What::Disable)),
        );
    if !computer.chip {
        automatic = automatic.description(
            "Automatic unlocking needs a TPM 2.0 security chip, which this computer doesn’t have or has turned off.",
        );
    } else if chip {
        automatic = automatic.description(
            "Set it up again to change the PIN, or if the disk started asking for its passphrase after a firmware or Secure Boot change.",
        );
    }
    let keys = PreferencesGroup::new()
        .title("Passphrase and Recovery")
        .row(
            NavigationRow::new("disk-passphrase", "Change Passphrase")
                .enabled(idle)
                .on_activated(|t: &mut Tuna, _| show(t, What::Passphrase)),
        )
        .row(
            NavigationRow::new("disk-recovery", "New Recovery Key")
                .value(if unlock.recovery {
                    "One exists"
                } else {
                    "None"
                })
                .enabled(idle)
                .on_activated(|t: &mut Tuna, _| show(t, What::Recovery)),
        );
    page.group(automatic).group(keys)
}

fn startup(t: &Tuna, computer: &Computer, page: Page<Tuna>) -> Page<Tuna> {
    let state = match computer.secure_boot {
        Some(true) => "On",
        Some(false) => "Off",
        None => "Not available",
    };
    let mut group = PreferencesGroup::new().title("Secure Boot").row(
        ActionRow::new("secure-boot", "Secure Boot")
            .value(state)
            .subtitle(if computer.secure_boot == Some(false) {
                "The computer starts any system it is given. It is turned on in the firmware settings."
            } else {
                ""
            }),
    );
    if let Some(key) = computer.key {
        let (value, about) = match key {
            Key::Enrolled => ("Added", ""),
            Key::Pending => (
                "Waiting for restart",
                "On the blue screen at the next start: Enroll MOK, Continue, Yes, password “dakota”, Reboot.",
            ),
            Key::Missing => ("Not added", "Needed before Secure Boot can be turned on."),
        };
        group = group
            .row(
                ActionRow::new("secure-boot-key", "Startup Key")
                    .value(value)
                    .subtitle(about),
            )
            .row(
                ButtonRow::new("secure-boot-setup", "Set Up Secure Boot…")
                    .visible(key != Key::Pending)
                    .enabled(!t.encryption.busy)
                    .on_activated(|t: &mut Tuna, _| show(t, What::SecureBoot)),
            );
    }
    page.group(group)
}

/// The recovery key, a warning, or what a change asks for.
pub fn dialog(t: &Tuna) -> Option<Dialog<Tuna>> {
    if let Some(key) = &t.encryption.key {
        let lines: Vec<_> = key.split('-').collect();
        let lines: Vec<_> = lines.chunks(4).map(|c| c.join("-")).collect();
        let copy = key.clone();
        let group = PreferencesGroup::new()
            .description(
                "Write this down and keep it away from this computer. It unlocks the disk if the passphrase is forgotten, and won’t be shown again.",
            )
            .row(
                ActionRow::new("recovery-key", "Recovery Key")
                    .subtitle(lines.join("\n"))
                    .property(),
            )
            .row(
                ButtonRow::new("recovery-copy", "Copy")
                    .on_activated(move |_: &mut Tuna, ev| {
                        ev.tx.copy(copy.clone());
                        ev.toast("Copied");
                    }),
            );
        let done = PreferencesGroup::new().row(
            ButtonRow::new("recovery-done", "I Have Written It Down")
                .suggested()
                .on_activated(|t: &mut Tuna, _| t.encryption.key = None),
        );
        // Escape or a click outside must not lose a key that is shown only once.
        return Some(
            Dialog::preferences("Recovery Key", [group, done])
                .size(460.0, 0.0)
                .on_close(|_: &mut Tuna, _| {}),
        );
    }
    if let Some(warning) = &t.encryption.warning {
        let group = PreferencesGroup::new().description(warning.clone()).row(
            ButtonRow::new("warning-done", "OK")
                .on_activated(|t: &mut Tuna, _| t.encryption.warning = None),
        );
        return Some(
            Dialog::preferences("Before You Restart", [group])
                .size(460.0, 0.0)
                .on_close(|t: &mut Tuna, _| t.encryption.warning = None),
        );
    }
    t.encryption.open.as_ref().map(|form| asking(t, form))
}

fn field(key: &str, title: &str, text: &str, put: fn(&mut Form, String)) -> EntryRow<Tuna> {
    EntryRow::new(key, title)
        .secret()
        .text(text)
        .on_change(move |t: &mut Tuna, text, _| {
            if let Some(form) = &mut t.encryption.open {
                put(form, text);
            }
        })
}

/// What is wrong with a new PIN or passphrase, once both are typed.
fn problem(first: &str, second: &str, least: usize) -> String {
    match () {
        () if first.is_empty() => String::new(),
        () if first.chars().count() < least => format!("Use {least} characters or more."),
        () if second.is_empty() || first == second => String::new(),
        () => "They don’t match.".to_owned(),
    }
}

fn asking(t: &Tuna, form: &Form) -> Dialog<Tuna> {
    let what = form.what;
    let new = match what {
        What::Automatic if form.with_pin => Some(("New PIN", 4)),
        What::Passphrase => Some(("New Passphrase", 8)),
        _ => None,
    };
    let (title, about, button) = match what {
        What::Automatic => (
            "Automatic Unlock",
            "The security chip keeps a key to the disk and gives it out while the Secure Boot setup is unchanged. Keep your passphrase: it is still needed if that changes.",
            "Set Up",
        ),
        What::Disable => (
            "Turn Off Automatic Unlock",
            "The disk will ask for its passphrase each time the computer starts.",
            "Turn Off",
        ),
        What::Recovery => (
            "New Recovery Key",
            "A long key to write down, for when the passphrase is forgotten. It replaces any earlier one, unless that is what you type here.",
            "Make Key",
        ),
        What::Passphrase => (
            "Change Passphrase",
            "Typed at startup when the disk doesn’t unlock by itself. With the recovery key, a new passphrase is added beside the old one.",
            "Change",
        ),
        What::SecureBoot => (
            "Set Up Secure Boot",
            "This installs the signed startup files and asks to add this system’s key. At the next start a blue screen waits: press a key, then Enroll MOK, Continue, Yes, type “dakota”, and Reboot. Then turn Secure Boot on in the firmware settings. Know your disk passphrase before you continue.",
            "Set Up",
        ),
    };
    let mut ready = what == What::SecureBoot || !form.secret.is_empty();
    let mut first = PreferencesGroup::new().description(about);
    if what != What::SecureBoot {
        first = first.row(field(
            "disk-secret",
            "Current Passphrase or Recovery Key",
            &form.secret,
            |f, s| f.secret = s,
        ));
    }
    if what == What::Automatic {
        first = first.row(
            SwitchRow::new("disk-with-pin", "Ask for a PIN at Startup")
                .active(form.with_pin)
                .on_toggle(|t: &mut Tuna, on, _| {
                    if let Some(form) = &mut t.encryption.open {
                        form.with_pin = on;
                    }
                }),
        );
    }
    let mut groups = vec![first];
    if let Some((name, least)) = new {
        let problem = problem(&form.first, &form.second, least);
        ready &= form.first.chars().count() >= least && form.first == form.second;
        groups.push(
            PreferencesGroup::new()
                .description(problem)
                .row(field("disk-new", name, &form.first, |f, s| f.first = s))
                .row(field("disk-again", "Again", &form.second, |f, s| {
                    f.second = s
                })),
        );
    }
    let unguarded = what == What::Automatic && !form.with_pin;
    let warning = match () {
        () if !unguarded => "",
        () if secure_boot_is_on(t) => {
            "Without a PIN, other startup media signed with the same keys can likely unlock this disk."
        }
        () => {
            "Secure Boot is off. Without a PIN, anyone who has this computer can likely unlock this disk."
        }
    };
    let apply = ButtonRow::new(
        "disk-apply",
        if unguarded {
            "Set Up Without a PIN"
        } else {
            button
        },
    )
    .enabled(ready)
    .on_activated(|t: &mut Tuna, _| apply(t));
    let apply = if unguarded || what == What::Disable {
        apply.destructive()
    } else {
        apply.suggested()
    };
    groups.push(PreferencesGroup::new().description(warning).row(apply));
    Dialog::preferences(title, groups)
        .size(460.0, 0.0)
        .on_close(|t: &mut Tuna, _| t.encryption.open = None)
}

fn apply(t: &mut Tuna) {
    let Some(form) = t.encryption.open.take() else {
        return;
    };
    let secret = form.secret;
    let (request, done) = match form.what {
        What::Automatic => (
            Request::Enroll {
                secret,
                pin: form.with_pin.then_some(form.first),
            },
            "Automatic unlock is set up",
        ),
        What::Disable => (Request::Disable { secret }, "Automatic unlock is off"),
        What::Recovery => (Request::Recovery { secret }, ""),
        What::Passphrase => (
            Request::Passphrase {
                secret,
                new: form.first,
            },
            "Passphrase changed",
        ),
        What::SecureBoot => (Request::SecureBoot, "Restart to finish adding the key"),
    };
    send(t, request, done);
}

#[cfg(test)]
mod tests {
    use adw::testing::Tester;

    use super::*;
    use crate::bus::Bus;

    fn start(secure_boot: bool, chip: Option<bool>) -> Tester<Tuna> {
        let mut tuna = Tuna::new(crate::Settings::memory(), Bus::fake(), Some("encryption"));
        tuna.encryption.computer = Some(Computer {
            device: Some("/dev/test".into()),
            secure_boot: Some(secure_boot),
            chip: true,
            tools: true,
            key: Some(Key::Missing),
        });
        tuna.encryption.unlock = Some(Unlock {
            chip,
            recovery: false,
        });
        Tester::new(tuna, (980.0, 1400.0))
    }

    #[test]
    fn an_open_disk_is_said_to_be() {
        let mut t = start(false, Some(false));
        assert!(t.reads("anyone who has this computer"));
        let mut t = start(true, Some(true));
        assert!(t.reads("Security chip and PIN"));
    }

    #[test]
    fn nothing_is_shown_before_an_administrator_agrees() {
        let mut t = start(true, None);
        t.act(|t, _| t.encryption.unlock = None);
        assert!(t.has("disk-look") && !t.has("disk-passphrase"));
    }

    #[test]
    fn a_pin_is_chosen_while_secure_boot_is_off() {
        let mut t = start(false, None);
        t.click("disk-automatic");
        assert!(t.app().encryption.open.as_ref().is_some_and(|f| f.with_pin));
        assert!(t.has("disk-new"));
        t.click("disk-with-pin");
        assert!(t.reads("Set Up Without a PIN"));
        // With Secure Boot on it isn't, as the installer leaves it.
        let mut t = start(true, None);
        t.click("disk-automatic");
        assert!(
            t.app()
                .encryption
                .open
                .as_ref()
                .is_some_and(|f| !f.with_pin)
        );
    }

    #[test]
    fn new_passwords_are_checked() {
        assert_eq!(problem("abc", "", 4), "Use 4 characters or more.");
        assert_eq!(problem("abcd", "abce", 4), "They don’t match.");
        assert!(problem("abcd", "abcd", 4).is_empty());
    }

    #[test]
    fn the_recovery_key_stays_until_it_is_written_down() {
        let mut t = start(true, None);
        t.act(|t, _| t.encryption.key = Some("abcd-efgh".into()));
        t.act(|t, _| leave(t));
        assert!(t.reads("abcd-efgh"));
        t.click("recovery-done");
        assert!(!t.reads("abcd-efgh"));
    }
}
