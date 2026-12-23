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

/// What GNOME can connect to: its name for that, the title, what it brings, and an icon.
const PROVIDERS: [(&str, &str, &str, &str); 7] = [
    (
        "owncloud",
        "Nextcloud",
        "Calendar, contacts, files",
        "goa-account-owncloud",
    ),
    (
        "google",
        "Google",
        "Email, calendar, contacts",
        "goa-account-google",
    ),
    (
        "ms_graph",
        "Microsoft 365",
        "Email, calendar, contacts, files",
        "goa-account-ms365",
    ),
    (
        "exchange",
        "Microsoft Exchange",
        "Email, calendar, contacts",
        "goa-account-exchange",
    ),
    (
        "imap_smtp",
        "Email Server",
        "IMAP/SMTP",
        "mail-unread-symbolic",
    ),
    (
        "webdav",
        "Calendar, Contacts and Files",
        "WebDAV",
        "x-office-calendar-symbolic",
    ),
    (
        "kerberos",
        "Enterprise Authentication",
        "Kerberos",
        "dialog-password-symbolic",
    ),
];

/// A service's picture. Plain ones are in a circle.
struct Picture(String);

impl Widget<Tuna> for Picture {
    fn build(self: Box<Self>, b: &mut adw::Build<'_, Tuna>) -> rune::El {
        if !self.0.ends_with("-symbolic") {
            return Box::new(crate::art::Colorful(self.0, 32.0)).build(b);
        }
        let s = b.style;
        let icon = adw::icon::symbolic(&self.0, 16.0, s.fg);
        let circle = rune::row().size(32.0, 32.0).radius(16.0).center();
        circle.fill(s.tint(0.08)).child(icon)
    }
}

/// Says that an account needs a new sign-in.
struct Trouble;

impl Widget<Tuna> for Trouble {
    fn build(self: Box<Self>, b: &mut adw::Build<'_, Tuna>) -> rune::El {
        let s = b.style;
        let color = s.destructive;
        let words = rune::TextStyle {
            weight: 600.0,
            ..s.body()
        };
        let icon = adw::icon::symbolic("dialog-error-symbolic", 16.0, color);
        let e = rune::row().items_center().gap(6.0).mr(6.0).child(icon);
        e.child(rune::text("Error").font(words).color(color))
    }
}

pub fn panel(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let rows = t.bus.objects(GOA, ACCOUNT).map(|account| {
        let at = account.path.to_owned();
        let kind = account.string("ProviderType");
        let known = PROVIDERS.iter().find(|p| p.0 == kind);
        let icon = known.map_or("goa-account", |p| p.3);
        let row = NavigationRow::new(format!("account-{at}"), account.string("ProviderName"))
            .subtitle(account.string("PresentationIdentity"))
            .prefix(Picture(icon.into()))
            .on_activated(move |t: &mut Tuna, ev| {
                t.online.open = at.clone();
                t.open("online-account", ev);
            });
        if account.bool("AttentionNeeded") {
            row.suffix(Trouble)
        } else {
            row
        }
    });
    let rows: Vec<_> = rows.collect();
    let page =
        page.description("Allow apps to access online services by connecting your cloud accounts");
    let page = if rows.is_empty() {
        page
    } else {
        page.group(group("Your Accounts").rows(rows))
    };
    // Signing in needs what only GNOME's own library has: its registration with each provider.
    let add = PROVIDERS.map(|(id, title, about, icon)| {
        NavigationRow::new(format!("account-add-{id}"), title)
            .subtitle(about)
            .prefix(Picture(icon.into()))
            .on_activated(move |t: &mut Tuna, ev| t.connect_account(id, ev))
    });
    page.group(group("Connect an Account").rows(add))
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
