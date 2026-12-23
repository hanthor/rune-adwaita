//! Installed apps: what they may do, what they open, and whether they notify and give search
//! results.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::process::Command;

use adw::Raw;
use adw::prelude::*;
use gio::glib;
use gio::{DesktopAppInfo, prelude::*};
use rune::{Pixels, SurfaceFit, el};

use crate::Tuna;
use crate::bus::{Call, PERMISSIONS};
use crate::keys::{
    app_menu, extensions, indexing, media, notifications, restore, screenshot, search_providers,
    tuna_search,
};
use crate::panels::{group, id, switch};

const STORE: &str = "org.freedesktop.impl.portal.PermissionStore";
const STORE_PATH: &str = "/org/freedesktop/impl/portal/PermissionStore";
const NOTIFIES: &str = "org.gnome.desktop.notifications.application";

/// What the panels remember between frames.
#[derive(Default)]
pub struct State {
    pub apps: Vec<App>,
    providers: Vec<Provider>,
    /// For each kind of file or link: the apps that open it, and the one that does.
    openers: BTreeMap<&'static str, (Vec<String>, String)>,
    /// The app whose page is open.
    open: String,
    search: String,
    details: Details,
    /// What sandboxed apps may do, by table and kind, then by app.
    allowed: HashMap<(&'static str, &'static str), HashMap<String, Vec<String>>>,
    clearing: bool,
}

/// An installed app that people see.
#[derive(Clone, Default)]
pub struct App {
    /// The name of its desktop file, without the ending.
    pub id: String,
    name: String,
    icon: Option<Pixels>,
    /// Its sandbox's name for it.
    flatpak: Option<String>,
    notifies: bool,
}

/// What is only looked up for the app whose page is open.
#[derive(Default)]
struct Details {
    of: String,
    /// What the sandbox always allows.
    fixed: Vec<(&'static str, &'static str)>,
    /// Types it opens by default: id and name.
    types: Vec<(String, String)>,
    /// Bytes of the app, its data and its cache.
    sizes: Option<[u64; 3]>,
}

struct Provider {
    app: String,
    off_at_first: bool,
}

fn load() -> (Vec<App>, Vec<Provider>) {
    let mut apps: Vec<App> = gio::AppInfo::all()
        .into_iter()
        .filter(|a| a.should_show())
        .filter_map(|a| {
            let info = a.downcast::<DesktopAppInfo>().ok()?;
            let id = info.id()?;
            let named: Vec<String> = match info.icon().and_downcast::<gio::ThemedIcon>() {
                Some(icon) => icon.names().iter().map(ToString::to_string).collect(),
                None => info
                    .string("Icon")
                    .iter()
                    .map(ToString::to_string)
                    .collect(),
            };
            Some(App {
                id: id.strip_suffix(".desktop").unwrap_or(&id).to_owned(),
                name: info.display_name().into(),
                icon: icon(&named),
                flatpak: info.string("X-Flatpak").map(Into::into),
                notifies: info.boolean("X-GNOME-UsesNotifications"),
            })
        })
        .collect();
    apps.sort_by_key(|a| a.name.to_lowercase());
    (apps, providers(&glib::system_data_dirs()))
}

fn icon(names: &[String]) -> Option<Pixels> {
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let (w, h, rgba) = match names.first() {
        Some(path) if path.starts_with('/') => {
            rune::image::app_icon_rgba(Path::new(path), 64).ok()?
        }
        _ => rune::image::themed_icon_rgba(&names, None, 32, 2).ok()??,
    };
    Some(Pixels::from_rgba(w, h, rgba))
}

fn providers(dirs: &[PathBuf]) -> Vec<Provider> {
    let mut all: Vec<Provider> = Vec::new();
    for dir in dirs {
        let files = std::fs::read_dir(dir.join("gnome-shell/search-providers"));
        for file in files.into_iter().flatten().flatten() {
            let ini = glib::KeyFile::new();
            if ini
                .load_from_file(file.path(), glib::KeyFileFlags::NONE)
                .is_err()
            {
                continue;
            }
            const GROUP: &str = "Shell Search Provider";
            let Ok(app) = ini.string(GROUP, "DesktopId") else {
                continue;
            };
            let app = app.strip_suffix(".desktop").unwrap_or(&app).to_owned();
            if !all.iter().any(|p| p.app == app) {
                let off_at_first = ini.boolean(GROUP, "DefaultDisabled").unwrap_or(false);
                all.push(Provider { app, off_at_first });
            }
        }
    }
    all
}

/// What the default apps are chosen for: a type, a title, and other types that go with it.
const KINDS: [(&str, &str, &[&str]); 8] = [
    (
        "x-scheme-handler/http",
        "Web",
        &[
            "text/html",
            "application/xhtml+xml",
            "x-scheme-handler/https",
        ],
    ),
    ("x-scheme-handler/mailto", "Mail", &[]),
    ("text/calendar", "Calendar", &[]),
    ("audio/x-vorbis+ogg", "Music", &["audio/"]),
    ("video/x-ogm+ogg", "Video", &["video/"]),
    ("image/jpeg", "Photos", &["image/"]),
    ("x-scheme-handler/tel", "Calls", &[]),
    ("x-scheme-handler/sms", "SMS", &[]),
];

/// Discs and devices an app can be started for.
const MEDIA: [(&str, &str); 5] = [
    ("x-content/audio-cdda", "CD Audio"),
    ("x-content/video-dvd", "DVD Video"),
    ("x-content/audio-player", "Music Player"),
    ("x-content/image-dcf", "Photos From Cameras"),
    ("x-content/unix-software", "Software"),
];

type Openers = BTreeMap<&'static str, (Vec<String>, String)>;

fn openers() -> Openers {
    let plain = |a: &gio::AppInfo| {
        let id = a.id()?;
        Some(id.strip_suffix(".desktop").unwrap_or(&id).to_owned())
    };
    let kinds = KINDS.iter().map(|k| k.0).chain(MEDIA.iter().map(|m| m.0));
    let one = |kind| {
        let all = gio::AppInfo::all_for_type(kind)
            .iter()
            .filter_map(plain)
            .collect();
        let now = gio::AppInfo::default_for_type(kind, false)
            .as_ref()
            .and_then(plain);
        (kind, (all, now.unwrap_or_default()))
    };
    kinds.map(one).collect()
}

/// Looks for apps when a panel that shows them opens.
pub fn enter(t: &mut Tuna) {
    t.bus.background(load, |t, (apps, providers), _| {
        t.apps.apps = apps;
        t.apps.providers = providers;
    });
    if t.panel.id == "default-apps" {
        refresh_openers(t);
    }
    if t.panel.id == "app-details" {
        t.bus.follow(&[PERMISSIONS]);
        look_up(t);
    }
}

fn refresh_openers(t: &Tuna) {
    t.bus
        .background(openers, |t, openers, _| t.apps.openers = openers);
}

/// What apps may ask for: table and kind in the permission store, title, description, and what
/// allows and forbids it.
type Asked = (
    (&'static str, &'static str),
    &'static str,
    &'static str,
    &'static [&'static str],
    &'static str,
);
const ASKED: [Asked; 8] = [
    (
        ("background", "background"),
        "Run in Background",
        "Allow activity when the app is closed",
        &["yes"],
        "no",
    ),
    (
        ("screenshot", "screenshot"),
        "Screenshots",
        "Take pictures of the screen at any time",
        &["yes"],
        "no",
    ),
    (
        ("wallpaper", "wallpaper"),
        "Change Wallpaper",
        "Change the desktop wallpaper",
        &["yes"],
        "no",
    ),
    (
        ("devices", "speakers"),
        "Sounds",
        "Reproduce sounds",
        &["yes"],
        "no",
    ),
    (
        ("devices", "camera"),
        "Camera",
        "Take pictures with the camera",
        &["yes"],
        "no",
    ),
    (
        ("devices", "microphone"),
        "Microphone",
        "Record audio with the microphone",
        &["yes"],
        "no",
    ),
    (
        ("location", "location"),
        "Location Services",
        "Access device location data",
        &["EXACT", "0"],
        "NONE",
    ),
    (
        ("gnome", "shortcuts-inhibitor"),
        "Inhibit Shortcuts",
        "Block standard keyboard shortcuts",
        &["GRANTED"],
        "DENIED",
    ),
];

/// Asks what the open app may do, opens and takes up.
fn look_up(t: &mut Tuna) {
    let app = t.app().cloned().unwrap_or_default();
    for (table, ..) in ASKED {
        let call = Call::new(PERMISSIONS, STORE_PATH, STORE, "Lookup").args(table);
        t.bus.call(call, move |t, answer, _| {
            // It fails when nobody has asked for this yet.
            let found = answer.ok().and_then(|a| a.try_child_value(0)?.get());
            t.apps.allowed.insert(table, found.unwrap_or_default());
        });
    }
    t.apps.details = Details::default();
    t.bus.background(
        move || details(&app),
        |t, found, _| {
            if found.of == t.apps.open {
                t.apps.details = found;
            }
        },
    );
}

fn details(app: &App) -> Details {
    let run = |args: &[&str]| {
        let done = Command::new("flatpak").args(args).output().ok()?;
        done.status
            .success()
            .then(|| String::from_utf8_lossy(&done.stdout).into_owned())
    };
    let mut found = Details {
        of: app.id.clone(),
        ..Default::default()
    };
    let desktop = format!("{}.desktop", app.id);
    if let Some(info) = DesktopAppInfo::new(&desktop) {
        for kind in info.supported_types() {
            let opener = gio::AppInfo::default_for_type(&kind, false).and_then(|a| a.id());
            if opener.as_deref() == Some(&desktop) {
                let name = match kind.strip_prefix("x-scheme-handler/") {
                    Some(scheme) => format!("{scheme}:"),
                    None => gio::content_type_get_description(&kind).into(),
                };
                found.types.push((kind.into(), name));
            }
        }
        found.types.sort_by_key(|(_, name)| name.to_lowercase());
    }
    if let Some(flatpak) = &app.flatpak {
        found.fixed = run(&["info", "-m", flatpak])
            .map(|m| fixed(&m))
            .unwrap_or_default();
        let app = run(&["info", "-s", flatpak])
            .and_then(|s| s.trim().parse().ok())
            .unwrap_or(0);
        let home = sandbox(flatpak);
        found.sizes = Some([app, size(&home.join("data")), size(&home.join("cache"))]);
    }
    found
}

fn sandbox(flatpak: &str) -> PathBuf {
    glib::home_dir().join(".var/app").join(flatpak)
}

/// How much a folder takes, without following links out of it.
fn size(dir: &Path) -> u64 {
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
    let of = |e: std::fs::DirEntry| match e.metadata() {
        Ok(m) if m.is_dir() => size(&e.path()),
        Ok(m) => m.len(),
        Err(_) => 0,
    };
    entries.map(of).sum()
}

/// What a sandbox's description always allows.
fn fixed(metadata: &str) -> Vec<(&'static str, &'static str)> {
    let ini = glib::KeyFile::new();
    if ini
        .load_from_data(metadata, glib::KeyFileFlags::NONE)
        .is_err()
    {
        return Vec::new();
    }
    let list = |key: &str| -> Vec<String> {
        let list = ini.string("Context", key).unwrap_or_default();
        list.split(';').map(str::to_owned).collect()
    };
    let has = |key: &str, any: &[&str]| list(key).iter().any(|v| any.contains(&v.as_str()));
    let dconf = ini.string("Session Bus Policy", "ca.desrt.dconf");
    [
        (has("sockets", &["system-bus"]), "System Bus", "Full access"),
        (
            has("sockets", &["session-bus"]),
            "Session Bus",
            "Full access",
        ),
        (has("devices", &["all"]), "Devices", "Full access to /dev"),
        (has("shared", &["network"]), "Network", "Has network access"),
        (
            has("filesystems", &["home", "home:rw"]),
            "Home",
            "Full access",
        ),
        (has("filesystems", &["home:ro"]), "Home", "Read-only"),
        (
            has("filesystems", &["host", "host:rw"]),
            "File System",
            "Full access",
        ),
        (has("filesystems", &["host:ro"]), "File System", "Read-only"),
        (
            dconf.is_ok_and(|p| p == "talk"),
            "Settings",
            "Can change settings",
        ),
    ]
    .into_iter()
    .filter_map(|(on, title, about)| on.then_some((title, about)))
    .collect()
}

/// A notification setting of one app.
fn app_key(app: &str, name: &'static str) -> Key {
    let path = format!(
        "/org/gnome/desktop/notifications/application/{}/",
        munged(app)
    );
    Key {
        schema: NOTIFIES,
        path: Some(crate::keys::kept(&path)),
        name,
    }
}

/// An app's id as its settings are filed.
fn munged(app: &str) -> String {
    let plain = |c: char| {
        if c.is_ascii_alphanumeric() {
            c.to_ascii_lowercase()
        } else {
            '-'
        }
    };
    app.chars().map(plain).collect()
}

impl Tuna {
    /// The app whose page is open.
    fn app(&self) -> Option<&App> {
        self.apps.apps.iter().find(|a| a.id == self.apps.open)
    }

    /// Every app's id and name.
    pub fn app_names(&self) -> impl Iterator<Item = (String, String)> {
        self.apps
            .apps
            .iter()
            .map(|a| (a.id.clone(), a.name.clone()))
    }

    pub fn app_name(&self, id: &str) -> String {
        let app = self.apps.apps.iter().find(|a| a.id == id);
        app.map_or_else(|| id.to_owned(), |a| a.name.clone())
    }

    fn open_app(&mut self, app: &str, panel: &str, ev: &mut Event<'_>) {
        self.apps.open = app.to_owned();
        self.open(panel, ev);
    }
}

fn picture(app: &App, size: f32) -> Raw {
    let picture = el().size(size, size).a11y_hidden();
    Raw(match &app.icon {
        Some(icon) => picture.pixels_fit(icon, SurfaceFit::Fit),
        None => picture,
    })
}

fn app_row(app: &App, panel: &'static str) -> ActionRow<Tuna> {
    let open = app.id.clone();
    ActionRow::new(format!("app-{}", app.id), app.name.clone())
        .prefix(picture(app, 32.0))
        .on_activated(move |t: &mut Tuna, ev| t.open_app(&open, panel, ev))
}

pub fn panel(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let search = t.apps.search.to_lowercase();
    let found: Vec<_> = t
        .apps
        .apps
        .iter()
        .filter(|a| a.name.to_lowercase().contains(&search))
        .collect();
    let next = || Image::new("go-next-symbolic");
    let list = PreferencesGroup::new()
        .description(match (found.is_empty(), t.apps.apps.is_empty()) {
            (_, true) => "Looking for apps…",
            (true, _) => "No apps found",
            _ => "",
        })
        .rows(
            found
                .into_iter()
                .map(|a| app_row(a, "app-details").suffix(next())),
        );
    page.group(
        PreferencesGroup::new().row(
            NavigationRow::new("open-default-apps", "Default Apps")
                .subtitle("Set which apps open links, files, and media")
                .on_activated(|t: &mut Tuna, ev| t.open("default-apps", ev)),
        ),
    )
    .group(
        group("Tuna Desktop")
            .row(switch(t, restore::APPS, "Reopen Apps After Login"))
            .row(
                switch(t, app_menu::STORE_PAGES, "Open Store Pages")
                    .subtitle("App Details shows a Flatpak app’s own store page"),
            )
            .row(switch(t, screenshot::GRADIA, "Edit Screenshots in Gradia"))
            .row(
                crate::panels::open("extensions")
                    .subtitle("Small programs that add to the shell")
                    .visible(t.settings.has(extensions::ENABLED)),
            ),
    )
    .group(
        PreferencesGroup::new().title("Installed Apps").row(
            EntryRow::new("app-search", "Search Apps")
                .text(t.apps.search.clone())
                .on_change(|t: &mut Tuna, text, _| t.apps.search = text),
        ),
    )
    .group(list)
}

fn opener_row(t: &Tuna, kind: &'static str, title: &str) -> Option<ComboRow<Tuna>> {
    let (all, now) = t.apps.openers.get(kind)?;
    let choices = all.iter().map(|a| Choice::new(a.clone(), t.app_name(a)));
    Some(
        ComboRow::new(format!("opens-{kind}"), title, choices)
            .selected(now.clone())
            .visible(!all.is_empty()),
    )
}

pub fn defaults(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let kinds = KINDS.iter().filter_map(|&(kind, title, also)| {
        let row = opener_row(t, kind, title)?;
        Some(row.on_select(move |t: &mut Tuna, app, _| {
            t.bus.background(
                move || set_opener(&app, kind, also),
                |t, done, ev| {
                    if !done {
                        ev.toast("Couldn’t change the default app");
                    }
                    refresh_openers(t);
                },
            );
        }))
    });
    let s = &t.settings;
    let never = s.bool(media::NEVER);
    let media_rows = MEDIA.iter().filter_map(|&(kind, title)| {
        let (all, now) = t.apps.openers.get(kind)?;
        let listed = |key| s.strings(key).iter().any(|k| k == kind);
        let mut choices = vec![
            Choice::new("ask", "Ask What to Do"),
            Choice::new("ignore", "Do Nothing"),
            Choice::new("folder", "Open Folder"),
        ];
        choices.extend(
            all.iter()
                .map(|a| Choice::new(format!("app:{a}"), t.app_name(a))),
        );
        let selected = match () {
            () if listed(media::START) && !now.is_empty() => format!("app:{now}"),
            () if listed(media::IGNORE) => "ignore".into(),
            () if listed(media::FOLDER) => "folder".into(),
            () => "ask".into(),
        };
        Some(
            ComboRow::new(format!("media-{kind}"), title, choices)
                .selected(selected)
                .visible(!never)
                .on_select(move |t: &mut Tuna, id, ev| {
                    let app = id.strip_prefix("app:").map(str::to_owned);
                    let chosen = [
                        (media::START, app.is_some()),
                        (media::IGNORE, id == "ignore"),
                        (media::FOLDER, id == "folder"),
                    ];
                    for (key, on) in chosen {
                        let mut all = t.settings.strings(key);
                        all.retain(|k| k != kind);
                        if on {
                            all.push(kind.into());
                        }
                        t.set(ev, |s| s.set_strings(key, &all));
                    }
                    if let Some(app) = app {
                        t.bus.background(
                            move || set_opener(&app, kind, &[]),
                            |t, _, _| refresh_openers(t),
                        );
                    }
                }),
        )
    });
    page.group(
        PreferencesGroup::new()
            .rows(kinds)
            .row(crate::tuna::store(t))
            .row(crate::tuna::agent(t)),
    )
    .group(
        group("Removable Media")
            .row(
                SwitchRow::new(id(media::NEVER), "Automatic Launch")
                    .subtitle("Start apps when media are connected")
                    .bind_inverted(s, media::NEVER),
            )
            .rows(media_rows),
    )
}

/// Makes an app open `kind`, and of what goes with that (`also`: types, or their beginnings)
/// everything it can.
fn set_opener(app: &str, kind: &str, also: &[&str]) -> bool {
    let Some(info) = DesktopAppInfo::new(&format!("{app}.desktop")) else {
        return false;
    };
    for other in info.supported_types() {
        if also
            .iter()
            .any(|a| *other == **a || (a.ends_with('/') && other.starts_with(a)))
        {
            let _ = info.set_as_default_for_type(&other);
        }
    }
    info.set_as_default_for_type(kind).is_ok()
}

/// "1.5 MB".
fn bytes(n: u64) -> String {
    glib::format_size(n).into()
}

pub fn app(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let Some(app) = t.app() else {
        return page
            .group(PreferencesGroup::new().description("This app isn’t installed any more."));
    };
    let launch = app.id.clone();
    let about = if app.flatpak.is_some() {
        ""
    } else {
        "Not sandboxed: it can do anything you can."
    };
    let head = PreferencesGroup::new().row(
        ActionRow::new("app-head", app.name.clone())
            .subtitle(about)
            .prefix(picture(app, 48.0))
            .button(
                Button::new("app-launch", "Open").on_press(move |_: &mut Tuna, ev| {
                    let info = DesktopAppInfo::new(&format!("{launch}.desktop"));
                    let launched =
                        info.is_some_and(|i| i.launch(&[], None::<&gio::AppLaunchContext>).is_ok());
                    if !launched {
                        ev.toast("Couldn’t open the app");
                    }
                }),
            ),
    );
    let mut can = group("Permissions");
    if let Some(row) = provider_switch(t, &app.id, "Search") {
        can = can.row(row.subtitle("Receive system searches and send results"));
    }
    let enable = app_key(&app.id, "enable");
    let known = t
        .settings
        .strings(notifications::CHILDREN)
        .contains(&munged(&app.id));
    if t.settings.has(enable) && (app.notifies || known) {
        can = can.row(
            SwitchRow::new("app-notifies", "Notifications")
                .subtitle("Show system notifications")
                .bind(&t.settings, enable),
        );
    }
    if let Some(flatpak) = &app.flatpak {
        for (table, title, about, yes, no) in ASKED {
            let now = t.apps.allowed.get(&table).and_then(|all| all.get(flatpak));
            // Others haven't asked. Running in the background needs no asking.
            if now.is_none() && table.0 != "background" {
                continue;
            }
            let on = now.and_then(|p| p.first()).is_none_or(|p| p != no);
            let of = flatpak.clone();
            can = can.row(
                SwitchRow::new(format!("may-{}", table.1), title)
                    .subtitle(about)
                    .active(on)
                    .on_toggle(move |t: &mut Tuna, on, _| {
                        let value: Vec<String> = if on {
                            yes.iter().map(ToString::to_string).collect()
                        } else {
                            vec![no.into()]
                        };
                        let args = (table.0, true, table.1, of.as_str(), &value);
                        let call =
                            Call::new(PERMISSIONS, STORE_PATH, STORE, "SetPermission").args(args);
                        let of = of.clone();
                        t.bus.call(call, move |t, answer, ev| match answer {
                            Ok(_) => {
                                t.apps.allowed.entry(table).or_default().insert(of, value);
                            }
                            Err(_) => ev.toast("Couldn’t change the permission"),
                        });
                    }),
            );
        }
    }
    let details = &t.apps.details;
    let mut page = page.group(head).group(can);
    if !details.fixed.is_empty() {
        let rows = details
            .fixed
            .iter()
            .map(|(title, about)| ActionRow::new(format!("fixed-{title}"), *title).value(*about));
        page = page.group(
            group("Required Permissions")
                .description("To stop this access, the app must be removed.")
                .rows(rows),
        );
    }
    if !details.types.is_empty() {
        let rows = details.types.iter().map(|(kind, name)| {
            let forget = kind.clone();
            ActionRow::new(format!("type-{kind}"), name.clone()).button(
                Button::icon(
                    format!("forget-{kind}"),
                    "edit-delete-symbolic",
                    "Don’t Open These",
                )
                .style(ButtonStyle::Flat)
                .on_press(move |t: &mut Tuna, _| {
                    let (kind, id) = (forget.clone(), format!("{}.desktop", t.apps.open));
                    t.bus.background(
                        move || {
                            DesktopAppInfo::new(&id)
                                .is_some_and(|i| i.remove_supports_type(&kind).is_ok())
                        },
                        |t, _, _| look_up(t),
                    );
                }),
            )
        });
        page = page.group(
            group("Files & Links")
                .description("Opened by this app unless you choose another.")
                .rows(rows),
        );
    }
    if let (Some([app_size, data, cache]), Some(flatpak)) = (details.sizes, app.flatpak.clone()) {
        let row = |name: &str, n| ActionRow::new(format!("size-{name}"), name).value(bytes(n));
        page = page.group(
            group("Storage")
                .row(row("App", app_size))
                .row(row("Data", data))
                .row(row("Cache", cache))
                .row(row("Total", app_size + data + cache))
                .row(
                    ButtonRow::new("clear-cache", "Clear Cache")
                        .enabled(cache > 0 && !t.apps.clearing)
                        .on_activated(move |t: &mut Tuna, _| {
                            t.apps.clearing = true;
                            let dir = sandbox(&flatpak).join("cache");
                            t.bus.background(
                                move || clear(&dir),
                                |t, done, ev| {
                                    t.apps.clearing = false;
                                    if done.is_err() {
                                        ev.toast("Couldn’t clear everything");
                                    }
                                    look_up(t);
                                },
                            );
                        }),
                ),
        );
    }
    page
}

/// Empties a folder. Links are removed, not followed.
fn clear(dir: &Path) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            std::fs::remove_dir_all(entry.path())?;
        } else {
            std::fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}

pub fn notifications_panel(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let known = t.settings.strings(notifications::CHILDREN);
    let apps = t
        .apps
        .apps
        .iter()
        .filter(|a| a.notifies || known.contains(&munged(&a.id)));
    let rows = apps.map(|a| {
        let on = t.settings.bool(app_key(&a.id, "enable"));
        app_row(a, "app-notifications").value(if on { "On" } else { "Off" })
    });
    page.group(
        PreferencesGroup::new()
            .row(
                SwitchRow::new(id(notifications::BANNERS), "Do Not Disturb")
                    .bind_inverted(&t.settings, notifications::BANNERS),
            )
            .row(switch(
                t,
                notifications::LOCK_SCREEN,
                "Lock Screen Notifications",
            )),
    )
    .group(group("App Notifications").rows(rows))
}

pub fn app_notifications(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    if t.apps.open.is_empty() {
        return notifications_panel(t, page);
    }
    let s = &t.settings;
    let key = |name| app_key(&t.apps.open, name);
    let on = s.bool(key("enable"));
    let (banners, locked) = (
        s.bool(notifications::BANNERS),
        s.bool(notifications::LOCK_SCREEN),
    );
    let row = |name: &'static str, title: &str, about: &str, enabled: bool| {
        let row = SwitchRow::new(format!("app-{name}"), title)
            .subtitle(about)
            .bind(s, key(name));
        // `bind` sets it too, from whether the key is locked.
        if enabled { row } else { row.enabled(false) }
    };
    page.group(
        PreferencesGroup::new()
            .title(t.app_name(&t.apps.open))
            .row(row(
                "enable",
                "Notifications",
                "Show in notifications list",
                true,
            ))
            .row(row(
                "enable-sound-alerts",
                "Sound",
                "Allow notification sounds from app",
                on,
            )),
    )
    .group(
        group("Banners")
            .row(row(
                "show-banners",
                "Show Banners",
                "Show notifications above apps",
                on && banners,
            ))
            .row(row(
                "force-expanded",
                "Show Content",
                "Include message details in notification banners",
                on && banners && s.bool(key("show-banners")),
            )),
    )
    .group(
        group("Lock Screen")
            .row(row(
                "show-in-lock-screen",
                "Show on Lock Screen",
                "Show notifications on lock screen",
                on && locked,
            ))
            .row(row(
                "details-in-lock-screen",
                "Show Content",
                "Include message details on lock screen",
                on && locked && s.bool(key("show-in-lock-screen")),
            )),
    )
}

/// Whether an app gives search results, if it can.
fn provider_switch(t: &Tuna, app: &str, title: &str) -> Option<SwitchRow<Tuna>> {
    let provider = t.apps.providers.iter().find(|p| p.app == app)?;
    // The list holds the exceptions.
    let off_at_first = provider.off_at_first;
    let key = if off_at_first {
        search_providers::ENABLED
    } else {
        search_providers::DISABLED
    };
    let desktop = format!("{app}.desktop");
    let listed = t.settings.strings(key).contains(&desktop);
    Some(
        SwitchRow::new(format!("results-{app}"), title)
            .active(listed == off_at_first)
            .enabled(
                t.settings.is_writable(key) && !t.settings.bool(search_providers::DISABLE_EXTERNAL),
            )
            .on_toggle(move |t: &mut Tuna, on, ev| {
                let mut all = t.settings.strings(key);
                all.retain(|a| *a != desktop);
                if on == off_at_first {
                    all.push(desktop.clone());
                }
                t.set(ev, |s| s.set_strings(key, &all));
            }),
    )
}

/// The providers as they are shown: those in `order` first, then by name.
fn ordered<'a>(t: &'a Tuna, order: &[String]) -> Vec<&'a App> {
    let given = |a: &&App| t.apps.providers.iter().any(|p| p.app == a.id);
    let mut all: Vec<_> = t.apps.apps.iter().filter(given).collect();
    let place = |a: &App| {
        order
            .iter()
            .position(|o| o.strip_suffix(".desktop") == Some(&a.id))
    };
    all.sort_by_key(|a| (place(a).unwrap_or(usize::MAX), a.name.to_lowercase()));
    all
}

pub fn search(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let order = t.settings.strings(search_providers::ORDER);
    let all = ordered(t, &order);
    let ids: Vec<_> = all.iter().map(|a| format!("{}.desktop", a.id)).collect();
    let off = t.settings.bool(search_providers::DISABLE_EXTERNAL);
    let rows = all.iter().enumerate().filter_map(|(i, app)| {
        let row = provider_switch(t, &app.id, &app.name)?;
        let ids = ids.clone();
        let up = Button::icon(format!("up-{}", app.id), "go-up-symbolic", "Move Up")
            .style(ButtonStyle::Flat)
            .enabled(i > 0 && !off)
            .on_press(move |t: &mut Tuna, ev| {
                let mut ids = ids.clone();
                ids.swap(i, i - 1);
                t.set(ev, |s| s.set_strings(search_providers::ORDER, &ids));
            });
        Some(row.prefix(picture(app, 32.0)).button(up))
    });
    page.group(
        PreferencesGroup::new()
            .row(
                SwitchRow::new(id(search_providers::DISABLE_EXTERNAL), "App Search")
                    .subtitle("Include results from apps in the Activities Overview")
                    .bind_inverted(&t.settings, search_providers::DISABLE_EXTERNAL),
            )
            .row(
                switch(t, tuna_search::FUZZY, "Forgiving App Search")
                    .subtitle("Find apps despite typing mistakes"),
            )
            .row(
                NavigationRow::new("open-locations", "Search Locations")
                    .subtitle("Folders that are searched by system apps")
                    .visible(t.settings.has(indexing::RECURSIVE))
                    .on_activated(|t: &mut Tuna, ev| t.open("search-locations", ev)),
            ),
    )
    .group(
        group("Search Results")
            .description("Results are shown in this order.")
            .rows(rows),
    )
}

/// The folders everybody has, as the indexer writes them.
const FOLDERS: [(&str, &str); 6] = [
    ("&DOCUMENTS", "Documents"),
    ("&DOWNLOAD", "Downloads"),
    ("&MUSIC", "Music"),
    ("&PICTURES", "Pictures"),
    ("&VIDEOS", "Videos"),
    ("&DESKTOP", "Desktop"),
];

pub fn locations(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let deep = t.settings.strings(indexing::RECURSIVE);
    let listed = |t: &mut Tuna, ev: &mut Event<'_>, key: Key, folder: &str, on: bool| {
        let mut all = t.settings.strings(key);
        all.retain(|f| f != folder);
        if on {
            all.push(folder.into());
        }
        t.set(ev, |s| s.set_strings(key, &all));
    };
    let known = FOLDERS.iter().map(|&(folder, title)| {
        SwitchRow::new(format!("index-{folder}"), title)
            .active(deep.iter().any(|f| f == folder))
            .on_toggle(move |t: &mut Tuna, on, ev| listed(t, ev, indexing::RECURSIVE, folder, on))
    });
    let home = t
        .settings
        .strings(indexing::SINGLE)
        .iter()
        .any(|f| f == "$HOME");
    let others = deep
        .iter()
        .filter(|f| !FOLDERS.iter().any(|(k, _)| k == f))
        .map(|folder| {
            let gone = folder.clone();
            ActionRow::new(format!("index-{folder}"), folder.clone()).button(
                Button::icon(
                    format!("unindex-{folder}"),
                    "edit-delete-symbolic",
                    "Remove",
                )
                .style(ButtonStyle::Flat)
                .on_press(move |t: &mut Tuna, ev| listed(t, ev, indexing::RECURSIVE, &gone, false)),
            )
        });
    page.group(
        group("Default Locations")
            .row(
                SwitchRow::new("index-home", "Home")
                    .subtitle("Subfolders must be added on their own")
                    .active(home)
                    .on_toggle(move |t: &mut Tuna, on, ev| {
                        listed(t, ev, indexing::SINGLE, "$HOME", on)
                    }),
            )
            .rows(known),
    )
    .group(group("Custom Locations").rows(others).row(
        EntryRow::new("index-add", "Add a Folder, such as /data/papers").on_apply(
            move |t: &mut Tuna, text, ev| {
                let path = Path::new(text.trim());
                if path.is_absolute() && path.is_dir() {
                    listed(t, ev, indexing::RECURSIVE, &path.to_string_lossy(), true);
                } else {
                    ev.toast("There is no such folder");
                }
            },
        ),
    ))
}

/// A sandboxed app with a camera permission, and one that isn't.
#[cfg(test)]
pub fn sample(t: &mut Tuna) {
    let app = |id: &str, name: &str, flatpak: bool| App {
        id: id.into(),
        name: name.into(),
        flatpak: flatpak.then(|| id.into()),
        notifies: true,
        icon: None,
    };
    t.apps.apps = vec![
        app("org.a.Cheese", "Cheese", true),
        app("org.b.Files", "Files", false),
    ];
    let given = |app: &str, off_at_first| Provider {
        app: app.into(),
        off_at_first,
    };
    t.apps.providers = vec![given("org.a.Cheese", true), given("org.b.Files", false)];
    let allowed = HashMap::from([("org.a.Cheese".to_owned(), vec!["yes".to_owned()])]);
    t.apps.allowed.insert(("devices", "camera"), allowed);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sandboxes_are_described() {
        let found = fixed(
            "[Context]\nshared=network;ipc;\nfilesystems=home:ro;\n[Session Bus Policy]\nca.desrt.dconf=talk\n",
        );
        let titles: Vec<_> = found.iter().map(|f| f.0).collect();
        assert_eq!(titles, ["Network", "Home", "Settings"]);
        assert_eq!(munged("org.gnome.Text_Editor"), "org-gnome-text-editor");
    }

    #[test]
    fn caches_are_cleared_without_following_links() {
        let dir = std::env::temp_dir().join(format!("tuna-cache-{}", std::process::id()));
        let (cache, kept) = (dir.join("cache"), dir.join("kept"));
        std::fs::create_dir_all(cache.join("deep")).expect("folders");
        std::fs::create_dir_all(&kept).expect("a folder");
        std::fs::write(kept.join("file"), "12345").expect("a file");
        std::fs::write(cache.join("deep/file"), "123").expect("a file");
        std::os::unix::fs::symlink(&kept, cache.join("link")).expect("a link");
        assert!(size(&cache) < 3 + 200);
        clear(&cache).expect("cleared");
        assert_eq!(size(&cache), 0);
        assert!(kept.join("file").exists());
        std::fs::remove_dir_all(dir).expect("cleaned up");
    }
}
