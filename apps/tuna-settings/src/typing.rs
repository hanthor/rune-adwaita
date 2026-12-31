//! Input sources, special keys, and keyboard shortcuts.

use std::collections::BTreeMap;

use adw::prelude::*;
use rune::Key as Pressed;
use rune::{KeyEvent, Mods};

use crate::Tuna;
use crate::keys::{input_sources, media_keys, mutter};
use crate::panels::{group, id};
use crate::picker::{Item, Picker};

/// What the panels remember between frames.
#[derive(Default)]
pub struct State {
    /// Every layout and input method: kind and id, and its name.
    known: BTreeMap<(String, String), String>,
    search: String,
    editing: Option<Editing>,
    /// Every shortcut, by section.
    sections: Vec<Section>,
    /// The title of the section whose page is open.
    open: String,
    resetting: bool,
}

/// Shortcuts that are shown together.
struct Section {
    title: String,
    shortcuts: Vec<Shortcut>,
}

struct Shortcut {
    key: Key,
    title: String,
    /// Does the same the other way round, with Shift.
    reverse: Option<Key>,
    /// Only looked at to avoid using keys twice.
    hidden: bool,
}

impl State {
    /// Opens the page of a section.
    pub fn start_with(&mut self, section: String) {
        self.open = section;
    }

    /// The section that is open.
    pub fn section(&self) -> &str {
        &self.open
    }
}

#[cfg(test)]
impl State {
    pub fn is_editing(&self) -> bool {
        self.editing.is_some()
    }

    pub fn clear_search(&mut self) {
        self.search.clear();
    }
}

/// The shortcut being changed.
struct Editing {
    what: What,
    /// The new keys, once pressed.
    keys: Option<String>,
    /// Whether the next keys are the new ones.
    listening: bool,
}

impl Editing {
    fn found(&mut self, keys: String) {
        self.keys = Some(keys);
        self.listening = false;
    }
}

enum What {
    /// One of the desktop's.
    Setting(Key, String),
    /// Keys to send, which may be in use elsewhere.
    Sent(Key, String),
    /// One the person made: where it is stored, unless it is new.
    Own {
        path: Option<String>,
        name: String,
        command: String,
        old: String,
    },
}

/// Reads the layouts and input methods there are.
pub fn enter(t: &mut Tuna) {
    if t.typing.known.is_empty() {
        t.bus
            .background(known, |t, known, _| t.typing.known = known);
    }
    if t.typing.sections.is_empty() {
        t.typing.sections = sections(t);
    }
}

fn known() -> BTreeMap<(String, String), String> {
    let mut all = BTreeMap::new();
    for file in ["evdev.xml", "evdev.extras.xml"] {
        if let Ok(text) = std::fs::read_to_string(format!("/usr/share/X11/xkb/rules/{file}")) {
            layouts(&text, &mut all);
        }
    }
    for entry in std::fs::read_dir("/usr/share/ibus/component")
        .into_iter()
        .flatten()
        .flatten()
    {
        if let Ok(text) = std::fs::read_to_string(entry.path()) {
            methods(&text, &mut all);
        }
    }
    all
}

fn parse(text: &str) -> Option<roxmltree::Document<'_>> {
    let options = roxmltree::ParsingOptions {
        allow_dtd: true,
        ..Default::default()
    };
    roxmltree::Document::parse_with_options(text, options).ok()
}

/// The text of the first child called `name`.
fn child<'a>(node: roxmltree::Node<'a, '_>, name: &str) -> Option<&'a str> {
    node.children()
        .find(|c| c.has_tag_name(name))?
        .text()
        .map(str::trim)
}

fn layouts(text: &str, all: &mut BTreeMap<(String, String), String>) {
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

fn methods(text: &str, all: &mut BTreeMap<(String, String), String>) {
    let Some(doc) = parse(text) else { return };
    for engine in doc.descendants().filter(|n| n.has_tag_name("engine")) {
        if let Some(id) = child(engine, "name").filter(|id| !id.starts_with("xkb:")) {
            let name = child(engine, "longname").unwrap_or(id);
            all.insert(("ibus".into(), id.into()), name.into());
        }
    }
}

fn source_name(t: &Tuna, source: &(String, String)) -> String {
    t.typing.known.get(source).unwrap_or(&source.1).clone()
}

/// The part of the Keyboard panel about input sources.
pub fn sources(t: &Tuna) -> PreferencesGroup<Tuna> {
    let all = t.settings.pairs(input_sources::SOURCES);
    let writable = t.settings.is_writable(input_sources::SOURCES);
    let last = all.len().saturating_sub(1);
    let rows = all.iter().enumerate().map(|(i, source)| {
        let key = |what: &str| format!("source-{what}-{}-{}", source.0, source.1);
        let change = move |f: fn(&mut Vec<(String, String)>, usize)| {
            move |t: &mut Tuna, ev: &mut Event<'_>| {
                let mut all = t.settings.pairs(input_sources::SOURCES);
                if i < all.len() {
                    f(&mut all, i);
                    t.set(ev, |s| s.set_pairs(input_sources::SOURCES, &all));
                }
            }
        };
        let mut menu = Menu::new();
        if i > 0 {
            menu = menu.item("Move Up", change(|all, i| all.swap(i, i - 1)));
        }
        if i < last {
            menu = menu.item("Move Down", change(|all, i| all.swap(i, i + 1)));
        }
        if source.0 == "xkb" {
            let layout = source.1.clone();
            menu = menu
                .section()
                .item("View Keyboard Layout", move |_: &mut Tuna, ev| {
                    let started = std::process::Command::new("tecla").arg(&layout).spawn();
                    match started {
                        Ok(mut child) => {
                            std::thread::spawn(move || child.wait());
                        }
                        Err(_) => ev.toast("The keyboard viewer isn’t installed"),
                    }
                });
        }
        if last > 0 {
            menu = menu.section().item(
                "Remove",
                change(|all, i| {
                    all.remove(i);
                }),
            );
        }
        let more = MenuButton::icon(key("more"), "view-more-symbolic", "View More", menu);
        ActionRow::new(key("row"), source_name(t, source))
            .icon("list-drag-handle-symbolic")
            .suffix(more)
            .enabled(writable)
    });
    group("Input Sources")
        .description("Includes keyboard layouts and input methods")
        .rows(rows)
        .row(
            ButtonRow::new("source-add", "Add Input Source")
                .icon("list-add-symbolic")
                .enabled(writable)
                .on_activated(add_source),
        )
}

fn add_source(t: &mut Tuna, _: &mut Event<'_>) {
    let used = t.settings.pairs(input_sources::SOURCES);
    let mut items: Vec<_> = t
        .typing
        .known
        .iter()
        .filter(|(source, _)| !used.contains(source))
        .map(|((kind, id), name)| Item::new(format!("{kind}:{id}"), name.clone()))
        .collect();
    items.sort_by(|a, b| a.title.cmp(&b.title));
    t.picker = Some(Picker::new(
        "Add an Input Source",
        items,
        "",
        |t, picked, ev| {
            if let Some((kind, id)) = picked.split_once(':') {
                let mut all = t.settings.pairs(input_sources::SOURCES);
                all.push((kind.into(), id.into()));
                t.set(ev, |s| s.set_pairs(input_sources::SOURCES, &all));
            }
        },
    ));
}

/// Whether windows share the input source. Only asked where there are several.
pub fn switching(t: &Tuna) -> PreferencesGroup<Tuna> {
    let s = &t.settings;
    let list = group("Input Source Switching");
    if !s.has(input_sources::PER_WINDOW) {
        return list;
    }
    let keys = Key::new("org.gnome.desktop.wm.keybindings", "switch-input-source");
    let keys = s.strings(keys).into_iter().next().unwrap_or_default();
    let about = if keys.is_empty() {
        String::new()
    } else {
        format!(
            "Input sources can be switched using the {} keyboard shortcut.\nThis can be changed \
             in the keyboard shortcut settings.",
            spoken(&keys)
        )
    };
    let choice = |on: bool, key: &str, title: &str| {
        RadioRow::new(key, title)
            .active(s.bool(input_sources::PER_WINDOW) == on)
            .enabled(s.is_writable(input_sources::PER_WINDOW))
            .on_activated(move |t: &mut Tuna, ev| {
                t.set(ev, |s| s.set_bool(input_sources::PER_WINDOW, on))
            })
    };
    list.description(about)
        .row(choice(
            false,
            "same-source",
            "Use the same source for all windows",
        ))
        .row(choice(
            true,
            "own-source",
            "Switch input sources individually for each window",
        ))
}

/// `<Super>space` as people say it.
fn spoken(keys: &str) -> String {
    let (mods, key) = normal(keys);
    let word = |w: &str| {
        let mut w = w.replace('_', " ");
        if let Some(first) = w.get_mut(..1) {
            first.make_ascii_uppercase();
        }
        match w.as_str() {
            "Control" | "Primary" => "Ctrl".to_owned(),
            _ => w,
        }
    };
    let all: Vec<_> = mods
        .iter()
        .map(String::as_str)
        .chain([key.as_str()])
        .collect();
    all.into_iter().map(word).collect::<Vec<_>>().join("+")
}

/// A key that gives more characters, stored as a layout option with this beginning.
struct Special {
    page: &'static str,
    start: &'static str,
    about: &'static str,
    /// The switch to not choose any, and what the row reads then.
    unset: (&'static str, &'static str),
    /// The switch is on while nothing is chosen.
    default: bool,
    keys: &'static [(&'static str, &'static str)],
}

const ALTERNATE: Special = Special {
    page: "alternate-characters",
    start: "lv3:",
    about: "The alternate characters key can be used to enter additional characters. These are \
            sometimes printed as a third-option on your keyboard.",
    unset: ("Layout Default", "Default"),
    default: true,
    keys: &[
        ("ralt_alt", "None"),
        ("lalt_switch", "Left Alt"),
        ("ralt_switch", "Right Alt"),
        ("lwin_switch", "Left Super"),
        ("rwin_switch", "Right Super"),
        ("menu_switch", "Menu key"),
        ("switch", "Right Ctrl"),
    ],
};
const COMPOSE: Special = Special {
    page: "compose-key",
    start: "compose:",
    about: "The compose key allows a wide variety of characters to be entered. To use it, press \
            compose then a sequence of characters. For example, compose key followed by C and o \
            will enter ©, a followed by ' will enter á.",
    unset: ("Compose Key", "Disabled"),
    default: false,
    keys: &[
        ("ralt", "Right Alt"),
        ("lwin", "Left Super"),
        ("rwin", "Right Super"),
        ("menu", "Menu key"),
        ("lctrl", "Left Ctrl"),
        ("rctrl", "Right Ctrl"),
        ("caps", "Caps Lock"),
        ("sclk", "Scroll Lock"),
        ("prsc", "Print Screen"),
        ("ins", "Insert"),
    ],
};

impl Special {
    fn now(&self, t: &Tuna) -> Option<&'static str> {
        let options = t.settings.strings(input_sources::OPTIONS);
        let now = options.iter().find_map(|o| o.strip_prefix(self.start))?;
        self.keys.iter().map(|k| k.0).find(|k| *k == now)
    }

    fn row(&self, t: &Tuna) -> NavigationRow<Tuna> {
        let now = self.now(t);
        let name = self.keys.iter().find(|k| Some(k.0) == now);
        crate::panels::open(self.page)
            .value(name.map_or(self.unset.1, |k| k.1))
            .visible(t.settings.has(input_sources::OPTIONS))
    }

    fn page(&self, t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
        let start = self.start;
        let choose = move |t: &mut Tuna, option: Option<&str>, ev: &mut Event<'_>| {
            let mut all = t.settings.strings(input_sources::OPTIONS);
            all.retain(|o| !o.starts_with(start));
            all.extend(option.map(|o| format!("{start}{o}")));
            t.set(ev, |s| s.set_strings(input_sources::OPTIONS, &all));
        };
        let now = self.now(t);
        let (default, first) = (self.default, self.keys[0].0);
        let writable = t.settings.is_writable(input_sources::OPTIONS);
        let rows = self.keys.iter().map(|&(id, name)| {
            RadioRow::new(format!("option-{id}"), name)
                .active(now == Some(id))
                .on_activated(move |t: &mut Tuna, ev| choose(t, Some(id), ev))
        });
        page.description(self.about)
            .group(
                PreferencesGroup::new().row(
                    SwitchRow::new("option-on", self.unset.0)
                        .active(now.is_none() == default)
                        .enabled(writable)
                        .on_toggle(move |t: &mut Tuna, on, ev| {
                            choose(t, (on != default).then_some(first), ev)
                        }),
                ),
            )
            .group(
                PreferencesGroup::new()
                    .enabled(now.is_some() && writable)
                    .rows(rows),
            )
    }
}

pub fn special(t: &Tuna) -> PreferencesGroup<Tuna> {
    group("Special Character Entry")
        .description("Methods for entering symbols and letter variants using the keyboard")
        .row(ALTERNATE.row(t))
        .row(COMPOSE.row(t))
}

pub fn alternate(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    ALTERNATE.page(t, page)
}

pub fn compose(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    COMPOSE.page(t, page)
}

macro_rules! list {
    ($name:literal) => {
        ($name, include_str!(concat!("../data/keybindings/", $name)))
    };
}

/// GNOME's lists of shortcuts. Those of the installed version are used instead where there are any.
const LISTS: [(&str, &str); 12] = [
    list!("00-multimedia.xml"),
    list!("01-input-sources.xml"),
    list!("01-launchers.xml"),
    list!("01-system.xml"),
    list!("50-accessibility.xml"),
    list!("50-gnome-shell-launchers.xml"),
    list!("50-gnome-shell-screenshots.xml"),
    list!("50-gnome-shell-system.xml"),
    list!("50-mutter-navigation.xml"),
    list!("50-mutter-system.xml"),
    list!("50-mutter-wayland.xml"),
    list!("50-mutter-windows.xml"),
];

/// Tuna's own shortcuts, whose schemas say what they do.
const TUNA: [(&str, &str); 2] = [
    ("Scrolling Layout", "org.tuna.shell.strip.keybindings"),
    ("Tuna Shell", "org.tuna.shell.keybindings"),
];

const OWN: &str = "Custom Shortcuts";

fn sections(t: &Tuna) -> Vec<Section> {
    let mut files: BTreeMap<String, String> = LISTS
        .iter()
        .map(|(name, text)| ((*name).to_owned(), (*text).to_owned()))
        .collect();
    let dirs = gio::glib::system_data_dirs();
    // The first folder wins.
    for dir in dirs.iter().rev() {
        let dir = std::fs::read_dir(dir.join("gnome-control-center/keybindings"));
        for file in dir.into_iter().flatten().flatten() {
            let name = file.file_name().to_string_lossy().into_owned();
            if name.ends_with(".xml")
                && let Ok(text) = std::fs::read_to_string(file.path())
            {
                files.insert(name, text);
            }
        }
    }
    let mut all: BTreeMap<String, Vec<Shortcut>> = BTreeMap::new();
    for text in files.values() {
        if let Some((title, shortcuts)) = shortcuts_in(t, text) {
            all.entry(title).or_default().extend(shortcuts);
        }
    }
    for (title, schema) in TUNA {
        let keys = t.settings.keys(schema).into_iter();
        let shortcuts: Vec<_> = keys
            .filter(|k| t.settings.kind(*k) == "as")
            .map(|key| Shortcut {
                key,
                title: summary(t, key),
                reverse: None,
                hidden: false,
            })
            .collect();
        all.entry(title.into()).or_default().extend(shortcuts);
    }
    all.into_iter()
        .filter(|(_, shortcuts)| shortcuts.iter().any(|s| !s.hidden))
        .map(|(title, mut shortcuts)| {
            shortcuts.sort_by_key(|s| s.title.to_lowercase());
            Section { title, shortcuts }
        })
        .collect()
}

/// What one of the lists names, as far as it is installed.
fn shortcuts_in(t: &Tuna, text: &str) -> Option<(String, Vec<Shortcut>)> {
    let xml = parse(text)?;
    let root = xml.root_element();
    let title = root.attribute("name")?;
    if !matches!(
        root.attribute("wm_name"),
        None | Some("Mutter" | "GNOME Shell")
    ) {
        return None;
    }
    let entries = root.children().filter(|n| n.has_tag_name("KeyListEntry"));
    let shortcuts = entries.filter_map(|entry| {
        let schema = entry.attribute("schema").or(root.attribute("schema"))?;
        let key = |name| Key::new(crate::keys::kept(schema), crate::keys::kept(name));
        let name = entry.attribute("name")?;
        let reverse = entry.attribute("reverse-entry").map(key);
        let key = key(name);
        t.settings.has(key).then(|| Shortcut {
            key,
            title: entry.attribute("description").unwrap_or(name).to_owned(),
            reverse: reverse.filter(|r| t.settings.has(*r)),
            hidden: entry.attribute("hidden") == Some("true"),
        })
    });
    Some((title.to_owned(), shortcuts.collect()))
}

fn summary(t: &Tuna, key: Key) -> String {
    let title = t
        .settings
        .summary(key)
        .unwrap_or_else(|| key.name.replace('-', " "));
    title.trim_end_matches('.').to_owned()
}

/// An accelerator in words, with the modifiers in the usual order.
pub fn label(keys: &str) -> String {
    let at = keys.rfind('>').map_or(0, |i| i + 1);
    if keys[at..].is_empty() {
        return "Disabled".into();
    }
    let has = normal(keys).0;
    let mods = ["shift", "control", "alt", "super"];
    let mods = mods.iter().filter(|m| has.iter().any(|h| h == *m));
    let mods: String = mods.map(|m| format!("<{m}>")).collect();
    ShortcutLabel::text(&(mods + &keys[at..]))
}

fn assigned(t: &Tuna, key: Key) -> String {
    t.settings
        .strings(key)
        .into_iter()
        .find(|k| !k.is_empty())
        .unwrap_or_default()
}

/// A setting of a shortcut the person made.
fn own_key(path: &str, name: &'static str) -> Key {
    Key {
        schema: "org.gnome.settings-daemon.plugins.media-keys.custom-keybinding",
        path: Some(crate::keys::kept(path)),
        name,
    }
}

const OWN_PATH: &str = "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/custom";

/// Every section, or what was searched for.
pub fn shortcuts(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let search = t.typing.search.to_lowercase();
    let field = crate::apps::SearchField {
        key: "shortcut-search",
        about: "Search shortcuts",
        text: t.typing.search.clone(),
        change: |t, text| t.typing.search = text,
    };
    let titles = t.typing.sections.iter().map(|s| s.title.as_str());
    let titles = titles.chain(t.settings.has(media_keys::OWN).then_some(OWN));
    if !search.trim().is_empty() {
        let found: Vec<_> = titles
            .map(|title| (title, rows(t, title, &search)))
            .filter(|(_, rows)| !rows.is_empty())
            .collect();
        if found.is_empty() {
            let status = StatusPage::new("edit-find-symbolic", "No Results Found");
            let status = status.description("Try a different search");
            return Page::status("Keyboard Shortcuts", status).top_bar(field);
        }
        let groups = found.into_iter();
        return groups.fold(page.top_bar(field), |page, (title, rows)| {
            page.group(group(title).rows(rows))
        });
    }
    let sections = titles.map(|title| {
        let open = title.to_owned();
        let changed = shown(t, title).filter(|s| t.settings.is_set(s.key)).count();
        let row = NavigationRow::new(format!("section-{title}"), title).on_activated(
            move |t: &mut Tuna, ev| {
                t.typing.open.clone_from(&open);
                t.open("shortcut-section", ev);
            },
        );
        match changed {
            0 => row,
            n => row.value(format!("{n} modified")),
        }
    });
    let mut page = page
        .top_bar(field)
        .group(PreferencesGroup::new().rows(sections));
    if t.settings.has(mutter::OVERLAY) {
        let on = matches!(
            t.settings.string(mutter::OVERLAY).as_str(),
            "Super" | "Super_L"
        );
        page = page.group(
            PreferencesGroup::new().row(
                SwitchRow::new(id(mutter::OVERLAY), "Activities Overview Shortcut")
                    .subtitle("Use the Super key to open the overview")
                    .active(on)
                    .on_toggle(|t: &mut Tuna, on, ev| {
                        let to = if on { "Super" } else { "" };
                        t.set(ev, |s| s.set_string(mutter::OVERLAY, to));
                    }),
            ),
        );
    }
    page.group(
        PreferencesGroup::new().row(
            ButtonRow::new("shortcuts-reset", "Reset All…")
                .destructive()
                .on_activated(|t: &mut Tuna, _| t.typing.resetting = true),
        ),
    )
}

/// Asks before every change is lost.
pub fn question(t: &Tuna) -> Option<AlertDialog<Tuna>> {
    t.typing.resetting.then(|| {
        AlertDialog::new(
            "Reset All Shortcuts?",
            "All changes to keyboard shortcuts will be lost",
        )
        .response("cancel", "Cancel", ResponseStyle::Default)
        .response("reset", "Reset All", ResponseStyle::Destructive)
        .on_response(|t: &mut Tuna, answer, _| {
            t.typing.resetting = false;
            if answer == "reset" {
                for shortcut in t.typing.sections.iter().flat_map(|s| &s.shortcuts) {
                    t.settings.reset(shortcut.key);
                }
                t.settings.reset(mutter::OVERLAY);
            }
        })
    })
}

/// The shortcuts of one section.
pub fn section(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let title = &t.typing.open;
    let rows = rows(t, title, "");
    if title != OWN {
        return page
            .title(title.clone())
            .group(PreferencesGroup::new().rows(rows));
    }
    if rows.is_empty() {
        return Page::status(
            OWN,
            StatusPage::new("input-keyboard-symbolic", "Add Custom Shortcuts")
                .description(
                    "Set up custom shortcuts for launching apps, running scripts, and more",
                )
                .button(
                    Button::new("own-add", "Add Shortcut…")
                        .style(ButtonStyle::Suggested)
                        .pill()
                        .on_press(add),
                ),
        );
    }
    page.title(OWN).group(
        PreferencesGroup::new().rows(rows).row(
            ButtonRow::new("own-add", "Add Shortcut")
                .icon("list-add-symbolic")
                .on_activated(add),
        ),
    )
}

fn add(t: &mut Tuna, ev: &mut Event<'_>) {
    let what = What::Own {
        path: None,
        name: String::new(),
        command: String::new(),
        old: String::new(),
    };
    start(t, what, ev);
}

fn shown<'a>(t: &'a Tuna, title: &str) -> impl Iterator<Item = &'a Shortcut> {
    let section = t.typing.sections.iter().find(|s| s.title == title);
    let all = section.into_iter().flat_map(|s| &s.shortcuts);
    all.filter(|s| !s.hidden)
}

/// The rows of a section that have all these words.
fn rows(t: &Tuna, section: &str, search: &str) -> Vec<ActionRow<Tuna>> {
    let shows = |title: &str, keys: &str| {
        let text = format!("{title} {}", label(keys)).to_lowercase();
        search.split_whitespace().all(|w| text.contains(w))
    };
    let row = |key: String, title: String, keys: &str, changed: Option<Key>| {
        let words = label(keys);
        let row = ActionRow::new(key.clone(), title);
        let row = match changed {
            None => row.value(words),
            Some(changed) => row.bold_value(words).button(
                Button::icon(
                    format!("reset-{key}"),
                    "edit-clear-symbolic",
                    "Reset Shortcut",
                )
                .style(ButtonStyle::Flat)
                .circular()
                .on_press(move |t: &mut Tuna, _| t.settings.reset(changed)),
            ),
        };
        let pencil = Image::new("document-edit-symbolic");
        row.suffix(hbox(6.0).child(hbox(0.0)).child(pencil))
    };
    if section == OWN {
        let own = t.settings.strings(media_keys::OWN).into_iter();
        return own
            .filter_map(|path| {
                let get = |name| t.settings.string(own_key(&path, name));
                let (name, old, command) = (get("name"), get("binding"), get("command"));
                shows(&name, &old).then(|| {
                    let row = row(format!("own-{path}"), name.clone(), &old, None);
                    row.on_activated(move |t: &mut Tuna, ev| {
                        let what = What::Own {
                            path: Some(path.clone()),
                            name: name.clone(),
                            command: command.clone(),
                            old: old.clone(),
                        };
                        start(t, what, ev);
                    })
                })
            })
            .collect();
    }
    shown(t, section)
        .filter_map(|s| {
            let (key, title, keys) = (s.key, s.title.clone(), assigned(t, s.key));
            shows(&title, &keys).then(|| {
                let changed = t.settings.is_set(key).then_some(key);
                row(id(key), title.clone(), &keys, changed)
                    .enabled(t.settings.is_writable(key))
                    .on_activated(move |t: &mut Tuna, ev| {
                        start(t, What::Setting(key, title.clone()), ev);
                    })
            })
        })
        .collect()
}

fn start(t: &mut Tuna, what: What, ev: &mut Event<'_>) {
    let listening = !matches!(what, What::Own { .. });
    t.typing.editing = Some(Editing {
        what,
        keys: None,
        listening,
    });
    // Or the desktop acts on the keys instead of passing them on.
    ev.tx.set_inhibit_shortcuts(listening);
}

/// Asks for keys that a button sends, for a setting that holds one accelerator.
pub fn choose_keys(t: &mut Tuna, key: Key, title: &str, ev: &mut Event<'_>) {
    start(t, What::Sent(key, title.to_owned()), ev);
}

fn stop(t: &mut Tuna, ev: &mut Event<'_>) {
    t.typing.editing = None;
    ev.tx.set_inhibit_shortcuts(false);
}

/// Whoever else has these keys: a setting and its title.
fn taken(t: &Tuna, keys: &str, but: Option<Key>) -> Option<(Key, String)> {
    let same = |k: &String| normal(k) == normal(keys);
    let mut all = t.typing.sections.iter().flat_map(|s| &s.shortcuts);
    let found = all.find(|s| Some(s.key) != but && t.settings.strings(s.key).iter().any(same))?;
    Some((found.key, found.title.clone()))
}

/// An accelerator in one spelling, to compare it.
fn normal(keys: &str) -> (Vec<String>, String) {
    let mut rest = keys;
    let mut mods = Vec::new();
    while let Some((name, after)) = rest.strip_prefix('<').and_then(|r| r.split_once('>')) {
        mods.push(match name.to_lowercase().as_str() {
            "primary" | "ctrl" | "ctl" => "control".into(),
            "mod4" => "super".into(),
            "mod1" => "alt".into(),
            other => other.to_owned(),
        });
        rest = after;
    }
    mods.sort();
    (mods, rest.to_lowercase())
}

/// Hears keys while a shortcut is being changed.
pub fn key(t: &mut Tuna, key: &KeyEvent, ev: &mut Event<'_>) -> bool {
    let base = ev.tx.key_base();
    let Some(editing) = t.typing.editing.as_mut().filter(|e| e.listening) else {
        return false;
    };
    let own = matches!(editing.what, What::Own { .. });
    let plain = !(key.mods.ctrl || key.mods.alt || key.mods.logo || key.mods.shift);
    match &key.key {
        Pressed::Modifier { .. } => {}
        Pressed::Escape if plain && !own => stop(t, ev),
        Pressed::Escape if plain => editing.listening = false,
        Pressed::Backspace if plain => editing.found(String::new()),
        _ => {
            if let Some(keys) = accelerator(key, base) {
                editing.found(keys);
            }
        }
    }
    let listening = t.typing.editing.as_ref().is_some_and(|e| e.listening);
    ev.tx.set_inhibit_shortcuts(listening);
    true
}

/// A key press as settings write it; none when it is needed for typing.
fn accelerator(event: &KeyEvent, base: Option<char>) -> Option<String> {
    let Mods {
        shift,
        alt,
        ctrl,
        logo,
        ..
    } = event.mods;
    // These do nothing by themselves in most apps, so they may be used alone.
    let (name, alone) = match &event.key {
        Pressed::Text(s) => (symbol(base.or_else(|| s.chars().next())?)?, false),
        Pressed::Command(c) => (symbol(base.unwrap_or(*c))?, false),
        Pressed::Function(n) => (format!("F{n}"), true),
        Pressed::PrintScreen => ("Print".into(), true),
        Pressed::Pause => ("Pause".into(), true),
        Pressed::ScrollLock => ("Scroll_Lock".into(), true),
        Pressed::Enter => ("Return".into(), false),
        Pressed::Backspace => ("BackSpace".into(), false),
        Pressed::Delete => ("Delete".into(), false),
        Pressed::Insert => ("Insert".into(), false),
        Pressed::Left => ("Left".into(), false),
        Pressed::Right => ("Right".into(), false),
        Pressed::Up => ("Up".into(), false),
        Pressed::Down => ("Down".into(), false),
        Pressed::Home => ("Home".into(), false),
        Pressed::End => ("End".into(), false),
        Pressed::PageUp => ("Page_Up".into(), false),
        Pressed::PageDown => ("Page_Down".into(), false),
        Pressed::Escape => ("Escape".into(), false),
        Pressed::Tab => ("Tab".into(), false),
        Pressed::ContextMenu => ("Menu".into(), false),
        Pressed::Media(key) => {
            use rune::MediaKey as M;
            let name = match key {
                M::PlayPause | M::Play => "XF86AudioPlay",
                M::Pause => "XF86AudioPause",
                M::Next => "XF86AudioNext",
                M::Previous => "XF86AudioPrev",
                M::Stop => "XF86AudioStop",
                M::FastForward => "XF86AudioForward",
                M::Rewind => "XF86AudioRewind",
                _ => return None,
            };
            (name.into(), true)
        }
        _ => return None,
    };
    if !(alone || ctrl || alt || logo) {
        return None;
    }
    let mods = [
        (ctrl, "<Control>"),
        (shift, "<Shift>"),
        (alt, "<Alt>"),
        (logo, "<Super>"),
    ];
    let mods: String = mods.iter().filter(|m| m.0).map(|m| m.1).collect();
    Some(mods + &name)
}

/// What the keyboard system calls the key of a character.
fn symbol(c: char) -> Option<String> {
    let name = match c {
        ' ' => "space",
        '-' => "minus",
        '=' => "equal",
        '+' => "plus",
        ',' => "comma",
        '.' => "period",
        '/' => "slash",
        '\\' => "backslash",
        ';' => "semicolon",
        '\'' => "apostrophe",
        '`' => "grave",
        '[' => "bracketleft",
        ']' => "bracketright",
        '<' => "less",
        '>' => "greater",
        '#' => "numbersign",
        '*' => "asterisk",
        c if c.is_control() => return None,
        c if c.is_ascii_alphanumeric() => return Some(c.to_ascii_lowercase().into()),
        c if c.is_ascii() => return None,
        // Any other character has a name made of its number.
        c => return Some(format!("U{:04X}", c as u32)),
    };
    Some(name.into())
}

pub fn dialog(t: &Tuna) -> Option<Dialog<Tuna>> {
    let editing = t.typing.editing.as_ref()?;
    let own = matches!(editing.what, What::Own { .. });
    let (heading, asks, old, but) = match &editing.what {
        What::Setting(key, title) => ("Edit Shortcut", title, assigned(t, *key), Some(*key)),
        What::Sent(key, title) => ("Edit Shortcut", title, t.settings.string(*key), None),
        What::Own {
            path: None, old, ..
        } => ("Add Custom Shortcut", old, old.clone(), None),
        What::Own { name, old, .. } => ("Custom Shortcut", name, old.clone(), None),
    };
    let asks = if asks.is_empty() {
        "Enter the new shortcut".to_owned()
    } else {
        format!("Enter new keyboard shortcut for “{asks}”")
    };
    let said = |text: String| {
        let name = text.find('“').map(|at| text[at..].to_owned());
        let label = Label::new(text).bold(name.as_deref().unwrap_or_default());
        PreferencesGroup::new().widget(label.centered())
    };
    let keys = editing.keys.clone().unwrap_or(old);
    let mut groups = Vec::new();
    if editing.listening {
        let mut help = "Press Esc to cancel.".to_owned();
        if !keys.is_empty() {
            help += " Press Backspace to disable the keyboard shortcut";
            help += if own { "." } else { " for this action." };
        }
        groups.push(said(asks));
        groups.push(
            PreferencesGroup::new().widget(
                adw::vbox(0.0)
                    .margin(0.0, 13.0)
                    .child(crate::art::Plain("enter-keyboard-shortcut")),
            ),
        );
        let help = Label::new(help).bold("Esc").bold("Backspace");
        groups.push(PreferencesGroup::new().widget(help.dimmed().centered()));
        let dialog = Dialog::preferences(heading, groups).size(500.0, 350.0);
        return Some(dialog.on_close(stop));
    }
    let sent = matches!(editing.what, What::Sent(..));
    let other =
        taken(t, &keys, but).filter(|_| !sent && !keys.is_empty() && editing.keys.is_some());
    let warning = other.map(|(_, title)| {
        let text = format!(
            "This key combination is already being used for “{title}”. This shortcut will be \
             disabled."
        );
        let label = Label::new(text).style(LabelStyle::Heading);
        PreferencesGroup::new().widget(label.centered())
    });
    let mut ready = true;
    let mut adds = false;
    if let What::Own {
        path,
        name,
        command,
        ..
    } = &editing.what
    {
        adds = path.is_none();
        ready = !name.trim().is_empty() && !command.trim().is_empty();
        let field =
            |key: &str, title: &str, text: &str, put: fn(&mut String, &mut String, String)| {
                EntryRow::new(key, title)
                    .text(text)
                    .on_change(move |t: &mut Tuna, text, _| {
                        if let Some(Editing {
                            what: What::Own { name, command, .. },
                            ..
                        }) = &mut t.typing.editing
                        {
                            put(name, command, text);
                        }
                    })
            };
        groups.push(
            PreferencesGroup::new()
                .row(field("own-name", "Name", name, |name, _, text| {
                    *name = text
                }))
                .row(field(
                    "own-command",
                    "Command",
                    command,
                    |_, command, text| *command = text,
                ))
                .row(
                    ActionRow::new("own-keys", "Shortcut")
                        .subtitle(label(&keys))
                        .property()
                        .suffix(Image::new("document-edit-symbolic"))
                        .on_activated(|t: &mut Tuna, ev| {
                            if let Some(editing) = &mut t.typing.editing {
                                editing.listening = true;
                                ev.tx.set_inhibit_shortcuts(true);
                            }
                        }),
                ),
        );
        if let (Some(path), None) = (path.clone(), &warning) {
            let remove = Button::new("own-remove", "Remove")
                .style(ButtonStyle::Destructive)
                .pill()
                .on_press(move |t: &mut Tuna, ev| {
                    let mut all = t.settings.strings(media_keys::OWN);
                    all.retain(|p| *p != path);
                    t.set(ev, |s| s.set_strings(media_keys::OWN, &all));
                    for name in ["name", "binding", "command"] {
                        t.settings.reset(own_key(&path, name));
                    }
                    stop(t, ev);
                });
            groups.push(PreferencesGroup::new().widget(hbox(0.0).centered().child(remove)));
        }
    } else {
        groups.push(said(asks));
        groups.push(if keys.is_empty() {
            let label = Label::new("Shortcut Disabled").style(LabelStyle::Title2);
            PreferencesGroup::new().widget(label.centered())
        } else {
            let label = ShortcutLabel::new(keys);
            PreferencesGroup::new().widget(hbox(0.0).centered().child(label))
        });
    }
    groups.extend(warning);
    let done = Button::new("keys-set", if adds { "Add" } else { "Done" })
        .style(ButtonStyle::Suggested)
        .enabled(ready)
        .on_press(|t: &mut Tuna, ev| {
            save(t, ev);
            stop(t, ev);
        });
    Some(
        Dialog::preferences(heading, groups)
            .size(500.0, 350.0)
            .answers(Button::new("keys-cancel", "Cancel").on_press(stop), done)
            .on_close(stop),
    )
}

/// The same keys with Shift, or without if they had it.
fn shifted(keys: &str) -> String {
    match keys.to_lowercase().find("<shift>") {
        Some(at) => format!("{}{}", &keys[..at], &keys[at + "<shift>".len()..]),
        None => format!("<Shift>{keys}"),
    }
}

fn save(t: &mut Tuna, ev: &mut Event<'_>) {
    let Some(Editing { what, keys, .. }) = t.typing.editing.take() else {
        return;
    };
    let but = match &what {
        What::Sent(key, _) => {
            let (key, keys) = (*key, keys.unwrap_or_default());
            return t.set(ev, |s| s.set_string(key, &keys));
        }
        What::Setting(key, _) => Some(*key),
        What::Own { .. } => None,
    };
    if let Some(keys) = keys.as_ref().filter(|k| !k.is_empty())
        && let Some((other, _)) = taken(t, keys, but)
    {
        let mut left = t.settings.strings(other);
        left.retain(|k| normal(k) != normal(keys));
        t.set(ev, |s| s.set_strings(other, &left));
    }
    match what {
        What::Sent(..) => {}
        What::Setting(key, _) => {
            let keys: Vec<_> = keys.into_iter().filter(|k| !k.is_empty()).collect();
            t.set(ev, |s| s.set_strings(key, &keys));
            let mut all = t.typing.sections.iter().flat_map(|s| &s.shortcuts);
            if let Some(reverse) = all.find(|s| s.key == key).and_then(|s| s.reverse) {
                let keys: Vec<_> = keys.iter().map(|k| shifted(k)).collect();
                t.set(ev, |s| s.set_strings(reverse, &keys));
            }
        }
        What::Own {
            path,
            name,
            command,
            old,
        } => {
            let mut all = t.settings.strings(media_keys::OWN);
            let path = path.unwrap_or_else(|| {
                let mut paths = (0..).map(|n| format!("{OWN_PATH}{n}/"));
                let path = paths.find(|p| !all.contains(p)).unwrap_or_default();
                all.push(path.clone());
                t.typing.search.clear();
                path
            });
            t.set(ev, |s| {
                s.set_string(own_key(&path, "name"), name.trim())
                    && s.set_string(own_key(&path, "command"), command.trim())
                    && s.set_string(own_key(&path, "binding"), &keys.unwrap_or(old))
                    && s.set_strings(media_keys::OWN, &all)
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(key: Pressed, mods: Mods) -> KeyEvent {
        KeyEvent { key, mods }
    }

    #[test]
    fn accelerators() {
        let logo = Mods {
            logo: true,
            shift: true,
            ..Default::default()
        };
        let write = |key, mods, base| accelerator(&press(key, mods), base);
        assert_eq!(
            write(Pressed::Text("!".into()), logo, Some('1')).as_deref(),
            Some("<Shift><Super>1")
        );
        let ctrl = Mods {
            ctrl: true,
            cmd: true,
            ..Default::default()
        };
        assert_eq!(
            write(Pressed::Command('t'), ctrl, None).as_deref(),
            Some("<Control>t")
        );
        assert_eq!(
            write(Pressed::Text("a".into()), Mods::default(), None),
            None
        );
        assert_eq!(
            write(Pressed::Function(8), Mods::default(), None).as_deref(),
            Some("F8")
        );
        assert_eq!(normal("<Primary><Shift>T"), normal("<shift><Control>t"));
    }

    #[test]
    fn layouts_and_variants() {
        let mut all = BTreeMap::new();
        let xml = "<x><layout><configItem><name>us</name><description>English (US)</description></configItem>\
                   <variantList><variant><configItem><name>intl</name><description>English (intl.)</description>\
                   </configItem></variant></variantList></layout></x>";
        layouts(xml, &mut all);
        let ids: Vec<_> = all.keys().map(|k| k.1.as_str()).collect();
        assert_eq!(ids, ["us", "us+intl"]);
    }
}
