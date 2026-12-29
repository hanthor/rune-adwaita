use std::process::Command;
use std::sync::Arc;

use adw::ui::{Signal, Ui};
use gio::glib::prelude::ToVariant;

use crate::dbus::{self, Call, Side};
use crate::items::matching;
use crate::{Item, Mode, Setup, greeting, i18n, osinfo};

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
    shown_rows: Vec<String>,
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

/// The languages GNOME Initial Setup lists before "more", with the one in use.
const COMMON: [&str; 8] = [
    "en_US", "de_DE", "fr_FR", "es_ES", "zh_CN", "ja_JP", "ru_RU", "ar_EG",
];

fn is_common(locale: &str) -> bool {
    COMMON.contains(&locale.split('.').next().unwrap_or(locale))
}

fn in_parallel(locales: &[&str]) -> Vec<Item> {
    let threads = std::thread::available_parallelism().map_or(4, usize::from);
    let size = locales.len().div_ceil(threads).max(1);
    std::thread::scope(|scope| {
        let jobs: Vec<_> = locales
            .chunks(size)
            .map(|part| {
                scope.spawn(|| {
                    part.iter()
                        .map(|l| installed_language(l))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        jobs.into_iter()
            .flat_map(|job| job.join().unwrap_or_default())
            .collect()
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
        let locales: Vec<&str> = unicode_locales(&listing).collect();
        let mut found = in_parallel(&locales);
        found.sort_by_key(|i| {
            (
                !is_common(&i.id),
                i.title.to_lowercase(),
                i.subtitle.clone(),
            )
        });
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

const LIST: &str = "welcome/language_chooser/language_list";
const SEARCH: &str = "welcome/language_chooser/filter_entry";
const CAROUSEL: &str = "welcome/welcome_widget/carousel";
const ROW: &str = "language_row_";
const MORE_ROW: &str = "language_more_row";
const NO_RESULTS_ROW: &str = "language_no_results_row";

pub fn wire(ui: &mut Ui) {
    ui.connect(SEARCH, "search-changed", "language_search");
    ui.append(CAROUSEL, "LanguageWelcomeLabel", "welcome_label");
    show_logo(ui);
}

pub fn enter(app: &mut Setup, ev: &mut adw::Event<'_>) {
    if !app.language.languages.is_empty() {
        return refresh(app);
    }
    let backend = app.services.language.clone();
    app.background(
        ev,
        move || (backend.languages(), backend.current()),
        |s, (languages, current), _| {
            s.language.languages = languages;
            s.language.current = current.clone();
            select(s, current);
            refresh(s);
        },
    );
}

pub fn apply(app: &mut Setup) {
    // New-account setup gives the language to the account as it makes it.
    if app.mode() == Mode::NewUser {
        return;
    }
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

fn refresh(app: &mut Setup) {
    let search = app.ui.string(SEARCH, "text");
    let searching = !search.trim().is_empty();
    let state = &app.language;
    let found = matching(&state.languages, &search, &state.current);
    let initial = |item: &&Item| is_common(&item.id) || item.id == state.current;
    // Where none of the common ones is installed, the first few stand in for them.
    let any_initial = found.iter().any(initial);
    let all = state.expanded || searching;
    let shown: Vec<Item> = found
        .iter()
        .enumerate()
        .filter(|(i, item)| {
            all || if any_initial {
                initial(item)
            } else {
                *i < SHOWN
            }
        })
        .map(|(_, item)| (*item).clone())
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
    if rows != app.language.shown_rows {
        rebuild(app, &rows);
        for language in &shown {
            let row = format!("{ROW}{}", language.id);
            app.ui.set(&row, "name", language.title.as_str());
            app.ui.set(&row, "country", language.subtitle.as_str());
        }
    }
    show_checkmark(app);
}

fn rebuild(app: &mut Setup, rows: &[String]) {
    for old in std::mem::take(&mut app.language.shown_rows) {
        app.ui.remove(&old);
    }
    for row in rows {
        let class = match row.as_str() {
            MORE_ROW => "LanguageMoreRow",
            NO_RESULTS_ROW => "LanguageNoResultsRow",
            _ => "LanguageRow",
        };
        app.ui.append(LIST, class, row);
    }
    app.language.shown_rows = rows.to_vec();
}

fn select(app: &mut Setup, locale: String) {
    app.ui
        .set("welcome_label", "label", greeting::welcome(&locale));
    app.language.selected = locale;
}

/// A language picked from the list takes effect at once, as in GNOME Initial Setup: the pages
/// are shown in it, and new-account setup makes it the computer's.
fn choose(app: &mut Setup, locale: String, ev: &mut adw::Event<'_>) {
    select(app, locale.clone());
    if i18n::use_language(&locale) {
        app.relocalize();
    }
    if app.mode() == Mode::NewUser && !app.mock {
        let system = app.services.locale.clone();
        app.background(
            ev,
            move || system.set_locale(&locale),
            |_, result, _| {
                if let Err(e) = result {
                    eprintln!("Couldn’t set the computer’s language: {e}");
                }
            },
        );
    }
}

fn show_logo(ui: &mut Ui) {
    if let Some(logo) = osinfo::logo_name() {
        ui.set("welcome/logo", "icon-name", logo);
    }
}

fn show_checkmark(app: &mut Setup) {
    for row in &app.language.shown_rows {
        let chosen = row.strip_prefix(ROW) == Some(app.language.selected.as_str());
        app.ui.set(row, "checked", if chosen { 1.0 } else { 0.0 });
    }
}

pub fn signal(app: &mut Setup, signal: &Signal, ev: &mut adw::Event<'_>) -> bool {
    match signal.handler.as_str() {
        "language_search" => refresh(app),
        "language_more" => {
            app.language.expanded = true;
            refresh(app);
        }
        "language_chosen" => {
            let locale = signal
                .object
                .strip_prefix(ROW)
                .unwrap_or_default()
                .to_owned();
            if locale == app.language.selected {
                app.advance(ev);
            } else {
                choose(app, locale, ev);
                show_checkmark(app);
            }
        }
        _ => return false,
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installed_locales_become_named_languages() {
        let found = in_parallel(&["C.utf8", "C.UTF-8"]);
        assert_eq!(found.len(), 2);
        assert!(found.iter().all(|l| !l.title.is_empty()));
    }

    #[test]
    fn widely_spoken_languages_come_first() {
        assert!(is_common("de_DE.UTF-8") && !is_common("af_ZA.UTF-8"));
    }
    use crate::Step;
    use crate::tests::start;

    fn row(locale: &str) -> String {
        format!("{ROW}{locale}")
    }

    #[test]
    fn choosing_a_language_and_going_on_sets_it() {
        let mut t = start(Step::Welcome);
        t.click(&row("de_DE.UTF-8"));
        assert_eq!(t.app().language.selected(), "de_DE.UTF-8");
        t.click("setup_forward");
        assert_eq!(t.app().step(), Step::Keyboard);
    }

    #[test]
    fn the_chosen_language_carries_the_check_mark() {
        let mut t = start(Step::Welcome);
        t.click(&row("de_DE.UTF-8"));
        let checked = |t: &adw::testing::Tester<Setup>, locale: &str| {
            t.app().ui.number(&row(locale), "checked")
        };
        assert_eq!(checked(&t, "de_DE.UTF-8"), 1.0);
        assert_eq!(checked(&t, "en_US.UTF-8"), 0.0);
    }

    #[test]
    fn choosing_the_chosen_language_again_goes_on() {
        let mut t = start(Step::Welcome);
        t.click(&row("en_US.UTF-8"));
        assert_eq!(t.app().step(), Step::Keyboard);
    }

    #[test]
    fn searching_filters_the_list_and_tells_when_nothing_matches() {
        let mut t = start(Step::Welcome);
        t.click("filter_entry-entry");
        t.type_text("fran");
        assert!(t.has(&row("fr_FR.UTF-8")));
        assert!(!t.has(&row("de_DE.UTF-8")));
        t.type_text("xyz");
        assert!(t.has(NO_RESULTS_ROW));
    }

    #[test]
    fn the_more_row_shows_the_rest() {
        let mut t = start(Step::Welcome);
        t.act(|s, _| {
            s.language.languages = (0..12)
                .map(|i| Item::new(format!("l{i}"), format!("Language {i:02}")))
                .collect();
            refresh(s);
        });
        assert!(t.has(MORE_ROW));
        assert!(!t.has(&row("l11")));
        t.act(|s, ev| {
            let more = Signal {
                handler: "language_more".into(),
                object: MORE_ROW.into(),
                name: "activated".into(),
                detail: None,
            };
            signal(s, &more, ev);
        });
        assert!(t.has(&row("l11")));
        assert!(!t.has(MORE_ROW));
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
