use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use adw::prelude::*;
use adw::ui::{Signal, Ui};

use crate::items::matching;
use crate::{Item, Mode, Setup};

/// Rows before "more", GNOME Initial Setup's `MIN_ROWS`.
const SHOWN: usize = 5;
/// The variants of the language's layout that are offered first.
const VARIANTS: [&str; 6] = [
    "intl",
    "altgr-intl",
    "dvorak",
    "colemak",
    "nodeadkeys",
    "mac",
];
const FALLBACK: &str = "xkb:us";
const SOURCES: Key = Key {
    schema: "org.gnome.desktop.input-sources",
    path: None,
    name: "sources",
};

pub trait Backend: Send + Sync {
    fn inputs(&self) -> Vec<Item>;
    /// Whether a layout can be shown, which takes GNOME's Tecla.
    fn previews(&self) -> bool {
        false
    }
    /// Shows the layout, written as `us` or `us+dvorak`.
    fn preview(&self, _layout: &str) {}
}

struct System;

pub fn system() -> Arc<dyn Backend> {
    Arc::new(System)
}

impl Backend for System {
    fn inputs(&self) -> Vec<Item> {
        read_inputs(&RULES, Path::new("/usr/share/ibus/component"))
    }

    fn previews(&self) -> bool {
        std::env::var_os("PATH")
            .is_some_and(|path| std::env::split_paths(&path).any(|d| d.join("tecla").is_file()))
    }

    fn preview(&self, layout: &str) {
        match std::process::Command::new("tecla").arg(layout).spawn() {
            // Waited for, so that it doesn't stay behind as a zombie.
            Ok(mut tecla) => drop(std::thread::spawn(move || tecla.wait())),
            Err(e) => eprintln!("Couldn’t show the layout: {e}"),
        }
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

/// The few offered before "more": the language's layout, then its best known variants.
fn suggested<'a>(default: &str, items: &[&'a Item]) -> Vec<&'a str> {
    let variants = format!("{default}+");
    let rank = |id: &str| match id.strip_prefix(&variants) {
        _ if id == default => Some(0),
        Some(variant) => {
            let known = VARIANTS.iter().position(|v| *v == variant);
            Some(known.map_or(VARIANTS.len() + 1, |at| at + 1))
        }
        None => None,
    };
    let mut ranked: Vec<(usize, &str)> = items
        .iter()
        .filter_map(|item| Some((rank(&item.id)?, item.id.as_str())))
        .collect();
    ranked.sort_by_key(|(rank, _)| *rank);
    ranked.into_iter().take(SHOWN).map(|(_, id)| id).collect()
}

fn source(id: &str) -> Option<(String, String)> {
    let (kind, name) = id.split_once(':')?;
    Some((kind.to_owned(), name.to_owned()))
}

#[derive(Default)]
pub struct State {
    inputs: Vec<Item>,
    shown_rows: Vec<String>,
    selected: String,
    preselected: String,
    chosen: bool,
    expanded: bool,
}

const LIST: &str = "keyboard/input_chooser/input_list";
const SEARCH: &str = "keyboard/input_chooser/filter_entry";
const ROW: &str = "input_row_";
const MORE_ROW: &str = "input_more_row";
const NO_RESULTS_ROW: &str = "input_no_results_row";

pub fn wire(ui: &mut Ui) {
    ui.connect(SEARCH, "search-changed", "input_search");
}

fn preselect(app: &mut Setup) {
    if !app.keyboard.chosen {
        let default = default_input(app.language.selected(), &app.keyboard.inputs);
        app.keyboard.selected = default.clone();
        app.keyboard.preselected = default;
    }
    refresh(app);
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
    let Some(source) = source(&app.keyboard.selected) else {
        return;
    };
    app.settings
        .set_pairs(SOURCES, std::slice::from_ref(&source));
    // The login screen and new accounts take the computer's layout from localed.
    if app.mode() != Mode::NewUser || app.mock || source.0 != "xkb" {
        return;
    }
    let (layout, variant) = source.1.split_once('+').unwrap_or((&source.1, ""));
    let (layout, variant) = (layout.to_owned(), variant.to_owned());
    let system = app.services.locale.clone();
    let set = move || {
        if let Err(e) = system.set_keyboard(&layout, &variant) {
            eprintln!("Couldn’t set the computer’s keyboard: {e}");
        }
    };
    if app.handle().is_some() {
        std::thread::spawn(set);
    } else {
        set();
    }
}

fn refresh(app: &mut Setup) {
    let search = app.ui.string(SEARCH, "text");
    let searching = !search.trim().is_empty();
    let state = &app.keyboard;
    let mut found = matching(&state.inputs, &search, &state.preselected);
    found.sort_by_key(|item| item.title.to_lowercase());
    // The suggestions and the choice come first, the rest behind "more".
    let first = suggested(&state.preselected, &found);
    let is_first = |item: &Item| first.contains(&item.id.as_str()) || item.id == state.selected;
    found.sort_by_key(|item| !is_first(item));
    let all = state.expanded || searching || found.len() <= SHOWN;
    let shown: Vec<Item> = found
        .iter()
        .filter(|item| all || is_first(item))
        .map(|item| (*item).clone())
        .collect();
    let hidden = found.len() - shown.len();
    let mut rows: Vec<String> = shown
        .iter()
        .map(|item| format!("{ROW}{}", item.id))
        .collect();
    if found.is_empty() {
        rows.push(NO_RESULTS_ROW.into());
    }
    if hidden > 0 {
        rows.push(MORE_ROW.into());
    }
    let previews = app.services.keyboard.previews();
    if rows != app.keyboard.shown_rows {
        rebuild(app, &rows);
        for input in &shown {
            let row = format!("{ROW}{}", input.id);
            app.ui.set(&row, "name", input.title.as_str());
            app.ui.set(&row, "kind", input.subtitle.as_str());
            let preview = previews && input.id.starts_with("xkb:");
            app.ui.set(&row, "preview", preview);
        }
    }
    show_checkmark(app);
}

fn rebuild(app: &mut Setup, rows: &[String]) {
    for old in std::mem::take(&mut app.keyboard.shown_rows) {
        app.ui.remove(&old);
    }
    for row in rows {
        let class = match row.as_str() {
            MORE_ROW => "InputMoreRow",
            NO_RESULTS_ROW => "InputNoResultsRow",
            _ => "InputRow",
        };
        app.ui.append(LIST, class, row);
    }
    app.keyboard.shown_rows = rows.to_vec();
}

fn show_checkmark(app: &mut Setup) {
    for row in &app.keyboard.shown_rows {
        let chosen = row.strip_prefix(ROW) == Some(app.keyboard.selected.as_str());
        app.ui.set(row, "checked", if chosen { 1.0 } else { 0.0 });
    }
}

pub fn signal(app: &mut Setup, signal: &Signal, ev: &mut adw::Event<'_>) -> bool {
    match signal.handler.as_str() {
        "input_search" => refresh(app),
        "input_preview" => {
            let row = signal.object.strip_prefix(ROW).unwrap_or_default();
            if let Some((_, layout)) = source(row) {
                app.services.keyboard.preview(&layout);
            }
        }
        "input_more" => {
            app.keyboard.expanded = true;
            refresh(app);
        }
        "input_chosen" => {
            let id = signal
                .object
                .strip_prefix(ROW)
                .unwrap_or_default()
                .to_owned();
            if app.keyboard.chosen && id == app.keyboard.selected {
                app.advance(ev);
            } else {
                app.keyboard.selected = id;
                app.keyboard.chosen = true;
                show_checkmark(app);
            }
        }
        _ => return false,
    }
    true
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
        t.click("language_row_de_DE.UTF-8");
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
    fn the_languages_layout_and_its_variants_are_offered_first() {
        let items: Vec<Item> = [
            "xkb:fr",
            "xkb:us",
            "xkb:us+chr",
            "xkb:us+dvorak",
            "xkb:us+euro",
            "xkb:us+haw",
            "xkb:us+intl",
        ]
        .map(|id| Item::new(id, id))
        .into();
        let items: Vec<&Item> = items.iter().collect();
        assert_eq!(
            suggested("xkb:us", &items),
            [
                "xkb:us",
                "xkb:us+intl",
                "xkb:us+dvorak",
                "xkb:us+chr",
                "xkb:us+euro"
            ]
        );
    }

    #[test]
    fn next_writes_the_chosen_source_and_back_writes_none() {
        let mut t = after_choosing_german();
        t.click("input_row_xkb:fr");
        let settings = t.app().settings.clone();
        if !settings.has(SOURCES) {
            return println!("not checked: the settings aren't installed");
        }
        let before = settings.pairs(SOURCES);
        t.click("setup_back");
        assert_eq!(settings.pairs(SOURCES), before);

        let mut t = after_choosing_german();
        t.click("input_row_xkb:fr");
        t.click("setup_forward");
        let settings = t.app().settings.clone();
        assert_eq!(
            settings.pairs(SOURCES),
            [("xkb".to_owned(), "fr".to_owned())]
        );
    }

    #[test]
    fn the_preselected_layout_has_the_check_mark_and_searching_filters() {
        let mut t = after_choosing_german();
        assert_eq!(t.app().ui.number("input_row_xkb:de", "checked"), 1.0);
        assert_eq!(t.app().ui.number("input_row_xkb:fr", "checked"), 0.0);
        t.act(|s, ev| {
            s.ui.set(SEARCH, "text", "pinyin");
            let search = adw::ui::Signal {
                handler: "input_search".into(),
                object: SEARCH.into(),
                name: "search-changed".into(),
                detail: None,
            };
            signal(s, &search, ev);
        });
        assert!(t.has("input_row_ibus:libpinyin"));
        assert!(!t.has("input_row_xkb:fr"));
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
