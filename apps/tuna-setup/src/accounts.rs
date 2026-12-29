use std::process::Command;
use std::sync::Arc;

use adw::prelude::*;
use gio::glib::Variant;

use crate::Setup;
use crate::dbus::{self, Call, Side};
use crate::header::page_header;

const GOA: &str = "org.gnome.OnlineAccounts";
const ACCOUNT_INTERFACE: &str = "org.gnome.OnlineAccounts.Account";

struct Provider {
    id: &'static str,
    title: &'static str,
    about: &'static str,
    icon: &'static str,
}

const PROVIDERS: [Provider; 7] = [
    Provider {
        id: "owncloud",
        title: "Nextcloud",
        about: "Calendar, contacts, files",
        icon: "folder-remote-symbolic",
    },
    Provider {
        id: "google",
        title: "Google",
        about: "Email, calendar, contacts",
        icon: "mail-unread-symbolic",
    },
    Provider {
        id: "ms_graph",
        title: "Microsoft 365",
        about: "Email, calendar, contacts, files",
        icon: "mail-unread-symbolic",
    },
    Provider {
        id: "exchange",
        title: "Microsoft Exchange",
        about: "Email, calendar, contacts",
        icon: "mail-unread-symbolic",
    },
    Provider {
        id: "imap_smtp",
        title: "Email Server",
        about: "IMAP/SMTP",
        icon: "mail-send-symbolic",
    },
    Provider {
        id: "webdav",
        title: "Calendar, Contacts and Files",
        about: "WebDAV",
        icon: "x-office-calendar-symbolic",
    },
    Provider {
        id: "kerberos",
        title: "Enterprise Authentication",
        about: "Kerberos",
        icon: "dialog-password-symbolic",
    },
];

#[derive(Clone, Debug, PartialEq)]
pub struct Account {
    pub provider: String,
    pub identity: String,
}

pub trait Backend: Send + Sync {
    fn accounts(&self) -> Option<Vec<Account>>;
    fn add(&self, provider: &str) -> Result<(), String>;
}

struct System;

pub fn system() -> Arc<dyn Backend> {
    Arc::new(System)
}

pub fn handoff_arguments(provider: &str) -> [&str; 3] {
    ["online-accounts", "add", provider]
}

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

    fn add(&self, provider: &str) -> Result<(), String> {
        Command::new("gnome-control-center")
            .args(handoff_arguments(provider))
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
    added: std::sync::Mutex<Vec<String>>,
    appears_after_add: Option<Account>,
}

#[cfg(test)]
impl Backend for Fake {
    fn accounts(&self) -> Option<Vec<Account>> {
        self.connected.lock().unwrap().clone()
    }

    fn add(&self, provider: &str) -> Result<(), String> {
        self.added.lock().unwrap().push(provider.to_owned());
        if let (Some(account), Some(list)) = (
            &self.appears_after_add,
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

#[derive(Default)]
pub struct State {
    available: Option<bool>,
    accounts: Vec<Account>,
    adding: Option<&'static str>,
    message: String,
}

fn refresh(app: &mut Setup, ev: &mut adw::Event<'_>) {
    let backend = app.services.accounts.clone();
    app.background(
        ev,
        move || backend.accounts(),
        |s, accounts, _| {
            s.accounts.available = Some(accounts.is_some());
            s.accounts.accounts = accounts.unwrap_or_default();
        },
    );
}

pub fn enter(app: &mut Setup, ev: &mut adw::Event<'_>) {
    refresh(app, ev);
}

pub fn apply(_: &mut Setup) {}

fn connect(app: &mut Setup, provider: &'static Provider, ev: &mut adw::Event<'_>) {
    if app.accounts.adding.is_some() {
        return;
    }
    app.accounts.adding = Some(provider.id);
    app.accounts.message = "Add your account in Settings, then close it to continue.".into();
    let backend = app.services.accounts.clone();
    let id = provider.id;
    app.background(
        ev,
        move || (backend.add(id), backend.accounts()),
        |s, (added, accounts), _| {
            s.accounts.adding = None;
            s.accounts.message = match added {
                Ok(()) => String::new(),
                Err(_) => "GNOME Settings could not be opened.".into(),
            };
            if let Some(accounts) = accounts {
                s.accounts.accounts = accounts;
            }
        },
    );
}

fn provider_rows(state: &State) -> Vec<ActionRow<Setup>> {
    PROVIDERS
        .iter()
        .map(|provider| {
            ActionRow::new(format!("provider-{}", provider.id), provider.title)
                .subtitle(provider.about)
                .prefix(Image::new(provider.icon))
                .suffix(Image::new("go-next-symbolic"))
                .on_activated(move |s: &mut Setup, ev| connect(s, provider, ev))
        })
        .map(|row| row.enabled(state.adding.is_none()))
        .collect()
}

fn connected_rows(state: &State) -> Vec<ActionRow<Setup>> {
    state
        .accounts
        .iter()
        .enumerate()
        .map(|(i, account)| {
            ActionRow::new(format!("account-{i}"), account.provider.clone())
                .subtitle(account.identity.clone())
        })
        .collect()
}

fn unavailable() -> Container<Setup> {
    let page = StatusPage::new("dialog-error-symbolic", "Online accounts are not available")
        .description("Accounts can be added later in Settings.");
    vbox::<Setup>(0.0).expand().child(page)
}

pub fn view(app: &Setup) -> Container<Setup> {
    let state = &app.accounts;
    if state.available == Some(false) {
        return unavailable();
    }
    let mut groups = vbox::<Setup>(18.0)
        .child(page_header(
            "goa-panel-symbolic",
            "Connect Your Online Accounts",
            "Connect your accounts to see your mail, calendar, files and contacts in your apps. Nothing is added unless you add it.",
        ))
        .child(PreferencesGroup::new().title("Add an Account").rows(provider_rows(state)));
    if !state.accounts.is_empty() {
        groups = groups.child(
            PreferencesGroup::new()
                .title("Connected Accounts")
                .rows(connected_rows(state)),
        );
    }
    if !state.message.is_empty() {
        groups = groups.child(Label::new(state.message.clone()).dimmed().centered());
    }
    vbox::<Setup>(0.0)
        .margin(12.0, 24.0)
        .child(Clamp::new(groups).max_width(420.0))
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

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
    fn connected_accounts_are_listed_on_entering() {
        let (t, _) = page_with(Fake {
            connected: Mutex::new(Some(vec![account("Google", "me@example.org")])),
            ..Default::default()
        });
        assert!(t.has("account-0"));
        assert!(t.has("provider-google"));
    }

    #[test]
    fn without_goa_there_is_only_a_status_page() {
        let (t, _) = page_with(Fake::default());
        assert!(!t.has("provider-google"));
    }

    #[test]
    fn a_provider_hands_off_to_settings_and_the_list_is_refreshed_afterwards() {
        let (mut t, fake) = page_with(Fake {
            connected: Mutex::new(Some(Vec::new())),
            appears_after_add: Some(account("Nextcloud", "me@cloud.example")),
            ..Default::default()
        });
        assert!(!t.has("account-0"));
        t.click("provider-owncloud");
        assert_eq!(*fake.added.lock().unwrap(), ["owncloud"]);
        assert!(t.has("account-0"));
        assert_eq!(t.app().accounts.adding, None);
    }

    #[test]
    fn the_hand_off_runs_gnome_control_center_online_accounts_add() {
        assert_eq!(
            handoff_arguments("google"),
            ["online-accounts", "add", "google"]
        );
    }

    #[test]
    fn next_and_skip_add_nothing() {
        let (mut t, fake) = page_with(Fake {
            connected: Mutex::new(Some(Vec::new())),
            ..Default::default()
        });
        t.click("setup_skip");
        assert!(fake.added.lock().unwrap().is_empty());
    }
}

pub fn signal(_: &mut Setup, _: &adw::ui::Signal, _: &mut adw::Event<'_>) -> bool {
    false
}
