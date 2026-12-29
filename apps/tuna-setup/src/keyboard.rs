use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use adw::prelude::*;

use crate::header::page_header;
use crate::items::matching;
use crate::{Item, Setup};

const SHOWN: usize = 8;
const FALLBACK: &str = "xkb:us";
const SOURCES: Key = Key {
    schema: "org.gnome.desktop.input-sources",
    path: None,
    name: "sources",
};

pub trait Backend: Send + Sync {
    fn inputs(&self) -> Vec<Item>;
}

struct System;

pub fn system() -> Arc<dyn Backend> {
    Arc::new(System)
}

impl Backend for System {
    fn inputs(&self) -> Vec<Item> {
        read_inputs(&RULES, Path::new("/usr/share/ibus/component"))
    }
}

const RULES: [&str; 2] = [
    "/usr/share/X11/xkb/rules",
    "/usr/share/xkeyboard-config-2/rules",
];

fn read_inputs(rules: &[&str], ibus: &Path) -> Vec<Item> {
    {
        let mut all = BTreeMap::new();
        for file in ["evdev.xml", "evdev.extras.xml"] {
            let found = rules
                .iter()
                .find_map(|dir| std::fs::read_to_string(Path::new(dir).join(file)).ok());
            if let Some(text) = found {
                layouts(&text, &mut all);
            }
        }
        let components = std::fs::read_dir(ibus);
        for entry in components.into_iter().flatten().flatten() {
            if let Ok(text) = std::fs::read_to_string(entry.path()) {
                methods(&text, &mut all);
            }
        }
        let mut items: Vec<Item> = all
            .into_iter()
            .map(|((kind, id), title)| {
                let subtitle = if kind == "ibus" { "Input method" } else { "" };
                Item::new(format!("{kind}:{id}"), title).subtitle(subtitle)
            })
            .collect();
        items.sort_by_key(|i| i.title.to_lowercase());
        items
    }
}

fn parse(text: &str) -> Option<roxmltree::Document<'_>> {
    let options = roxmltree::ParsingOptions {
        allow_dtd: true,
        ..Default::default()
    };
    roxmltree::Document::parse_with_options(text, options).ok()
}

fn child<'a>(node: roxmltree::Node<'a, '_>, name: &str) -> Option<&'a str> {
    node.children()
        .find(|c| c.has_tag_name(name))?
        .text()
        .map(str::trim)
}

type Known = BTreeMap<(String, String), String>;

fn layouts(text: &str, all: &mut Known) {
    let Some(doc) = parse(text) else { return };
    let item = |node: roxmltree::Node<'_, '_>| {
        let item = node.children().find(|c| c.has_tag_name("configItem"))?;
        Some((
            child(item, "name")?.to_owned(),
            child(item, "description")?.to_owned(),
        ))
    };
    for layout in doc.descendants().filter(|n| n.has_tag_name("layout")) {
        let Some((id, name)) = item(layout) else {
            continue;
        };
        for variant in layout.descendants().filter(|n| n.has_tag_name("variant")) {
            if let Some((variant, name)) = item(variant) {
                all.insert(("xkb".into(), format!("{id}+{variant}")), name);
            }
        }
        all.entry(("xkb".into(), id)).or_insert(name);
    }
}

fn methods(text: &str, all: &mut Known) {
    let Some(doc) = parse(text) else { return };
    for engine in doc.descendants().filter(|n| n.has_tag_name("engine")) {
        if let Some(id) = child(engine, "name").filter(|id| !id.starts_with("xkb:")) {
            let name = child(engine, "longname").unwrap_or(id);
            all.insert(("ibus".into(), id.into()), name.into());
        }
    }
}

fn default_input(locale: &str, items: &[Item]) -> String {
    let name = locale.split(['.', '@']).next().unwrap_or_default();
    let (language, country) = name.split_once('_').unwrap_or((name, ""));
    [country, language]
        .into_iter()
        .filter(|code| !code.is_empty())
        .map(|code| format!("xkb:{}", code.to_lowercase()))
        .find(|id| items.iter().any(|i| &i.id == id))
        .unwrap_or_else(|| FALLBACK.to_owned())
}

fn source(id: &str) -> Option<(String, String)> {
    let (kind, name) = id.split_once(':')?;
    Some((kind.to_owned(), name.to_owned()))
}

#[derive(Default)]
pub struct State {
    inputs: Vec<Item>,
    search: String,
    selected: String,
    chosen: bool,
    expanded: bool,
}

fn preselect(app: &mut Setup) {
    if app.keyboard.chosen {
        return;
    }
    app.keyboard.selected = default_input(app.language.selected(), &app.keyboard.inputs);
}

pub fn enter(app: &mut Setup, ev: &mut adw::Event<'_>) {
    if !app.keyboard.inputs.is_empty() {
        return preselect(app);
    }
    let backend = app.services.keyboard.clone();
    app.background(
        ev,
        move || backend.inputs(),
        |s, inputs, _| {
            s.keyboard.inputs = inputs;
            preselect(s);
        },
    );
}

pub fn apply(app: &mut Setup) {
    if let Some(source) = source(&app.keyboard.selected) {
        app.settings.set_pairs(SOURCES, &[source]);
    }
}

pub fn can_continue(_: &Setup) -> bool {
    true
}

pub fn view(app: &Setup) -> Container<Setup> {
    let state = &app.keyboard;
    let found = matching(&state.inputs, &state.search, &state.selected);
    let searching = !state.search.trim().is_empty();
    let hidden = if state.expanded || searching {
        0
    } else {
        found.len().saturating_sub(SHOWN)
    };
    let mut group = PreferencesGroup::new();
    for item in found.iter().take(found.len() - hidden) {
        let id = item.id.clone();
        let row = ActionRow::new(format!("keyboard-{}", item.id), item.title.clone())
            .subtitle(item.subtitle.clone())
            .on_activated(move |s: &mut Setup, _| {
                s.keyboard.selected = id.clone();
                s.keyboard.chosen = true;
            });
        group = group.row(if item.id == state.selected {
            row.suffix(Image::new("object-select-symbolic"))
        } else {
            row
        });
    }
    if hidden > 0 {
        group = group.row(
            ButtonRow::new("keyboard-more", "More…")
                .on_activated(|s: &mut Setup, _| s.keyboard.expanded = true),
        );
    }
    let search = Entry::new("keyboard-search", "Search", state.search.clone())
        .icon("system-search-symbolic")
        .on_change(|s: &mut Setup, text, _| s.keyboard.search = text);
    vbox::<Setup>(18.0)
        .margin(12.0, 24.0)
        .child(page_header(
            "input-keyboard-symbolic",
            "Typing",
            "Select your keyboard layout or an input method.",
        ))
        .child(Clamp::new(vbox::<Setup>(12.0).child(search).child(group)).max_width(420.0))
}

#[cfg(test)]
pub struct Fake;

#[cfg(test)]
impl Backend for Fake {
    fn inputs(&self) -> Vec<Item> {
        vec![
            Item::new("xkb:de", "German"),
            Item::new("xkb:fr", "French"),
            Item::new("xkb:us", "English (US)"),
            Item::new("ibus:libpinyin", "Chinese (Intelligent Pinyin)").subtitle("Input method"),
        ]
    }
}

#[cfg(test)]
pub fn fake() -> Arc<dyn Backend> {
    Arc::new(Fake)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Step;
    use crate::tests::start;

    fn after_choosing_german() -> adw::testing::Tester<Setup> {
        let mut t = start(Step::Welcome);
        t.act(crate::language::enter);
        t.click("language-de_DE.UTF-8");
        t.click("setup_forward");
        t
    }

    #[test]
    fn the_layout_of_the_chosen_language_is_preselected() {
        let t = after_choosing_german();
        assert_eq!(t.app().step(), Step::Keyboard);
        assert_eq!(t.app().keyboard.selected, "xkb:de");
    }

    #[test]
    fn next_writes_the_chosen_source_and_skip_writes_none() {
        let mut t = after_choosing_german();
        t.click("keyboard-xkb:fr");
        let settings = t.app().settings.clone();
        if !settings.has(SOURCES) {
            return println!("not checked: the settings aren't installed");
        }
        let before = settings.pairs(SOURCES);
        t.click("setup_skip");
        assert_eq!(settings.pairs(SOURCES), before);

        let mut t = after_choosing_german();
        t.click("keyboard-xkb:fr");
        t.click("setup_forward");
        let settings = t.app().settings.clone();
        assert_eq!(
            settings.pairs(SOURCES),
            [("xkb".to_owned(), "fr".to_owned())]
        );
    }

    #[test]
    fn unknown_countries_fall_back_to_the_language_and_then_to_us() {
        let items = Fake.inputs();
        assert_eq!(default_input("de_DE.UTF-8", &items), "xkb:de");
        assert_eq!(default_input("fr_CA.UTF-8", &items), "xkb:fr");
        assert_eq!(default_input("ja_JP.UTF-8", &items), "xkb:us");
        assert_eq!(default_input("", &items), "xkb:us");
    }

    #[test]
    fn the_installed_layouts_are_listed() {
        let dir = std::env::temp_dir().join(format!("setup-xkb-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("evdev.xml"),
            "<!DOCTYPE xkbConfigRegistry SYSTEM \"xkb.dtd\"><xkbConfigRegistry><layoutList>\
             <layout><configItem><name>us</name><description>English (US)</description>\
             </configItem></layout></layoutList></xkbConfigRegistry>",
        )
        .unwrap();
        let found = read_inputs(&[dir.to_str().unwrap()], Path::new("/nonexistent"));
        std::fs::remove_dir_all(dir).unwrap();
        assert_eq!(found, [Item::new("xkb:us", "English (US)")]);
    }

    #[test]
    fn layouts_and_input_methods_are_read_from_their_files() {
        let mut all = Known::new();
        layouts(
            "<xkbConfigRegistry><layoutList><layout><configItem><name>de</name>\
             <description>German</description></configItem><variantList><variant>\
             <configItem><name>nodeadkeys</name><description>German (no dead keys)</description>\
             </configItem></variant></variantList></layout></layoutList></xkbConfigRegistry>",
            &mut all,
        );
        methods(
            "<component><engines><engine><name>libpinyin</name><longname>Pinyin</longname></engine>\
             <engine><name>xkb:us::eng</name></engine></engines></component>",
            &mut all,
        );
        let names: Vec<_> = all.keys().map(|(k, id)| format!("{k}:{id}")).collect();
        assert_eq!(names, ["ibus:libpinyin", "xkb:de", "xkb:de+nodeadkeys"]);
    }
}

pub fn signal(_: &mut Setup, _: &adw::ui::Signal, _: &mut adw::Event<'_>) -> bool {
    false
}
