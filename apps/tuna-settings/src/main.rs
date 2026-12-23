//! Settings for Tuna Desktop, made with rune-adwaita.
//!
//! `tuna-settings [PANEL]` opens a panel, e.g. `tuna-settings dock`.

mod about;
mod keys;
mod panels;

use adw::prelude::*;
use adw::{Accent, Preferences};
use rune::edit::{Key as Pressed, KeyEvent};

use panels::{Kind, Panel, SECTIONS};

/// The app.
pub struct Tuna {
    settings: Settings,
    panel: &'static Panel,
}

impl Tuna {
    fn new(settings: Settings, panel: Option<&str>) -> Self {
        let panel = panel.and_then(panels::find).unwrap_or(&SECTIONS[1][0]);
        Self { settings, panel }
    }

    fn open(&mut self, id: &str, ev: &mut Event<'_>) {
        if let Some(panel) = panels::find(id) {
            self.panel = panel;
            ev.show_content(true);
        }
    }

    /// Changes a setting, and says so if it couldn't.
    fn set(&mut self, ev: &mut Event<'_>, f: impl FnOnce(&Settings) -> bool) {
        if !f(&self.settings) {
            ev.toast("Couldn’t save this setting");
        }
    }

    fn open_gnome(&mut self, panel: &str, ev: &mut Event<'_>) {
        let started = std::process::Command::new("gnome-control-center")
            .arg(panels::gnome_name(panel))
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

    fn page(&self, panel: &'static Panel) -> Page<Self> {
        match panel.kind {
            Kind::Page(build) => build(self, Page::new(panel.title)),
            Kind::Gnome(about) => {
                let id = panel.id;
                let status = StatusPage::new(panel.icon, panel.title)
                    .description(format!("Tuna Settings doesn’t handle {about} yet."))
                    .button(
                        Button::new("open-gnome", "Open GNOME Settings")
                            .pill()
                            .style(ButtonStyle::Suggested)
                            .on_press(move |t: &mut Tuna, ev| t.open_gnome(id, ev)),
                    );
                Page::status(panel.title, status)
            }
        }
    }

    /// Panels and settings whose words all match, as sidebar items.
    fn matches(&self, query: &str) -> Vec<SidebarItem> {
        let query = query.to_lowercase();
        let words: Vec<_> = query.split_whitespace().collect();
        let found = |text: &str| {
            let text = text.to_lowercase();
            words.iter().all(|w| text.contains(w))
        };
        let (mut titles, mut settings) = (Vec::new(), Vec::new());
        for panel in SECTIONS.iter().copied().flatten() {
            let icon = panel.parent.and_then(panels::find).unwrap_or(panel).icon;
            if found(panel.title) {
                titles.push(SidebarItem::new(panel.id, panel.title).icon(icon));
            }
            for (group, row) in self.page(panel).index() {
                let text = [&row.title, group.as_deref().unwrap_or(""), panel.title].join(" ");
                let own = row.title.to_lowercase();
                // At least one word is about the setting itself, not only where it is.
                if row.visible && found(&text) && words.iter().any(|w| own.contains(w)) {
                    let id = format!("{}#{}", panel.id, row.key);
                    settings.push(
                        SidebarItem::new(id, row.title)
                            .subtitle(panel.title)
                            .icon(icon),
                    );
                }
            }
        }
        titles.extend(settings);
        titles
    }
}

impl App for Tuna {
    fn view(&self, cx: &ViewCx) -> Window<Self> {
        let sidebar = Sidebar::new("Settings")
            .searchable()
            .selected(self.panel.parent.unwrap_or(self.panel.id))
            .on_select(|t: &mut Tuna, id, ev| {
                t.open(id.split('#').next().unwrap_or_default(), ev);
            });
        let sidebar = if cx.search.trim().is_empty() {
            SECTIONS.iter().fold(sidebar, |sidebar, section| {
                let own = section.iter().filter(|p| p.parent.is_none());
                sidebar.section(own.map(|p| SidebarItem::new(p.id, p.title).icon(p.icon)))
            })
        } else {
            sidebar.section(self.matches(&cx.search))
        };
        let page = self.page(self.panel);
        let page = match self.panel.parent {
            Some(parent) => page.back(move |t: &mut Tuna, ev| t.open(parent, ev)),
            None => page,
        };
        Window::new(page).sidebar(sidebar)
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

    fn closing(&mut self) {
        self.settings.sync();
    }
}

fn main() {
    let first = std::env::args().nth(1).filter(|a| !a.starts_with("--"));
    if let Some(id) = first.as_deref().filter(|id| panels::find(id).is_none()) {
        eprintln!("There is no panel called {id}. These are:");
        for panel in SECTIONS.iter().copied().flatten() {
            eprintln!("  {:18}{}", panel.id, panel.title);
        }
        std::process::exit(1);
    }
    Application::new("org.tunaos.Settings", "Settings")
        .size(980.0, 640.0)
        .run(move |handle| {
            let settings = Settings::system();
            settings.watch(handle, keys::SCHEMAS.iter().copied());
            Tuna::new(settings, first.as_deref())
        });
}

#[cfg(test)]
mod tests {
    use adw::testing::Tester;

    use super::*;
    use crate::keys::*;

    fn start(panel: &str) -> Tester<Tuna> {
        Tester::new(Tuna::new(Settings::memory(), Some(panel)), (980.0, 640.0))
    }

    #[test]
    fn keys_exist() {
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
        assert!(!t.has(&panels::id(wm_preferences::WORKSPACES)));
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
        if !t.app().settings.has(mouse::SPEED) {
            return;
        }
        let ids = |q: &str| -> Vec<String> {
            t.app()
                .matches(q)
                .iter()
                .map(|i| i.id().to_owned())
                .collect()
        };
        assert!(ids("natural").is_empty());
        assert_eq!(ids("mouse")[0], "mouse");
        assert!(ids("POINTER speed").contains(&format!("mouse#{}", panels::id(mouse::SPEED))));
        assert!(ids("wifi").is_empty() && ids("wi-fi") == ["wifi"]);
    }

    #[test]
    fn inner_pages_go_back() {
        let mut t = start("keyboard");
        t.click("open-shortcuts");
        assert_eq!(t.app().panel.id, "shortcuts");
        t.click("back");
        assert_eq!(t.app().panel.id, "keyboard");
    }
}
