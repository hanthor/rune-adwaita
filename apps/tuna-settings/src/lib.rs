//! Settings for Tuna Desktop, made with rune-adwaita.
//!
//! `tuna-settings [PANEL]` opens a panel, e.g. `tuna-settings dock`.

mod about;
mod access;
mod agent;
mod appearance;
mod apps;
mod art;
mod battery;
mod bluetooth;
mod bus;
mod color;
mod disk;
mod displays;
mod drives;
mod encryption;
mod hardware;
mod input;
mod insta360;
mod ipp;
mod keys;
mod mouse;
mod network;
mod online;
mod overlays;
mod panels;
mod passkeys;
mod picker;
mod printers;
mod privacy;
mod proxy;
mod read_aloud;
mod remote;
mod sharing;
mod sound;
mod system;
mod tablet;
mod tuna;
mod typing;
mod users;
mod wallpaper;
mod webcam;
mod wellbeing;
mod words;
mod wwan;

use std::collections::HashMap;

use adw::prelude::*;
use adw::{Accent, Preferences};
use rune::edit::{Key as Pressed, KeyEvent};

use bus::Bus;
use panels::{Panel, SECTIONS};

/// The app.
pub struct Tuna {
    settings: Settings,
    /// What extensions bring.
    overlays: overlays::Overlays,
    bus: Bus,
    panel: &'static Panel,
    /// Whether the app was started for this panel, and not for the one that was open last.
    asked: bool,
    /// The devices that point.
    input: input::Devices,
    /// The view that is open where a panel has several.
    tabs: HashMap<&'static str, String>,
    bluetooth: bluetooth::State,
    apps: apps::State,
    displays: displays::State,
    mouse: mouse::State,
    network: network::State,
    online: online::State,
    power: battery::State,
    printers: printers::State,
    sharing: sharing::State,
    sound: sound::State,
    system: system::State,
    tuna: tuna::State,
    read_aloud: read_aloud::State,
    hardware: hardware::State,
    remote: remote::State,
    tablet: tablet::State,
    wwan: wwan::State,
    typing: typing::State,
    users: users::State,
    passkeys: passkeys::State,
    wallpaper: wallpaper::State,
    webcam: webcam::State,
    wellbeing: wellbeing::State,
    color: color::State,
    encryption: encryption::State,
    drives: drives::State,
    /// The open list to pick from, over any other dialog.
    picker: Option<picker::Picker>,
    /// What to delete, once it is confirmed.
    clearing: Option<privacy::Clear>,
    /// The window of the main menu that is open.
    window: Option<Shown>,
    /// The size of text being tried out.
    text_size: Option<f64>,
}

/// What the main menu shows.
#[derive(Clone, Copy, PartialEq)]
enum Shown {
    Shortcuts,
    About,
}

impl Tuna {
    fn new(settings: Settings, bus: Bus, panel: Option<&str>) -> Self {
        let asked = panel.and_then(panels::find);
        Self {
            settings,
            overlays: overlays::Overlays::default(),
            bus,
            panel: asked.unwrap_or(&SECTIONS[1][0]),
            asked: asked.is_some(),
            input: input::Devices::plugged_in(),
            tabs: HashMap::new(),
            bluetooth: bluetooth::State::default(),
            apps: apps::State::default(),
            displays: displays::State::default(),
            mouse: mouse::State::default(),
            network: network::State::default(),
            online: online::State::default(),
            power: battery::State::default(),
            printers: printers::State::default(),
            sharing: sharing::State::default(),
            sound: sound::State::default(),
            system: system::State::default(),
            tuna: tuna::State::default(),
            read_aloud: read_aloud::State::default(),
            hardware: hardware::State::default(),
            remote: remote::State::default(),
            tablet: tablet::State::default(),
            wwan: wwan::State::default(),
            typing: typing::State::default(),
            users: users::State::default(),
            passkeys: passkeys::State::default(),
            wallpaper: wallpaper::State::default(),
            webcam: webcam::State::default(),
            wellbeing: wellbeing::State::default(),
            color: color::State::default(),
            encryption: encryption::State::default(),
            drives: drives::State::default(),
            picker: None,
            clearing: None,
            window: None,
            text_size: None,
        }
    }

    /// Whether this is Tuna Desktop, which has more to set than GNOME.
    fn is_tuna(&self) -> bool {
        self.settings.has(keys::tuna_wm::LAYOUT)
    }

    /// Gives a page with several views a switcher, and tells which one is open.
    fn views(
        &self,
        page: Page<Self>,
        of: &'static str,
        views: impl IntoIterator<Item = View>,
    ) -> (Page<Self>, String) {
        let views: Vec<_> = views.into_iter().collect();
        let first = views.first().map(|v| v.id.clone()).unwrap_or_default();
        let open = self
            .tabs
            .get(of)
            .filter(|o| views.iter().any(|v| v.id == **o));
        let open = open.cloned().unwrap_or(first);
        if views.len() < 2 {
            return (page, open);
        }
        let switcher =
            ViewSwitcher::new(views, open.clone()).on_select(move |t: &mut Self, id, _| {
                t.tabs.insert(of, id);
            });
        (page.title_widget(switcher), open)
    }

    fn open(&mut self, id: &str, ev: &mut Event<'_>) {
        if let Some(panel) = panels::find(id) {
            self.leave();
            self.panel = panel;
            self.enter();
            ev.show_content(true);
        }
    }

    /// Opens a part of the panel: `app-details` takes the app's id, and `shortcut-section` the
    /// section's name.
    fn start_at(&mut self, what: Option<String>) {
        match (what, self.panel.id) {
            (Some(section), "shortcut-section") => self.typing.start_with(section),
            (Some(app), _) => self.start_with_app(&app),
            (None, _) => {}
        }
    }

    /// The panel to come back to and, as on the command line, what it is about. Pages about
    /// something that has no lasting name, such as a printer, give the panel they are inside.
    fn place(&self) -> (&'static Panel, &str) {
        let mut panel = self.panel;
        loop {
            let about = match panel.id {
                "app-details" | "app-fixed" | "app-types" | "app-storage" | "app-notifications" => {
                    Some(self.shown_app())
                }
                "shortcut-section" => Some(self.typing.section()),
                "online-account" | "printer" | "add-printer" | "user" | "display-settings" => None,
                _ => return (panel, ""),
            };
            if let Some(about) = about.filter(|a| !a.is_empty() && !a.contains('\n')) {
                return (panel, about);
            }
            match panel.parent.and_then(panels::find) {
                Some(parent) => panel = parent,
                None => return (panel, ""),
            }
        }
    }

    /// Starts what a panel only needs while it is open.
    fn enter(&mut self) {
        use bus::*;
        // The sidebar only has what there is hardware for.
        self.bus.follow(&[NETWORK, MODEMS]);
        match self.panel.id {
            "wifi" | "wifi-saved" | "network" => {
                self.bus.follow(&[NETWORK, RFKILL]);
                network::scan(self);
            }
            "bluetooth" => {
                self.bus.follow(&[BLUEZ, RFKILL]);
                bluetooth::scan(self, true);
            }
            "applications" | "default-apps" | "app-details" | "notifications"
            | "search-locations" | "app-notifications" | "search" => apps::enter(self),
            "extensions" => tuna::enter(self),
            "read-aloud" => read_aloud::enter(self),
            "wwan" => self.bus.follow(&[MODEMS, NETWORK, RFKILL]),
            "thunderbolt" => self.bus.follow(&[BOLT]),
            "device-security" => {
                self.bus.follow(&[FWUPD]);
                hardware::enter(self);
            }
            "remote-desktop" => {
                self.bus.follow(&[HOSTNAME]);
                remote::enter(self);
            }
            "encryption" => encryption::enter(self),
            "drives" => drives::enter(self),
            "tablet" => {
                self.bus.follow(&[DISPLAYS]);
                tablet::enter(self);
            }
            "blur-apps" | "app-access" | "window-rules" => apps::enter(self),
            "dock-behavior" => self.bus.follow(&[DISPLAYS]),
            "sound" | "volume-levels" | "sound-menu" => sound::enter(self),
            "display" | "night-light" => self.bus.follow(&[DISPLAYS, NIGHT_LIGHT]),
            "power" => battery::enter(self),
            "mouse" => self.input = input::Devices::plugged_in(),
            "privacy" => self.bus.follow(&[BOLT, PROBLEMS]),
            "screen-lock" => self.bus.follow(&[USB_PROTECTION, DISPLAYS]),
            "location" | "cameras" => apps::enter(self),
            "region" => {
                self.bus.follow(&[LOCALE, ACCOUNTS]);
                system::refresh(self);
            }
            "online-accounts" | "online-account" => self.bus.follow(&[GOA]),
            "sharing" | "file-sharing" | "media-sharing" => {
                self.bus.follow(&[SHARING, HOSTNAME]);
                sharing::enter(self);
            }
            "color" => self.bus.follow(&[COLORD]),
            "printers" | "printer" => printers::enter(self),
            "add-printer" => printers::look(self),
            "keyboard" | "shortcuts" | "shortcut-section" => typing::enter(self),
            "appearance" => wallpaper::enter(self),
            "wellbeing" => wellbeing::enter(self),
            "webcam" => webcam::enter(self),
            "datetime" => {
                self.bus.follow(&[TIMEDATE]);
                system::enter_time(self);
            }
            "users" | "user" => {
                self.bus.follow(&[ACCOUNTS]);
                system::refresh(self);
                passkeys::enter(self);
            }
            "about" => {
                self.bus.follow(&[HOSTNAME]);
                system::enter_about(self);
            }
            "system" | "secure-shell" => {
                self.bus.follow(&[HOSTNAME]);
                system::refresh(self);
            }
            _ => {}
        }
    }

    fn leave(&mut self) {
        if self.panel.id == "bluetooth" {
            bluetooth::scan(self, false);
        }
        printers::leave(self);
        sound::leave(self);
        read_aloud::leave(self);
        webcam::leave(self);
        encryption::leave(self);
        passkeys::leave(self);
    }

    /// Changes a setting, and says so if it couldn't.
    fn set(&mut self, ev: &mut Event<'_>, f: impl FnOnce(&Settings) -> bool) {
        if !f(&self.settings) {
            ev.toast("Couldn’t save this setting");
        }
    }

    /// Asks GNOME Settings to sign in to a service.
    fn connect_account(&mut self, provider: &str, ev: &mut Event<'_>) {
        self.gnome(&["online-accounts", "add", provider], ev);
    }

    fn open_gnome(&mut self, panel: &str, ev: &mut Event<'_>) {
        self.gnome(&[panel], ev);
    }

    fn gnome(&mut self, args: &[&str], ev: &mut Event<'_>) {
        let started = std::process::Command::new("gnome-control-center")
            .args(args)
            // GNOME Settings only starts in a desktop it knows.
            .env("XDG_CURRENT_DESKTOP", "GNOME")
            .spawn();
        match started {
            Ok(mut child) => {
                // Collected when it ends, so that it doesn't linger.
                std::thread::spawn(move || child.wait());
            }
            Err(_) => ev.toast("GNOME Settings isn’t installed"),
        }
    }

    /// What was opened from the main menu.
    fn window(&self) -> Option<adw::Dialog<Self>> {
        let close = |t: &mut Self, _: &mut Event<'_>| t.window = None;
        Some(match self.window? {
            Shown::Shortcuts => ShortcutsDialog::new()
                .section(
                    "General",
                    [("Search", "<Control>f"), ("Quit", "<Control>q")],
                )
                .on_close(close)
                .into(),
            Shown::About => AboutDialog::new(
                "Settings",
                "org.gnome.Settings-symbolic",
                "Tuna Desktop",
                env!("CARGO_PKG_VERSION"),
            )
            .comments("The settings of Tuna Desktop, after those of GNOME")
            .link("Website", env!("CARGO_PKG_REPOSITORY"))
            .license("GNU General Public License, version 3 or later")
            .on_close(close)
            .into(),
        })
    }

    /// Whether there is anything for a panel to be about.
    fn has(&self, panel: &str) -> bool {
        let there = match panel {
            "wifi" => network::has_wifi(self),
            "wwan" => wwan::has_modem(self),
            "tablet" => self.input.tablet,
            _ => true,
        };
        there && overlays::shown(self, panel)
    }

    fn page(&self, panel: &'static Panel) -> Page<Self> {
        overlays::page(self, panel)
    }

    /// What a panel is called, and its icon in the sidebar.
    fn look(&self, panel: &'static Panel) -> (&str, &str) {
        overlays::look(self, panel)
    }

    /// What the sidebar shows for `query`: the panels GNOME Settings would, those with it early
    /// in their name first, and then Tuna Desktop's own pages and settings.
    fn matches(&self, query: &str) -> (Vec<SidebarItem>, Vec<SidebarItem>) {
        let query = query.trim().to_lowercase();
        let words: Vec<_> = query.split_whitespace().collect();
        let (mut titles, mut own) = (Vec::new(), Vec::new());
        let panels: Vec<_> = panels::all().collect();
        let panels = panels.into_iter();
        let page_of = |title: &str| {
            let mut own = panels
                .clone()
                .filter(|p| panels::TUNA.contains(&p.id) || overlays::brought(self, p));
            own.any(|p| self.look(p).0 == title)
        };
        let there = |p: &&'static Panel| self.has(p.id) && self.has(panels::root(p).id);
        for panel in panels.clone().filter(there) {
            let (name, _) = self.look(panel);
            let icon = self.look(panels::root(panel)).1;
            let title = name.to_lowercase();
            if let Some((_, about, others)) = words::WORDS.iter().find(|w| w.0 == panel.id) {
                let low = about.to_lowercase();
                let found = words.iter().all(|w| {
                    title.contains(w)
                        || low.contains(w)
                        || others.split(';').any(|k| k.starts_with(w))
                });
                if found {
                    let item = SidebarItem::new(panel.id, name)
                        .icon(panels::own_icon(panel).unwrap_or(icon))
                        .subtitle(*about);
                    titles.push((title.find(&query).unwrap_or(usize::MAX), item));
                }
            }
            let brought = overlays::brought(self, panel);
            let tunas = brought || panels::TUNA.contains(&panel.id);
            let rows = self.page(panel).index();
            let shown =
                |key: &str| tunas || key.starts_with("org.tuna.") || key.starts_with(overlays::ROW);
            let rows: Vec<_> = rows
                .into_iter()
                // Rows that lead to a page are listed as that page.
                .filter(|(_, row)| row.visible && shown(&row.key) && !page_of(&row.title))
                .collect();
            if (brought || tunas && !rows.is_empty()) && words.iter().all(|w| title.contains(w)) {
                own.push(SidebarItem::new(panel.id, name).icon(icon));
            }
            for (group, row) in rows {
                let text = [&row.title, group.as_deref().unwrap_or(""), name].join(" ");
                let (text, own_name) = (text.to_lowercase(), row.title.to_lowercase());
                // At least one word is about the setting itself, not only where it is.
                let found = words.iter().all(|w| text.contains(w));
                if found && words.iter().any(|w| own_name.contains(w)) {
                    let id = format!("{}#{}", panel.id, row.key);
                    own.push(SidebarItem::new(id, row.title).subtitle(name).icon(icon));
                }
            }
        }
        titles.sort_by_key(|t| t.0);
        (titles.into_iter().map(|t| t.1).collect(), own)
    }
}

impl App for Tuna {
    fn view(&self, cx: &ViewCx) -> Window<Self> {
        let menu = Menu::new()
            .item("Keyboard Shortcuts", |t: &mut Self, _| {
                t.window = Some(Shown::Shortcuts);
            })
            .item("Help", |_, ev| {
                let none = None::<&gio::AppLaunchContext>;
                if gio::AppInfo::launch_default_for_uri("help:gnome-help/prefs", none).is_err() {
                    ev.toast("The help isn’t installed");
                }
            })
            .item("About Settings", |t: &mut Self, _| {
                t.window = Some(Shown::About)
            });
        let sidebar = Sidebar::new("Settings")
            .header_end(MenuButton::icon(
                "main-menu",
                "open-menu-symbolic",
                "Main Menu",
                menu,
            ))
            .row_height(43.0)
            .searchable()
            .selected(panels::root(self.panel).id)
            .on_select(|t: &mut Tuna, id, ev| {
                t.open(id.split('#').next().unwrap_or_default(), ev);
            });
        let sidebar = if cx.search.trim().is_empty() {
            let sections = overlays::sections(self);
            sections.into_iter().fold(sidebar, |sidebar, section| {
                let own = section.into_iter().filter(|p| self.has(p.id));
                sidebar.section(own.map(|p| {
                    let (title, icon) = self.look(p);
                    SidebarItem::new(p.id, title).icon(icon)
                }))
            })
        } else {
            let (panels, own) = self.matches(&cx.search);
            sidebar.section(panels).section(own)
        };
        let page = self.page(self.panel);
        let page = match self.panel.parent {
            Some(parent) => page.back(move |t: &mut Tuna, ev| t.open(parent, ev)),
            None => page,
        };
        Window::new(page)
            .sidebar(sidebar)
            .dialog(bluetooth::dialog(self))
            .dialog(network::dialog(self))
            .dialog(wwan::dialog(self))
            .dialog(users::dialog(self))
            .dialog(passkeys::dialog(self))
            .dialog(system::dialog(self))
            .dialog(remote::dialog(self))
            .dialog(hardware::dialog(self))
            .dialog(sound::dialog(self))
            .dialog(typing::dialog(self))
            .dialog(access::dialog(self))
            .dialog(encryption::dialog(self))
            .dialog(picker::dialog(self))
            .dialog(self.window())
            .alert(
                bluetooth::question(self)
                    .or_else(|| network::question(self))
                    .or_else(|| users::question(self))
                    .or_else(|| passkeys::question(self))
                    .or_else(|| system::question(self))
                    .or_else(|| online::question(self))
                    .or_else(|| printers::question(self))
                    .or_else(|| privacy::question(self))
                    .or_else(|| typing::question(self))
                    .or_else(|| tuna::question(self)),
            )
    }

    fn preferences(&self, system: Preferences) -> Preferences {
        // Read directly, so that the app follows its own switches without the desktop's help.
        let s = &self.settings;
        let accent = Accent::from_nick(&s.string(keys::interface::ACCENT));
        Preferences {
            dark: match s.string(keys::interface::COLOR_SCHEME).as_str() {
                "" => system.dark,
                scheme => scheme == "prefer-dark",
            },
            accent: accent.map_or(system.accent, Accent::color),
            ..system
        }
    }

    fn key(&mut self, key: &KeyEvent, ev: &mut Event<'_>) -> bool {
        if typing::key(self, key, ev) {
            return true;
        }
        match (&key.key, self.panel.parent) {
            (Pressed::Command('f'), _) => ev.set_searching(true),
            (Pressed::Command('q' | 'w'), _) => ev.close(),
            (Pressed::Escape, Some(parent)) => self.open(parent, ev),
            _ => return false,
        }
        true
    }

    fn poll(&mut self) -> bool {
        self.settings.pump();
        false
    }

    /// Only which page is open. Nothing that was typed is kept: it could be a password.
    fn save(&self) -> String {
        let (panel, about) = self.place();
        format!("{}\n{about}", panel.id)
    }

    fn restore(&mut self, state: &str, why: Restored) {
        let (panel, about) = state.split_once('\n').unwrap_or((state, ""));
        let panel = panels::find(panel).filter(|p| self.has(panels::root(p).id));
        if let Some(panel) = panel.filter(|_| why.was_open() && !self.asked) {
            self.leave();
            self.panel = panel;
            self.start_at(Some(about.to_owned()).filter(|a| !a.is_empty()));
            self.enter();
        }
    }

    fn closing(&mut self) {
        self.leave();
        self.settings.sync();
    }

    /// As GNOME Settings does: the window that is open turns to the panel asked for.
    fn started_again(&mut self, args: &[String], ev: &mut Event<'_>) {
        let mut args = args.iter();
        if let Some(panel) = args.next().and_then(|id| panels::find(id)) {
            self.window = None;
            self.leave();
            self.panel = panel;
            self.start_at(args.next().cloned());
            self.enter();
            ev.show_content(true);
        }
    }
}

/// Runs the program. Desktops that build it with their own shell call it too.
pub fn main() {
    // Run as the administrator, through polkit: no window, and nothing but the one request. This
    // has to come first, or `pkexec tuna-settings --disk-helper` would open the app as root.
    if std::env::args().nth(1).as_deref() == Some(disk::HELPER) {
        return disk::serve();
    }
    if std::env::args().nth(1).as_deref() == Some(drives::HELPER) {
        return drives::serve(std::env::args().skip(2));
    }
    if std::env::args().nth(1).as_deref() == Some(webcam::WATCH) {
        return webcam::watch();
    }
    if std::env::args().nth(1).as_deref() == Some(webcam::SET) {
        return webcam::set(std::env::args().skip(2));
    }
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    // `--try FILE` shows what a manifest that isn't installed does.
    let try_out = tuna_overlay::option(&args, "--try");
    if let Some(at) = args.iter().position(|a| a == "--try") {
        args.drain(at..(at + 2).min(args.len()));
    }
    let extensions = tuna_overlay::all(try_out.as_deref());
    overlays::add_panels(&extensions);
    if args.first().is_some_and(|a| a == "--ids") {
        return overlays::print_ids(extensions, args.get(1).map(String::as_str));
    }
    let first = args.first().filter(|a| !a.starts_with("--")).cloned();
    let about = args.get(1).cloned();
    if let Some(id) = first.as_deref().filter(|id| panels::find(id).is_none()) {
        eprintln!("There is no panel called {id}. These are:");
        for panel in panels::all() {
            eprintln!("  {:18}{}", panel.id, panel.title);
        }
        std::process::exit(1);
    }
    let app = Application::new("org.tunaos.Settings", "Settings").size(980.0, 640.0);
    // One that tries something out is a window of its own, and isn't the one to come back to.
    let app = match try_out {
        Some(_) => app,
        None => app.single().saves_state(),
    };
    app.run(move |handle| {
        adw::icon::add(art::ICONS.iter().copied());
        let settings = Settings::system().with_schema_dirs(tuna_overlay::schema_dirs());
        let theirs = overlays::schemas(&extensions);
        settings.watch(handle.clone(), keys::SCHEMAS.iter().copied().chain(theirs));
        let mut tuna = Tuna::new(settings, Bus::system(handle), first.as_deref());
        tuna.overlays = overlays::Overlays::new(extensions);
        tuna.start_at(about);
        tuna.enter();
        tuna
    });
}

#[cfg(test)]
mod tests {
    use adw::testing::Tester;

    use super::*;
    use crate::keys::*;

    fn start(panel: &str) -> Tester<Tuna> {
        let mut bus = Bus::fake();
        bluetooth::sample(&mut bus);
        network::sample(&mut bus);
        battery::sample(&mut bus);
        users::sample(&mut bus);
        color::sample(&mut bus);
        online::sample(&mut bus);
        bus.put(
            bus::DISPLAYS,
            "/org/gnome/Mutter/DisplayConfig",
            "org.gnome.Mutter.DisplayConfig",
            [(bus::ANSWER, displays::sample())],
        );
        // Tall enough that nothing has to be scrolled to.
        let mut tuna = Tuna::new(Settings::memory(), bus, Some(panel));
        tuna.input = input::Devices {
            mouse: true,
            ..tuna.input
        };
        read_aloud::sample(&mut tuna);
        Tester::new(tuna, (980.0, 1400.0))
    }

    /// Quick settings open panels while the window is there already.
    #[test]
    fn starting_it_again_turns_to_the_panel() {
        let mut t = start("sound");
        let again = |t: &mut Tester<Tuna>, args: &[&str]| {
            let args: Vec<_> = args.iter().map(|a| a.to_string()).collect();
            t.act(move |app, ev| app.started_again(&args, ev));
            t.app().panel.id
        };
        assert_eq!(again(&mut t, &["power"]), "power");
        assert_eq!(again(&mut t, &["app-details", "org.x.App"]), "app-details");
        // Only brought to the front.
        assert_eq!(again(&mut t, &[]), "app-details");
        assert_eq!(again(&mut t, &["no-such-panel"]), "app-details");
    }

    /// What the app says before a logout, and where it is after it.
    fn back(from: &Tester<Tuna>, why: Restored) -> Tuna {
        let mut tuna = Tuna::new(Settings::memory(), Bus::fake(), None);
        tuna.restore(&from.app().save(), why);
        tuna
    }

    #[test]
    fn it_comes_back_on_the_panel_that_was_open() {
        let first = SECTIONS[1][0].id;
        let t = start("night-light");
        assert_eq!(back(&t, Restored::LoggedIn).panel.id, "night-light");
        assert_eq!(back(&t, Restored::Crashed).panel.id, "night-light");
        assert_eq!(back(&t, Restored::Launched).panel.id, first);
        // One that was asked for wins.
        let mut asked = Tuna::new(Settings::memory(), Bus::fake(), Some("dock"));
        asked.restore(&t.app().save(), Restored::Crashed);
        assert_eq!(asked.panel.id, "dock");
        // From another version, or damaged.
        for state in ["", "\n", "no-such-panel\n", "no-such-panel", "\n\nsound"] {
            let mut tuna = Tuna::new(Settings::memory(), Bus::fake(), None);
            tuna.restore(state, Restored::LoggedIn);
            assert_eq!(tuna.panel.id, first, "{state:?}");
        }
    }

    #[test]
    fn it_comes_back_to_what_a_page_was_about() {
        let mut t = start("app-storage");
        t.act(|t, _| t.start_with_app("org.x.App"));
        let tuna = back(&t, Restored::LoggedIn);
        assert_eq!(
            (tuna.panel.id, tuna.place().1),
            ("app-storage", "org.x.App")
        );
        let mut t = start("shortcut-section");
        t.act(|t, _| t.typing.start_with("Windows".into()));
        let tuna = back(&t, Restored::LoggedIn);
        assert_eq!(
            (tuna.panel.id, tuna.place().1),
            ("shortcut-section", "Windows")
        );
        // Those that can't be found again, or have nothing to be about, give their panel.
        for (page, panel) in [
            ("printer", "printers"),
            ("user", "users"),
            ("online-account", "online-accounts"),
            ("display-settings", "display"),
            ("app-storage", "applications"),
        ] {
            let tuna = back(&start(page), Restored::LoggedIn);
            assert_eq!(tuna.panel.id, panel);
        }
    }

    #[test]
    fn what_was_typed_is_not_kept() {
        let mut t = start("wifi");
        t.click("ap-Office-WPA/WPA2");
        t.click("join-password");
        t.type_text("correct horse");
        assert_eq!(t.app().save(), "wifi\n");
    }

    /// Only for schemas chosen for it: an older GNOME rightly lacks some keys, which are hidden.
    #[test]
    fn keys_exist() {
        if std::env::var_os("GSETTINGS_SCHEMA_DIR").is_none() {
            return println!("not checked: GSETTINGS_SCHEMA_DIR isn't set");
        }
        let s = Settings::memory();
        let mut checked = 0;
        for key in keys::ALL {
            // Only Ubuntu has this one.
            if s.keys(key.schema).is_empty() || key.name.starts_with("ubuntu-") {
                continue;
            }
            checked += 1;
            assert!(s.has(*key), "{} has no {}", key.schema, key.name);
        }
        println!(
            "{checked} of {} keys checked; the rest aren't installed",
            keys::ALL.len()
        );
    }

    /// Every choice a drop-down offers can be stored, and what is stored is on offer.
    #[test]
    fn panels_open() {
        let mut ids = std::collections::HashSet::new();
        for panel in SECTIONS.iter().copied().flatten() {
            assert!(ids.insert(panel.id), "{} is there twice", panel.id);
            assert!(panel.parent.is_none_or(|p| panels::find(p).is_some()));
            let t = start(panel.id);
            let mut rows = std::collections::HashSet::new();
            for (_, row) in t.app().page(panel).index() {
                assert!(
                    rows.insert(row.key.clone()),
                    "{}: {} is there twice",
                    panel.id,
                    row.key
                );
            }
        }
    }

    #[test]
    fn switches_and_radios_write() {
        let mut t = start("windows");
        let s = t.app().settings.clone();
        if !s.has(mutter::DYNAMIC_WORKSPACES) {
            return;
        }
        let corner = s.bool(interface::HOT_CORNERS);
        t.click(&panels::id(interface::HOT_CORNERS));
        assert_eq!(s.bool(interface::HOT_CORNERS), !corner);
        t.click("fixed");
        assert!(!s.bool(mutter::DYNAMIC_WORKSPACES));
        assert!(t.has(&panels::id(wm_preferences::WORKSPACES)));
        t.click("dynamic");
        t.click(&format!(
            "{}-increase",
            panels::id(wm_preferences::WORKSPACES)
        ));
        assert!(!s.is_set(wm_preferences::WORKSPACES));
    }

    #[test]
    fn read_aloud_is_reached_from_seeing() {
        let mut t = start("seeing");
        let s = t.app().settings.clone();
        if !s.has(keys::speech::VOICE) {
            return;
        }
        t.click("open-read-aloud");
        assert_eq!(t.app().panel.id, "read-aloud");
        for row in ["voice", "speed", "pitch", "test", "shortcuts"] {
            assert!(t.has(&format!("read-aloud-{row}")), "{row}");
        }
        t.click(&panels::id(keys::speech::NOTIFICATIONS));
        assert!(s.bool(keys::speech::NOTIFICATIONS));
        t.click(&panels::id(keys::speech::SHORTCUTS));
        assert!(!s.bool(keys::speech::SHORTCUTS));
    }

    #[test]
    fn style_changes_the_app_itself() {
        let mut t = start("appearance");
        let s = t.app().settings.clone();
        if !s.has(interface::ACCENT) {
            return;
        }
        t.click("style-dark");
        t.click("accent-orange");
        assert_eq!(s.string(interface::COLOR_SCHEME), "prefer-dark");
        assert_eq!(s.string(interface::ACCENT), "orange");
    }

    #[test]
    fn search_finds_settings() {
        let t = start("about");
        let names = |items: Vec<SidebarItem>| -> Vec<String> {
            items.iter().map(|i| i.id().to_owned()).collect()
        };
        let ids = |q: &str| names(t.app().matches(q).0);
        assert_eq!(ids("mouse")[0], "mouse");
        assert_eq!(ids("sound"), ["sound", "accessibility"]);
        assert!(ids("wifi")[0] == "wifi" && ids("wi-fi")[0] == "wifi");
        // By description, and by a keyword.
        assert!(ids("projectors")[0] == "display" && ids("wallp")[0] == "appearance");
        for (id, ..) in words::WORDS {
            assert!(panels::find(id).is_some(), "{id}");
        }
        for id in panels::TUNA {
            assert!(panels::find(id).is_some(), "{id}");
        }
        let own = names(t.app().matches("DOCK").1);
        let installed = t.app().settings.has(keys::dock::POSITION);
        assert_eq!(own.iter().any(|i| i == "dock"), installed);
    }

    #[test]
    fn inner_pages_go_back() {
        let mut t = start("keyboard");
        t.click("open-shortcuts");
        assert_eq!(t.app().panel.id, "shortcuts");
        t.click("back");
        assert_eq!(t.app().panel.id, "keyboard");
    }

    #[test]
    fn bluetooth_devices() {
        let mut t = start("bluetooth");
        assert!(t.reads("Mouse") && t.reads("Buds") && !t.reads("CC-DD"));
        t.click("/org/bluez/hci0/dev_2");
        let methods: Vec<_> = t.app().bus.calls().iter().map(|c| c.method).collect();
        assert_eq!(methods, ["RegisterAgent", "Pair"]);
        t.act(|t, _| t.bluetooth.ask = Some(agent::Ask::Pin(String::new())));
        t.click("pair-pin");
        t.type_text("0000");
        t.click("pair-yes");
        assert!(t.app().bluetooth.ask.is_none());

        t.click("/org/bluez/hci0/dev_1");
        t.click("device-forget");
        t.click("response-forget");
        let calls = t.app().bus.calls();
        assert_eq!(calls.last().map(|c| c.method), Some("RemoveDevice"));
    }

    #[test]
    fn wifi_joins() {
        let mut t = start("wifi");
        assert!(t.reads("Connected"));
        // Open: no questions.
        t.click("ap-Café-None");
        let calls = t.app().bus.calls();
        assert_eq!(
            calls.last().map(|c| c.method),
            Some("AddAndActivateConnection")
        );
        t.click("ap-Office-WPA/WPA2");
        t.click("join-password");
        t.type_text("correct horse");
        t.click("join-connect");
        let calls = t.app().bus.calls();
        let args = calls[0].args.as_ref().expect("arguments").print(false);
        assert!(
            args.contains("'psk': <'correct horse'>") && args.contains("'/ap/4'"),
            "{args}"
        );
        assert!(!t.has("join-connect"));
    }

    #[test]
    fn addresses_are_saved() {
        let mut t = start("wifi");
        t.click("options-Home");
        t.act(|t, _| t.network.manual("10.0.0.2/24"));
        t.click("edit-save");
        let calls = t.app().bus.calls();
        let args = calls[0].args.as_ref().expect("arguments").print(false);
        // What wasn't edited is still there.
        assert!(
            args.contains("'method': <'manual'>") && args.contains("'ssid'"),
            "{args}"
        );
        t.click("options-Home");
        t.click("edit-forget");
        t.click("response-yes");
        assert_eq!(t.app().bus.calls()[0].method, "Delete");
    }

    #[test]
    fn network_switches() {
        let mut t = start("network");
        assert!(t.reads("Work"));
        t.click("switch-/s/3");
        assert_eq!(t.app().bus.calls()[0].method, "ActivateConnection");
        t.click("open-proxy");
        if t.app().settings.has(crate::keys::proxy::MODE) {
            t.click("proxy-on");
            assert_eq!(t.app().settings.string(crate::keys::proxy::MODE), "auto");
        }
    }

    #[test]
    fn screens_are_arranged() {
        let mut t = start("display");
        assert!(t.has("arrange-1") && !t.has("displays-apply"));
        t.click("open-screen1");
        assert!(t.reads("Resolution"));
        t.click("screen1-on");
        assert!(t.has("displays-apply") && !t.reads("Resolution"));
        t.click("displays-cancel");
        assert!(t.reads("Resolution"));
        t.click("screen1-on");
        t.click("displays-apply");
        let calls = t.app().bus.calls();
        let args = calls[0].args.as_ref().expect("arguments");
        assert_eq!(args.child_value(2).n_children(), 1);
    }

    #[test]
    fn users_are_added() {
        let mut t = start("users");
        assert!(t.reads("Grace"));
        t.click("user-add");
        t.click("new-name");
        t.type_text("Alan Turing");
        t.click("new-add");
        let calls = t.app().bus.calls();
        let args = calls[0].args.as_ref().expect("arguments").print(false);
        assert_eq!(args, "('alan', 'Alan Turing', 0)");
        t.click("user-/u/2");
        t.click("user-remove");
        t.click("response-keep");
        assert_eq!(
            t.app().bus.calls()[0]
                .args
                .as_ref()
                .map(|a| a.print(false).to_string()),
            Some("(4242, false)".into())
        );
    }

    #[test]
    fn a_passkey_is_added_only_with_a_good_pin() {
        let mut t = start("users");
        assert!(!t.reads("Passkeys"), "not where it can't be used");
        t.act(|t, _| passkeys::sample(t));
        assert!(t.reads("Blue key") && t.reads("Added 2027-01-01"));
        t.click("passkey-add");
        assert!(t.reads("Looking for the security key…"));
        t.act(|t, _| passkeys::plugged_in(t, false));
        t.click("passkey-pin");
        t.type_text("12");
        assert!(t.reads("A PIN has four characters or more."));
        t.type_text("34");
        t.click("passkey-again");
        t.type_text("1235");
        assert!(t.reads("The PINs don’t match."));
        t.click("passkey-finish");
        assert!(!t.reads("Touch the key when it blinks. Then your password is asked."));
        t.act(|t, _| passkeys::plugged_in(t, true));
        t.click("passkey-finish");
        assert!(t.reads("Touch the key when it blinks. Then your password is asked."));
    }

    #[test]
    fn a_security_key_s_pin_is_changed_and_the_key_reset_here() {
        let mut t = start("users");
        t.act(|t, _| passkeys::sample(t));
        t.click("passkey-change-pin");
        t.act(|t, _| passkeys::plugged_in(t, false));
        assert!(t.reads("This key has no PIN yet. You choose one when you add the key."));
        t.act(|t, _| passkeys::plugged_in(t, true));
        for (field, text) in [("old", "1234"), ("pin", "5678"), ("again", "5678")] {
            assert!(!t.reads("Changing the PIN…"));
            t.click(&format!("passkey-{field}"));
            t.type_text(text);
        }
        t.click("passkey-finish");
        assert!(t.reads("Changing the PIN…"));

        let mut t = start("users");
        t.act(|t, _| passkeys::sample(t));
        t.click("passkey-reset");
        t.act(|t, _| passkeys::plugged_in(t, true));
        t.click("passkey-finish");
        assert!(t.reads("Unplug the key and plug it in again. Then touch it when it blinks."));
    }

    #[test]
    fn apps_are_limited() {
        let mut t = start("applications");
        t.act(|t, _| apps::sample(t));
        t.click("app-org.a.Cheese");
        t.click("may-camera");
        let calls = t.app().bus.calls();
        let last = calls.last().and_then(|c| c.args.as_ref()).expect("a call");
        assert_eq!(
            last.print(false),
            "('devices', true, 'camera', 'org.a.Cheese', ['no'])"
        );
        t.act(|t, ev| t.open("applications", ev));
        t.click("app-org.b.Files");
        assert!(t.has("app-launch") && !t.has("may-background"));
    }

    #[test]
    fn search_results_are_ordered() {
        let mut t = start("search");
        t.act(|t, _| apps::sample(t));
        if !t.app().settings.has(keys::search_providers::ORDER) {
            return;
        }
        t.click("more-org.b.Files");
        t.click("more-org.b.Files-Move Up");
        t.click("results-org.b.Files");
        t.click("results-org.a.Cheese");
        let s = &t.app().settings;
        let first = s.strings(keys::search_providers::ORDER)[0].clone();
        assert_eq!(first, "org.b.Files.desktop");
        let listed = |key| s.strings(key).join(" ");
        assert_eq!(
            listed(keys::search_providers::DISABLED),
            "org.b.Files.desktop"
        );
        assert_eq!(
            listed(keys::search_providers::ENABLED),
            "org.a.Cheese.desktop"
        );
    }

    #[test]
    fn noise_cancellation_is_for_one_microphone() {
        let mut t = start("sound");
        let chosen = |t: &Tester<Tuna>| t.app().settings.strings(audio_devices::NOISE);
        t.act(|t, _| crate::sound::sample(t));
        assert!(!t.has("noise-cancellation"));
        t.act(|t, _| crate::sound::sample_microphone(t));
        if !t.app().settings.has(audio_devices::NOISE) {
            // Tuna Desktop's schemas aren't installed, so there is nothing to set.
            assert!(!t.has("noise-cancellation"));
            return;
        }
        let other = ["other".to_owned()];
        assert!(t.app().settings.set_strings(audio_devices::NOISE, &other));
        t.click("noise-cancellation");
        assert_eq!(chosen(&t), ["other", "usb-mic"]);
        t.click("noise-cancellation");
        assert_eq!(chosen(&t), ["other"]);
    }

    #[test]
    fn sound_is_set() {
        let mut t = start("sound");
        t.act(|t, _| crate::sound::sample(t));
        assert!(t.reads("Speakers – Built-in") && t.reads("No Input Devices"));
        t.click("output-mute");
        let ran = t.app().bus.ran();
        assert!(ran[0][4].contains("\"mute\":true"), "{ran:?}");
        t.click("test-speakers");
        assert!(t.has("test-FL") && t.has("test-FR"));
        t.act(|t, ev| t.open("volume-levels", ev));
        assert!(t.reads("Music"));
    }

    #[test]
    fn power_modes() {
        let mut t = start("power");
        assert!(t.reads("61 %") && t.reads("2 hours 5 minutes remaining"));
        t.click("mode-power-saver");
        assert_eq!(t.app().bus.calls()[0].method, "Set");
    }

    #[test]
    fn shortcuts_are_changed() {
        let mut t = start("shortcuts");
        let s = t.app().settings.clone();
        let close = Key::new("org.gnome.desktop.wm.keybindings", "close");
        let maximize = Key::new("org.gnome.desktop.wm.keybindings", "maximize");
        assert!(s.set_strings(close, &["<Alt>F4".into()]));
        let press = |t: &mut Tester<Tuna>, key: Pressed, mods: rune::Mods| {
            t.act(move |app, ev| {
                app.key(&KeyEvent { key, mods }, ev);
            });
        };
        let alt = rune::Mods {
            alt: true,
            ..Default::default()
        };
        t.click("shortcut-search-entry");
        t.type_text("nothing like this");
        assert!(t.reads("No Results Found"));
        t.act(|t, _| t.typing.start_with("Windows".into()));
        t.act(|t, ev| t.open("shortcut-section", ev));
        t.click(&panels::id(maximize));
        assert!(t.app().typing.is_editing());
        press(&mut t, Pressed::Function(4), alt);
        assert!(t.reads("already being used for “Close window”"));
        t.click("keys-set");
        assert_eq!(s.strings(maximize), ["<Alt>F4"]);
        assert!(s.strings(close).is_empty());
        assert!(!t.app().typing.is_editing());
        // Escape changes nothing.
        t.click(&panels::id(maximize));
        press(&mut t, Pressed::Escape, Default::default());
        assert!(!t.app().typing.is_editing());
        assert_eq!(s.strings(maximize), ["<Alt>F4"]);
        t.click(&format!("reset-{}", panels::id(maximize)));
        assert!(!s.is_set(maximize));

        // The other direction follows.
        let switch = |name| Key::new("org.gnome.desktop.wm.keybindings", name);
        t.act(|t, _| t.typing.start_with("Navigation".into()));
        t.click(&panels::id(switch("switch-windows")));
        press(&mut t, Pressed::Tab, alt);
        t.click("keys-set");
        assert_eq!(s.strings(switch("switch-windows")), ["<Alt>Tab"]);
        assert_eq!(
            s.strings(switch("switch-windows-backward")),
            ["<Shift><Alt>Tab"]
        );
        t.act(|t, ev| t.open("shortcuts", ev));
        t.act(|t, _| t.typing.clear_search());
        t.click("shortcuts-reset");
        t.click("response-reset");
        assert!(!s.is_set(switch("switch-windows-backward")) && !s.is_set(close));

        // One of the person's own.
        if !s.has(media_keys::OWN) {
            return println!("custom shortcuts not checked: the settings aren't installed");
        }
        t.click("section-Custom Shortcuts");
        t.click("own-add");
        t.click("own-name");
        t.type_text("Terminal");
        t.click("own-command");
        t.type_text("ptyxis --new-window");
        t.click("own-keys");
        press(&mut t, Pressed::Command('t'), alt);
        t.click("keys-set");
        let own = s.strings(media_keys::OWN);
        assert_eq!(own.len(), 1);
        assert!(t.reads("Terminal") && t.reads("Alt+T"));
        t.click(&format!("own-{}", own[0]));
        t.click("own-remove");
        assert!(s.strings(media_keys::OWN).is_empty());
    }

    #[test]
    fn input_sources_are_added_and_ordered() {
        let mut t = start("keyboard");
        let s = t.app().settings.clone();
        let pair = |id: &str| ("xkb".to_owned(), id.to_owned());
        assert!(s.set_pairs(input_sources::SOURCES, &[pair("us"), pair("de")]));
        t.act(|_, _| {});
        t.click("source-more-xkb-de");
        t.click("source-more-xkb-de-Move Up");
        assert_eq!(s.pairs(input_sources::SOURCES), [pair("de"), pair("us")]);
        t.click("source-more-xkb-us");
        t.click("source-more-xkb-us-Remove");
        assert_eq!(s.pairs(input_sources::SOURCES), [pair("de")]);
    }

    #[test]
    fn wallpapers_are_chosen() {
        let mut t = start("appearance");
        let s = t.app().settings.clone();
        t.act(|app, _| wallpaper::sample(app));
        t.click("wallpaper-0");
        assert_eq!(s.string(background::LIGHT), "file:///w/sea.jpg");
        assert_eq!(s.string(background::COLOR), "#112233");
        assert_eq!(s.string(screensaver::PICTURE), "file:///w/sea.jpg");
    }

    #[test]
    fn printers_are_changed() {
        let mut t = start("printers");
        t.act(|app, _| printers::sample(app));
        assert!(t.reads("Office Printer") && t.reads("Ready · 1 job"));
        t.click("printer-Office");
        t.click("printer-default");
        t.click("job-cancel-7");
        t.click("printer-remove");
        t.click("response-remove");
        let calls: Vec<_> = t.app().bus.calls().into_iter().map(|c| c.method).collect();
        assert_eq!(
            calls,
            ["PrinterSetDefault", "JobCancelPurge", "PrinterDelete"]
        );
    }

    #[test]
    fn color_profiles_are_chosen() {
        let mut t = start("color");
        assert!(t.reads("Automatic") && t.reads("Measured"));
        if !t.has("color-use-/d/1-/p/b") {
            t.click("color-show-/d/1");
        }
        t.click("color-use-/d/1-/p/b");
        t.click("color-add-/d/1");
        assert!(t.reads("sRGB"));
        let calls: Vec<_> = t.app().bus.calls().into_iter().map(|c| c.method).collect();
        assert_eq!(calls, ["MakeProfileDefault"]);
    }

    #[test]
    fn online_accounts_are_limited() {
        let mut t = start("online-accounts");
        t.click("account-/a/1");
        assert!(t.reads("me@cloud.example.com"));
        t.click("account-CalendarDisabled");
        t.click("account-remove");
        t.click("response-remove");
        let calls: Vec<_> = t.app().bus.calls().into_iter().map(|c| c.method).collect();
        assert_eq!(calls, ["Set", "Remove"]);
    }

    #[test]
    fn extensions_are_limited() {
        let mut t = start("extensions");
        let s = t.app().settings.clone();
        if !s.has(extensions::ENABLED) {
            return println!("not checked: Tuna isn't installed");
        }
        t.act(|app, _| tuna::sample(app));
        t.click("extension-org.example.Clock-enable");
        assert_eq!(s.strings(extensions::ENABLED), ["org.example.Clock"]);
        t.click("extension-org.example.Clock");
        t.click("may-org.example.Clock-send-notification");
        let taken = || {
            s.variant(extensions::REVOKED)
                .expect("a value")
                .print(false)
        };
        assert_eq!(taken(), "{'org.example.Clock': ['send-notification']}");
        t.click("may-org.example.Clock-send-notification");
        assert_eq!(taken(), "{}");
    }

    #[test]
    fn one_that_sees_searches_asks_first() {
        let mut t = start("extensions");
        let s = t.app().settings.clone();
        if !s.has(extensions::ENABLED) {
            return println!("not checked: Tuna isn't installed");
        }
        t.act(|app, _| tuna::sample(app));
        t.click("extension-org.example.Notes-enable");
        assert!(s.strings(extensions::ENABLED).is_empty());
        assert!(t.reads("Sees what you type in search after “nt ”"));
        t.click("response-cancel");
        assert!(s.strings(extensions::ENABLED).is_empty());
        t.click("extension-org.example.Notes-enable");
        t.click("response-enable");
        assert_eq!(s.strings(extensions::ENABLED), ["org.example.Notes"]);
        t.click("extension-org.example.Notes-enable");
        assert!(s.strings(extensions::ENABLED).is_empty());
    }

    #[test]
    fn window_rules_keep_what_they_dont_know() {
        let mut t = start("window-rules");
        let s = t.app().settings.clone();
        if !s.has(strip::RULES) {
            return println!("not checked: Tuna isn't installed");
        }
        let text = "[{'app-id': <'a.b'>, 'later': <true>}, {'title': <'/x/'>}]";
        let rules = gio::glib::Variant::parse(None, text).expect("rules");
        assert!(s.set_variant(strip::RULES, &rules));
        t.act(|_, _| {});
        assert!(t.reads("a.b") && t.reads("“/x/”"));
        t.click("rule-remove-1");
        let left = s.variant(strip::RULES).expect("a value").print(false);
        assert!(
            left.contains("'later': <true>") && !left.contains("title"),
            "{left}"
        );
    }

    fn methods(t: &Tester<Tuna>) -> Vec<&'static str> {
        t.app().bus.calls().iter().map(|c| c.method).collect()
    }

    #[test]
    fn mobile_network() {
        let mut t = start("wwan");
        t.act(|app, _| wwan::sample(&mut app.bus, true));
        t.act(|app, _| {
            app.bus.put(
                crate::bus::NETWORK,
                network::ROOT,
                network::MANAGER,
                [("WwanEnabled", true.into())],
            )
        });
        t.click("unlock-/m/0");
        t.click("sim-pin");
        t.type_text("0000");
        t.click("sim-unlock");
        assert_eq!(methods(&t), ["SendPin"]);
        t.act(|app, _| wwan::sample(&mut app.bus, false));
        assert!(t.reads("Example Mobile") && t.reads("3G, 4G (Preferred)"));
        for (row, says) in [
            ("details-/m/0", "72%"),
            ("points-/m/0", "internet"),
            ("lock-/m/0", "Current PIN"),
            ("modes-/m/0", "3G Only"),
        ] {
            t.click(row);
            assert!(t.reads(says), "{says}");
            t.act(|app, _| app.wwan = wwan::State::default());
        }
        t.click("roaming-/m/0");
        let calls = t.app().bus.calls();
        let args = calls[0].args.as_ref().expect("arguments").print(false);
        assert!(
            args.contains("'home-only': <false>") && args.contains("'apn': <'internet'>"),
            "{args}"
        );
    }

    #[test]
    fn thunderbolt_devices() {
        let mut t = start("thunderbolt");
        t.act(|app, _| hardware::sample(app));
        t.click("bolt-u1");
        t.click("bolt-allow-u1");
        t.click("bolt-u2");
        t.click("bolt-forget-u2");
        t.click("bolt-access");
        assert_eq!(methods(&t), ["EnrollDevice", "ForgetDevice", "Set"]);
    }

    #[test]
    fn hardware_checks() {
        let mut t = start("device-security");
        assert!(t.has("security-help") && !t.reads("Secure Boot"));
        t.act(|app, _| hardware::sample(app));
        assert!(t.reads("Secure Boot") && !t.reads("Old check"));
    }

    #[test]
    fn tablets_are_set_up() {
        let mut t = start("tablet");
        t.act(|app, _| tablet::sample(app));
        let s = t.app().settings.clone();
        let path = "/org/gnome/desktop/peripherals/tablets/056a:0375/";
        let key = |name| Key {
            schema: "org.gnome.desktop.peripherals.tablet",
            path: Some(keys::kept(path)),
            name,
        };
        if !s.has(key("mapping")) {
            return println!("not checked: the settings aren't installed");
        }
        assert!(t.reads("Wacom Intuos M"));
        t.click("tablet-absolute-056a:0375");
        assert_eq!(s.string(key("mapping")), "relative");
        t.click("tablet-left-056a:0375");
        assert!(s.bool(key("left-handed")));
    }
}
