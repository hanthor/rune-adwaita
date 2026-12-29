//! Accounts through AccountsService, in the order GNOME Initial Setup's pages save them.

use std::path::PathBuf;

use adw::rune;
use gio::glib::{self, Variant, prelude::*, variant::ObjectPath};

use super::Created;
use crate::dbus::{self, Call, Side};
use crate::parental::AppFilter;

const ACCOUNTS: &str = "org.freedesktop.Accounts";
const USER: &str = "org.freedesktop.Accounts.User";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
const FILTER: &str = "com.endlessm.ParentalControls.AppFilter";
/// GDBus's "no timeout": systemd-homed makes a whole file system for a new account.
const NO_TIMEOUT: i32 = i32::MAX;
/// Changing the password of such an account is slow too; systemd waits as long.
const HOMED_TIMEOUT: i32 = 120_000;

/// `ACT_USER_PASSWORD_MODE_SET_AT_LOGIN`.
pub const SET_AT_LOGIN: i32 = 1;
const NO_PASSWORD: i32 = 2;

/// Something to change about an account.
#[derive(Debug)]
pub enum Change<'a> {
    Administrator,
    PasswordMode(i32),
    Password(&'a str),
    /// The password of an account systemd-homed made with an empty one.
    HomePassword(&'a str),
    Language(&'a str),
    /// A PNG file.
    Picture(&'a [u8]),
    /// Marks who sets the parental controls of the others.
    Parent,
    Filter(&'a AppFilter),
}

pub trait Users: Send + Sync {
    /// Makes an account and returns its object.
    fn create(&self, username: &str, full_name: &str, admin: bool) -> Result<String, String>;
    /// Tells AccountsService of an account that is made elsewhere, and returns its object.
    fn cache(&self, login: &str, cancellable: &gio::Cancellable) -> Result<String, String>;
    fn change(&self, user: &str, change: &Change<'_>) -> Result<(), String>;
    fn uses_homed(&self, user: &str) -> bool;
    fn username(&self, user: &str) -> Option<String>;
    fn uid(&self, user: &str) -> Option<u32>;
}

/// The picture for an account.
#[derive(Clone, Debug, PartialEq)]
pub enum Picture {
    /// One of the system's faces.
    Face(PathBuf),
    /// The initials, drawn by this app: width, height and pixels.
    Generated(u32, u32, Vec<u8>),
}

/// How large GNOME Initial Setup saves pictures.
pub const PICTURE_SIZE: u32 = 512;

impl Picture {
    /// The PNG file GNOME Initial Setup would hand to AccountsService. It notes where the
    /// picture came from: Settings draws the initials again when the name changes.
    fn png(&self) -> Option<Vec<u8>> {
        let (source, (w, h, rgba)) = match self {
            Self::Face(file) => {
                let bytes = std::fs::read(file).ok()?;
                let size = PICTURE_SIZE;
                let pixels = rune::raster_rgba_contain(&bytes, size, size, Default::default());
                ("gnome-face", pixels.ok()?)
            }
            Self::Generated(w, h, rgba) => ("gnome-generated", (*w, *h, rgba.clone())),
        };
        let png = rune::encode_png_rgba8(w, h, &rgba).ok()?;
        Some(with_text(png, "source", source))
    }
}

/// Adds a text chunk to a PNG file, after its header.
fn with_text(mut png: Vec<u8>, key: &str, text: &str) -> Vec<u8> {
    /// The signature, then the header's length, type, content and checksum.
    const HEADER_END: usize = 8 + 4 + 4 + 13 + 4;
    let mut chunk = b"tEXt".to_vec();
    chunk.extend(key.bytes());
    chunk.push(0);
    chunk.extend(text.bytes());
    let length = (chunk.len() - 4) as u32;
    let sum = crc32(&chunk);
    let whole = [&length.to_be_bytes()[..], &chunk, &sum.to_be_bytes()].concat();
    png.splice(HEADER_END..HEADER_END, whole);
    png
}

fn crc32(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0u32, |sum, b| {
        (0..8).fold(sum ^ u32::from(*b), |sum, _| {
            (sum >> 1) ^ (0xedb8_8320 & (sum & 1).wrapping_neg())
        })
    })
}

/// The account of the parent.
pub struct Parent {
    /// "Administrator", translated.
    pub full_name: String,
    pub password: String,
    pub filter: AppFilter,
    /// What to say before an error, translated.
    pub failed: String,
}

/// What the pages collected.
pub struct Plan {
    pub username: String,
    pub full_name: String,
    pub password: String,
    pub language: String,
    pub picture: Option<Picture>,
    pub parent: Option<Parent>,
    pub failed: String,
}

/// Makes the accounts: each page's part in the order of the pages.
pub fn save(users: &dyn Users, plan: &Plan) -> Result<Created, String> {
    // What GNOME Initial Setup only warns of.
    let attempt = |what: &str, done: Result<(), String>| {
        if let Err(e) = done {
            eprintln!("Couldn’t {what}: {e}");
        }
    };
    let speak = |user: &str| {
        if !plan.language.is_empty() {
            let change = Change::Language(&plan.language);
            attempt("set the language", users.change(user, &change));
        }
    };

    // About You.
    let mut parent_user = None;
    if let Some(parent) = &plan.parent {
        let user = users
            .create("administrator", &parent.full_name, true)
            .map_err(|e| parent.failed.clone() + &e)?;
        // It can be used even if this goes no further.
        let usable = users.change(&user, &Change::PasswordMode(SET_AT_LOGIN));
        attempt("let the parent choose a password", usable);
        speak(&user);
        let marked = users.change(&user, &Change::Parent);
        attempt("mark the parent’s account", marked);
        parent_user = Some((user, parent));
    }
    let user = users
        .create(&plan.username, &plan.full_name, plan.parent.is_none())
        .map_err(|e| plan.failed.clone() + &e)?;
    if let Some(png) = plan.picture.as_ref().and_then(Picture::png) {
        let set = users.change(&user, &Change::Picture(&png));
        attempt("set the picture", set);
    }
    speak(&user);

    // Password, Parental Controls and the parent's password.
    set_password(users, &user, &plan.password)?;
    if let Some((parent_user, parent)) = parent_user {
        users.change(&user, &Change::Filter(&parent.filter))?;
        set_password(users, &parent_user, &parent.password)?;
    }
    Ok(Created {
        username: plan.username.clone(),
        uid: users.uid(&user).ok_or("The new account has no user ID")?,
        password: plan.password.clone(),
    })
}

fn set_password(users: &dyn Users, user: &str, password: &str) -> Result<(), String> {
    let change = if users.uses_homed(user) {
        Change::HomePassword(password)
    } else if password.is_empty() {
        Change::PasswordMode(NO_PASSWORD)
    } else {
        Change::Password(password)
    };
    users.change(user, &change)
}

/// Registers an account of a domain and makes it an administrator.
pub fn save_enterprise(
    users: &dyn Users,
    login: &str,
    password: &str,
    language: &str,
    cancellable: &gio::Cancellable,
) -> Result<Created, String> {
    let user = users.cache(login, cancellable)?;
    let mut changes = vec![Change::Administrator];
    if !language.is_empty() {
        changes.push(Change::Language(language));
    }
    for change in changes {
        if let Err(e) = users.change(&user, &change) {
            eprintln!("Couldn’t change the new account: {e}");
        }
    }
    Ok(Created {
        username: users.username(&user).unwrap_or_else(|| login.to_owned()),
        uid: users.uid(&user).ok_or("The new account has no user ID")?,
        password: password.to_owned(),
    })
}

/// The password as `/etc/shadow` stores it.
fn crypt(password: &str) -> Option<String> {
    const ROUNDS: u32 = 200_000;
    let params = sha_crypt::Sha512Params::new(ROUNDS as usize).ok()?;
    let salt: String = glib::uuid_string_random()
        .chars()
        .filter(|c| *c != '-')
        .take(16)
        .collect();
    let hash = sha_crypt::sha512_crypt_b64(password.as_bytes(), salt.as_bytes(), &params).ok()?;
    Some(format!("$6$rounds={ROUNDS}${salt}${hash}"))
}

/// A user record for systemd-homed holding only a password.
fn home_secret(password: &str) -> String {
    serde_json::json!({ "password": [password] }).to_string()
}

pub struct System;

fn text(error: glib::Error) -> String {
    error.message().to_owned()
}

fn on(path: &str, interface: &str, method: &str, args: &Variant) -> Result<Variant, String> {
    let call = Call {
        side: Side::System,
        name: ACCOUNTS,
        path,
        interface,
        method,
    };
    dbus::call_within(&call, Some(args), NO_TIMEOUT, None).map_err(text)
}

fn set(user: &str, method: &str, args: impl ToVariant) -> Result<(), String> {
    on(user, USER, method, &args.to_variant()).map(|_| ())
}

fn set_property(user: &str, interface: &str, name: &str, value: Variant) -> Result<(), String> {
    let args = (interface, name, value).to_variant();
    on(user, PROPERTIES, "Set", &args).map(|_| ())
}

fn object(reply: &Variant) -> Result<String, String> {
    let (path,): (ObjectPath,) = reply.get().ok_or("AccountsService named no account")?;
    Ok(path.as_str().to_owned())
}

fn set_picture(user: &str, png: &[u8]) -> Result<(), String> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let name = format!("usericon-{}", glib::uuid_string_random());
    let file = std::env::temp_dir().join(name);
    let mut options = std::fs::OpenOptions::new();
    let options = options.write(true).create_new(true).mode(0o600);
    let written = options.open(&file).and_then(|mut f| f.write_all(png));
    let done = written
        .map_err(|e| e.to_string())
        // The service copies it.
        .and_then(|()| set(user, "SetIconFile", (file.to_string_lossy().as_ref(),)));
    let _ = std::fs::remove_file(&file);
    done
}

impl Users for System {
    fn create(&self, username: &str, full_name: &str, admin: bool) -> Result<String, String> {
        let args = (username, full_name, i32::from(admin)).to_variant();
        object(&on(
            "/org/freedesktop/Accounts",
            ACCOUNTS,
            "CreateUser",
            &args,
        )?)
    }

    fn cache(&self, login: &str, cancellable: &gio::Cancellable) -> Result<String, String> {
        let call = Call {
            side: Side::System,
            name: ACCOUNTS,
            path: "/org/freedesktop/Accounts",
            interface: ACCOUNTS,
            method: "CacheUser",
        };
        let args = (login,).to_variant();
        let reply = dbus::call_within(&call, Some(&args), NO_TIMEOUT, Some(cancellable));
        object(&reply.map_err(|mut e| {
            gio::DBusError::strip_remote_error(&mut e);
            text(e)
        })?)
    }

    fn change(&self, user: &str, change: &Change<'_>) -> Result<(), String> {
        match change {
            Change::Administrator => set(user, "SetAccountType", (1i32,)),
            Change::PasswordMode(mode) => set(user, "SetPasswordMode", (*mode,)),
            Change::Password(password) => {
                let hash = crypt(password).ok_or("The password couldn’t be encrypted")?;
                set(user, "SetPassword", (hash, ""))
            }
            Change::HomePassword(password) => {
                let username = self.username(user).ok_or("The account has no name")?;
                let call = Call {
                    side: Side::System,
                    name: "org.freedesktop.home1",
                    path: "/org/freedesktop/home1",
                    interface: "org.freedesktop.home1.Manager",
                    method: "ChangePasswordHome",
                };
                let args = (username, home_secret(password), home_secret("")).to_variant();
                dbus::call_within(&call, Some(&args), HOMED_TIMEOUT, None)
                    .map(|_| ())
                    .map_err(text)
            }
            Change::Language(language) => set(user, "SetLanguage", (*language,)),
            Change::Picture(png) => set_picture(user, png),
            Change::Parent => {
                let interface = "com.endlessm.ParentalControls.AccountInfo";
                set_property(user, interface, "IsParent", true.to_variant())
            }
            Change::Filter(filter) => filter
                .properties()
                .into_iter()
                .try_for_each(|(name, value)| set_property(user, FILTER, name, value)),
        }
    }

    fn uses_homed(&self, user: &str) -> bool {
        // AccountsService without systemd-homed has no such property.
        dbus::property(Side::System, ACCOUNTS, user, USER, "UsesHomed").unwrap_or(false)
    }

    fn username(&self, user: &str) -> Option<String> {
        dbus::property(Side::System, ACCOUNTS, user, USER, "UserName")
    }

    fn uid(&self, user: &str) -> Option<u32> {
        let uid: u64 = dbus::property(Side::System, ACCOUNTS, user, USER, "Uid")?;
        u32::try_from(uid).ok()
    }
}

/// Remembers what was asked of it.
#[cfg(test)]
#[derive(Default)]
pub struct Fake {
    pub asked: std::sync::Mutex<Vec<String>>,
    pub homed: bool,
    pub fails_at: Option<&'static str>,
}

#[cfg(test)]
impl Fake {
    fn note(&self, what: String) -> Result<(), String> {
        let fails = self.fails_at.is_some_and(|at| what.contains(at));
        self.asked.lock().unwrap().push(what);
        if fails { Err("no".into()) } else { Ok(()) }
    }

    pub fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }
}

#[cfg(test)]
impl Users for Fake {
    fn create(&self, username: &str, full_name: &str, admin: bool) -> Result<String, String> {
        self.note(format!("create {username} ({full_name}) admin={admin}"))?;
        Ok(username.to_owned())
    }

    fn cache(&self, login: &str, _: &gio::Cancellable) -> Result<String, String> {
        self.note(format!("cache {login}"))?;
        Ok(login.to_owned())
    }

    fn change(&self, user: &str, change: &Change<'_>) -> Result<(), String> {
        self.note(match change {
            Change::Picture(png) => format!("{user}: picture {}", png.starts_with(b"\x89PNG")),
            change => format!("{user}: {change:?}"),
        })
    }

    fn uses_homed(&self, _: &str) -> bool {
        self.homed
    }

    fn username(&self, user: &str) -> Option<String> {
        Some(user.to_owned())
    }

    fn uid(&self, _: &str) -> Option<u32> {
        Some(1000)
    }
}

/// Reads what [`with_text`] wrote.
#[cfg(test)]
fn texts(png: &[u8]) -> std::collections::HashMap<String, String> {
    let (mut at, mut found) = (8, std::collections::HashMap::new());
    while at + 8 < png.len() {
        let length = u32::from_be_bytes(png[at..at + 4].try_into().unwrap()) as usize;
        let chunk = &png[at + 4..at + 8 + length];
        let sum = u32::from_be_bytes(png[at + 8 + length..at + 12 + length].try_into().unwrap());
        assert_eq!(sum, crc32(chunk), "a checksum is wrong");
        if let Some(text) = chunk.strip_prefix(b"tEXt") {
            let text = String::from_utf8(text.to_vec()).unwrap();
            let (key, value) = text.split_once('\0').unwrap();
            found.insert(key.to_owned(), value.to_owned());
        }
        at += 12 + length;
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan(parent: bool) -> Plan {
        Plan {
            username: "ada".into(),
            full_name: "Ada".into(),
            password: "secret".into(),
            language: "pt_PT.UTF-8".into(),
            picture: Some(Picture::Generated(1, 1, vec![255, 0, 0, 255])),
            parent: parent.then(|| Parent {
                full_name: "Administrator".into(),
                password: "parent".into(),
                filter: AppFilter::default(),
                failed: "Failed to create parent user: ".into(),
            }),
            failed: "Failed to create user 'ada': ".into(),
        }
    }

    #[test]
    fn an_account_is_an_administrator_with_a_picture_language_and_password() {
        let users = Fake::default();
        let created = save(&users, &plan(false)).unwrap();
        assert_eq!((created.username.as_str(), created.uid), ("ada", 1000));
        assert_eq!(created.password, "secret");
        assert_eq!(
            users.asked(),
            [
                "create ada (Ada) admin=true",
                "ada: picture true",
                "ada: Language(\"pt_PT.UTF-8\")",
                "ada: Password(\"secret\")",
            ]
        );
    }

    #[test]
    fn with_parental_controls_the_parent_comes_first() {
        let users = Fake::default();
        save(&users, &plan(true)).unwrap();
        let asked = users.asked();
        let filter = format!("ada: Filter({:?})", AppFilter::default());
        assert_eq!(
            asked,
            [
                "create administrator (Administrator) admin=true",
                "administrator: PasswordMode(1)",
                "administrator: Language(\"pt_PT.UTF-8\")",
                "administrator: Parent",
                "create ada (Ada) admin=false",
                "ada: picture true",
                "ada: Language(\"pt_PT.UTF-8\")",
                "ada: Password(\"secret\")",
                filter.as_str(),
                "administrator: Password(\"parent\")",
            ]
        );
    }

    #[test]
    fn an_empty_password_and_a_homed_account_have_ways_of_their_own() {
        let users = Fake::default();
        let mut plan = plan(false);
        plan.password.clear();
        save(&users, &plan).unwrap();
        assert_eq!(users.asked().last().unwrap(), "ada: PasswordMode(2)");
        let users = Fake {
            homed: true,
            ..Fake::default()
        };
        plan.password = "secret".into();
        save(&users, &plan).unwrap();
        assert_eq!(
            users.asked().last().unwrap(),
            "ada: HomePassword(\"secret\")"
        );
        assert_eq!(home_secret("a\"b"), r#"{"password":["a\"b"]}"#);
    }

    #[test]
    fn a_failure_to_make_an_account_stops_and_a_smaller_one_does_not() {
        let failing = |at| Fake {
            fails_at: Some(at),
            ..Fake::default()
        };
        let users = failing("create administrator");
        let error = save(&users, &plan(true)).unwrap_err();
        assert_eq!(error, "Failed to create parent user: no");
        assert_eq!(users.asked().len(), 1);
        let error = save(&failing("create ada"), &plan(true)).unwrap_err();
        assert_eq!(error, "Failed to create user 'ada': no");
        for harmless in ["Parent", "PasswordMode", "Language", "picture"] {
            assert!(save(&failing(harmless), &plan(true)).is_ok(), "{harmless}");
        }
        for serious in ["Password(\"", "Filter"] {
            assert!(save(&failing(serious), &plan(true)).is_err(), "{serious}");
        }
    }

    #[test]
    fn a_domain_account_becomes_an_administrator() {
        let users = Fake::default();
        let cancel = gio::Cancellable::new();
        let created = save_enterprise(&users, "ada@example.com", "secret", "", &cancel).unwrap();
        assert_eq!(created.username, "ada@example.com");
        assert_eq!(
            users.asked(),
            ["cache ada@example.com", "ada@example.com: Administrator"]
        );
    }

    #[test]
    fn pictures_say_where_they_came_from() {
        let png = Picture::Generated(2, 1, vec![9; 8]).png().unwrap();
        assert_eq!(texts(&png)["source"], "gnome-generated");
        let (w, h, rgba) = rune::raster_rgba_contain(&png, 9, 9, Default::default()).unwrap();
        assert_eq!((w, h, rgba.len()), (2, 1, 8), "it is still a picture");
        let file = std::env::temp_dir().join(format!("tuna-face-{}", std::process::id()));
        std::fs::write(&file, &png).unwrap();
        let face = Picture::Face(file.clone()).png().unwrap();
        std::fs::remove_file(file).unwrap();
        assert_eq!(texts(&face)["source"], "gnome-face");
    }

    #[test]
    fn passwords_are_hashed_as_the_system_does() {
        let hash = crypt("secret").expect("a hash");
        assert!(hash.starts_with("$6$rounds=200000$") && !hash.contains("secret"));
        assert!(sha_crypt::sha512_check("secret", &hash).is_ok());
    }
}
