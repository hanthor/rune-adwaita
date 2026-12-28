use std::process::Command;
use std::sync::Arc;

use adw::prelude::*;
use gio::glib::prelude::ToVariant;

use crate::dbus::{self, Call, Side};
use crate::header::page_header;
use crate::items::matching;
use crate::{Item, Setup};

const SHOWN: usize = 8;
const ACCOUNTS: &str = "org.freedesktop.Accounts";

pub trait Backend: Send + Sync {
    fn languages(&self) -> Vec<Item>;
    fn current(&self) -> String;
    fn set_user_language(&self, locale: &str) -> Result<(), String>;
}

#[derive(Default)]
pub struct State {
    languages: Vec<Item>,
    search: String,
    selected: String,
    current: String,
    expanded: bool,
}

impl State {
    pub fn selected(&self) -> &str {
        &self.selected
    }
}

struct System;

pub fn system() -> Arc<dyn Backend> {
    Arc::new(System)
}

fn run(program: &str, args: &[&str], locale: Option<&str>) -> Option<String> {
    let mut command = Command::new(program);
    command.args(args);
    if let Some(locale) = locale {
        command.env("LC_ALL", locale);
    }
    let output = command.output().ok()?;
    String::from_utf8(output.stdout).ok()
}

fn capital(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

fn unicode_locales(listing: &str) -> impl Iterator<Item = &str> {
    listing.lines().filter(|locale| {
        let (base, encoding) = locale.split_once('.').unwrap_or((locale, ""));
        let unicode = matches!(
            encoding.to_lowercase().split('@').next(),
            Some("utf8" | "utf-8")
        );
        unicode && !matches!(base, "C" | "POSIX")
    })
}

fn installed_language(locale: &str) -> Item {
    let base = locale.split('.').next().unwrap_or(locale);
    let names =
        run("locale", &["-k", "lang_name", "country_name"], Some(locale)).unwrap_or_default();
    let name = |key: &str| {
        let line = names
            .lines()
            .find_map(|l| l.strip_prefix(key)?.strip_prefix('='))?;
        Some(line.trim_matches('"').to_owned()).filter(|n| !n.is_empty())
    };
    let title = name("lang_name").unwrap_or_else(|| base.to_owned());
    Item::new(locale.replace("utf8", "UTF-8"), capital(&title))
        .subtitle(name("country_name").unwrap_or_default())
}

fn user_path() -> Result<String, String> {
    let uid = run("id", &["-u"], None)
        .unwrap_or_default()
        .trim()
        .parse::<u32>()
        .map_err(|e| e.to_string())?;
    let find = Call {
        side: Side::System,
        name: ACCOUNTS,
        path: "/org/freedesktop/Accounts",
        interface: ACCOUNTS,
        method: "FindUserById",
    };
    let answer = dbus::call(&find, Some(&(i64::from(uid),).to_variant()))?;
    answer
        .try_child_value(0)
        .and_then(|p| p.str().map(str::to_owned))
        .ok_or_else(|| "no user path".to_owned())
}

impl Backend for System {
    fn languages(&self) -> Vec<Item> {
        let listing = run("locale", &["-a"], None).unwrap_or_default();
        let mut found: Vec<Item> = unicode_locales(&listing).map(installed_language).collect();
        found.sort_by_key(|i| (i.title.to_lowercase(), i.subtitle.clone()));
        found.dedup();
        found
    }

    fn current(&self) -> String {
        let from_accounts = user_path().ok().and_then(|path| {
            dbus::property::<String>(
                Side::System,
                ACCOUNTS,
                &path,
                "org.freedesktop.Accounts.User",
                "Language",
            )
        });
        from_accounts
            .filter(|l| !l.is_empty())
            .or_else(|| std::env::var("LANG").ok())
            .unwrap_or_default()
    }

    fn set_user_language(&self, locale: &str) -> Result<(), String> {
        let set = Call {
            side: Side::System,
            name: ACCOUNTS,
            path: &user_path()?,
            interface: "org.freedesktop.Accounts.User",
            method: "SetLanguage",
        };
        dbus::call(&set, Some(&(locale,).to_variant())).map(|_| ())
    }
}

#[cfg(test)]
pub struct Fake {
    pub languages: Vec<Item>,
    pub set: std::sync::Mutex<Vec<String>>,
}

#[cfg(test)]
impl Backend for Fake {
    fn languages(&self) -> Vec<Item> {
        self.languages.clone()
    }

    fn current(&self) -> String {
        "en_US.UTF-8".into()
    }

    fn set_user_language(&self, locale: &str) -> Result<(), String> {
        self.set.lock().unwrap().push(locale.to_owned());
        Ok(())
    }
}

#[cfg(test)]
pub fn fake() -> Arc<dyn Backend> {
    Arc::new(Fake {
        languages: vec![
            Item::new("en_US.UTF-8", "English").subtitle("United States"),
            Item::new("de_DE.UTF-8", "Deutsch").subtitle("Deutschland"),
            Item::new("fr_FR.UTF-8", "Français").subtitle("France"),
        ],
        set: Default::default(),
    })
}

pub fn enter(app: &mut Setup, ev: &mut adw::Event<'_>) {
    if !app.language.languages.is_empty() {
        return;
    }
    let backend = app.services.language.clone();
    app.background(
        ev,
        move || (backend.languages(), backend.current()),
        |s, (languages, current), _| {
            s.language.languages = languages;
            s.language.selected = current.clone();
            s.language.current = current;
        },
    );
}

pub fn apply(app: &mut Setup) {
    let state = &app.language;
    if state.selected.is_empty() || state.selected == state.current {
        return;
    }
    let (backend, locale) = (app.services.language.clone(), state.selected.clone());
    std::thread::spawn(move || {
        if let Err(e) = backend.set_user_language(&locale) {
            eprintln!("Couldn’t change the language: {e}");
        }
    });
    app.language.current = app.language.selected.clone();
}

pub fn can_continue(_: &Setup) -> bool {
    true
}

pub fn view(app: &Setup) -> Container<Setup> {
    let state = &app.language;
    let found = matching(&state.languages, &state.search, &state.selected);
    let searching = !state.search.trim().is_empty();
    let hidden = if state.expanded || searching {
        0
    } else {
        found.len().saturating_sub(SHOWN)
    };
    let mut group = PreferencesGroup::new();
    for item in found.iter().take(found.len() - hidden) {
        let id = item.id.clone();
        let row = ActionRow::new(format!("language-{}", item.id), item.title.clone())
            .subtitle(item.subtitle.clone())
            .on_activated(move |s: &mut Setup, _| s.language.selected = id.clone());
        group = group.row(if item.id == state.selected {
            row.suffix(Image::new("object-select-symbolic"))
        } else {
            row
        });
    }
    if hidden > 0 {
        group = group.row(
            ButtonRow::new("language-more", "More…")
                .on_activated(|s: &mut Setup, _| s.language.expanded = true),
        );
    }
    let search = Entry::new("language-search", "Search", state.search.clone())
        .icon("system-search-symbolic")
        .on_change(|s: &mut Setup, text, _| s.language.search = text);
    vbox::<Setup>(18.0)
        .margin(12.0, 24.0)
        .child(page_header("start-here-symbolic", "Welcome", ""))
        .child(Clamp::new(vbox::<Setup>(12.0).child(search).child(group)).max_width(420.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Step;
    use crate::tests::start;

    #[test]
    fn choosing_a_language_and_going_on_sets_it() {
        let mut t = start(Step::Welcome);
        t.act(enter);
        t.click("language-de_DE.UTF-8");
        assert_eq!(t.app().language.selected(), "de_DE.UTF-8");
        t.click("next");
        assert_eq!(t.app().step(), Step::Keyboard);
    }

    #[test]
    fn skipping_changes_nothing() {
        let mut t = start(Step::Welcome);
        t.act(enter);
        t.click("language-de_DE.UTF-8");
        t.click("skip");
        assert_eq!(t.app().language.current, "en_US.UTF-8");
    }

    #[test]
    fn unicode_locales_only() {
        let listing = "C\nPOSIX\nen_US\nen_US.utf8\nde_DE.iso88591\nfr_FR.UTF-8\n";
        assert_eq!(
            unicode_locales(listing).collect::<Vec<_>>(),
            ["en_US.utf8", "fr_FR.UTF-8"]
        );
    }
}
