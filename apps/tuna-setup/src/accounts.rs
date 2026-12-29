use std::process::Command;
use std::sync::Arc;

use adw::ui::Signal;
use gio::glib::Variant;

use crate::Setup;
use crate::dbus::{self, Call, Side};

const GOA: &str = "org.gnome.OnlineAccounts";
const ACCOUNT_INTERFACE: &str = "org.gnome.OnlineAccounts.Account";

#[derive(Clone, Debug, PartialEq)]
pub struct Account {
    pub provider: String,
    pub identity: String,
}

pub trait Backend: Send + Sync {
    fn accounts(&self) -> Option<Vec<Account>>;
    fn open_panel(&self) -> Result<(), String>;
}

struct System;

pub fn system() -> Arc<dyn Backend> {
    Arc::new(System)
}

const PANEL_ARGUMENTS: [&str; 1] = ["online-accounts"];

fn lookup(dictionary: &Variant, key: &str) -> Option<Variant> {
    let entry = dictionary
        .iter()
        .find(|e| e.child_value(0).str() == Some(key))?;
    let value = entry.child_value(1);
    Some(if value.is::<Variant>() {
        value.as_variant()?
    } else {
        value
    })
}

fn string_property(properties: &Variant, name: &str) -> String {
    lookup(properties, name)
        .and_then(|v| v.str().map(str::to_owned))
        .unwrap_or_default()
}

fn parse_accounts(managed_objects: &Variant) -> Vec<Account> {
    managed_objects
        .iter()
        .filter_map(|object| lookup(&object.child_value(1), ACCOUNT_INTERFACE))
        .map(|properties| Account {
            provider: string_property(&properties, "ProviderName"),
            identity: string_property(&properties, "PresentationIdentity"),
        })
        .collect()
}

impl Backend for System {
    fn accounts(&self) -> Option<Vec<Account>> {
        let list = Call {
            side: Side::Session,
            name: GOA,
            path: "/org/gnome/OnlineAccounts",
            interface: "org.freedesktop.DBus.ObjectManager",
            method: "GetManagedObjects",
        };
        let answer = dbus::call(&list, None).ok()?;
        Some(parse_accounts(&answer.try_child_value(0)?))
    }

    fn open_panel(&self) -> Result<(), String> {
        Command::new("gnome-control-center")
            .args(PANEL_ARGUMENTS)
            .env("XDG_CURRENT_DESKTOP", "GNOME")
            .status()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}

#[cfg(test)]
#[derive(Default)]
pub struct Fake {
    connected: std::sync::Mutex<Option<Vec<Account>>>,
    opened: std::sync::atomic::AtomicU32,
    appears_after_open: Option<Account>,
    cannot_open: bool,
}

#[cfg(test)]
impl Backend for Fake {
    fn accounts(&self) -> Option<Vec<Account>> {
        self.connected.lock().unwrap().clone()
    }

    fn open_panel(&self) -> Result<(), String> {
        if self.cannot_open {
            return Err("not installed".into());
        }
        self.opened
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        if let (Some(account), Some(list)) = (
            &self.appears_after_open,
            &mut *self.connected.lock().unwrap(),
        ) {
            list.push(account.clone());
        }
        Ok(())
    }
}

#[cfg(test)]
pub fn fake() -> Arc<dyn Backend> {
    Arc::new(Fake {
        connected: std::sync::Mutex::new(Some(Vec::new())),
        ..Default::default()
    })
}

const OPEN_ROW: &str = "accounts/open_row";
const STATUS_LABEL: &str = "accounts/status_label";
const OPENING: &str = "Add your accounts in Settings, then close it to continue.";
const CLOSED: &str = "Add or remove accounts any time in Settings.";
const CANNOT_OPEN: &str = "Online Accounts could not be opened.";

#[derive(Default)]
pub struct State {
    visited: bool,
    panel_open: bool,
}

fn status_with_accounts(text: &str, accounts: &[Account]) -> String {
    if accounts.is_empty() {
        return text.to_owned();
    }
    let connected: Vec<_> = accounts
        .iter()
        .map(|a| format!("{} ({})", a.provider, a.identity))
        .collect();
    format!("Connected: {}. {text}", connected.join(", "))
        .trim_end()
        .to_owned()
}

fn show_status(app: &mut Setup, text: &str, accounts: Option<Vec<Account>>) {
    let text = status_with_accounts(text, &accounts.unwrap_or_default());
    app.ui.set(STATUS_LABEL, "label", text);
}

pub fn enter(app: &mut Setup, ev: &mut adw::Event<'_>) {
    let backend = app.services.accounts.clone();
    app.background(
        ev,
        move || backend.accounts(),
        |s, accounts, _| {
            if !s.accounts.panel_open {
                show_status(s, "", accounts);
            }
        },
    );
}

pub fn apply(_: &mut Setup) {}

/// Ohio's page offers Skip until Settings has been opened from it.
pub fn complete(app: &Setup) -> bool {
    app.accounts.visited
}

fn open_panel(app: &mut Setup, ev: &mut adw::Event<'_>) {
    if app.accounts.panel_open {
        return;
    }
    app.accounts.panel_open = true;
    app.ui.set(OPEN_ROW, "sensitive", false);
    show_status(app, OPENING, None);
    let backend = app.services.accounts.clone();
    app.background(
        ev,
        move || (backend.open_panel(), backend.accounts()),
        |s, (opened, accounts), _| {
            s.accounts.panel_open = false;
            s.ui.set(OPEN_ROW, "sensitive", true);
            match opened {
                Ok(()) => {
                    s.accounts.visited = true;
                    show_status(s, CLOSED, accounts);
                }
                Err(e) => {
                    eprintln!("Unable to open Online Accounts: {e}");
                    show_status(s, CANNOT_OPEN, None);
                }
            }
        },
    );
}

pub fn signal(app: &mut Setup, signal: &Signal, ev: &mut adw::Event<'_>) -> bool {
    if signal.handler != "open_row_activated_cb" {
        return false;
    }
    open_panel(app, ev);
    true
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::sync::atomic::Ordering;

    use gio::glib::VariantTy;

    use super::*;
    use crate::Step;
    use crate::tests::start;

    fn account(provider: &str, identity: &str) -> Account {
        Account {
            provider: provider.into(),
            identity: identity.into(),
        }
    }

    fn page_with(fake: Fake) -> (adw::testing::Tester<Setup>, Arc<Fake>) {
        let fake = Arc::new(fake);
        let mut t = start(Step::Accounts);
        let backend = fake.clone();
        t.act(move |s, ev| {
            s.services.accounts = backend;
            enter(s, ev);
        });
        (t, fake)
    }

    fn status(t: &adw::testing::Tester<Setup>) -> String {
        t.app().ui.string("status_label", "label")
    }

    fn connected(accounts: Vec<Account>) -> Mutex<Option<Vec<Account>>> {
        Mutex::new(Some(accounts))
    }

    #[test]
    fn accounts_are_read_from_the_object_manager_reply() {
        let reply = Variant::parse(
            Some(VariantTy::new("a{oa{sa{sv}}}").unwrap()),
            "{'/org/gnome/OnlineAccounts/Accounts/account_1': {\
                'org.gnome.OnlineAccounts.Account': {\
                    'ProviderName': <'Google'>, 'PresentationIdentity': <'me@example.org'>},\
                'org.gnome.OnlineAccounts.Mail': {'EmailAddress': <'me@example.org'>}},\
              '/org/gnome/OnlineAccounts/Manager': {'org.gnome.OnlineAccounts.Manager': {}}}",
        )
        .unwrap();
        assert_eq!(
            parse_accounts(&reply),
            [account("Google", "me@example.org")]
        );
    }

    #[test]
    fn connected_accounts_are_named_in_the_status_on_entering() {
        let (t, _) = page_with(Fake {
            connected: connected(vec![account("Google", "me@example.org")]),
            ..Default::default()
        });
        assert_eq!(status(&t), "Connected: Google (me@example.org).");
    }

    #[test]
    fn without_goa_the_status_stays_empty() {
        let (t, _) = page_with(Fake::default());
        assert_eq!(status(&t), "");
    }

    #[test]
    fn the_row_opens_settings_and_names_the_accounts_afterwards() {
        let (mut t, fake) = page_with(Fake {
            connected: connected(Vec::new()),
            appears_after_open: Some(account("Nextcloud", "me@cloud.example")),
            ..Default::default()
        });
        t.click("open_row");
        assert_eq!(fake.opened.load(Ordering::SeqCst), 1);
        assert_eq!(
            status(&t),
            "Connected: Nextcloud (me@cloud.example). Add or remove accounts any time in Settings."
        );
        assert!(t.app().ui.bool("open_row", "sensitive"));
        assert!(!t.app().accounts.panel_open);
    }

    #[test]
    fn a_panel_that_cannot_open_says_so_and_stays_available() {
        let (mut t, fake) = page_with(Fake {
            connected: connected(Vec::new()),
            cannot_open: true,
            ..Default::default()
        });
        t.click("open_row");
        assert_eq!(fake.opened.load(Ordering::SeqCst), 0);
        assert_eq!(status(&t), CANNOT_OPEN);
        assert!(t.app().ui.bool("open_row", "sensitive"));
    }

    #[test]
    fn the_panel_is_gnome_control_center_online_accounts() {
        assert_eq!(PANEL_ARGUMENTS, ["online-accounts"]);
    }

    #[test]
    fn next_and_skip_open_nothing() {
        let (mut t, fake) = page_with(Fake {
            connected: connected(Vec::new()),
            ..Default::default()
        });
        t.click("setup_skip");
        assert_eq!(fake.opened.load(Ordering::SeqCst), 0);
    }
}
