//! The Users panel, on AccountsService.

use adw::prelude::*;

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

pub fn panel(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let Some(me) = me(&t.bus) else {
        let status = StatusPage::new("system-users-symbolic", "Accounts Can’t Be Changed")
            .description("The accounts service isn’t running, or doesn’t manage this account.");
        return Page::status("Users", status);
    };
    let page = page.group(account(t, &me, true));
    let mut others: Vec<_> = t
        .bus
        .objects(ACCOUNTS, USER)
        .filter(|u| u.path != me.path && !u.bool("SystemAccount"))
        .collect();
    others.sort_by_key(|u| name(u).to_lowercase());
    page.group(
        PreferencesGroup::new()
            .title("Other Users")
            .rows(others.iter().map(|user| {
                let of = user.path.to_owned();
                NavigationRow::new(format!("user-{}", user.path), name(user))
                    .subtitle(user.string("UserName"))
                    .value(if is_admin(user) { "Administrator" } else { "" })
                    .on_activated(move |t: &mut Tuna, _| t.users.open = Some(of.clone()))
            }))
            .row(
                ButtonRow::new("user-add", "Add User…").on_activated(|t: &mut Tuna, _| {
                    t.users.adding = Some(New::default());
                }),
            ),
    )
}

/// What can be changed about one account.
fn account(t: &Tuna, user: &Object<'_>, own: bool) -> PreferencesGroup<Tuna> {
    let (rename, password) = (user.path.to_owned(), user.path.to_owned());
    let (admin, automatic) = (user.path.to_owned(), user.path.to_owned());
    let admins = t.bus.objects(ACCOUNTS, USER).filter(is_admin).count();
    let key = |name: &str| format!("{}-{name}", if own { "me" } else { "user" });
    let group = PreferencesGroup::new();
    let group = if own { group.title(name(user)) } else { group };
    group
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
                .on_toggle(move |t: &mut Tuna, on, _| {
                    let call = set(&automatic, "SetAutomaticLogin").args((on,));
                    t.bus.tell(call, "Couldn’t change automatic login");
                }),
        )
        .row(
            SwitchRow::new(key("admin"), "Administrator")
                .subtitle("Can add and remove users and change settings for everyone")
                .active(is_admin(user))
                // Without any, nobody could undo it.
                .enabled(!(is_admin(user) && admins == 1))
                .on_toggle(move |t: &mut Tuna, on, _| {
                    let call = set(&admin, "SetAccountType").args((i32::from(on),));
                    t.bus.tell(call, "Couldn’t change the account");
                }),
        )
}

fn password_state(user: &Object<'_>) -> &'static str {
    match (user.bool("Locked"), user.get::<i32>("PasswordMode")) {
        (true, _) => "Account disabled",
        (_, Some(1)) => "To be set at next login",
        (_, Some(2)) => "None",
        _ => "",
    }
}

pub fn dialog(t: &Tuna) -> Option<Dialog<Tuna>> {
    let state = &t.users;
    if let Some(p) = &state.password {
        return Some(password_dialog(t, p));
    }
    if let Some(new) = &state.adding {
        return Some(add_dialog(t, new));
    }
    let user = t.bus.object(ACCOUNTS, state.open.as_deref()?, USER)?;
    let of = user.path.to_owned();
    let remove = PreferencesGroup::new().row(
        ButtonRow::new("user-remove", "Remove User…")
            .destructive()
            .on_activated(move |t: &mut Tuna, _| t.users.removing = Some(of.clone())),
    );
    Some(
        Dialog::preferences(name(&user), [account(t, &user, false), remove])
            .size(460.0, 0.0)
            .on_close(|t: &mut Tuna, _| t.users.open = None),
    )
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
            .on_response(move |t: &mut Tuna, answer, _| {
                t.users.removing = None;
                if answer != "keep" && answer != "delete" {
                    return;
                }
                t.users.open = None;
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
