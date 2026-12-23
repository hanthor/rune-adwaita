//! Remote Desktop: GNOME Remote Desktop shares the screen; its login is kept in the keyring.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use adw::prelude::*;
use gio::glib::variant::ObjectPath;
use gio::glib::{self, Variant, prelude::*};

use crate::Tuna;
use crate::bus::path;
use crate::keys::remote_desktop as keys;
use crate::panels::{group, switch};

const UNIT: &str = "gnome-remote-desktop.service";
const SECRETS: &str = "org.freedesktop.secrets";
const SCHEMA: &str = "org.gnome.RemoteDesktop.RdpCredentials";

/// What the page remembers between frames.
#[derive(Default)]
pub struct State {
    /// Whether the service starts with the session.
    runs: bool,
    login: Login,
    /// Why the login can't be shown.
    problem: Option<String>,
    fingerprint: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Login {
    user: String,
    password: String,
}

impl Login {
    /// As GNOME Remote Desktop keeps it: a printed dictionary.
    fn print(&self) -> String {
        let all = HashMap::from([
            ("username", self.user.to_variant()),
            ("password", self.password.to_variant()),
        ]);
        all.to_variant().print(true).into()
    }

    fn parse(text: &str) -> Option<Self> {
        let kind = glib::VariantTy::new("a{sv}").ok();
        let all: HashMap<String, Variant> = Variant::parse(kind, text).ok()?.get()?;
        let get = |key: &str| all.get(key)?.get::<String>();
        Some(Self {
            user: get("username")?,
            password: get("password").unwrap_or_default(),
        })
    }
}

/// Reads how things are, away from the interface.
pub fn enter(t: &mut Tuna) {
    let certificate = t.settings.string(keys::CERTIFICATE);
    t.bus.background(
        move || {
            let runs = Command::new("systemctl")
                .args(["--user", "is-enabled", "--quiet", UNIT])
                .status();
            (
                runs.is_ok_and(|s| s.success()),
                Keyring::open().and_then(|k| k.load()),
                fingerprint(&certificate),
            )
        },
        |t, (runs, login, fingerprint), _| {
            t.remote.runs = runs;
            t.remote.fingerprint = fingerprint;
            t.remote.problem = login.as_ref().err().cloned();
            if let Ok(login) = login {
                t.remote.login = login.unwrap_or_else(|| Login {
                    user: glib::user_name().to_string_lossy().into_owned(),
                    password: String::new(),
                });
            }
        },
    );
}

/// The session's keyring, through the Secret Service.
struct Keyring {
    bus: gio::DBusConnection,
    session: ObjectPath,
}

/// A secret as the Secret Service passes it: session, parameters, value and type.
type Secret = (ObjectPath, Vec<u8>, Vec<u8>, String);

impl Keyring {
    fn open() -> Result<Self, String> {
        let bus = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE)
            .map_err(|e| e.message().to_owned())?;
        let mut keyring = Self {
            bus,
            session: path("/"),
        };
        // Not encrypted once more: only programs of the same person can reach the bus.
        let args = ("plain", "".to_variant()).to_variant();
        let (_, session): (Variant, ObjectPath) = keyring.service("OpenSession", &args)?;
        keyring.session = session;
        Ok(keyring)
    }

    fn ask<T: glib::variant::FromVariant>(
        &self,
        at: &str,
        interface: &str,
        method: &str,
        args: &Variant,
    ) -> Result<T, String> {
        let flags = gio::DBusCallFlags::NONE;
        let interface = format!("org.freedesktop.Secret.{interface}");
        let answer = self.bus.call_sync(
            Some(SECRETS),
            at,
            &interface,
            method,
            Some(args),
            None,
            flags,
            30_000,
            gio::Cancellable::NONE,
        );
        let answer = answer.map_err(|e| e.message().to_owned())?;
        answer
            .get()
            .ok_or_else(|| format!("{method} answered something else"))
    }

    fn service<T: glib::variant::FromVariant>(
        &self,
        method: &str,
        args: &Variant,
    ) -> Result<T, String> {
        self.ask("/org/freedesktop/secrets", "Service", method, args)
    }

    fn attributes() -> HashMap<&'static str, &'static str> {
        [("xdg:schema", SCHEMA)].into()
    }

    /// None when no login was chosen yet.
    fn load(&self) -> Result<Option<Login>, String> {
        let (open, locked): (Vec<ObjectPath>, Vec<ObjectPath>) =
            self.service("SearchItems", &(Self::attributes(),).to_variant())?;
        let Some(item) = open.first() else {
            return if locked.is_empty() {
                Ok(None)
            } else {
                Err("The keyring is locked.".into())
            };
        };
        let ((_, _, value, _),): (Secret,) = self.ask(
            item.as_str(),
            "Item",
            "GetSecret",
            &(self.session.clone(),).to_variant(),
        )?;
        Ok(Login::parse(&String::from_utf8_lossy(&value)))
    }

    fn save(&self, login: &Login) -> Result<(), String> {
        let (collection,): (ObjectPath,) = self.service("ReadAlias", &("default",).to_variant())?;
        if collection.as_str() == "/" {
            return Err("There is no keyring yet.".into());
        }
        let (_, prompt): (Vec<ObjectPath>, ObjectPath) =
            self.service("Unlock", &(vec![collection.clone()],).to_variant())?;
        if prompt.as_str() != "/" {
            // The keyring asks for its password by itself.
            let _: () = self.ask(prompt.as_str(), "Prompt", "Prompt", &("",).to_variant())?;
            return Err("Unlock the keyring, then try again.".into());
        }
        let properties = HashMap::from([
            (
                "org.freedesktop.Secret.Item.Label",
                "GNOME Remote Desktop RDP credentials".to_variant(),
            ),
            (
                "org.freedesktop.Secret.Item.Attributes",
                Self::attributes().to_variant(),
            ),
        ]);
        let secret: Secret = (
            self.session.clone(),
            Vec::new(),
            login.print().into_bytes(),
            "text/plain".into(),
        );
        let args = (properties, secret, true).to_variant();
        let _: (ObjectPath, ObjectPath) =
            self.ask(collection.as_str(), "Collection", "CreateItem", &args)?;
        Ok(())
    }
}

/// What the other computer shows, to tell that it reached this one.
fn fingerprint(certificate: &str) -> Option<String> {
    let file = gio::TlsCertificate::from_file(certificate).ok()?;
    let bytes = gio::prelude::TlsCertificateExt::certificate(&file)?;
    let sum = glib::compute_checksum_for_data(glib::ChecksumType::Sha256, &bytes)?;
    let pairs: Vec<_> = sum
        .as_bytes()
        .chunks(2)
        .map(|p| String::from_utf8_lossy(p).into_owned())
        .collect();
    Some(pairs.join(":"))
}

/// Makes a certificate, unless there is one, and says where it and its key are.
fn certificate(dir: &Path) -> Result<(PathBuf, PathBuf), String> {
    use std::os::unix::fs::DirBuilderExt;
    let (cert, key) = (dir.join("rdp-tls.crt"), dir.join("rdp-tls.key"));
    if cert.exists() && key.exists() {
        return Ok((cert, key));
    }
    let dir = std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir);
    dir.map_err(|e| e.to_string())?;
    // openssl makes the key readable by its owner only.
    let made = Command::new("openssl")
        .args([
            "req",
            "-x509",
            "-newkey",
            "rsa:3072",
            "-nodes",
            "-days",
            "3650",
            "-subj",
            "/CN=Remote Desktop",
            "-keyout",
        ])
        .arg(&key)
        .arg("-out")
        .arg(&cert)
        .output();
    match made {
        Ok(done) if done.status.success() => Ok((cert, key)),
        Ok(done) => Err(String::from_utf8_lossy(&done.stderr)
            .lines()
            .last()
            .unwrap_or_default()
            .to_owned()),
        Err(_) => Err("openssl isn’t installed".into()),
    }
}

fn service(on: bool) -> Result<(), String> {
    let way = if on { "enable" } else { "disable" };
    let done = Command::new("systemctl")
        .args(["--user", way, "--now", UNIT])
        .output();
    match done {
        Ok(done) if done.status.success() => Ok(()),
        Ok(done) => Err(String::from_utf8_lossy(&done.stderr).trim().to_owned()),
        Err(e) => Err(e.to_string()),
    }
}

fn turn(t: &mut Tuna, on: bool, ev: &mut Event<'_>) {
    if !on {
        t.set(ev, |s| s.set_bool(keys::ENABLED, false));
        t.remote.runs = false;
        return t.bus.background(
            || service(false),
            |_, done, ev| {
                if let Err(why) = done {
                    ev.toast(format!("Couldn’t stop Remote Desktop: {why}"));
                }
            },
        );
    }
    let has = !t.settings.string(keys::CERTIFICATE).is_empty()
        && !t.settings.string(keys::KEY).is_empty();
    let dir = glib::user_data_dir().join("gnome-remote-desktop/certificates");
    t.bus.background(
        move || {
            if has {
                Ok(None)
            } else {
                certificate(&dir).map(Some)
            }
        },
        |t, made, ev| {
            match made {
                Ok(Some((cert, key))) => t.set(ev, |s| {
                    s.set_string(keys::CERTIFICATE, &cert.to_string_lossy())
                        && s.set_string(keys::KEY, &key.to_string_lossy())
                }),
                Ok(None) => {}
                Err(why) => return ev.toast(format!("Couldn’t make a certificate: {why}")),
            }
            t.set(ev, |s| s.set_bool(keys::ENABLED, true));
            t.bus.background(
                || service(true),
                |t, done, ev| {
                    if let Err(why) = done {
                        ev.toast(format!("Couldn’t start Remote Desktop: {why}"));
                    }
                    enter(t);
                },
            );
        },
    );
}

pub fn page(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let s = &t.settings;
    if !s.has(keys::ENABLED) {
        let status = StatusPage::new(
            "preferences-desktop-remote-desktop-symbolic",
            "No Remote Desktop",
        );
        return Page::status(
            "Remote Desktop",
            status.description("GNOME Remote Desktop isn’t installed."),
        );
    }
    let on = s.bool(keys::ENABLED) && t.remote.runs;
    let Login { user, password } = &t.remote.login;
    let ready = !user.trim().is_empty() && !password.is_empty();
    let port = s.number(keys::PORT);
    let page = page.group(
        PreferencesGroup::new()
            .description(
                "See and use this screen from another computer, with an app for the RDP protocol.",
            )
            .row(
                SwitchRow::new("remote-on", "Desktop Sharing")
                    .active(on)
                    .on_toggle(turn),
            )
            .row(
                SwitchRow::new("remote-control", "Remote Control")
                    .subtitle("Others can also use the pointer and keyboard")
                    .bind_inverted(s, keys::VIEW_ONLY),
            ),
    );
    let page = page.group(
        group("How to Connect")
            .row(ActionRow::new("remote-host", "Address").value(crate::system::hostname(t)))
            .row(ActionRow::new("remote-port", "Port").value(port.to_string()))
            .row(switch(t, keys::OTHER_PORT, "Use Another Port When Taken"))
            .row(
                ActionRow::new("remote-fingerprint", "Fingerprint of This Computer")
                    .subtitle(t.remote.fingerprint.clone().unwrap_or_default())
                    .visible(t.remote.fingerprint.is_some()),
            ),
    );
    page.group(
        group("Login Details")
            .description(t.remote.problem.clone().unwrap_or_else(|| {
                "Kept in your keyring. Don’t use your own account’s password.".into()
            }))
            .row(
                EntryRow::new("remote-user", "Username")
                    .text(user.clone())
                    .on_change(|t: &mut Tuna, text, _| t.remote.login.user = text),
            )
            .row(
                EntryRow::new("remote-password", "Password")
                    .secret()
                    .text(password.clone())
                    .on_change(|t: &mut Tuna, text, _| t.remote.login.password = text),
            )
            .row(
                ButtonRow::new("remote-generate", "Generate New Password").on_activated(
                    |t: &mut Tuna, _| {
                        t.remote.login.password = crate::network::random_password();
                    },
                ),
            )
            .row(
                ButtonRow::new("remote-save", "Save Login")
                    .enabled(ready)
                    .on_activated(|t: &mut Tuna, _| {
                        let login = t.remote.login.clone();
                        t.bus.background(
                            move || Keyring::open().and_then(|k| k.save(&login)),
                            |t, done, ev| {
                                if done.is_ok() {
                                    t.remote.problem = None;
                                }
                                ev.toast(done.map_or_else(
                                    |why| format!("Couldn’t save the login: {why}"),
                                    |()| "Saved".into(),
                                ));
                            },
                        );
                    }),
            ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn login() -> Login {
        Login {
            user: "ada".into(),
            password: "it's \"odd\" <1>".into(),
        }
    }

    #[test]
    fn logins_are_kept_whole() {
        assert_eq!(Login::parse(&login().print()), Some(login()));
        assert_eq!(Login::parse("nonsense"), None);
    }

    /// Needs a session with a keyring that may be changed: `KEYRING=1`.
    #[test]
    fn real_keyring() {
        if std::env::var_os("KEYRING").is_none() {
            return println!("not checked: KEYRING isn't set");
        }
        let keyring = Keyring::open().expect("a session");
        for user in ["ada", "grace"] {
            let login = Login {
                user: user.into(),
                ..login()
            };
            keyring.save(&login).expect("saved");
            assert_eq!(keyring.load(), Ok(Some(login)));
        }
    }

    #[test]
    fn certificates() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("tuna-settings-{}", std::process::id()));
        match certificate(&dir) {
            Ok((cert, key)) => {
                let mode = std::fs::metadata(&key).expect("a key").permissions().mode();
                assert_eq!(mode & 0o077, 0);
                assert_eq!(certificate(&dir), Ok((cert.clone(), key)));
                // GIO needs glib-networking for this.
                if let Some(print) = fingerprint(&cert.to_string_lossy()) {
                    assert_eq!(print.len(), 95);
                }
            }
            Err(why) => println!("not checked: {why}"),
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}
