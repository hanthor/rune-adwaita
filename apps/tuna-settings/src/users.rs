//! The Users panel, on AccountsService.

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::SystemTime;

use adw::Build;
use adw::prelude::*;
use rune::El;

use crate::Tuna;
use crate::bus::{ACCOUNTS, Bus, Call, Object};

const MANAGER: &str = "org.freedesktop.Accounts";
const ROOT: &str = "/org/freedesktop/Accounts";
pub const USER: &str = "org.freedesktop.Accounts.User";

/// What the panel remembers between frames.
#[derive(Default)]
pub struct State {
    /// Another person whose account is open.
    open: Option<String>,
    adding: Option<New>,
    password: Option<Password>,
    removing: Option<String>,
}

#[derive(Default)]
struct New {
    name: String,
    login: String,
    admin: bool,
}

struct Password {
    of: String,
    first: String,
    second: String,
}

/// The account this app runs in.
pub fn me(bus: &Bus) -> Option<Object<'_>> {
    use std::os::unix::fs::MetadataExt;
    let mine = std::fs::metadata("/proc/self").ok()?.uid();
    bus.objects(ACCOUNTS, USER)
        .find(|u| u.get::<u64>("Uid") == Some(u64::from(mine)))
}

fn name(user: &Object<'_>) -> String {
    Some(user.string("RealName"))
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| user.string("UserName"))
}

fn is_admin(user: &Object<'_>) -> bool {
    user.get::<i32>("AccountType") == Some(1)
}

fn set(of: &str, method: &'static str) -> Call {
    Call::new(ACCOUNTS, of, USER, method)
}

/// A login name made of a person's name.
fn login(name: &str) -> String {
    let plain = name.to_lowercase();
    let first = plain.split_whitespace().next().unwrap_or("");
    let login: String = first
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .take(31)
        .collect();
    login
        .trim_start_matches(|c: char| c.is_ascii_digit())
        .into()
}

fn valid_login(login: &str) -> bool {
    let mut chars = login.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_lowercase() || c == '_')
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '_' | '-'))
        && login.len() < 32
}

/// Someone's picture, or initials, with a button to change it.
struct Face {
    of: String,
    name: String,
    file: String,
    size: f32,
    edit: bool,
}

impl Face {
    fn of(user: &Object<'_>, size: f32, edit: bool) -> Self {
        Self {
            of: user.path.to_owned(),
            name: name(user),
            file: user.string("IconFile"),
            size,
            edit,
        }
    }
}

/// The picture in a file. It is read again when the file changes.
fn photo(file: &str, size: f32) -> Option<rune::Pixels> {
    type Known = HashMap<(String, u32), (SystemTime, Option<rune::Pixels>)>;
    thread_local!(static KNOWN: RefCell<Known> = RefCell::default());
    let changed = std::fs::metadata(file).ok()?.modified().ok()?;
    let read = || {
        let bytes = std::fs::read(file).ok()?;
        let px = size as u32 * 2;
        let (w, h, rgba) = rune::raster_rgba_contain(&bytes, px, px, Default::default()).ok()?;
        Some(rune::Pixels::from_rgba(w, h, rgba))
    };
    KNOWN.with_borrow_mut(|known| {
        let key = (file.to_owned(), size as u32);
        match known.get(&key) {
            Some((when, picture)) if *when == changed => picture.clone(),
            _ => {
                let picture = read();
                known.insert(key, (changed, picture.clone()));
                picture
            }
        }
    })
}

impl Widget<Tuna> for Face {
    fn build(self: Box<Self>, b: &mut Build<'_, Tuna>) -> El {
        let size = self.size;
        let face = match photo(&self.file, size) {
            Some(photo) => rune::el()
                .size(size, size)
                .radius(size / 2.0)
                .pixels_fit(&photo, rune::SurfaceFit::Fill)
                .a11y_hidden(),
            None => Box::new(Avatar::new(size, self.name)).build(b),
        };
        if !self.edit {
            return face;
        }
        let (choose, remove) = (self.of.clone(), self.of);
        let button = |right: f32, top: bool, button: Button<Tuna>, b: &mut Build<'_, Tuna>| {
            let button = Box::new(button.circular()).build(b);
            let ring = rune::row().px(2.0).py(2.0).radius(19.0);
            let ring = ring.fill(b.style.window_bg).child(button);
            if top {
                ring.pin(None, Some(0.0), Some(right), None)
            } else {
                ring.pin(None, None, Some(right), Some(0.0))
            }
        };
        let edit = Button::icon("avatar-edit", "document-edit-symbolic", "Change Avatar")
            .style(ButtonStyle::Regular)
            .on_press(move |_: &mut Tuna, ev| {
                let of = choose.clone();
                let kinds = [("Pictures", &["png", "jpg", "jpeg", "webp", "gif"][..])];
                ev.open_file("Select Image", &kinds, move |t: &mut Tuna, file, _| {
                    // The service copies it.
                    let call = set(&of, "SetIconFile").args((file.to_string_lossy().as_ref(),));
                    t.bus.tell(call, "Couldn’t change the picture");
                });
            });
        let mut face = rune::el()
            .size(size, size)
            .child(face)
            .child(button(0.0, false, edit, b));
        if !self.file.is_empty() && std::path::Path::new(&self.file).exists() {
            let gone = Button::icon("avatar-remove", "user-trash-symbolic", "Remove Avatar")
                .style(ButtonStyle::Destructive)
                .on_press(move |t: &mut Tuna, _| {
                    let call = set(&remove, "SetIconFile").args(("",));
                    t.bus.tell(call, "Couldn’t remove the picture");
                });
            face = face.child(button(0.0, true, gone, b));
        }
        rune::row().w_full().center().child(face)
    }
}

pub fn panel(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let Some(me) = me(&t.bus) else {
        let status = StatusPage::new("system-users-symbolic", "Accounts Can’t Be Changed")
            .description("The accounts service isn’t running, or doesn’t manage this account.");
        return Page::status("Users", status);
    };
    let mut page = account(t, &me, true, page);
    if let Some(passkeys) = crate::passkeys::group(t) {
        page = page.group(passkeys);
    }
    let mut others: Vec<_> = t
        .bus
        .objects(ACCOUNTS, USER)
        .filter(|u| u.path != me.path && !u.bool("SystemAccount"))
        .collect();
    others.sort_by_key(|u| name(u).to_lowercase());
    let rows = others.iter().map(|user| {
        let of = user.path.to_owned();
        NavigationRow::new(format!("user-{}", user.path), name(user))
            .prefix(Face::of(user, 32.0, false))
            .on_activated(move |t: &mut Tuna, ev| {
                t.users.open = Some(of.clone());
                t.open("user", ev);
            })
    });
    let rows: Vec<_> = rows.collect();
    let page = if rows.is_empty() {
        page
    } else {
        page.group(PreferencesGroup::new().title("Other Users").rows(rows))
    };
    page.group(
        PreferencesGroup::new().row(
            ButtonRow::new("user-add", "Add User")
                .end_icon("go-next-symbolic")
                .on_activated(|t: &mut Tuna, _| t.users.adding = Some(New::default())),
        ),
    )
}

/// Someone else's account.
pub fn other(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let open = t.users.open.as_deref();
    let Some(user) = open.and_then(|of| t.bus.object(ACCOUNTS, of, USER)) else {
        let status = StatusPage::new("system-users-symbolic", "No Such User");
        return Page::status("User", status);
    };
    let of = user.path.to_owned();
    let page = account(t, &user, false, page.title(name(&user)));
    page.group(
        PreferencesGroup::new().row(
            ButtonRow::new("user-remove", "Remove User…")
                .destructive()
                .on_activated(move |t: &mut Tuna, _| t.users.removing = Some(of.clone())),
        ),
    )
}

/// What can be changed about one account.
fn account(t: &Tuna, user: &Object<'_>, own: bool, page: Page<Tuna>) -> Page<Tuna> {
    let of = || user.path.to_owned();
    let (rename, password, admin, automatic, speaks) = (of(), of(), of(), of(), of());
    let admins = t.bus.objects(ACCOUNTS, USER).filter(is_admin).count();
    let key = |name: &str| format!("{}-{name}", if own { "me" } else { "user" });
    let language = user.string("Language");
    let names = PreferencesGroup::new()
        .row(
            EntryRow::new(key("name"), "Name")
                .text(name(user))
                .on_apply(move |t: &mut Tuna, text, ev| {
                    if text.trim().is_empty() {
                        return ev.toast("A name is needed");
                    }
                    t.bus.tell(
                        set(&rename, "SetRealName").args((text.trim(),)),
                        "Couldn’t change the name",
                    );
                }),
        )
        .row(
            NavigationRow::new(key("password"), "Password")
                .value(password_state(user))
                .on_activated(move |t: &mut Tuna, _| {
                    t.users.password = Some(Password {
                        of: password.clone(),
                        first: String::new(),
                        second: String::new(),
                    });
                }),
        )
        .row(
            SwitchRow::new(key("automatic"), "Automatic Login")
                .active(user.bool("AutomaticLogin"))
                .visible(user.bool("LocalAccount") || user.get::<bool>("LocalAccount").is_none())
                .suffix(crate::art::info(
                    &key("automatic"),
                    "Automatic login opens the user account when the device starts, without \
                     requiring authentication. Authentication is still required at other times, \
                     such as when unlocking the screen.",
                ))
                .on_toggle(move |t: &mut Tuna, on, _| {
                    let call = set(&automatic, "SetAutomaticLogin").args((on,));
                    t.bus.tell(call, "Couldn’t change automatic login");
                }),
        );
    let settings = PreferencesGroup::new()
        .row(
            SwitchRow::new(key("admin"), "Administrator")
                .active(is_admin(user))
                // Without any, nobody could undo it.
                .visible(!(is_admin(user) && admins == 1))
                .suffix(crate::art::info(
                    &key("admin"),
                    "Administrators have extra abilities, including adding and removing users, \
                     changing login settings, and removing software. Parental controls cannot be \
                     applied to administrators.",
                ))
                .on_toggle(move |t: &mut Tuna, on, _| {
                    let call = set(&admin, "SetAccountType").args((i32::from(on),));
                    t.bus.tell(call, "Couldn’t change the account");
                }),
        )
        .row(
            NavigationRow::new(key("language"), "Language")
                .value(crate::system::language_name(t, &language))
                .on_activated(move |t: &mut Tuna, _| {
                    crate::system::pick_language(t, speaks.clone(), language.clone());
                }),
        );
    page.group(PreferencesGroup::new().widget(Face::of(user, 120.0, true)))
        .group(names)
        .group(settings)
}

fn password_state(user: &Object<'_>) -> &'static str {
    match (user.bool("Locked"), user.get::<i32>("PasswordMode")) {
        (true, _) => "Account disabled",
        (_, Some(1)) => "To be set at next login",
        (_, Some(2)) => "None",
        _ => "•••••",
    }
}

pub fn dialog(t: &Tuna) -> Option<Dialog<Tuna>> {
    let state = &t.users;
    if let Some(p) = &state.password {
        return Some(password_dialog(t, p));
    }
    state.adding.as_ref().map(|new| add_dialog(t, new))
}

fn password_dialog(t: &Tuna, p: &Password) -> Dialog<Tuna> {
    let own = me(&t.bus).is_some_and(|m| m.path == p.of);
    let problem = match () {
        () if p.first.is_empty() => "",
        () if p.first.chars().count() < 6 => "Use six characters or more.",
        () if p.second.is_empty() => "",
        () if p.first != p.second => "The passwords don’t match.",
        () => "",
    };
    let ready = p.first.chars().count() >= 6 && p.first == p.second;
    let about = if own {
        "Saved passwords stay locked with the old one until you change that too: the desktop asks for it the next time you log in."
    } else {
        ""
    };
    let of = p.of.clone();
    let field = |key: &str, title: &str, text: &str, put: fn(&mut Password, String)| {
        EntryRow::new(key, title)
            .secret()
            .text(text)
            .on_change(move |t: &mut Tuna, text, _| {
                if let Some(p) = &mut t.users.password {
                    put(p, text);
                }
            })
    };
    let groups = [
        PreferencesGroup::new()
            .description(about)
            .row(field("password-new", "New Password", &p.first, |p, s| {
                p.first = s
            }))
            .row(field(
                "password-again",
                "Confirm Password",
                &p.second,
                |p, s| p.second = s,
            )),
        PreferencesGroup::new().description(problem).row(
            ButtonRow::new("password-set", "Change Password")
                .enabled(ready)
                .on_activated(move |t: &mut Tuna, _| {
                    let Some(p) = t.users.password.take() else {
                        return;
                    };
                    let of = of.clone();
                    // AccountsService takes it as the system stores it, never as it was typed.
                    t.bus.background(
                        move || crypt(&p.first),
                        move |t, hash, ev| match hash {
                            Some(hash) => t.bus.tell(
                                set(&of, "SetPassword").args((hash, "")),
                                "Couldn’t change the password",
                            ),
                            None => ev.toast("Couldn’t change the password"),
                        },
                    );
                }),
        ),
    ];
    Dialog::preferences("Change Password", groups)
        .size(420.0, 0.0)
        .on_close(|t: &mut Tuna, _| t.users.password = None)
}

/// The password as `/etc/shadow` stores it.
fn crypt(password: &str) -> Option<String> {
    let params = sha_crypt::Sha512Params::new(200_000).ok()?;
    let salt: String = gio::glib::uuid_string_random()
        .chars()
        .filter(|c| *c != '-')
        .take(16)
        .collect();
    let hash = sha_crypt::sha512_crypt_b64(password.as_bytes(), salt.as_bytes(), &params).ok()?;
    Some(format!("$6$rounds=200000${salt}${hash}"))
}

fn add_dialog(t: &Tuna, new: &New) -> Dialog<Tuna> {
    let taken = t
        .bus
        .objects(ACCOUNTS, USER)
        .any(|u| u.string("UserName") == new.login);
    let problem = match () {
        () if new.login.is_empty() => "",
        () if taken => "Someone already has this username.",
        () if !valid_login(&new.login) => {
            "The username may have small letters from a to z, digits, “-” and “_”, and starts with a letter."
        }
        () => "",
    };
    let ready = !taken && !new.name.trim().is_empty() && valid_login(&new.login);
    let groups = [
        PreferencesGroup::new()
            .description(problem)
            .row(
                EntryRow::new("new-name", "Name")
                    .text(new.name.clone())
                    .on_change(|t: &mut Tuna, text, _| {
                        if let Some(new) = &mut t.users.adding {
                            // Follows the name until it is edited itself.
                            if new.login == login(&new.name) {
                                new.login = login(&text);
                            }
                            new.name = text;
                        }
                    }),
            )
            .row(
                EntryRow::new("new-login", "Username")
                    .text(new.login.clone())
                    .on_change(|t: &mut Tuna, text, _| {
                        if let Some(new) = &mut t.users.adding {
                            new.login = text;
                        }
                    }),
            )
            .row(
                SwitchRow::new("new-admin", "Administrator")
                    .subtitle("Can add and remove users and change settings for everyone")
                    .active(new.admin)
                    .on_toggle(|t: &mut Tuna, on, _| {
                        if let Some(new) = &mut t.users.adding {
                            new.admin = on;
                        }
                    }),
            ),
        PreferencesGroup::new()
            .description("They choose a password the first time they log in.")
            .row(
                ButtonRow::new("new-add", "Add")
                    .enabled(ready)
                    .on_activated(|t: &mut Tuna, _| {
                        let Some(new) = t.users.adding.take() else {
                            return;
                        };
                        let call = Call::new(ACCOUNTS, ROOT, MANAGER, "CreateUser");
                        let call =
                            call.args((new.login.as_str(), new.name.trim(), i32::from(new.admin)));
                        t.bus.call(call, |t, answer, ev| {
                            let user: Option<(gio::glib::variant::ObjectPath,)> =
                                answer.ok().and_then(|a| a.get());
                            let Some((user,)) = user else {
                                return ev.toast("Couldn’t add the user");
                            };
                            // Otherwise the account stays locked.
                            let call = set(user.as_str(), "SetPasswordMode").args((1i32,));
                            t.bus.tell(
                                call,
                                "Added, but a password has to be set before they can log in",
                            );
                        });
                    }),
            ),
    ];
    Dialog::preferences("Add User", groups)
        .size(440.0, 0.0)
        .on_close(|t: &mut Tuna, _| t.users.adding = None)
}

pub fn question(t: &Tuna) -> Option<AlertDialog<Tuna>> {
    let user = t.bus.object(ACCOUNTS, t.users.removing.as_deref()?, USER)?;
    let uid = user.get::<u64>("Uid")? as i64;
    let body = "Their files can be kept in the home folder, or deleted for good.";
    Some(
        AlertDialog::new(format!("Remove {}?", name(&user)), body)
            .response("cancel", "Cancel", ResponseStyle::Default)
            .response("keep", "Keep Files", ResponseStyle::Default)
            .response("delete", "Delete Files", ResponseStyle::Destructive)
            .on_response(move |t: &mut Tuna, answer, ev| {
                t.users.removing = None;
                if answer != "keep" && answer != "delete" {
                    return;
                }
                t.users.open = None;
                t.open("users", ev);
                let call = Call::new(ACCOUNTS, ROOT, MANAGER, "DeleteUser");
                t.bus.tell(
                    call.args((uid, answer == "delete")),
                    "Couldn’t remove the user",
                );
            }),
    )
}

/// The person running the tests, an administrator, and someone else.
#[cfg(test)]
pub fn sample(bus: &mut Bus) {
    use gio::glib::prelude::*;
    use std::os::unix::fs::MetadataExt;
    let mine = std::fs::metadata("/proc/self").map_or(0, |m| m.uid());
    for (path, uid, name, admin) in [
        ("/u/1", u64::from(mine), "Ada", 1i32),
        ("/u/2", 4242, "Grace", 0),
    ] {
        let user = [
            ("Uid", uid.to_variant()),
            ("UserName", name.to_lowercase().to_variant()),
            ("RealName", name.to_variant()),
            ("AccountType", admin.to_variant()),
        ];
        bus.put(ACCOUNTS, path, USER, user);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logins() {
        assert_eq!(login("Ada Lovelace"), "ada");
        assert_eq!(login("3D Printer"), "d");
        assert!(valid_login("ada-2") && valid_login("_x"));
        assert!(
            !valid_login("") && !valid_login("2ada") && !valid_login("Ada") && !valid_login("a b")
        );
    }

    #[test]
    fn passwords_are_hashed_as_the_system_does() {
        let hash = crypt("secret").expect("a hash");
        assert!(hash.starts_with("$6$rounds=200000$") && !hash.contains("secret"));
        assert!(sha_crypt::sha512_check("secret", &hash).is_ok());
    }
}
