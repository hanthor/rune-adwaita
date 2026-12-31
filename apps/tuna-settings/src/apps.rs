//! Installed apps: what they may do, what they open, and whether they notify and give search
//! results.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::process::Command;

use adw::Build;
use adw::prelude::*;
use gio::glib;
use gio::{DesktopAppInfo, prelude::*};
use rune::{El, Pixels, SurfaceFit, el, row, text};

use crate::Tuna;
use crate::bus::{Call, PERMISSIONS};
use crate::keys::{
    app_menu, extensions, indexing, location, media, notifications, privacy, restore, screenshot,
    search_providers, tuna_search,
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
    bookmarks: Vec<(PathBuf, String)>,
}

/// An installed app that people see.
#[derive(Clone, Default)]
pub struct App {
    /// The name of its desktop file, without the ending.
    pub id: String,
    name: String,
    icon: Option<Icon>,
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
    /// Types it is offered for: id and name.
    types: Vec<(String, String)>,
    /// Whether what its sandbox allows is known.
    boxed: bool,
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

/// An app's icon. A theme without one for it may have a symbolic one, which takes the color of
/// text.
#[derive(Clone)]
enum Icon {
    Picture(Pixels),
    Symbol(String),
}

fn icon(names: &[String]) -> Option<Icon> {
    let themed = |name: &str| rune::image::themed_icon_rgba(&[name], None, 32, 2).ok()?;
    let pixels = |(w, h, rgba)| Some(Icon::Picture(Pixels::from_rgba(w, h, rgba)));
    if let Some(path) = names.first().filter(|n| n.starts_with('/')) {
        let found = rune::image::app_icon_rgba(Path::new(path), 64).ok();
        return found.or_else(|| themed("image-missing")).and_then(pixels);
    }
    for name in names {
        let symbol = format!("{}-symbolic", name.trim_end_matches("-symbolic"));
        let found = themed(name);
        if (found.is_none() || found == themed(&symbol)) && adw::icon::lookup(&symbol).is_some() {
            return Some(Icon::Symbol(symbol));
        }
        if let Some(found) = found {
            return pixels(found);
        }
    }
    themed("image-missing").and_then(pixels)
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
        if t.panel.id == "app-details" && t.apps.details.of != t.apps.open {
            look_up(t);
        }
    });
    if t.panel.id == "search-locations" {
        t.bus
            .background(bookmarks, |t, all, _| t.apps.bookmarks = all);
    }
    if t.panel.id == "default-apps" {
        refresh_openers(t);
    }
    if matches!(t.panel.id, "location" | "cameras") {
        t.bus.follow(&[PERMISSIONS]);
        look_up_permissions(t);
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
        ("gnome", "shortcuts-inhibitor"),
        "Inhibit Shortcuts",
        "Block standard keyboard shortcuts",
        &["GRANTED"],
        "DENIED",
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
];

/// Asks what the open app may do, opens and takes up.
fn look_up(t: &mut Tuna) {
    let app = t.app().cloned().unwrap_or_default();
    look_up_permissions(t);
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

fn look_up_permissions(t: &mut Tuna) {
    for (table, ..) in ASKED {
        let call = Call::new(PERMISSIONS, STORE_PATH, STORE, "Lookup").args(table);
        t.bus.call(call, move |t, answer, _| {
            // It fails when nobody has asked for this yet.
            let found = answer.ok().and_then(|a| a.try_child_value(0)?.get());
            t.apps.allowed.insert(table, found.unwrap_or_default());
        });
    }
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
            let openers = gio::AppInfo::recommended_for_type(&kind);
            let known = found.types.iter().any(|(k, _)| *k == *kind);
            if known || !openers.iter().any(|a| a.id().as_deref() == Some(&desktop)) {
                continue;
            }
            let name = match kind.strip_prefix("x-scheme-handler/") {
                Some("http") => "Web Links".into(),
                Some("https") => "Secure Web Links".into(),
                Some("mailto") => "Email Links".into(),
                Some(scheme) => format!("{scheme}:"),
                None => gio::content_type_get_description(&kind).into(),
            };
            found.types.push((kind.into(), name));
        }
        found.types.sort_by_key(|(_, name)| name.to_lowercase());
    }
    if let Some(flatpak) = &app.flatpak {
        let metadata = run(&["info", "-m", flatpak]);
        found.boxed = metadata.is_some();
        found.fixed = metadata.map(|m| fixed(&m)).unwrap_or_default();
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

    /// Opens the page of an app by its id.
    pub fn start_with_app(&mut self, id: &str) {
        self.apps.open = id.to_owned();
    }

    /// The id of the app whose page is open, or was last.
    pub fn shown_app(&self) -> &str {
        &self.apps.open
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

fn picture(app: &App, size: f32) -> Picture {
    Picture(app.icon.clone(), size)
}

/// An app's icon, this many points tall.
struct Picture(Option<Icon>, f32);

impl Widget<Tuna> for Picture {
    fn build(self: Box<Self>, b: &mut Build<'_, Tuna>) -> El {
        let empty = el().size(self.1, self.1);
        let picture = match &self.0 {
            Some(Icon::Picture(pixels)) => empty.pixels_fit(pixels, SurfaceFit::Fit),
            Some(Icon::Symbol(name)) => adw::icon::symbolic(name, self.1, b.style.fg),
            None => empty,
        };
        picture.a11y_hidden()
    }
}

fn app_row(app: &App, panel: &'static str) -> NavigationRow<Tuna> {
    let open = app.id.clone();
    NavigationRow::new(format!("app-{}", app.id), app.name.clone())
        .prefix(picture(app, 32.0))
        .on_activated(move |t: &mut Tuna, ev| t.open_app(&open, panel, ev))
}

pub fn panel(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let search = t.apps.search.to_lowercase();
    let found = t
        .apps
        .apps
        .iter()
        .filter(|a| a.name.to_lowercase().contains(&search));
    let rows: Vec<_> = found.map(|a| app_row(a, "app-details")).collect();
    let field = SearchField {
        key: "app-search",
        about: "Search apps",
        text: t.apps.search.clone(),
        change: |t, text| t.apps.search = text,
    };
    if !search.is_empty() && rows.is_empty() {
        return Page::status(
            "Apps",
            StatusPage::new("edit-find-symbolic", "No Results Found")
                .description("Try a different search"),
        )
        .top_bar(field);
    }
    page.top_bar(field)
        .group(
            PreferencesGroup::new().row(
                NavigationRow::new("open-default-apps", "Default Apps")
                    .subtitle("Set which apps open links, files, and media")
                    .on_activated(|t: &mut Tuna, ev| t.open("default-apps", ev)),
            ),
        )
        .group(
            group("Tuna Desktop")
                .row(
                    // Where windows are restored too, Multitasking has the one switch.
                    switch(t, restore::APPS, "Reopen Apps After Login")
                        .visible(!t.settings.has(restore::WINDOWS)),
                )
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
        .group(PreferencesGroup::new().rows(rows))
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
        group("Default Apps")
            .rows(kinds)
            .row(crate::tuna::store(t))
            .row(crate::tuna::agent(t)),
    )
    .group(
        group("Removable Media")
            .row(
                SwitchRow::new(id(media::NEVER), "Media Autostart")
                    .subtitle("Start apps or prompt when media is connected")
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

/// A switch for one thing a sandboxed app may do.
fn allow(
    key: String,
    table: (&'static str, &'static str),
    of: &str,
    title: &str,
    yes: &'static [&'static str],
    no: &'static str,
    now: Option<&Vec<String>>,
) -> SwitchRow<Tuna> {
    let on = now.and_then(|p| p.first()).is_none_or(|p| p != no);
    let of = of.to_owned();
    SwitchRow::new(key, title)
        .active(on)
        .on_toggle(move |t: &mut Tuna, on, _| {
            let value: Vec<String> = if on {
                yes.iter().map(ToString::to_string).collect()
            } else {
                vec![no.into()]
            };
            let args = (table.0, true, table.1, of.as_str(), &value);
            let call = Call::new(PERMISSIONS, STORE_PATH, STORE, "SetPermission").args(args);
            let of = of.clone();
            t.bus.call(call, move |t, answer, ev| match answer {
                Ok(_) => {
                    t.apps.allowed.entry(table).or_default().insert(of, value);
                }
                Err(_) => ev.toast("Couldn’t change the permission"),
            });
        })
}

/// The sandboxed apps that have asked for something, unless it is off for everything.
pub fn permitted(t: &Tuna, table: (&'static str, &'static str), on: bool) -> Vec<SwitchRow<Tuna>> {
    let Some((.., yes, no)) = ASKED.iter().find(|a| a.0 == table).copied() else {
        return Vec::new();
    };
    let asked = t.apps.allowed.get(&table);
    let row = |app: &App| {
        let flatpak = app.flatpak.as_ref()?;
        let now = asked?.get(flatpak)?;
        // Where an app may know the location, the time it last did is there too.
        if table.0 == "location" && now.len() < 2 {
            return None;
        }
        let key = format!("may-{flatpak}");
        let row = allow(key, table, flatpak, &app.name, yes, no, Some(now));
        let row = row.prefix(picture(app, 32.0));
        // Off for everything is off for each.
        Some(if on {
            row
        } else {
            row.active(false).enabled(false)
        })
    };
    t.apps.apps.iter().filter_map(row).collect()
}

/// Apps that nobody expects to be limited.
const PART_OF_GNOME: [&str; 6] = [
    "org.gnome.Settings",
    "org.gnome.Nautilus",
    "org.gnome.DiskUtility",
    "org.gnome.Tour",
    "org.gnome.baobab",
    "org.gnome.Yelp",
];

/// Says that an app isn't limited.
struct NotSandboxed;

impl Widget<Tuna> for NotSandboxed {
    fn build(self: Box<Self>, b: &mut Build<'_, Tuna>) -> El {
        let s = b.style;
        let words = text("App is not sandboxed").font(s.heading());
        let about = crate::art::info(
            "app-sandbox",
            "App settings cannot be fully enforced for apps which are not sandboxed. These apps \
             may use permissions which are not shown.",
        );
        let about = Box::new(about).build(b);
        row()
            .key("app-not-sandboxed")
            .role("status")
            .w_full()
            .h(42.0)
            .center()
            .fill(s.banner_bg())
            .child(words)
            .child(about.pin(None, Some(4.0), Some(3.0), None))
    }
}

/// An app's icon and name, with what can be done.
struct Head {
    icon: Option<Icon>,
    name: String,
    buttons: Vec<Button<Tuna>>,
}

impl Widget<Tuna> for Head {
    fn build(self: Box<Self>, b: &mut Build<'_, Tuna>) -> El {
        let s = b.style;
        let name = text(self.name).font(s.title_1()).wrap();
        let mut buttons = row().gap(18.0).mt(13.0).mb(12.0).center();
        for button in self.buttons {
            buttons = buttons.child(Box::new(button).build(b));
        }
        rune::col()
            .w_full()
            .items_center()
            .gap(6.0)
            .child(Box::new(Picture(self.icon, 96.0)).build(b))
            .child(name.align(rune::Align::Center))
            .child(buttons)
    }
}

fn count(n: usize, one: &str) -> String {
    match n {
        1 => format!("1 {one}"),
        n => format!("{n} {one}s"),
    }
}

pub fn app(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let Some(app) = t.app() else {
        return page.group(PreferencesGroup::new().description("This app isn’t installed."));
    };
    let launch = app.id.clone();
    let launch = Button::new("app-launch", "Open")
        .style(ButtonStyle::Suggested)
        .pill()
        .min_width(147.0)
        .on_press(move |_: &mut Tuna, ev| {
            let info = DesktopAppInfo::new(&format!("{launch}.desktop"));
            let launched =
                info.is_some_and(|i| i.launch(&[], None::<&gio::AppLaunchContext>).is_ok());
            if !launched {
                ev.toast("Couldn’t open the app");
            }
        });
    let mut buttons = vec![launch];
    if t.apps.apps.iter().any(|a| a.id == "org.gnome.Software") {
        let id = format!("--details={}", app.flatpak.as_ref().unwrap_or(&app.id));
        buttons.push(
            Button::new("app-store", "App Details")
                .pill()
                .min_width(147.0)
                .on_press(move |t: &mut Tuna, _| {
                    t.bus.run(vec!["gnome-software".into(), id.clone()]);
                }),
        );
    }
    let head = PreferencesGroup::new().widget(Head {
        icon: app.icon.clone(),
        name: app.name.clone(),
        buttons,
    });
    let mut can = group("Permissions");
    if let Some(row) = provider_switch(t, &app.id, "Search") {
        can = can.row(row.subtitle("Receive system searches and send results"));
    }
    let enable = app_key(&app.id, "enable");
    let known = t
        .settings
        .strings(notifications::CHILDREN)
        .contains(&munged(&app.id));
    if t.settings.has(enable) && (app.flatpak.is_some() || app.notifies || known) {
        can = can.row(
            SwitchRow::new("app-notifies", "Notifications")
                .subtitle("Show system notifications")
                .bind(&t.settings, enable),
        );
    }
    let s = &t.settings;
    // Off for every app.
    let off = |what: &str| match what {
        "speakers" => s.bool(privacy::NO_SOUND),
        "camera" => s.bool(privacy::NO_CAMERA),
        "microphone" => s.bool(privacy::NO_MICROPHONE),
        "location" => s.has(location::ENABLED) && !s.bool(location::ENABLED),
        _ => false,
    };
    if let Some(flatpak) = &app.flatpak {
        for (table, title, about, yes, no) in ASKED {
            let shortcuts = table.1 == "shortcuts-inhibitor";
            // The shell files this one under the desktop file's name.
            let of = match shortcuts {
                true => format!("{}.desktop", app.id),
                false => flatpak.clone(),
            };
            let now = t.apps.allowed.get(&table).and_then(|all| all.get(&of));
            // Others haven't asked. Running in the background needs no asking.
            if now.is_none() && table.0 != "background" {
                continue;
            }
            let key = format!("may-{}", table.1);
            can = if off(table.1) {
                can.row(ActionRow::new(key, title).subtitle(about).value("Disabled"))
            } else {
                can.row(allow(key, table, &of, title, yes, no, now).subtitle(about))
            };
        }
    }
    let details = &t.apps.details;
    let mut page = page.title(app.name.clone()).group(head).group(can);
    let known = details.of == app.id;
    if known && !details.boxed && !PART_OF_GNOME.contains(&app.id.as_str()) {
        page = page.top_bar(NotSandboxed);
    }
    let go = |id: &'static str, title: &str, about: &str, value: String| {
        NavigationRow::new(format!("open-{id}"), title)
            .subtitle(about)
            .value(value)
            .on_activated(move |t: &mut Tuna, ev| t.open(id, ev))
    };
    if !details.fixed.is_empty() {
        page = page.group(PreferencesGroup::new().row(go(
            "app-fixed",
            "Required Permissions",
            "System permissions that the app requires",
            count(details.fixed.len(), "permission"),
        )));
    }
    let mut general = Vec::new();
    if !details.types.is_empty() {
        general.push(go(
            "app-types",
            "Files & Links",
            "File and link types that are opened by the app",
            count(details.types.len(), "type"),
        ));
    }
    if let Some(sizes) = details.sizes {
        general.push(go(
            "app-storage",
            "Storage",
            "Disk space being used",
            bytes(sizes.iter().sum()),
        ));
    }
    if general.is_empty() {
        page
    } else {
        page.group(group("General").rows(general))
    }
}

/// What the open app's sandbox always allows.
pub fn required(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let name = t.app_name(&t.apps.open);
    let rows = t.apps.details.fixed.iter().map(|(title, about)| {
        ActionRow::new(format!("fixed-{title}"), *title)
            .subtitle(*about)
            .property()
    });
    page.description(format!(
        "{name} requires access to the following system resources. To stop this access, the app \
         must be removed."
    ))
    .group(PreferencesGroup::new().rows(rows))
}

/// What the open app is offered for.
pub fn types(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let name = t.app_name(&t.apps.open);
    let row = |(kind, name): &(String, String)| {
        let forget = kind.clone();
        ActionRow::new(format!("type-{kind}"), name.clone()).button(
            Button::icon(format!("forget-{kind}"), "edit-delete-symbolic", "Remove").on_press(
                move |t: &mut Tuna, _| {
                    let (kind, id) = (forget.clone(), format!("{}.desktop", t.apps.open));
                    t.bus.background(
                        move || {
                            DesktopAppInfo::new(&id)
                                .is_some_and(|i| i.remove_supports_type(&kind).is_ok())
                        },
                        |t, _, _| look_up(t),
                    );
                },
            ),
        )
    };
    let all = t.apps.details.types.iter();
    let (links, files): (Vec<_>, Vec<_>) =
        all.partition(|(kind, _)| kind.starts_with("x-scheme-handler/"));
    let mut page = page.description(format!(
        "{name} is used to open the following types of files and links"
    ));
    for (title, all) in [("File Types", files), ("Link Types", links)] {
        if !all.is_empty() {
            page = page.group(group(title).rows(all.into_iter().map(row)));
        }
    }
    page.group(
        PreferencesGroup::new().row(
            ButtonRow::new("types-reset", "Reset")
                .destructive()
                .on_activated(|t: &mut Tuna, _| {
                    let id = format!("{}.desktop", t.apps.open);
                    let reset = move || {
                        let info = DesktopAppInfo::new(&id);
                        let kinds = info.map(|i| i.supported_types()).unwrap_or_default();
                        for kind in kinds {
                            gio::AppInfo::reset_type_associations(&kind);
                        }
                    };
                    t.bus.background(reset, |t, (), _| look_up(t));
                }),
        ),
    )
}

/// What the open app takes up.
pub fn storage(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let [app_size, data, cache] = t.apps.details.sizes.unwrap_or_default();
    let flatpak = t.app().and_then(|a| a.flatpak.clone());
    let row = |name: &str, n| {
        ActionRow::new(format!("size-{name}"), name)
            .subtitle(bytes(n))
            .property()
    };
    page.group(
        PreferencesGroup::new()
            .row(row("App", app_size))
            .row(row("Data", data))
            .row(row("Cache", cache))
            .row(row("Total", app_size + data + cache)),
    )
    .group(
        PreferencesGroup::new().row(
            ButtonRow::new("clear-cache", "Clear Cache")
                .enabled(cache > 0 && !t.apps.clearing && flatpak.is_some())
                .on_activated(move |t: &mut Tuna, _| {
                    let Some(flatpak) = &flatpak else {
                        return;
                    };
                    t.apps.clearing = true;
                    let dir = sandbox(flatpak).join("cache");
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
    )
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
                "Show Banners",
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
    let last = all.len().saturating_sub(1);
    let rows = all.iter().enumerate().filter_map(|(i, app)| {
        let row = provider_switch(t, &app.id, &app.name)?;
        let ids = &ids;
        let to = |to: usize| {
            let mut ids = ids.clone();
            ids.swap(i, to);
            move |t: &mut Tuna, ev: &mut Event<'_>| {
                t.set(ev, |s| s.set_strings(search_providers::ORDER, &ids))
            }
        };
        let mut menu = Menu::new();
        if i > 0 {
            menu = menu.item("Move Up", to(i - 1));
        }
        if i < last {
            menu = menu.item("Move Down", to(i + 1));
        }
        let more = MenuButton::icon(
            format!("more-{}", app.id),
            "view-more-symbolic",
            "View More",
            menu,
        );
        let start = hbox(6.0)
            .child(crate::art::Handle)
            .child(picture(app, 32.0));
        let line = adw::vbox(0.0)
            .margin(0.0, 12.0)
            .child(Separator::vertical());
        Some(row.prefix(start).after(line).after(more))
    });
    let rows: Vec<_> = rows.collect();
    let results =
        group("Search Results").description("Results are displayed according to the list order");
    page.group(
        PreferencesGroup::new()
            .row(
                SwitchRow::new(id(search_providers::DISABLE_EXTERNAL), "App Search")
                    .subtitle("Include app-provided search results")
                    .bind_inverted(&t.settings, search_providers::DISABLE_EXTERNAL),
            )
            .row(
                NavigationRow::new("open-locations", "Search Locations")
                    .subtitle("Filesystem locations which are searched by system apps")
                    .visible(t.settings.has(indexing::RECURSIVE))
                    .on_activated(|t: &mut Tuna, ev| t.open("search-locations", ev)),
            )
            .row(
                switch(t, tuna_search::FUZZY, "Forgiving App Search")
                    .subtitle("Find apps despite typing mistakes"),
            ),
    )
    .group(if rows.is_empty() {
        results.row(crate::art::placeholder("no-providers", "No Apps Found"))
    } else {
        results.rows(rows)
    })
}

/// The folders everybody has, as the indexer writes them.
const FOLDERS: [(&str, glib::UserDirectory); 5] = [
    ("&DOCUMENTS", glib::UserDirectory::Documents),
    ("&DOWNLOAD", glib::UserDirectory::Downloads),
    ("&MUSIC", glib::UserDirectory::Music),
    ("&PICTURES", glib::UserDirectory::Pictures),
    ("&VIDEOS", glib::UserDirectory::Videos),
];

/// Where a folder the indexer names is.
fn folder(name: &str) -> PathBuf {
    let known = FOLDERS.iter().find(|f| f.0 == name).map(|f| f.1);
    match (name, known) {
        ("$HOME", _) => glib::home_dir(),
        ("&DESKTOP", _) => glib::user_special_dir(glib::UserDirectory::Desktop).unwrap_or_default(),
        (_, Some(known)) => glib::user_special_dir(known).unwrap_or_default(),
        _ => PathBuf::from(name),
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map_or_else(|| "/".into(), |n| n.to_string_lossy().into_owned())
}

/// Adds a folder to those searched, or removes it.
fn index(t: &mut Tuna, ev: &mut Event<'_>, key: Key, folder: &str, on: bool) {
    let mut all = t.settings.strings(key);
    all.retain(|f| f != folder);
    if on {
        all.push(folder.into());
    }
    t.set(ev, |s| s.set_strings(key, &all));
}

pub fn locations(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let (deep, single) = (
        t.settings.strings(indexing::RECURSIVE),
        t.settings.strings(indexing::SINGLE),
    );
    let on = |name: &str| deep.iter().chain(&single).any(|f| f == name);
    let shallow: Vec<String> = t
        .settings
        .default_value(indexing::SINGLE)
        .and_then(|v| v.get())
        .unwrap_or_default();
    let place = |name: String, title: String| {
        let key = if single.contains(&name) || shallow.contains(&name) {
            indexing::SINGLE
        } else {
            indexing::RECURSIVE
        };
        let row = SwitchRow::new(format!("index-{name}"), title).active(on(&name));
        let row = if key == indexing::SINGLE {
            row.subtitle("Subfolders must be manually added for this location")
        } else {
            row
        };
        row.on_toggle(move |t: &mut Tuna, on, ev| index(t, ev, key, &name, on))
    };
    let home = glib::home_dir();
    let mut known: Vec<_> = FOLDERS
        .iter()
        .map(|(name, _)| (*name, folder(name)))
        .filter(|(_, path)| *path != home && !path.as_os_str().is_empty())
        .map(|(name, path)| (name, file_name(&path)))
        .collect();
    known.sort_by(|a, b| a.1.cmp(&b.1));
    let marked: Vec<_> = t
        .apps
        .bookmarks
        .iter()
        .filter(|(path, _)| *path != home && !FOLDERS.iter().any(|f| folder(f.0) == *path))
        .collect();
    let others = deep
        .iter()
        .map(|f| (f, indexing::RECURSIVE))
        .chain(single.iter().map(|f| (f, indexing::SINGLE)))
        .filter(|(f, _)| *f != "$HOME" && !FOLDERS.iter().any(|(k, _)| k == f))
        .filter(|(f, _)| !marked.iter().any(|(path, _)| *path == folder(f)));
    let others = others.map(|(name, key)| {
        let (path, gone) = (folder(name), name.clone());
        let there = path.is_dir();
        let row = ActionRow::new(format!("index-{name}"), file_name(&path));
        let row = match (there, key == indexing::SINGLE) {
            (false, _) => row.subtitle("Location not found"),
            (_, true) => row.subtitle("Subfolders must be manually added for this location"),
            _ => row,
        };
        let flat = |id: &str, icon: &str, about: &str| {
            Button::icon(format!("{id}-{name}"), icon, about).style(ButtonStyle::Flat)
        };
        row.button(
            flat("open", "folder-open-symbolic", "Open Folder").on_press(
                move |_: &mut Tuna, ev| {
                    let uri = gio::File::for_path(&path).uri();
                    let none = None::<&gio::AppLaunchContext>;
                    if gio::AppInfo::launch_default_for_uri(&uri, none).is_err() {
                        ev.toast("Couldn’t open the folder");
                    }
                },
            ),
        )
        .button(
            flat("unindex", "edit-delete-symbolic", "Remove Folder")
                .on_press(move |t: &mut Tuna, ev| index(t, ev, key, &gone, false)),
        )
    });
    page.description("Filesystem locations which are searched by system apps, such as Files")
        .group(
            group("Default Locations")
                .row(place("$HOME".into(), "Home".into()))
                .rows(
                    known
                        .into_iter()
                        .map(|(name, title)| place(name.into(), title)),
                ),
        )
        .group(
            group("Bookmarked Locations").rows(
                marked
                    .iter()
                    .map(|(path, title)| place(path.to_string_lossy().into(), title.clone())),
            ),
        )
        .group(
            group("Custom Locations").rows(others).row(
                ButtonRow::new("index-add", "Add Location")
                    .icon("list-add-symbolic")
                    .on_activated(|_: &mut Tuna, ev| {
                        ev.open_folder("Select Location", |t: &mut Tuna, path, ev| {
                            let path = path.to_string_lossy();
                            index(t, ev, indexing::RECURSIVE, &path, true);
                        });
                    }),
            ),
        )
}

/// The folders bookmarked in Files: where they are, and what they are called.
fn bookmarks() -> Vec<(PathBuf, String)> {
    let file = glib::user_config_dir().join("gtk-3.0/bookmarks");
    let text = std::fs::read_to_string(file).unwrap_or_default();
    let one = |line: &str| {
        let (uri, name) = line.split_once(' ').unwrap_or((line, ""));
        let path = gio::File::for_uri(uri).path()?;
        let name = if name.is_empty() {
            file_name(&path)
        } else {
            name.to_owned()
        };
        Some((path, name))
    };
    let mut all: Vec<_> = text.lines().filter_map(one).collect();
    all.sort_by(|a, b| a.1.cmp(&b.1));
    all
}

/// A field to search a list with, over it.
pub struct SearchField {
    pub key: &'static str,
    pub about: &'static str,
    pub text: String,
    pub change: fn(&mut Tuna, String),
}

impl Widget<Tuna> for SearchField {
    fn build(self: Box<Self>, b: &mut Build<'_, Tuna>) -> El {
        let change = self.change;
        let entry = Entry::new(self.key, self.about, self.text)
            .placeholder(self.about)
            .icon("edit-find-symbolic")
            .on_change(move |t: &mut Tuna, text, _| change(t, text));
        let field = Box::new(Clamp::new(entry).max_width(401.0)).build(b);
        rune::col().w_full().pb(6.0).child(field)
    }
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
