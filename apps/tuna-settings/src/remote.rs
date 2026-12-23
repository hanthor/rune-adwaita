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
use crate::panels::group;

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
    verifying: bool,
    /// Whether the page is about logging in from elsewhere.
    others: bool,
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

/// Keeps the login, if there is a whole one.
fn save(t: &mut Tuna) {
    let login = t.remote.login.clone();
    if login.user.trim().is_empty() || login.password.is_empty() {
        return;
    }
    t.bus.background(
        move || Keyring::open().and_then(|k| k.save(&login)),
        |t, done, ev| match done {
            Ok(()) => t.remote.problem = None,
            Err(why) => ev.toast(format!("Couldn’t save the login: {why}")),
        },
    );
}

fn copy(key: &str, what: String) -> Button<Tuna> {
    Button::icon(format!("copy-{key}"), "edit-copy-symbolic", "Copy")
        .on_press(move |_: &mut Tuna, ev| ev.tx.copy(what.clone()))
}

pub fn page(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let s = &t.settings;
    if !s.has(keys::ENABLED) {
        let status = StatusPage::new(
            "org.gnome.Settings-remote-desktop-symbolic",
            "No Remote Desktop",
        );
        return Page::status(
            "Remote Desktop",
            status.description("GNOME Remote Desktop isn’t installed."),
        );
    }
    let view = |id: &str, title: &str, icon: &str| {
        View::new(id, title).icon(format!("org.gnome.Settings-{icon}-symbolic"))
    };
    let views = [
        view("sharing", "Desktop Sharing", "desktop-sharing"),
        view("login", "Remote Login", "remote-desktop"),
    ];
    let shown = if t.remote.others { "login" } else { "sharing" };
    let views = ViewSwitcher::new(views, shown)
        .on_select(|t: &mut Tuna, id, _| t.remote.others = id == "login");
    let page = page.title_widget(views);
    if t.remote.others {
        // It is the system's own service, which only GNOME's helper may set up.
        return page
            .description(
                "Remotely connect to your user account when it’s not already being used. The \
                 display resolution can be controlled from the connecting device.",
            )
            .group(
                PreferencesGroup::new().row(
                    ActionRow::new("remote-login", "Remote Login")
                        .subtitle("Is set up in GNOME Settings")
                        .button(Button::new("remote-login-open", "Open…").on_press(
                            |t: &mut Tuna, ev| t.gnome(&["system", "remote-desktop"], ev),
                        )),
                ),
            );
    }
    let on = s.bool(keys::ENABLED) && t.remote.runs;
    let Login { user, password } = t.remote.login.clone();
    let (host, port) = (crate::system::hostname(t), s.number(keys::PORT).to_string());
    let property = |key: &str, title: &str, value: String| {
        ActionRow::new(format!("remote-{key}"), title)
            .subtitle(value.clone())
            .property()
            .button(copy(key, value))
    };
    let page = page
        .description(
            "Share your existing desktop with other devices. The remote connection uses the \
             existing screen resolution.",
        )
        .group(
            PreferencesGroup::new()
                .row(
                    SwitchRow::new("remote-on", "Desktop Sharing")
                        .active(on)
                        .on_toggle(turn),
                )
                .row(
                    SwitchRow::new("remote-control", "Remote Control")
                        .subtitle("Allows desktop shares to control the screen")
                        .active(on && !s.bool(keys::VIEW_ONLY))
                        .enabled(s.is_writable(keys::VIEW_ONLY))
                        .on_toggle(|t: &mut Tuna, on, ev| {
                            t.set(ev, |s| s.set_bool(keys::VIEW_ONLY, !on));
                        }),
                ),
        )
        .group(
            group("How to Connect")
                .description(
                    "Use a remote desktop app to connect using the RDP protocol. Additional \
                     information about the device’s network location may also be required.",
                )
                .row(property("host", "Hostname", host))
                .row(property("port", "Port", if on { port } else { "—".into() }).enabled(on)),
        );
    let login = group("Login Details")
        .description(t.remote.problem.clone().unwrap_or_default())
        .row(
            EntryRow::new("remote-user", "Username")
                .text(user.clone())
                .suffix(copy("user", user))
                .on_apply(|t: &mut Tuna, text, _| {
                    t.remote.login.user = text;
                    save(t);
                }),
        )
        .row(
            EntryRow::new("remote-password", "Password")
                .secret()
                .text(password.clone())
                .suffix(copy("password", password))
                .on_apply(|t: &mut Tuna, text, _| {
                    t.remote.login.password = text;
                    save(t);
                }),
        );
    page.group(login).group(
        PreferencesGroup::new()
            .separate_rows()
            .row(
                ButtonRow::new("remote-generate", "Generate New Password")
                    .enabled(on)
                    .on_activated(|t: &mut Tuna, _| {
                        t.remote.login.password = crate::network::random_password();
                        save(t);
                    }),
            )
            .row(
                ButtonRow::new("remote-verify", "Verify Fingerprint")
                    .enabled(on && t.remote.fingerprint.is_some())
                    .on_activated(|t: &mut Tuna, _| t.remote.verifying = true),
            ),
    )
}

/// Shows what the other computer should show when it connects.
pub fn dialog(t: &Tuna) -> Option<Dialog<Tuna>> {
    let print = t
        .remote
        .fingerprint
        .clone()
        .filter(|_| t.remote.verifying)?;
    let about = "The encryption fingerprint can be seen in connecting clients and should be \
                 identical.";
    let lines: Vec<_> = print.as_bytes().chunks(24).collect();
    let lines: Vec<_> = lines.iter().map(|l| String::from_utf8_lossy(l)).collect();
    let content = PreferencesGroup::new().description(about).row(
        ActionRow::new("remote-fingerprint", "Fingerprint")
            .subtitle(lines.join("\n"))
            .property()
            .button(copy("fingerprint", print)),
    );
    Some(
        Dialog::preferences("Encryption Fingerprint", [content])
            .size(420.0, 0.0)
            .on_close(|t: &mut Tuna, _| t.remote.verifying = false),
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
