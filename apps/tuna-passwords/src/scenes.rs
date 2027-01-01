//! Made-up states, for pictures: `tuna-passwords --snap out.png --scene entry`.

use std::path::{Path, PathBuf};

use adw::Shell;

use crate::app::{Ask, NewKey, Over, Passwords, Place};
use crate::store::{Recent, Store};
use crate::vault::{Field, Scope, Vault};

pub const ALL: &[adw::Scene<Passwords>] = &[
    ("unlock", |s| locked(&mut s.app)),
    ("welcome", |s| {
        s.app = Passwords::new(Store::default(), None)
    }),
    ("list", |s| open(s)),
    ("entry", |s| {
        open(s);
        entry(&mut s.app);
    }),
    ("edit", |s| {
        open(s);
        edit(&mut s.app);
    }),
    ("generator", |s| {
        open(s);
        edit(&mut s.app);
        s.app.over = Some(Over::Generator("vK4;rZ(mB7]wq~T9Hc+x".into()));
    }),
    ("new", |s| {
        s.app = Passwords::new(Store::default(), None);
        s.app.over = Some(Over::NewKey(NewKey {
            path: Some("/home/alex/Passwords.kdbx".into()),
            name: "Passwords".into(),
            ..NewKey::default()
        }));
    }),
    ("preferences", |s| {
        open(s);
        s.app.over = Some(Over::Preferences);
    }),
    ("versions", |s| {
        open(s);
        entry(&mut s.app);
        if let Place::Entry(id) = s.app.place {
            s.app.over = Some(Over::Versions(id));
        }
    }),
    ("changed", |s| {
        open(s);
        if let Some(vault) = &mut s.app.vault {
            s.app.ask = Some(Ask::Changed(Box::new(vault.job(false))));
        }
    }),
    ("shortcuts", |s| {
        open(s);
        s.app.over = Some(Over::Shortcuts);
    }),
    ("about", |s| {
        open(s);
        s.app.over = Some(Over::About);
    }),
];

fn locked(app: &mut Passwords) {
    let home = gio::glib::home_dir();
    let recent = ["Documents/Passwords.kdbx", "Sync/Family.kdbx"];
    let store = Store {
        recent: recent
            .map(|path| Recent {
                path: home.join(path),
                key_file: None,
            })
            .into(),
        ..Store::default()
    };
    *app = Passwords::new(store, None);
}

fn open(s: &mut Shell<Passwords>) {
    s.app = Passwords::new(Store::default(), None);
    s.app.vault = Some(demo());
}

fn entry(app: &mut Passwords) {
    let vault = app.vault.as_ref().expect("a vault is open");
    app.place = Place::Entry(vault.list(Scope::All, "fastmail")[0].id);
}

fn edit(app: &mut Passwords) {
    entry(app);
    let Place::Entry(id) = app.place else {
        return;
    };
    let vault = app.vault.as_ref().expect("a vault is open");
    if let Some(draft) = vault.draft(id) {
        app.place = Place::Edit(Box::new(crate::app::Edit {
            before: draft.clone(),
            draft,
        }));
    }
}

/// A database that is nowhere on the disk.
pub fn demo() -> Vault {
    let mut vault = Vault::unsaved(Path::new("/home/alex/Passwords.kdbx"), "Passwords");
    let root = vault.root();
    let mut group = |parent, name| vault.add_group(parent, name).expect("the group is there");
    let home = group(root, "Home");
    let streaming = group(home, "Streaming");
    let work = group(root, "Work");
    let servers = group(work, "Servers");
    let all = [
        (
            home,
            "Fastmail",
            "alex@example.org",
            "https://app.fastmail.com",
        ),
        (home, "City Library", "20481", "https://library.example.org"),
        (home, "Home Wi-Fi", "", ""),
        (streaming, "Jellyfin", "alex", "https://media.example.org"),
        (work, "GitHub", "alex-example", "https://github.com"),
        (work, "Payroll", "a.example", "https://pay.example.com"),
        (
            servers,
            "Backup Server",
            "root",
            "https://backup.example.com",
        ),
        (root, "Passport", "", ""),
    ];
    for (group, title, username, url) in all {
        let mut draft = vault.blank(group);
        draft.title = title.into();
        draft.username = username.into();
        draft.url = url.into();
        draft.password = "correct horse battery staple".into();
        let id = vault.apply(draft);
        if title == "Fastmail" {
            let mut draft = id.and_then(|id| vault.draft(id)).expect("it was added");
            draft.otp = "JBSWY3DPEHPK3PXP".into();
            draft.tags = "mail, important".into();
            draft.notes = "The recovery codes are in the safe.\nRenew every March.".into();
            draft.fields.push(Field {
                name: "App password".into(),
                value: "abcd efgh ijkl".into(),
                protected: true,
            });
            draft.new_files = vec![("recovery-codes.txt".into(), b"1234".to_vec())];
            vault.apply(draft);
        }
    }
    vault.path = PathBuf::from("/nowhere/Passwords.kdbx");
    vault
}
