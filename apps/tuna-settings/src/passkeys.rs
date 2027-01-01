//! Security keys that this user logs in with: a group on the Users panel.
//!
//! Tuna Desktop's `tuna-login-passkeys` has the list, and the login and lock screens read it
//! (`docs/login-passkeys.md` there). Without it, or the tools that talk to a key, the group isn't
//! shown. The key and its PIN are only used here, as this user. What goes to the administrator's
//! side, through polkit, is the key's public half.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;

use crate::Tuna;

const HELPER: &str = "/usr/libexec/tuna-login-passkeys";
/// What the login screen's service checks the key for.
const ORIGIN: &str = "pam://tuna-desktop";
const SHORTEST_PIN: usize = 4;

#[derive(Default)]
pub struct State {
    /// None where a key can't be used to log in.
    keys: Option<Vec<Key>>,
    adding: Option<Adding>,
    removing: Option<Key>,
}

/// A line of `tuna-login-passkeys list`.
#[derive(Clone, Debug, PartialEq)]
struct Key {
    handle: String,
    added: String,
    name: String,
}

struct Adding {
    name: String,
    pin: String,
    again: String,
    /// None while it is looked for.
    found: Option<Result<Found, String>>,
    busy: bool,
    problem: String,
    /// The dialog was closed: nothing more is to happen.
    gone: Arc<AtomicBool>,
}

/// The security key that is plugged in.
#[derive(Clone, Debug, PartialEq)]
struct Found {
    device: String,
    has_pin: bool,
}

fn keys(list: &str) -> Vec<Key> {
    list.lines()
        .filter_map(|line| {
            let mut parts = line.splitn(3, '\t').map(str::to_owned);
            Some(Key {
                handle: parts.next()?,
                added: parts.next()?,
                name: parts.next()?,
            })
        })
        .collect()
}

fn installed(tool: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|path| std::env::split_paths(&path).any(|dir| dir.join(tool).is_file()))
}

fn read() -> Option<Vec<Key>> {
    let tools = ["pamu2fcfg", "fido2-token", "pkexec", "setsid"];
    if !Path::new(HELPER).exists() || !tools.into_iter().all(installed) {
        return None;
    }
    let list = Command::new(HELPER).arg("list").output().ok()?;
    list.status
        .success()
        .then(|| keys(&String::from_utf8_lossy(&list.stdout)))
}

/// Reads the list, away from the interface.
pub fn enter(t: &mut Tuna) {
    t.bus.background(read, |t, keys, _| t.passkeys.keys = keys);
}

/// Nothing typed stays when the page is left.
pub fn leave(t: &mut Tuna) {
    if let Some(adding) = t.passkeys.adding.take() {
        adding.gone.store(true, Ordering::Relaxed);
    }
}

/// Runs a program that reads `typed`. Without a terminal it can't ask there instead.
fn run(program: &[&str], typed: &str) -> std::io::Result<Output> {
    let mut child = Command::new("setsid")
        .arg("--wait")
        .args(program)
        .env("LC_ALL", "C")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    if let Some(mut to) = child.stdin.take() {
        // One that ends early closes the pipe; its exit status says why.
        let _ = to.write_all(typed.as_bytes());
    }
    child.wait_with_output()
}

/// The devices in `fido2-token -L`: a path, a colon, and what it is.
fn devices(list: &str) -> Vec<String> {
    list.lines()
        .filter_map(|line| line.split_once(": ").map(|(path, _)| path.to_owned()))
        .collect()
}

/// Whether `fido2-token -I` says that the key has a PIN. None: it can't have one.
fn has_pin(about: &str) -> Option<bool> {
    let options = about.lines().find_map(|l| l.strip_prefix("options: "))?;
    options.split(", ").find_map(|option| match option.trim() {
        "clientPin" => Some(true),
        "noclientPin" => Some(false),
        _ => None,
    })
}

fn look() -> Result<Found, String> {
    let said = |args: &[&str]| {
        let done = run(args, "").map_err(|e| e.to_string())?;
        Ok::<_, String>(String::from_utf8_lossy(&done.stdout).into_owned())
    };
    let mut found = devices(&said(&["fido2-token", "-L"])?);
    let Some(device) = found.pop() else {
        return Err("Plug in the security key, then look again.".to_owned());
    };
    if !found.is_empty() {
        return Err("Leave only one security key plugged in, then look again.".to_owned());
    }
    match has_pin(&said(&["fido2-token", "-I", &device])?) {
        Some(has_pin) => Ok(Found { device, has_pin }),
        None => Err("This key can’t have a PIN, so it can’t be used to log in.".to_owned()),
    }
}

/// What libfido2 said, for people.
fn explain(said: &[u8]) -> String {
    let said = String::from_utf8_lossy(said);
    for (code, why) in [
        (
            "PIN_AUTH_BLOCKED",
            "Too many wrong PINs. Unplug the key, plug it in again, and try once more.",
        ),
        (
            "PIN_BLOCKED",
            "The key has blocked itself after too many wrong PINs. It has to be reset before it can be used.",
        ),
        ("PIN_INVALID", "That isn’t the key’s PIN."),
        (
            "PIN_POLICY",
            "The key doesn’t accept this PIN. Try a longer one.",
        ),
        ("TIMEOUT", "The key wasn’t touched in time."),
    ] {
        if said.contains(code) {
            return why.to_owned();
        }
    }
    "The security key couldn’t be set up.".to_owned()
}

/// Asks polkit, and then the helper.
fn change(args: &[&str], typed: &[u8]) -> Result<(), String> {
    let mut child = Command::new("pkexec")
        .arg(HELPER)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    if let Some(mut to) = child.stdin.take() {
        let _ = to.write_all(typed);
    }
    let done = child.wait_with_output().map_err(|e| e.to_string())?;
    match done.status.code() {
        Some(0) => Ok(()),
        // pkexec: the question was closed, or the answer was no.
        Some(126 | 127) => Err("Not authorized.".to_owned()),
        _ => {
            eprint!("tuna-settings: {}", String::from_utf8_lossy(&done.stderr));
            Err("The passkeys couldn’t be changed.".to_owned())
        }
    }
}

/// Makes a passkey on the key and adds it. The key asks for a touch on the way.
fn add(found: &Found, name: &str, pin: &str, gone: &AtomicBool) -> Result<(), String> {
    let stop = || gone.load(Ordering::Relaxed);
    if !found.has_pin {
        let set = run(
            &["fido2-token", "-S", &found.device],
            &format!("{pin}\n{pin}\n"),
        );
        let set = set.map_err(|e| e.to_string())?;
        if !set.status.success() {
            return Err(explain(&set.stderr));
        }
    }
    let make = ["pamu2fcfg", "-n", "-N", "-o", ORIGIN, "-i", ORIGIN];
    let made = run(&make, &format!("{pin}\n")).map_err(|e| e.to_string())?;
    if !made.status.success() {
        return Err(explain(&made.stderr));
    }
    if stop() {
        return Ok(());
    }
    change(&["add", name], &made.stdout)
}

fn begin(t: &mut Tuna) {
    t.passkeys.adding = Some(Adding {
        name: "Security key".to_owned(),
        pin: String::new(),
        again: String::new(),
        found: None,
        busy: false,
        problem: String::new(),
        gone: Arc::default(),
    });
    find(t);
}

fn find(t: &mut Tuna) {
    if let Some(adding) = &mut t.passkeys.adding {
        adding.found = None;
    }
    t.bus.background(look, |t, found, _| {
        if let Some(adding) = &mut t.passkeys.adding {
            adding.found = Some(found);
        }
    });
}

fn finish(t: &mut Tuna) {
    let Some(adding) = &mut t.passkeys.adding else {
        return;
    };
    let Some(Ok(found)) = adding.found.clone() else {
        return;
    };
    adding.busy = true;
    adding.problem.clear();
    let (name, pin) = (adding.name.trim().to_owned(), adding.pin.clone());
    let (gone, closed) = (adding.gone.clone(), adding.gone.clone());
    t.bus.background(
        move || add(&found, &name, &pin, &gone),
        move |t, done, ev| {
            enter(t);
            if closed.load(Ordering::Relaxed) {
                return;
            }
            match done {
                Ok(()) => {
                    t.passkeys.adding = None;
                    ev.toast("Passkey added");
                }
                Err(why) => {
                    if let Some(adding) = &mut t.passkeys.adding {
                        adding.busy = false;
                        adding.problem = why;
                        adding.pin.clear();
                        adding.again.clear();
                    }
                    // It may have a PIN now.
                    find(t);
                }
            }
        },
    );
}

/// The group on one's own account.
pub fn group(t: &Tuna) -> Option<PreferencesGroup<Tuna>> {
    let keys = t.passkeys.keys.as_ref()?;
    let rows = keys.iter().map(|key| {
        let removed = key.clone();
        NavigationRow::new(format!("passkey-{}", key.handle), key.name.clone())
            .subtitle(format!("Added {}", key.added))
            .value("Remove…")
            .on_activated(move |t: &mut Tuna, _| t.passkeys.removing = Some(removed.clone()))
    });
    Some(
        PreferencesGroup::new()
            .title("Passkeys")
            .description(
                "Log in and unlock the screen with a security key, its PIN and a touch. Your password keeps working.",
            )
            .rows(rows.collect::<Vec<_>>())
            .row(
                ButtonRow::new("passkey-add", "Add Security Key…")
                    .on_activated(|t: &mut Tuna, _| begin(t)),
            ),
    )
}

pub fn dialog(t: &Tuna) -> Option<Dialog<Tuna>> {
    let adding = t.passkeys.adding.as_ref()?;
    let groups =
        match &adding.found {
            None => vec![PreferencesGroup::new().description("Looking for the security key…")],
            Some(Err(why)) => vec![
                PreferencesGroup::new().description(why.clone()).row(
                    ButtonRow::new("passkey-look", "Look Again")
                        .on_activated(|t: &mut Tuna, _| find(t)),
                ),
            ],
            Some(Ok(found)) => fields(adding, found),
        };
    Some(
        Dialog::preferences("Add Security Key", groups)
            .size(440.0, 0.0)
            .on_close(|t: &mut Tuna, _| leave(t)),
    )
}

fn fields(adding: &Adding, found: &Found) -> Vec<PreferencesGroup<Tuna>> {
    let field = |key: &str, title: &str, text: &str, put: fn(&mut Adding, String)| {
        EntryRow::new(key, title)
            .text(text)
            .on_change(move |t: &mut Tuna, text, _| {
                if let Some(adding) = &mut t.passkeys.adding {
                    put(adding, text);
                }
            })
    };
    let long = adding.pin.chars().count() >= SHORTEST_PIN;
    let same = found.has_pin || adding.pin == adding.again;
    let note = match () {
        () if adding.busy => "Touch the key when it blinks. Then your password is asked.",
        () if !adding.problem.is_empty() => &adding.problem,
        () if !long && !adding.pin.is_empty() => "A PIN has four characters or more.",
        () if !same && !adding.again.is_empty() => "The PINs don’t match.",
        () => "",
    };
    let mut about = PreferencesGroup::new()
        .description(if found.has_pin {
            "The PIN is the security key’s own, not your password."
        } else {
            "This key has no PIN yet. Choose one: it is asked each time you log in with the key, and other places that use the key may ask for it too."
        })
        .row(field("passkey-name", "Name", &adding.name, |a, s| a.name = s))
        .row(field("passkey-pin", if found.has_pin { "PIN" } else { "New PIN" }, &adding.pin, |a, s| a.pin = s).secret());
    if !found.has_pin {
        about = about.row(
            field("passkey-again", "Confirm PIN", &adding.again, |a, s| {
                a.again = s
            })
            .secret(),
        );
    }
    let named = !adding.name.trim().is_empty() && adding.name.trim().len() <= 64;
    vec![
        about,
        PreferencesGroup::new().description(note).row(
            ButtonRow::new("passkey-finish", "Add")
                .enabled(!adding.busy && named && long && same)
                .on_activated(|t: &mut Tuna, _| finish(t)),
        ),
    ]
}

pub fn question(t: &Tuna) -> Option<AlertDialog<Tuna>> {
    let key = t.passkeys.removing.as_ref()?;
    let handle = key.handle.clone();
    Some(
        AlertDialog::new(
            format!("Remove “{}”?", key.name),
            "You can’t log in with this security key any more. Your password keeps working.",
        )
        .response("cancel", "Cancel", ResponseStyle::Default)
        .response("remove", "Remove", ResponseStyle::Destructive)
        .on_response(move |t: &mut Tuna, answer, _| {
            t.passkeys.removing = None;
            if answer == "remove" {
                let handle = handle.clone();
                t.bus.background(
                    move || change(&["remove", &handle], b""),
                    |t, done, ev| {
                        if let Err(why) = done {
                            ev.toast(why);
                        }
                        enter(t);
                    },
                );
            }
        }),
    )
}

#[cfg(test)]
pub fn sample(t: &mut Tuna) {
    t.passkeys.keys = Some(keys("ab12\t2027-01-01\tBlue key\n"));
}

#[cfg(test)]
pub fn plugged_in(t: &mut Tuna, has_pin: bool) {
    let device = "/dev/hidraw1".to_owned();
    if let Some(adding) = &mut t.passkeys.adding {
        adding.found = Some(Ok(Found { device, has_pin }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_tools_say_is_read() {
        assert_eq!(
            keys("ab\t2027-01-01\tBlue\tkey\nbroken\n"),
            [Key {
                handle: "ab".into(),
                added: "2027-01-01".into(),
                name: "Blue\tkey".into()
            }]
        );
        let list = "/dev/hidraw1: vendor=0x1050, product=0x0407 (Yubico YubiKey)\n/dev/hidraw3: vendor=0x1, product=0x2 (A B)\n";
        assert_eq!(devices(list), ["/dev/hidraw1", "/dev/hidraw3"]);
        assert!(devices("").is_empty());
        assert_eq!(has_pin("options: rk, up, noclientPin\n"), Some(false));
        assert_eq!(
            has_pin("proto: 2\noptions: rk, clientPin, credMgmt\n"),
            Some(true)
        );
        assert_eq!(has_pin("options: rk, up\n"), None);
        assert_eq!(has_pin("proto: 2\n"), None);
    }

    #[test]
    fn a_wrong_pin_is_told_from_a_blocked_one() {
        let said = |code: &str| explain(format!("error: FIDO_ERR_{code} (0x31)").as_bytes());
        assert_eq!(said("PIN_INVALID"), "That isn’t the key’s PIN.");
        assert!(said("PIN_AUTH_BLOCKED").contains("plug it in again"));
        assert!(said("PIN_BLOCKED").contains("reset"));
    }

    #[test]
    fn the_pin_goes_by_standard_input_and_not_through_a_terminal() {
        let done = run(&["sh", "-c", "cat; ! (: </dev/tty) 2>/dev/null"], "1234\n").unwrap();
        assert!(done.status.success());
        assert_eq!(done.stdout, b"1234\n");
    }
}
