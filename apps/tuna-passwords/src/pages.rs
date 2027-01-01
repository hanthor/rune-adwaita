//! What the window looks like.

use adw::prelude::*;
use adw::{Event, Raw, rune};
use gio::prelude::FileExt;
use keepass::db::{EntryId, GroupId};

use crate::app::{After, Ask, Edit, NewKey, Over, PAGE, Passwords, Place};
use crate::file;
use crate::generator::{Recipe, strength};
use crate::vault::{Draft, Field, Scope, Summary, Vault, otp_works, web_address};

/// The fields of an edit, to forget what is typed in them.
pub const FIELDS: [&str; 8] = [
    "title",
    "username",
    "entry-password",
    "url",
    "otp",
    "tags",
    "notes",
    "group-name",
];
/// How many fields of one's own are forgotten at the end of an edit.
pub const MOST_FIELDS: usize = 64;
pub const KEY_FIELDS: [&str; 4] = ["key-name", "key-current", "key-password", "key-again"];

const DOTS: &str = "••••••••••";

type A = Passwords;

pub fn window(app: &A) -> Window<A> {
    let window = match &app.vault {
        None => Window::new(unlock(app)),
        Some(vault) => {
            let page = match &app.place {
                Place::List => list(app, vault),
                Place::Entry(id) => match vault.shown(*id) {
                    Some(shown) => entry(app, vault, *id, shown),
                    None => list(app, vault),
                },
                Place::Edit(edit) => editor(vault, edit),
            };
            Window::new(page).sidebar(sidebar(app, vault))
        }
    };
    window.dialog(over(app)).alert(ask(app))
}

fn menu(app: &A) -> Menu<A> {
    let menu = Menu::new()
        .item("New Database…", |a: &mut A, ev| {
            ev.close_popover();
            a.new_database(ev);
        })
        .item("Open Database…", |a: &mut A, ev| {
            ev.close_popover();
            a.open_dialog(ev);
        });
    let menu = match &app.vault {
        Some(vault) if !vault.read_only() => menu
            .section()
            .item("New Group…", |a: &mut A, _| {
                let parent = match (a.scope, &a.vault) {
                    (Scope::Group(id), Some(vault)) if !vault.in_bin(id) => Some(id),
                    (_, vault) => vault.as_ref().map(Vault::root),
                };
                a.over = Some(Over::Group {
                    parent,
                    rename: None,
                    name: String::new(),
                });
            })
            .item("Change Password…", |a: &mut A, _| {
                a.over = Some(Over::NewKey(NewKey {
                    key_file: a.unlock.key_file.clone(),
                    ..NewKey::default()
                }));
            }),
        _ => menu,
    };
    menu.section()
        .item("Preferences", |a: &mut A, _| {
            a.over = Some(Over::Preferences)
        })
        .item("Keyboard Shortcuts", |a: &mut A, _| {
            a.over = Some(Over::Shortcuts)
        })
        .item("About Passwords", |a: &mut A, _| a.over = Some(Over::About))
}

fn main_menu(app: &A) -> MenuButton<A> {
    MenuButton::icon("main-menu", "open-menu-symbolic", "Main Menu", menu(app))
}

// Locked.

fn unlock(app: &A) -> Page<A> {
    let form = &app.unlock;
    let Some(path) = &form.path else {
        return Page::status(
            "Passwords",
            StatusPage::new("dialog-password-symbolic", "Your Passwords")
                .description(
                    "Open a database of KeePassXC or another KeePass app, or make a new one",
                )
                .button(
                    Button::new("open", "Open Database…")
                        .style(ButtonStyle::Suggested)
                        .pill()
                        .on_press(|a: &mut A, ev| a.open_dialog(ev)),
                )
                .button(
                    Button::new("new", "New Database…")
                        .pill()
                        .on_press(|a: &mut A, ev| a.new_database(ev)),
                ),
        )
        .header_end(main_menu(app));
    };
    let key_file = ActionRow::new("key-file", "Key File");
    let key_file = match &form.key_file {
        Some(file) => key_file.subtitle(file_name(file)).button(
            Button::icon("key-file-none", "edit-clear-symbolic", "Use No Key File")
                .style(ButtonStyle::Flat)
                .on_press(|a: &mut A, _| a.unlock.key_file = None),
        ),
        None => key_file.subtitle("Only if your database needs one"),
    };
    let mut fields = PreferencesGroup::new()
        .title(file::name(path))
        .description(folder_name(path))
        .row(
            EntryRow::new("password", "Password")
                .secret()
                .autofocus()
                .error(form.error.is_some())
                .text(&form.password)
                .enabled(!form.busy)
                .on_change(|a: &mut A, text, _| a.unlock.password = text)
                .on_activate(|a: &mut A, ev| a.unlock(ev)),
        )
        .row(key_file.enabled(!form.busy).button(
            Button::new("key-file-choose", "Choose…").on_press(|_: &mut A, ev| {
                ev.open_file("Key File", &[], |a: &mut A, path, _| {
                    a.unlock.key_file = Some(path);
                });
            }),
        ));
    if let Some(error) = &form.error {
        fields = fields.row(ActionRow::new("error", error.clone()).error(true));
    }
    let go = hbox(12.0).centered();
    let go = if form.busy {
        go.child(Spinner::new(24.0)).child(Label::new("Unlocking…"))
    } else {
        go.child(
            Button::new("unlock", "Unlock")
                .style(ButtonStyle::Suggested)
                .pill()
                .on_press(|a: &mut A, ev| a.unlock(ev)),
        )
    };
    let others = app.store.recent.iter().filter(|r| r.path != *path);
    let others: Vec<_> = others
        .enumerate()
        .map(|(n, recent)| {
            let (open, forget) = (recent.path.clone(), recent.path.clone());
            NavigationRow::new(format!("recent-{n}"), file::name(&recent.path))
                .subtitle(folder_name(&recent.path))
                .suffix(
                    Button::icon(
                        format!("forget-{n}"),
                        "window-close-symbolic",
                        "Remove From This List",
                    )
                    .style(ButtonStyle::Flat)
                    .on_press(move |a: &mut A, _| a.store.forget(&forget)),
                )
                .on_activated(move |a: &mut A, ev| a.choose(open.clone(), ev))
        })
        .collect();
    let page = Page::new("Passwords")
        .header_end(main_menu(app))
        .group(fields)
        .group(PreferencesGroup::new().widget(go));
    let page = if others.is_empty() {
        page
    } else {
        page.group(
            PreferencesGroup::new()
                .title("Other Databases")
                .rows(others),
        )
    };
    page.group(
        PreferencesGroup::new().row(
            ButtonRow::new("open-another", "Open Another Database…")
                .on_activated(|a: &mut A, ev| a.open_dialog(ev)),
        ),
    )
}

fn file_name(path: &std::path::Path) -> String {
    let name = path.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

/// The folder a file is in, unless it is one the desktop made up for a sandboxed app.
/// Where a file really is that the document portal lent to a sandbox.
fn real_path(path: &std::path::Path) -> Option<std::path::PathBuf> {
    const REAL: &str = "xattr::document-portal.host-path";
    let file = gio::File::for_path(path);
    let info = file.query_info(REAL, gio::FileQueryInfoFlags::NONE, gio::Cancellable::NONE);
    Some(info.ok()?.attribute_string(REAL)?.as_str().into())
}

fn folder_name(path: &std::path::Path) -> String {
    let real = path.starts_with("/run/").then(|| real_path(path)).flatten();
    let path = real.as_deref().unwrap_or(path);
    let folder = path.parent().unwrap_or(path).display().to_string();
    if folder.starts_with("/run/") {
        return file_name(path);
    }
    let home = gio::glib::home_dir().display().to_string();
    match folder.strip_prefix(&home) {
        Some(rest) => format!("~{rest}"),
        None => folder,
    }
}

// Unlocked.

fn sidebar(app: &A, vault: &Vault) -> Sidebar<A> {
    let selected = match app.scope {
        Scope::All => "all".to_owned(),
        Scope::Group(id) => id.to_string(),
    };
    let folders = vault.folders();
    let item = |folder: &crate::vault::Folder| {
        let icon = match (folder.bin, folder.level) {
            (true, 0) => "user-trash-symbolic",
            _ => "folder-symbolic",
        };
        SidebarItem::new(folder.id.to_string(), folder.name.clone())
            .icon(icon)
            .level(folder.level)
    };
    let (bin, groups): (Vec<_>, Vec<_>) = folders.iter().partition(|f| f.bin);
    let ids: Vec<_> = folders.iter().map(|f| f.id).collect();
    let root = vault.root();
    let loose = !vault.list(Scope::Group(root), "").is_empty() && !groups.is_empty();
    let first = [SidebarItem::new("all", "All Entries").icon("dialog-password-symbolic")];
    let ungrouped = loose
        .then(|| SidebarItem::new(root.to_string(), "Not in a Group").icon("view-list-symbolic"));
    Sidebar::new(vault.name())
        .header_start(
            Button::icon("lock", "system-lock-screen-symbolic", "Lock")
                .style(ButtonStyle::Flat)
                .on_press(|a: &mut A, ev| a.leave(After::Lock, ev)),
        )
        .header_end(main_menu(app))
        .section(first.into_iter().chain(ungrouped))
        .section(groups.into_iter().map(item))
        .section(bin.into_iter().map(item))
        .selected(selected)
        .on_select(move |a: &mut A, id, ev| {
            let all = ids.iter().copied().chain([root]);
            let group = all.into_iter().find(|g| g.to_string() == id);
            a.leave(After::Show(group.map_or(Scope::All, Scope::Group)), ev);
        })
}

fn list(app: &A, vault: &Vault) -> Page<A> {
    let entries = vault.list(app.scope, &app.search);
    let (title, group) = match app.scope {
        Scope::All => ("All Entries".to_owned(), None),
        Scope::Group(id) if id == vault.root() => ("Not in a Group".to_owned(), None),
        Scope::Group(id) => (vault.group_name(id).unwrap_or_default(), Some(id)),
    };
    let search = Clamp::new(
        vbox(0.0).margin(12.0, 6.0).child(
            Entry::new("search", "Search", &app.search)
                .placeholder("Search")
                .icon("edit-find-symbolic")
                .on_change(|a: &mut A, text, _| {
                    a.search = text;
                    a.shown = PAGE;
                }),
        ),
    );
    let empty = match (
        app.search.is_empty(),
        group.is_some_and(|g| vault.in_bin(g)),
    ) {
        (false, _) => StatusPage::new("edit-find-symbolic", "No Results Found")
            .description("Passwords and protected fields aren’t searched"),
        (true, true) => StatusPage::new("user-trash-symbolic", "Nothing Here"),
        (true, false) => StatusPage::new("dialog-password-symbolic", "No Entries Yet"),
    };
    let writable = !vault.read_only();
    let mut page = if entries.is_empty() {
        Page::status(title, empty)
    } else {
        let more = entries.len().saturating_sub(app.shown);
        let rows = entries.into_iter().take(app.shown).map(row);
        let group = PreferencesGroup::new().rows(rows);
        let group = if more > 0 {
            group.row(
                ButtonRow::new("more", format!("Show More ({more})"))
                    .on_activated(|a: &mut A, _| a.shown += PAGE),
            )
        } else {
            group
        };
        Page::new(title).group(group)
    };
    page = page.top_bar(search);
    if !writable {
        page = page.banner(
            "This database has an older format. Convert it to make changes.",
            Some(
                Button::new("convert", "Convert…")
                    .on_press(|a: &mut A, _| a.ask = Some(Ask::Convert)),
            ),
        );
    }
    if app.saving() {
        page = page.subtitle("Saving…");
    }
    let in_bin = group.is_some_and(|g| vault.in_bin(g));
    if writable && !in_bin {
        page = page.header_start(
            Button::icon("add", "list-add-symbolic", "New Entry")
                .style(ButtonStyle::Flat)
                .on_press(|a: &mut A, ev| a.add(ev)),
        );
    }
    match group.filter(|_| writable) {
        Some(id) => page.header_end(MenuButton::icon(
            "group-menu",
            "view-more-symbolic",
            "Group",
            group_menu(vault, id),
        )),
        None => page,
    }
}

fn group_menu(vault: &Vault, id: GroupId) -> Menu<A> {
    let name = vault.group_name(id).unwrap_or_default();
    let bin = vault
        .folders()
        .iter()
        .any(|f| f.bin && f.level == 0 && f.id == id);
    if bin {
        return Menu::new().item("Empty Recycle Bin…", |a: &mut A, _| {
            a.ask = Some(Ask::EmptyBin);
        });
    }
    Menu::new()
        .item("Rename…", move |a: &mut A, _| {
            a.over = Some(Over::Group {
                parent: None,
                rename: Some(id),
                name: name.clone(),
            });
        })
        .item("Delete Group…", move |a: &mut A, _| {
            a.ask = Some(Ask::DeleteGroup(id));
        })
}

fn named(title: &str) -> String {
    if title.trim().is_empty() {
        "(No title)".into()
    } else {
        title.to_owned()
    }
}

fn row(entry: Summary) -> ActionRow<A> {
    let id = entry.id;
    let title = named(&entry.title);
    let mut row = ActionRow::new(format!("entry-{id}"), title.clone())
        .prefix(Avatar::new(32.0, title.clone()))
        .on_activated(move |a: &mut A, _| a.show_entry(id));
    let subtitle = match (entry.expired, entry.username.is_empty()) {
        (true, true) => "Expired".to_owned(),
        (true, false) => format!("{} · Expired", entry.username),
        _ => entry.username.clone(),
    };
    if !subtitle.is_empty() {
        row = row.subtitle(subtitle);
    }
    if !entry.username.is_empty() {
        row = row.button(
            Button::icon(
                format!("user-{id}"),
                "avatar-default-symbolic",
                "Copy Username",
            )
            .style(ButtonStyle::Flat)
            .on_press(move |a: &mut A, ev| a.copy_field(id, "Username", ev)),
        );
    }
    if entry.has_password {
        row = row.button(
            Button::icon(
                format!("pass-{id}"),
                "dialog-password-symbolic",
                "Copy Password",
            )
            .style(ButtonStyle::Flat)
            .on_press(move |a: &mut A, ev| a.copy_field(id, "Password", ev)),
        );
    }
    row
}

// One entry.

fn copy_button(key: &str, what: &str, text: String) -> Button<A> {
    let label = what.to_owned();
    Button::icon(
        format!("copy-{key}"),
        "edit-copy-symbolic",
        format!("Copy {what}"),
    )
    .style(ButtonStyle::Flat)
    .on_press(move |a: &mut A, ev| a.copy(text.clone(), &label, ev))
}

/// A row with a text to copy, hidden behind dots when it is a secret.
fn value(app: &A, key: &str, title: &str, text: &str, secret: bool) -> ActionRow<A> {
    let shown = !secret || app.revealed.contains(key);
    let mut row = ActionRow::new(key, title)
        .property()
        .subtitle(if shown { text } else { DOTS });
    if secret {
        let (icon, label) = if shown {
            ("view-conceal-symbolic", "Hide")
        } else {
            ("view-reveal-symbolic", "Show")
        };
        let of = key.to_owned();
        row = row.button(
            Button::icon(format!("reveal-{key}"), icon, format!("{label} {title}"))
                .style(ButtonStyle::Flat)
                .on_press(move |a: &mut A, _| {
                    if !a.revealed.remove(&of) {
                        a.revealed.insert(of.clone());
                    }
                }),
        );
    }
    row.button(copy_button(key, title, text.to_owned()))
}

fn entry(app: &A, vault: &Vault, id: EntryId, shown: Draft) -> Page<A> {
    let mut login = PreferencesGroup::new();
    if !shown.username.is_empty() {
        login = login.row(value(app, "username", "Username", &shown.username, false));
    }
    if !shown.password.is_empty() {
        login = login.row(value(
            app,
            "entry-password",
            "Password",
            &shown.password,
            true,
        ));
    }
    match vault.otp(id) {
        Some(Ok(otp)) => {
            if let Ok(now) = otp.value_now() {
                let left = now.valid_for.as_secs().max(1);
                let middle = now.code.len().div_ceil(2);
                let (a, b) = now.code.split_at(middle);
                login = login.row(
                    ActionRow::new("otp", "One-Time Code")
                        .property()
                        .subtitle(format!("{a} {b}"))
                        .value(format!("{left} s"))
                        .button(
                            Button::icon("copy-otp", "edit-copy-symbolic", "Copy One-Time Code")
                                .style(ButtonStyle::Flat)
                                .on_press(move |a: &mut A, ev| a.copy_field(id, "Code", ev)),
                        ),
                );
            }
        }
        Some(Err(why)) => {
            let row = ActionRow::new("otp", "One-Time Code");
            login = login.row(row.subtitle(format!("It can’t be shown here: {why}")));
        }
        None => {}
    }
    if !shown.url.is_empty() {
        let row = value(app, "url", "Website", &shown.url, false);
        login = login.row(match web_address(&shown.url) {
            Some(address) => row.button(
                Button::icon("open-url", "open-website-symbolic", "Open Website")
                    .style(ButtonStyle::Flat)
                    .on_press(move |_: &mut A, ev| {
                        if ev.tx.open_url(&address).is_err() {
                            ev.toast("The website couldn’t be opened");
                        }
                    }),
            ),
            None => row,
        });
    }
    if let Some((site, name)) = vault.passkey(id) {
        let whose = if name.is_empty() {
            site
        } else {
            format!("{name} at {site}")
        };
        login = login.row(
            ActionRow::new("passkey", "Passkey")
                .property()
                .subtitle(whose)
                .value("Kept for KeePassXC"),
        );
    }
    let title = named(&shown.title);
    let writable = !vault.read_only();
    let in_bin = vault.in_bin(shown.group);
    let mut page = Page::new(title.clone()).back(|a: &mut A, _| a.place = Place::List);
    if app.saving() {
        page = page.subtitle("Saving…");
    }
    if in_bin && writable {
        page = page.banner(
            "This entry is in the recycle bin",
            Some(
                Button::new("restore", "Restore").on_press(move |a: &mut A, ev| {
                    a.change(ev, |vault| vault.restore(id));
                    ev.toast("The entry is back");
                }),
            ),
        );
    }
    page = page.group(login);
    if !shown.fields.is_empty() {
        let rows = shown.fields.iter().enumerate().map(|(n, field)| {
            let key = format!("field-{n}");
            value(app, &key, &field.name, &field.value, field.protected)
        });
        page = page.group(
            PreferencesGroup::new()
                .title("More Fields")
                .rows(rows.collect::<Vec<_>>()),
        );
    }
    if !shown.notes.is_empty() {
        page = page.group(
            PreferencesGroup::new().title("Notes").widget(
                vbox(0.0).card().child(
                    vbox(0.0)
                        .margin(14.0, 12.0)
                        .child(Label::new(shown.notes).selectable()),
                ),
            ),
        );
    }
    if !shown.files.is_empty() {
        let rows = shown.files.into_iter().enumerate().map(|(n, name)| {
            let file = name.clone();
            ActionRow::new(format!("file-{n}"), name)
                .icon("mail-attachment-symbolic")
                .button(
                    Button::icon(format!("save-{n}"), "document-save-symbolic", "Save…")
                        .style(ButtonStyle::Flat)
                        .on_press(move |a: &mut A, ev| a.save_attachment(id, file.clone(), ev)),
                )
        });
        page = page.group(PreferencesGroup::new().title("Files").rows(rows));
    }
    let mut about = PreferencesGroup::new().title("About This Entry");
    let path = vault.group_path(shown.group);
    if !path.is_empty() {
        about = about.row(ActionRow::new("group", "Group").value(path));
    }
    if !shown.tags.is_empty() {
        about = about.row(ActionRow::new("tags", "Tags").value(shown.tags));
    }
    if let Some((changed, expires)) = vault.times(id) {
        if let Some(expires) = expires {
            about = about.row(ActionRow::new("expires", "Expires").value(format!("{expires} UTC")));
        }
        about = about.row(ActionRow::new("changed", "Changed").value(format!("{changed} UTC")));
    }
    let versions = vault.versions(id).len();
    if versions > 0 {
        about = about.row(
            NavigationRow::new("versions", "Older Versions")
                .value(versions.to_string())
                .on_activated(move |a: &mut A, _| a.over = Some(Over::Versions(id))),
        );
    }
    page = page.group(about);
    if !writable {
        return page;
    }
    page.header_end(
        Button::icon("edit", "document-edit-symbolic", "Edit")
            .style(ButtonStyle::Flat)
            .on_press(move |a: &mut A, ev| a.edit(id, ev)),
    )
    .header_end(
        Button::icon("delete", "user-trash-symbolic", "Delete")
            .style(ButtonStyle::Flat)
            .on_press(move |a: &mut A, _| a.ask = Some(Ask::Delete(id))),
    )
}

// Editing.

fn change(f: impl Fn(&mut Draft, String) + 'static) -> impl Fn(&mut A, String, &mut Event<'_>) {
    move |a: &mut A, text, _| {
        if let Some(draft) = a.draft() {
            f(draft, text);
        }
    }
}

fn editor(vault: &Vault, edit: &Edit) -> Page<A> {
    let draft = &edit.draft;
    let (score, word) = strength(&draft.password);
    let login = PreferencesGroup::new()
        .row(
            EntryRow::new("title", "Title")
                .text(&draft.title)
                .on_change(change(|d, text| d.title = text)),
        )
        .row(
            EntryRow::new("username", "Username")
                .text(&draft.username)
                .on_change(change(|d, text| d.username = text)),
        )
        .row(
            EntryRow::new("entry-password", "Password")
                .secret()
                .text(&draft.password)
                .suffix(
                    Button::icon("generate", "view-refresh-symbolic", "Generate Password")
                        .style(ButtonStyle::Flat)
                        .on_press(|a: &mut A, _| {
                            a.over = Some(Over::Generator(a.store.recipe.make()));
                        }),
                )
                .on_change(change(|d, text| d.password = text)),
        );
    let login = if word.is_empty() {
        login
    } else {
        login.row(
            ActionRow::new("strength", "Strength").value(word).below(
                vbox(0.0)
                    .margin(14.0, 0.0)
                    .child(ProgressBar::new(f64::from(score) / 4.0).label(word))
                    .child(Raw(rune::el().h(12.0))),
            ),
        )
    };
    let login = login
        .row(
            EntryRow::new("url", "Website")
                .text(&draft.url)
                .on_change(change(|d, text| d.url = text)),
        )
        .row(
            EntryRow::new("otp", "One-Time Code Secret or Link")
                .secret()
                .error(!otp_works(&draft.otp))
                .text(&draft.otp)
                .on_change(change(|d, text| d.otp = text)),
        );
    let mut groups = vec![Choice::new(vault.root().to_string(), "None")];
    let folders = vault.folders();
    let places = folders.iter().filter(|f| !f.bin || f.id == draft.group);
    groups.extend(places.map(|f| Choice::new(f.id.to_string(), vault.group_path(f.id))));
    let ids: Vec<_> = folders.iter().map(|f| f.id).chain([vault.root()]).collect();
    let sorted = PreferencesGroup::new()
        .row(
            ComboRow::new("group", "Group", groups)
                .selected(draft.group.to_string())
                .on_select(move |a: &mut A, id, _| {
                    let group = ids.iter().find(|g| g.to_string() == id);
                    if let (Some(draft), Some(group)) = (a.draft(), group) {
                        draft.group = *group;
                    }
                }),
        )
        .row(
            EntryRow::new("tags", "Tags, Separated by Commas")
                .text(&draft.tags)
                .on_change(change(|d, text| d.tags = text)),
        );
    let notes = PreferencesGroup::new().row(
        EntryRow::new("notes", "Notes")
            .multiline()
            .text(&draft.notes)
            .on_change(change(|d, text| d.notes = text)),
    );
    let mut more = PreferencesGroup::new().title("More Fields").title_suffix(
        Button::new("add-field", "Add Field")
            .with_icon("list-add-symbolic")
            .style(ButtonStyle::Flat)
            .on_press(|a: &mut A, _| {
                if let Some(draft) = a.draft() {
                    draft.fields.push(Field::default());
                }
            }),
    );
    for (n, field) in draft.fields.iter().enumerate() {
        more = more
            .row(
                EntryRow::new(format!("field-name-{n}"), "Name")
                    .text(&field.name)
                    .suffix(
                        Button::icon(
                            format!("field-remove-{n}"),
                            "user-trash-symbolic",
                            "Remove Field",
                        )
                        .style(ButtonStyle::Flat)
                        .on_press(move |a: &mut A, ev| {
                            // What is typed is kept by place, and the places change.
                            for n in 0..MOST_FIELDS {
                                ev.forget_typed(&format!("field-name-{n}"));
                                ev.forget_typed(&format!("field-value-{n}"));
                            }
                            if let Some(draft) = a.draft().filter(|d| n < d.fields.len()) {
                                draft.fields.remove(n);
                            }
                        }),
                    )
                    .on_change(change(move |d, text| {
                        if let Some(field) = d.fields.get_mut(n) {
                            field.name = text;
                        }
                    })),
            )
            .row(field_value(n, field))
            .row(
                SwitchRow::new(format!("field-secret-{n}"), "Hide the Value")
                    .active(field.protected)
                    .on_toggle(move |a: &mut A, on, _| {
                        if let Some(field) = a.draft().and_then(|d| d.fields.get_mut(n)) {
                            field.protected = on;
                        }
                    }),
            );
    }
    let mut files = PreferencesGroup::new().title("Files").title_suffix(
        Button::new("attach", "Attach File…")
            .with_icon("mail-attachment-symbolic")
            .style(ButtonStyle::Flat)
            .on_press(|a: &mut A, ev| a.attach(ev)),
    );
    let old = draft.files.iter().cloned().map(|name| (name, false));
    let new = draft.new_files.iter().map(|(name, _)| (name.clone(), true));
    for (n, (name, new)) in old.chain(new).enumerate() {
        let file = name.clone();
        files = files.row(
            ActionRow::new(format!("file-{n}"), name)
                .icon("mail-attachment-symbolic")
                .button(
                    Button::icon(
                        format!("file-remove-{n}"),
                        "user-trash-symbolic",
                        "Remove File",
                    )
                    .style(ButtonStyle::Flat)
                    .on_press(move |a: &mut A, _| {
                        let Some(draft) = a.draft() else {
                            return;
                        };
                        if new {
                            draft.new_files.retain(|(name, _)| *name != file);
                        } else {
                            draft.files.retain(|name| *name != file);
                        }
                    }),
                ),
        );
    }
    let title = if draft.id.is_some() {
        "Edit Entry"
    } else {
        "New Entry"
    };
    Page::new(title)
        .without_window_buttons()
        .header_start(
            Button::new("cancel", "Cancel").on_press(|a: &mut A, ev| a.leave(After::Back, ev)),
        )
        .header_end(
            Button::new("save", "Save")
                .style(ButtonStyle::Suggested)
                .enabled(crate::app::problem(draft).is_none())
                .on_press(|a: &mut A, ev| a.apply(ev)),
        )
        .group(login)
        .group(sorted)
        .group(notes)
        .group(more)
        .group(files)
}

fn field_value(n: usize, field: &Field) -> EntryRow<A> {
    let row = EntryRow::new(format!("field-value-{n}"), "Value").text(&field.value);
    let row = if field.protected {
        row.secret()
    } else {
        row.multiline()
    };
    row.on_change(change(move |d, text| {
        if let Some(field) = d.fields.get_mut(n) {
            field.value = text;
        }
    }))
}

// Dialogs.

fn over(app: &A) -> Option<Dialog<A>> {
    let close = |a: &mut A, _: &mut Event<'_>| a.over = None;
    Some(match app.over.as_ref()? {
        Over::About => AboutDialog::new(
            "Passwords",
            "org.tunaos.Passwords",
            "TunaOS",
            env!("CARGO_PKG_VERSION"),
        )
        .comments(
            "Opens and edits the password databases of KeePassXC. It isn’t made by the KeePassXC \
             team.",
        )
        .link(
            "Source Code",
            "https://github.com/hanthor/rune-adwaita/tree/main/apps/tuna-passwords",
        )
        .link(
            "Report an Issue",
            "https://github.com/hanthor/rune-adwaita/issues",
        )
        .license("MIT")
        .on_close(close)
        .into(),
        Over::Shortcuts => ShortcutsDialog::new()
            .section(
                "Database",
                [
                    ("Open Database", "<Control>o"),
                    ("Lock", "<Control>l"),
                    ("Search", "<Control>f"),
                    ("New Entry", "<Control>n"),
                ],
            )
            .section(
                "Entry",
                [
                    ("Copy Username", "<Control>b"),
                    ("Copy Password", "<Control>c"),
                    ("Copy One-Time Code", "<Control>t"),
                    ("Edit", "<Control>e"),
                    ("Save", "<Control>s"),
                    ("Back", "Escape"),
                ],
            )
            .on_close(close)
            .into(),
        Over::Preferences => preferences(app).on_close(close),
        Over::NewKey(asked) => new_key(asked),
        Over::Generator(password) => generator(app, password).on_close(close),
        Over::Group { rename, name, .. } => group_dialog(*rename, name),
        Over::Versions(id) => versions(app, *id)?.on_close(close),
    })
}

fn preferences(app: &A) -> Dialog<A> {
    let minutes = [
        ("1", "1 Minute"),
        ("5", "5 Minutes"),
        ("10", "10 Minutes"),
        ("30", "30 Minutes"),
        ("60", "1 Hour"),
        ("0", "Never"),
    ];
    let seconds = [
        ("10", "10 Seconds"),
        ("30", "30 Seconds"),
        ("60", "1 Minute"),
        ("120", "2 Minutes"),
    ];
    Dialog::preferences(
        "Preferences",
        [
            PreferencesGroup::new()
                .title("Locking")
                .description("An edit that isn’t saved keeps the database open")
                .row(
                    ComboRow::new("lock-after", "Lock When Not Used For", minutes)
                        .selected(app.store.lock_minutes.to_string())
                        .on_select(|a: &mut A, id, _| {
                            a.set_lock_minutes(id.parse().unwrap_or(10));
                        }),
                )
                .row(
                    SwitchRow::new("lock-screen", "Lock With the Screen")
                        .active(app.store.lock_with_screen)
                        .on_toggle(|a: &mut A, on, _| {
                            a.store.lock_with_screen = on;
                            a.store.save();
                        }),
                ),
            PreferencesGroup::new().title("Clipboard").row(
                ComboRow::new("clear-after", "Clear What Was Copied After", seconds)
                    .selected(app.store.clear_seconds.to_string())
                    .on_select(|a: &mut A, id, _| {
                        a.store.clear_seconds = id.parse().unwrap_or(30);
                        a.store.save();
                    }),
            ),
        ],
    )
    .size(560.0, 0.0)
}

fn new_key(asked: &NewKey) -> Dialog<A> {
    fn set(f: impl Fn(&mut NewKey, String) + 'static) -> impl Fn(&mut A, String, &mut Event<'_>) {
        move |a: &mut A, text, _| {
            if let Some(Over::NewKey(asked)) = &mut a.over {
                f(asked, text);
            }
        }
    }
    let new = asked.path.is_some();
    let mut first = PreferencesGroup::new();
    if new {
        first = first.row(
            EntryRow::new("key-name", "Name")
                .text(&asked.name)
                .on_change(set(|k, text| k.name = text)),
        );
    } else {
        first = first.row(
            EntryRow::new("key-current", "Current Password")
                .secret()
                .autofocus()
                .text(&asked.current)
                .on_change(set(|k, text| k.current = text)),
        );
    }
    let (_, word) = strength(&asked.password);
    let mut keys = PreferencesGroup::new()
        .description(if word.is_empty() {
            "There is no way to get in without it, so keep it somewhere safe.".to_owned()
        } else {
            format!("Strength: {word}. There is no way to get in without it.")
        })
        .row(
            EntryRow::new("key-password", "New Password")
                .secret()
                .text(&asked.password)
                .on_change(set(|k, text| k.password = text)),
        )
        .row(
            EntryRow::new("key-again", "New Password Again")
                .secret()
                .text(&asked.again)
                .on_change(set(|k, text| k.again = text))
                .on_activate(|a: &mut A, ev| a.set_key(ev)),
        );
    if new {
        keys = keys.title("Password");
    }
    let file = ActionRow::new("key-file", "Key File").button(
        Button::new("key-file-choose", "Choose…").on_press(|_: &mut A, ev| {
            ev.open_file("Key File", &[], |a: &mut A, path, _| {
                if let Some(Over::NewKey(asked)) = &mut a.over {
                    asked.key_file = Some(path);
                }
            });
        }),
    );
    keys = keys.row(match &asked.key_file {
        Some(path) => file.subtitle(file_name(path)).button(
            Button::icon("key-file-none", "edit-clear-symbolic", "Use No Key File")
                .style(ButtonStyle::Flat)
                .on_press(|a: &mut A, _| {
                    if let Some(Over::NewKey(asked)) = &mut a.over {
                        asked.key_file = None;
                    }
                }),
        ),
        None => file.subtitle("Optional: any file that never changes"),
    });
    if let Some(error) = &asked.error {
        keys = keys.row(ActionRow::new("key-error", error.clone()).error(true));
    }
    let content = vbox(24.0).margin(12.0, 12.0).child(first).child(keys);
    let (title, done) = match (new, asked.busy) {
        (true, true) => ("New Database", "Creating…"),
        (true, false) => ("New Database", "Create"),
        (false, _) => ("Change Password", "Change"),
    };
    Dialog::new(title, content)
        .size(460.0, 0.0)
        .answers(
            Button::new("key-cancel", "Cancel").on_press(|a: &mut A, ev| a.close_key(ev)),
            Button::new("key-done", done)
                .style(ButtonStyle::Suggested)
                .enabled(!asked.busy)
                .on_press(|a: &mut A, ev| a.set_key(ev)),
        )
        .on_close(|a: &mut A, ev| a.close_key(ev))
}

fn generator(app: &A, password: &str) -> Dialog<A> {
    fn recipe(a: &mut A, f: impl FnOnce(&mut Recipe)) {
        f(&mut a.store.recipe);
        a.store.save();
        a.over = Some(Over::Generator(a.store.recipe.make()));
    }
    let now = app.store.recipe;
    let shown = if password.is_empty() {
        "Turn something on"
    } else {
        password
    };
    type Set = fn(&mut Recipe, bool);
    let kinds: [(&str, &str, bool, Set); 5] = [
        ("upper", "Capital Letters", now.upper, |r, on| r.upper = on),
        ("lower", "Small Letters", now.lower, |r, on| r.lower = on),
        ("digits", "Digits", now.digits, |r, on| r.digits = on),
        ("symbols", "Symbols", now.symbols, |r, on| r.symbols = on),
        ("clear", "Leave Out Look-Alikes", now.clear, |r, on| {
            r.clear = on
        }),
    ];
    let rows = kinds.map(|(key, title, on, set)| {
        let row = SwitchRow::new(format!("recipe-{key}"), title).active(on);
        let row = if key == "clear" {
            row.subtitle("Such as 0 and O, or 1 and l")
        } else {
            row
        };
        row.on_toggle(move |a: &mut A, on, _| recipe(a, |r| set(r, on)))
    });
    let content = vbox(24.0)
        .margin(12.0, 12.0)
        .child(
            PreferencesGroup::new().row(
                ActionRow::new("generated", "Password")
                    .property()
                    .subtitle(shown)
                    .button(
                        Button::icon("another", "view-refresh-symbolic", "Another One")
                            .style(ButtonStyle::Flat)
                            .on_press(|a: &mut A, _| recipe(a, |_| {})),
                    ),
            ),
        )
        .child(
            PreferencesGroup::new()
                .row(
                    SpinRow::new("recipe-length", "Length", 6.0, 128.0)
                        .value(now.length as f64)
                        .on_change(|a: &mut A, to, _| recipe(a, |r| r.length = to as usize)),
                )
                .rows(rows),
        );
    Dialog::new("Generate Password", content)
        .size(440.0, 0.0)
        .answers(
            Button::new("generator-cancel", "Cancel").on_press(|a: &mut A, _| a.over = None),
            Button::new("generator-use", "Use")
                .style(ButtonStyle::Suggested)
                .enabled(!password.is_empty())
                .on_press(|a: &mut A, ev| {
                    if let Some(Over::Generator(made)) = a.over.take()
                        && let Some(draft) = a.draft()
                    {
                        draft.password = made;
                        ev.forget_typed("entry-password");
                    }
                }),
        )
}

fn group_dialog(rename: Option<GroupId>, name: &str) -> Dialog<A> {
    fn done(a: &mut A, ev: &mut Event<'_>) {
        ev.forget_typed("group-name");
        let Some(Over::Group {
            parent,
            rename,
            name,
        }) = a.over.take()
        else {
            return;
        };
        let name = name.trim().to_owned();
        if name.is_empty() {
            return;
        }
        if let Some(id) = rename {
            a.change(ev, |vault| vault.rename_group(id, &name));
        } else if let Some(parent) = parent
            && let Some(Some(id)) = a.change(ev, |vault| vault.add_group(parent, &name))
        {
            a.leave(After::Show(Scope::Group(id)), ev);
        }
    }
    fn cancel(a: &mut A, ev: &mut Event<'_>) {
        ev.forget_typed("group-name");
        a.over = None;
    }
    let content = vbox(0.0).margin(12.0, 12.0).child(
        PreferencesGroup::new().row(
            EntryRow::new("group-name", "Name")
                .autofocus()
                .text(name)
                .on_change(|a: &mut A, text, _| {
                    if let Some(Over::Group { name, .. }) = &mut a.over {
                        *name = text;
                    }
                })
                .on_activate(done),
        ),
    );
    let (title, button) = match rename {
        Some(_) => ("Rename Group", "Rename"),
        None => ("New Group", "Add"),
    };
    Dialog::new(title, content)
        .size(400.0, 0.0)
        .answers(
            Button::new("group-cancel", "Cancel").on_press(cancel),
            Button::new("group-done", button)
                .style(ButtonStyle::Suggested)
                .enabled(!name.trim().is_empty())
                .on_press(done),
        )
        .on_close(cancel)
}

fn versions(app: &A, id: EntryId) -> Option<Dialog<A>> {
    let vault = app.vault.as_ref()?;
    let writable = !vault.read_only();
    let rows = vault.versions(id).into_iter().map(|version| {
        let index = version.index;
        let row = ActionRow::new(format!("version-{index}"), format!("{} UTC", version.when))
            .subtitle(named(&version.title));
        if writable {
            row.button(
                Button::new(format!("version-use-{index}"), "Edit From This")
                    .on_press(move |a: &mut A, _| a.restore_version(id, index)),
            )
        } else {
            row
        }
    });
    let rows: Vec<_> = rows.collect();
    Some(Dialog::preferences(
        "Older Versions",
        [PreferencesGroup::new()
            .description("Nothing changes until you save. Files stay as they are now.")
            .rows(rows)],
    ))
}

// Questions.

fn ask(app: &A) -> Option<AlertDialog<A>> {
    let vault = app.vault.as_ref();
    let good = |group| vault.is_some_and(|v| v.deletes_for_good(group));
    Some(match app.ask.as_ref()? {
        Ask::Delete(id) => {
            let draft = vault?.draft(*id)?;
            let name = named(&draft.title);
            let (heading, body, button) = if good(draft.group) {
                (
                    "Delete for Good?",
                    format!("“{name}” and its older versions can’t be brought back."),
                    "Delete",
                )
            } else {
                (
                    "Delete Entry?",
                    format!("“{name}” goes to the recycle bin."),
                    "Delete",
                )
            };
            yes_or_no(heading, body, button, |a, ev| {
                let Some(Ask::Delete(id)) = a.ask.take() else {
                    return;
                };
                a.place = Place::List;
                a.change(ev, |vault| vault.delete(id));
            })
        }
        Ask::DeleteGroup(id) => {
            let name = vault?.group_name(*id)?;
            let body = if good(*id) {
                format!("“{name}” and everything in it can’t be brought back.")
            } else {
                format!("“{name}” and everything in it goes to the recycle bin.")
            };
            yes_or_no("Delete Group?", body, "Delete", |a, ev| {
                let Some(Ask::DeleteGroup(id)) = a.ask.take() else {
                    return;
                };
                a.follow(After::Show(Scope::All), ev);
                a.change(ev, |vault| vault.delete_group(id));
            })
        }
        Ask::EmptyBin => yes_or_no(
            "Empty the Recycle Bin?",
            "Everything in it is deleted for good.".into(),
            "Empty",
            |a, ev| {
                a.ask = None;
                a.change(ev, Vault::empty_bin);
            },
        ),
        Ask::Discard(_) => yes_or_no(
            "Discard Changes?",
            "What you changed in this entry isn’t saved.".into(),
            "Discard",
            |a, ev| {
                if let Some(Ask::Discard(after)) = a.ask.take() {
                    a.follow(after, ev);
                }
            },
        ),
        Ask::Convert => AlertDialog::new(
            "Convert the Database?",
            "It gets the format KDBX 4, which KeePassXC 2.2 and KeePass 2.35 and later can read. \
             The password stays the same.",
        )
        .response("close", "Cancel", ResponseStyle::Default)
        .response("yes", "Convert", ResponseStyle::Suggested)
        .on_response(|a: &mut A, id, ev| {
            a.ask = None;
            if id == "yes" {
                a.change(ev, Vault::convert);
            }
        }),
        Ask::Changed(job) => AlertDialog::new(
            "Changed by Another Program",
            format!(
                "“{}” was changed since it was opened here, so your last changes aren’t saved. \
                 KeePassXC can merge a copy with it.",
                file::name(&job.path)
            ),
        )
        .response("theirs", "Discard", ResponseStyle::Destructive)
        .response("mine", "Replace", ResponseStyle::Destructive)
        .response("copy", "Save Copy…", ResponseStyle::Suggested)
        .on_response(|a: &mut A, id, ev| {
            if let Some(Ask::Changed(job)) = a.ask.take() {
                a.settle(*job, &id, ev);
            }
        }),
        Ask::Failed(job, why) => AlertDialog::new(
            "Your Changes Aren’t Saved",
            format!("“{}” couldn’t be written. {why}", file::name(&job.path)),
        )
        .response("discard", "Discard", ResponseStyle::Destructive)
        .response("copy", "Save Copy…", ResponseStyle::Default)
        .response("again", "Try Again", ResponseStyle::Suggested)
        .on_response(|a: &mut A, id, ev| {
            if let Some(Ask::Failed(job, why)) = a.ask.take() {
                a.settle_failed(*job, why, &id, ev);
            }
        }),
    })
}

fn yes_or_no(
    heading: &str,
    body: String,
    yes: &str,
    f: impl Fn(&mut A, &mut Event<'_>) + 'static,
) -> AlertDialog<A> {
    AlertDialog::new(heading, body)
        .response("close", "Cancel", ResponseStyle::Default)
        .response("yes", yes, ResponseStyle::Destructive)
        .on_response(move |a: &mut A, id, ev| {
            if id == "yes" {
                f(a, ev);
            } else {
                a.ask = None;
            }
        })
}
