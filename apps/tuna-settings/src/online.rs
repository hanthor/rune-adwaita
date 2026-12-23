//! Accounts elsewhere, through GNOME Online Accounts.

use adw::prelude::*;

use crate::Tuna;
use crate::bus::{Call, GOA};
use crate::panels::group;

pub const ACCOUNT: &str = "org.gnome.OnlineAccounts.Account";

/// What an account can be used for: its interface, the property that turns it off, and its title.
const USES: [(&str, &str, &str); 10] = [
    ("org.gnome.OnlineAccounts.Mail", "MailDisabled", "Mail"),
    (
        "org.gnome.OnlineAccounts.Calendar",
        "CalendarDisabled",
        "Calendar",
    ),
    (
        "org.gnome.OnlineAccounts.Contacts",
        "ContactsDisabled",
        "Contacts",
    ),
    ("org.gnome.OnlineAccounts.Chat", "ChatDisabled", "Chat"),
    (
        "org.gnome.OnlineAccounts.Documents",
        "DocumentsDisabled",
        "Documents",
    ),
    ("org.gnome.OnlineAccounts.Files", "FilesDisabled", "Files"),
    (
        "org.gnome.OnlineAccounts.Photos",
        "PhotosDisabled",
        "Photos",
    ),
    ("org.gnome.OnlineAccounts.Music", "MusicDisabled", "Music"),
    (
        "org.gnome.OnlineAccounts.Printers",
        "PrintersDisabled",
        "Printers",
    ),
    (
        "org.gnome.OnlineAccounts.Ticketing",
        "TicketingDisabled",
        "Network Resources",
    ),
];

/// What the panel remembers between frames.
#[derive(Default)]
pub struct State {
    /// The account whose page is open.
    open: String,
    removing: Option<String>,
}

pub fn panel(t: &Tuna, mut page: Page<Tuna>) -> Page<Tuna> {
    let rows: Vec<_> = t
        .bus
        .objects(GOA, ACCOUNT)
        .map(|account| {
            let at = account.path.to_owned();
            let who = account.string("PresentationIdentity");
            let about = if account.bool("AttentionNeeded") {
                format!("{who} · Sign in again")
            } else {
                who
            };
            NavigationRow::new(format!("account-{at}"), account.string("ProviderName"))
                .subtitle(about)
                .icon("goa-panel-symbolic")
                .on_activated(move |t: &mut Tuna, ev| {
                    t.online.open = at.clone();
                    t.open("online-account", ev);
                })
        })
        .collect();
    if !rows.is_empty() {
        page = page.group(group("Your Accounts").rows(rows));
    }
    // Signing in needs what only GNOME's own library has: its registration with each provider.
    let add = NavigationRow::new("account-add", "Connect an Account")
        .subtitle("Opens GNOME Settings, which signs in to Google, Microsoft, Nextcloud and others")
        .external()
        .on_activated(|t: &mut Tuna, ev| t.open_gnome("online-accounts", ev));
    page.group(
        PreferencesGroup::new()
            .description("Mail, calendars, contacts and files of these accounts appear in apps.")
            .row(add),
    )
}

pub fn account(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let at = &t.online.open;
    let Some(account) = t.bus.object(GOA, at, ACCOUNT) else {
        return panel(t, page);
    };
    let locked = account.bool("IsLocked");
    let uses = USES
        .iter()
        .filter(|(interface, ..)| t.bus.object(GOA, at, interface).is_some());
    let uses = uses.map(|(_, off, title)| {
        let at = at.clone();
        SwitchRow::new(format!("account-{off}"), *title)
            .active(!account.bool(off))
            .enabled(!locked)
            .on_toggle(move |t: &mut Tuna, on, _| {
                t.bus.tell(
                    Call::set(GOA, at.as_str(), ACCOUNT, off, !on),
                    "Couldn’t change the account",
                );
            })
    });
    let mut page = page;
    if account.bool("AttentionNeeded") {
        page = page.group(
            PreferencesGroup::new().row(
                NavigationRow::new("account-again", "Sign In Again")
                    .subtitle("Opens GNOME Settings")
                    .external()
                    .on_activated(|t: &mut Tuna, ev| t.open_gnome("online-accounts", ev)),
            ),
        );
    }
    page.group(
        group(&account.string("ProviderName"))
            .description(account.string("PresentationIdentity"))
            .rows(uses),
    )
    .group(
        PreferencesGroup::new().row(
            ButtonRow::new("account-remove", "Remove Account…")
                .destructive()
                .enabled(!locked)
                .on_activated(|t: &mut Tuna, _| t.online.removing = Some(t.online.open.clone())),
        ),
    )
}

pub fn question(t: &Tuna) -> Option<AlertDialog<Tuna>> {
    let at = t.online.removing.clone()?;
    let who = t
        .bus
        .object(GOA, &at, ACCOUNT)?
        .string("PresentationIdentity");
    let body =
        format!("{who} is no longer used by apps on this computer. The account itself stays.");
    Some(
        AlertDialog::new("Remove Account?", body)
            .response("cancel", "Cancel", ResponseStyle::Default)
            .response("remove", "Remove", ResponseStyle::Destructive)
            .on_response(move |t: &mut Tuna, answer, ev| {
                t.online.removing = None;
                if answer == "remove" {
                    t.bus.tell(
                        Call::new(GOA, at.as_str(), ACCOUNT, "Remove"),
                        "Couldn’t remove the account",
                    );
                    t.open("online-accounts", ev);
                }
            }),
    )
}

#[cfg(test)]
pub fn sample(bus: &mut crate::bus::Bus) {
    use gio::glib::prelude::*;
    let account = [
        ("ProviderName", "Nextcloud".to_variant()),
        ("PresentationIdentity", "me@cloud.example.com".to_variant()),
    ];
    bus.put(GOA, "/a/1", ACCOUNT, account);
    bus.put(GOA, "/a/1", USES[1].0, []);
}
