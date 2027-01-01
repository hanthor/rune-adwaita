//! What extensions add to this app and change in it. See `tuna-overlay`.

use adw::Side;
use adw::prelude::*;
use tuna_overlay::overlay::{self, Group, SettingsPage};
use tuna_overlay::{Control, Extension, SETTINGS, SettingsChange, kept};

use crate::Tuna;
use crate::bus::Bus;
use crate::panels::{self, Panel, SECTIONS};

/// What the keys of extensions' rows start with.
pub const ROW: &str = "overlay/";
const ICON: &str = "application-x-addon-symbolic";

/// The extensions with something for this app.
#[derive(Default)]
pub struct Overlays(Vec<Extension>);

impl Overlays {
    pub fn new(mut all: Vec<Extension>) -> Self {
        all.retain(|e| e.overlay.for_settings());
        Self(all)
    }

    /// Those that are on.
    fn on<'a>(&'a self, s: &'a Settings) -> impl Iterator<Item = &'a Extension> {
        self.0.iter().filter(|e| e.may(s, SETTINGS))
    }

    /// Who brings a page, on or not.
    fn from(&self, panel: &Panel) -> Option<(&Extension, &SettingsPage)> {
        // None of these is an extension's, whatever one calls its pages.
        if SECTIONS.iter().copied().flatten().any(|p| p.id == panel.id) {
            return None;
        }
        self.0.iter().find_map(|e| {
            let page = e.overlay.settings_pages.iter().find(|p| p.id == panel.id);
            Some((e, page?))
        })
    }

    fn changes<'a>(
        &'a self,
        s: &'a Settings,
        page: &'a str,
    ) -> impl Iterator<Item = (&'a Extension, &'a SettingsChange)> {
        self.on(s).flat_map(move |e| {
            let changes = e.overlay.settings_changes.iter();
            changes.filter(move |c| c.page == page).map(move |c| (e, c))
        })
    }
}

/// Has the pages of extensions found with the app's own. Once, before anything looks for one.
pub fn add_panels(all: &[Extension]) {
    for (e, page) in all
        .iter()
        .flat_map(|e| e.overlay.settings_pages.iter().map(move |p| (e, p)))
    {
        let new = panels::add(Panel {
            id: kept(&page.id),
            title: kept(&page.title),
            icon: if page.icon.is_empty() {
                ICON
            } else {
                kept(&page.icon)
            },
            parent: page.parent.as_deref().map(kept),
            build: |_, page| page,
        });
        if !new {
            eprintln!("{}: there is a page called {} already", e.id, page.id);
        }
    }
}

/// The schemas their rows show, to follow.
pub fn schemas(all: &[Extension]) -> Vec<(&'static str, Option<&'static str>)> {
    all.iter().flat_map(Extension::schemas).collect()
}

/// Whether an extension brings this page, and is on.
pub fn brought(t: &Tuna, panel: &Panel) -> bool {
    let from = t.overlays.from(panel);
    from.is_some_and(|(e, _)| e.may(&t.settings, SETTINGS))
}

/// Whether extensions leave a page where it can be found: none hides it, and the one it is from
/// is on.
pub fn shown(t: &Tuna, id: &str) -> bool {
    let from = panels::find(id).and_then(|p| t.overlays.from(p));
    from.is_none_or(|(e, _)| e.may(&t.settings, SETTINGS))
        && !t.overlays.changes(&t.settings, id).any(|(_, c)| c.hide)
}

/// A page's title and icon. The last extension that changes one has its way.
pub fn look<'a>(t: &'a Tuna, panel: &'static Panel) -> (&'a str, &'a str) {
    let changes = t.overlays.changes(&t.settings, panel.id);
    changes.fold((panel.title, panel.icon), |(title, icon), (_, c)| {
        (
            c.title.as_deref().unwrap_or(title),
            c.icon.as_deref().unwrap_or(icon),
        )
    })
}

/// The panels of the sidebar, in its sections. What an extension brings comes after the one it
/// names, or in a section of its own at the end.
pub fn sections(t: &Tuna) -> Vec<Vec<&'static Panel>> {
    let own = |s: &&'static [Panel]| s.iter().filter(|p| p.parent.is_none()).collect();
    let mut all: Vec<Vec<&Panel>> = SECTIONS.iter().map(own).collect();
    let mut rest = Vec::new();
    let pages = t.overlays.on(&t.settings);
    for page in pages.flat_map(|e| &e.overlay.settings_pages) {
        let Some(panel) = panels::find(&page.id).filter(|p| p.parent.is_none()) else {
            continue;
        };
        if t.overlays.from(panel).is_none_or(|(_, p)| p != page) {
            continue;
        }
        let place = page.after.as_deref().and_then(|after| {
            let (at, section) = all
                .iter()
                .enumerate()
                .find(|(_, s)| s.iter().any(|p| p.id == after))?;
            Some((at, section.iter().position(|p| p.id == after)?))
        });
        match place {
            Some((section, at)) => all[section].insert(at + 1, panel),
            None => rest.push(panel),
        }
    }
    all.push(rest);
    all
}

/// Builds a page, with what extensions do to it.
pub fn page(t: &Tuna, panel: &'static Panel) -> Page<Tuna> {
    let mut page = match t.overlays.from(panel) {
        Some((e, _)) if !e.may(&t.settings, SETTINGS) => {
            let status = StatusPage::new(ICON, panel.title);
            return Page::status(
                panel.title,
                status.description(format!(
                    "This page is from {}, which is turned off.",
                    e.name
                )),
            );
        }
        Some((e, own)) => brought_page(t, e, own, Page::new(panel.title)),
        None => (panel.build)(t, Page::new(panel.title)),
    };
    for (e, change) in t.overlays.changes(&t.settings, panel.id) {
        if let Some(title) = &change.title {
            page = page.title(title.clone());
        }
        for key in &change.hide_rows {
            page = page.without_row(key);
        }
        for (i, r) in change.rows.iter().enumerate() {
            let key = format!("{ROW}{}/{}/row-{i}", e.id, panel.id);
            if let Some(row) = row(t, e, key, r) {
                page = match place(&r.before, &r.after) {
                    Some((beside, side)) => page.row_at(beside, side, row),
                    None => page.group(PreferencesGroup::new().row(row)),
                };
            }
        }
        for (i, g) in change.groups.iter().enumerate() {
            let key = format!("{ROW}{}/{}/change-{i}", e.id, panel.id);
            let built = group(t, e, &key, g, !e.system);
            page = match place(&g.before, &g.after) {
                Some((beside, side)) => page.group_at(beside, side, built),
                None => page.group(built),
            };
        }
    }
    // The pages inside this one: those that are hidden lose their row, and new ones get one.
    for inner in panels::all().filter(|p| p.parent == Some(panel.id)) {
        if !shown(t, inner.id) {
            page = page.without_row(&format!("open-{}", inner.id));
        } else if brought(t, inner) {
            let (title, icon) = look(t, inner);
            let row = NavigationRow::new(format!("open-{}", inner.id), title)
                .icon(icon)
                .on_activated(|t: &mut Tuna, ev| t.open(inner.id, ev));
            page = page.group(PreferencesGroup::new().row(row));
        }
    }
    page
}

fn place<'a>(before: &'a Option<String>, after: &'a Option<String>) -> Option<(&'a str, Side)> {
    let before = before.as_deref().map(|k| (k, Side::Before));
    before.or_else(|| after.as_deref().map(|k| (k, Side::After)))
}

fn brought_page(t: &Tuna, e: &Extension, own: &SettingsPage, page: Page<Tuna>) -> Page<Tuna> {
    let about = match (e.system, own.description.as_str()) {
        (true, about) => about.to_owned(),
        (false, "") => from(e),
        (false, about) => format!("{about} {}", from(e)),
    };
    let page = page.description(about);
    own.groups.iter().enumerate().fold(page, |page, (i, g)| {
        let key = format!("{ROW}{}/{}/{i}", e.id, own.id);
        page.group(group(t, e, &key, g, false))
    })
}

/// Said of what the person added, so that it isn't taken for the system's.
fn from(e: &Extension) -> String {
    format!("Added by the extension {}.", e.name)
}

fn group(t: &Tuna, e: &Extension, key: &str, g: &Group, say: bool) -> PreferencesGroup<Tuna> {
    let about = match (say, g.description.as_str()) {
        (true, "") => from(e),
        (true, about) => format!("{about} {}", from(e)),
        (false, about) => about.to_owned(),
    };
    let built = PreferencesGroup::new().description(about);
    let built = if g.title.is_empty() {
        built
    } else {
        built.title(g.title.clone())
    };
    let rows = g.rows.iter().enumerate();
    built.rows(rows.filter_map(|(i, r)| row(t, e, format!("{key}/{i}"), r)))
}

type Built = Box<dyn Row<Tuna>>;

/// None when there is nothing for the row to do here, such as a key that isn't installed.
fn row(t: &Tuna, e: &Extension, id: String, r: &overlay::Row) -> Option<Built> {
    if r.key.is_some() {
        return setting(t, e.key(r)?, id, r);
    }
    let title = r.title.clone();
    // Every kind of row has these, but no trait says so.
    macro_rules! finish {
        ($row:expr) => {{
            let row = $row.subtitle(r.subtitle.clone());
            if r.icon.is_empty() {
                Box::new(row) as Built
            } else {
                Box::new(row.icon(r.icon.clone())) as Built
            }
        }};
    }
    if let Some(page) = &r.open {
        let page = panels::find(page).filter(|p| shown(t, p.id))?.id;
        let row = NavigationRow::new(id, title).on_activated(|t: &mut Tuna, ev| t.open(page, ev));
        return Some(finish!(row));
    }
    if let Some(uri) = r.uri.clone() {
        let row = NavigationRow::new(id, title)
            .external()
            .on_activated(move |_: &mut Tuna, ev| {
                let none = None::<&gio::AppLaunchContext>;
                if gio::AppInfo::launch_default_for_uri(&uri, none).is_err() {
                    ev.toast("Couldn’t open this link");
                }
            });
        return Some(finish!(row));
    }
    if r.run.is_empty() {
        return Some(finish!(ActionRow::new(id, title)));
    }
    let run = r.run.clone();
    let row = NavigationRow::new(id, title)
        .external()
        .on_activated(move |_: &mut Tuna, ev| {
            if let Err(why) = tuna_overlay::run(&run) {
                eprintln!("Couldn’t start {}: {why}", run[0]);
                ev.toast("Couldn’t start this program");
            }
        });
    Some(finish!(row))
}

fn setting(t: &Tuna, key: Key, id: String, r: &overlay::Row) -> Option<Built> {
    let (s, title) = (&t.settings, r.title.clone());
    macro_rules! finish {
        ($row:expr) => {{
            let row = $row.subtitle(r.subtitle.clone());
            if r.icon.is_empty() {
                Box::new(row) as Built
            } else {
                Box::new(row.icon(r.icon.clone())) as Built
            }
        }};
    }
    Some(match tuna_overlay::control(s, key, r)? {
        Control::Switch => finish!(SwitchRow::new(id, title).bind(s, key)),
        Control::Combo { choices, number } => {
            let row = ComboRow::new(
                id,
                title,
                choices.iter().map(|(v, l)| (v.as_str(), l.as_str())),
            );
            finish!(if number {
                row.bind_number(s, key)
            } else {
                row.bind(s, key)
            })
        }
        Control::Number {
            min,
            max,
            step,
            slider: true,
            ..
        } => finish!(SliderRow::new(id, title, min, max).step(step).bind(s, key)),
        Control::Number {
            min,
            max,
            step,
            digits,
            ..
        } => finish!(
            SpinRow::new(id, title, min, max)
                .step(step, digits)
                .bind(s, key)
        ),
        Control::Entry => finish!(EntryRow::new(id, title).bind(s, key)),
    })
}

/// `--ids [PAGE]`: what a manifest can name. Of a page with no name given, only the page.
pub fn print_ids(extensions: Vec<Extension>, which: Option<&str>) {
    let settings = Settings::system().with_schema_dirs(tuna_overlay::schema_dirs());
    let mut tuna = Tuna::new(settings, Bus::quiet(), which);
    tuna.overlays = Overlays::new(extensions);
    for panel in panels::all().filter(|p| which.is_none_or(|w| p.id == w)) {
        println!("{}  ({})", panel.id, tuna.look(panel).0);
        if which.is_none() {
            continue;
        }
        for (group, row) in tuna.page(panel).index() {
            let group = group.map(|g| format!("{g}: ")).unwrap_or_default();
            println!("    {}  ({group}{})", row.key, row.title);
        }
    }
}

#[cfg(test)]
mod tests {
    use adw::testing::Tester;

    use super::*;

    /// The app on `panel`, with an extension that has `tables`.
    fn start(panel: &str, system: bool, tables: &str) -> Tester<Tuna> {
        let text = format!(
            "api = 1\nid = \"org.example.Test\"\nname = \"Test\"\n\
             capabilities = [\"extend-settings\"]\n{tables}"
        );
        let mut e = tuna_overlay::parse(&text, system).expect("valid");
        e.tried = true;
        add_panels(std::slice::from_ref(&e));
        let mut tuna = Tuna::new(Settings::memory(), Bus::fake(), Some(panel));
        tuna.overlays = Overlays::new(vec![e]);
        Tester::new(tuna, (1000.0, 2000.0))
    }

    const PAGES: &str = r#"
        [[settings-page]]
        id = "looks"
        title = "Looks"
        description = "How it looks."
        after = "power"
        [[settings-page.group]]
        title = "Movement"
        [[settings-page.group.row]]
        title = "Animations"
        schema = "org.gnome.desktop.interface"
        key = "enable-animations"
        [[settings-page.group.row]]
        title = "Not there"
        schema = "org.example.missing"
        key = "nothing"
        [[settings-page.group.row]]
        title = "See Power"
        open = "power"
        [[settings-page]]
        id = "deeper"
        title = "Deeper"
        parent = "looks"
    "#;

    #[test]
    fn a_page_is_in_the_sidebar_where_it_says() {
        let mut t = start("power", true, PAGES);
        let all = sections(t.app());
        let section = all.iter().find(|s| s.iter().any(|p| p.id == "looks"));
        let ids: Vec<_> = section.expect("there").iter().map(|p| p.id).collect();
        let at = ids.iter().position(|id| *id == "looks").expect("there");
        assert_eq!(ids[at - 1], "power");
        // One with a parent is inside it.
        assert!(!all.iter().flatten().any(|p| p.id == "deeper"));

        t.act(|t, ev| t.open("looks", ev));
        assert!(t.reads("How it looks.") && t.reads("Movement") && !t.reads("Not there"));
        assert!(!t.reads("Added by the extension Test."));
        t.click("open-deeper");
        assert_eq!(t.app().panel.id, "deeper");
        t.act(|t, ev| t.open("looks", ev));
        t.click("overlay/org.example.Test/looks/0/2");
        assert_eq!(t.app().panel.id, "power");
    }

    #[test]
    fn its_settings_are_changed_and_found() {
        let mut t = start("looks", true, PAGES);
        let s = t.app().settings.clone();
        let key = Key::new("org.gnome.desktop.interface", "enable-animations");
        if !s.has(key) {
            return println!("not checked: the settings aren't installed");
        }
        let was = s.bool(key);
        t.click("overlay/org.example.Test/looks/0/0");
        assert_eq!(s.bool(key), !was);
        let found = |query: &str| {
            let (titles, own) = t.app().matches(query);
            !titles.is_empty() || !own.is_empty()
        };
        assert!(found("looks") && found("animations") && !found("zebra"));
    }

    #[test]
    fn a_page_of_the_app_is_changed() {
        let before = start("windows", true, "");
        let index = before.app().page(before.app().panel).index();
        let (first, second) = (index[0].1.key.clone(), index[1].1.key.clone());
        let mut t = start(
            "windows",
            true,
            &format!(
                r#"
                [[settings-change]]
                page = "windows"
                title = "Windows & Work"
                hide-rows = ["{first}"]
                [[settings-change.row]]
                title = "Before the second"
                before = "{second}"
                [[settings-change.group]]
                title = "At the end"
                [[settings-change.group.row]]
                title = "Last"
                [[settings-change.row]]
                title = "With nowhere to go"
                after = "no-such-row"
                "#
            ),
        );
        let now: Vec<_> = t.app().page(t.app().panel).index();
        let keys: Vec<_> = now.iter().map(|(_, r)| r.key.as_str()).collect();
        assert!(!keys.contains(&first.as_str()));
        let at = keys.iter().position(|k| *k == second).expect("still there");
        assert_eq!(now[at - 1].1.title, "Before the second");
        assert_eq!(now.last().expect("a row").1.title, "Last");
        assert!(now.iter().any(|(_, r)| r.title == "With nowhere to go"));
        assert!(t.reads("Windows & Work"));
    }

    #[test]
    fn a_hidden_page_is_nowhere_but_opens_by_name() {
        let hide = "[[settings-change]]\npage = \"power\"\nhide = true\n";
        let mut t = start("sound", true, hide);
        assert!(!t.app().has("power") && t.app().matches("suspend").1.is_empty());
        t.act(|t, ev| t.open("power", ev));
        assert_eq!(t.app().panel.id, "power");
    }

    #[test]
    fn what_the_person_added_says_so() {
        let mut t = start("looks", false, PAGES);
        assert!(t.reads("How it looks. Added by the extension Test."));
        // Turned off, it is gone, and its page says why.
        t.act(|t, _| t.overlays.0[0].tried = false);
        assert!(!t.app().has("looks"));
        assert!(t.reads("This page is from Test, which is turned off."));
    }

    #[test]
    fn a_page_cant_take_the_name_of_one_of_the_apps() {
        let t = start(
            "power",
            true,
            "[[settings-page]]\nid = \"power\"\ntitle = \"Mine\"\n",
        );
        assert_eq!(t.app().look(t.app().panel).0, "Power");
        let all = sections(t.app());
        assert_eq!(all.iter().flatten().filter(|p| p.id == "power").count(), 1);
    }
}
