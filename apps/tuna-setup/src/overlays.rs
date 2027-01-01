//! What extensions add to this app and change in it. See `tuna-overlay`.

use std::collections::HashMap;

use adw::Event;
use adw::prelude::*;
use adw::ui::{Signal, Ui};
use tuna_overlay::overlay::{Group, Row};
use tuna_overlay::{Control, Extension, SETUP, SetupPage, When, control, kept};

use crate::steps::{Extra, Mode, Step};
use crate::{Setup, i18n};

/// What extensions brought into this run.
#[derive(Default)]
pub struct State {
    settings: Vec<Setting>,
    actions: HashMap<String, Action>,
    headers: Vec<Header>,
    /// Objects made so far, which are named by number.
    made: usize,
}

/// What a page of the app says instead.
struct Header {
    page: &'static str,
    header: String,
    title: Option<String>,
    about: Option<String>,
}

/// A row with a setting, which Next writes as it does those of the app's own pages.
struct Setting {
    page: &'static str,
    row: String,
    key: Key,
    control: Control,
    /// What it was when its page was first shown.
    was: Option<Shown>,
}

#[derive(Clone, PartialEq)]
enum Shown {
    On(bool),
    Text(String),
    Number(f64),
}

#[derive(Clone)]
enum Action {
    Run(Vec<String>),
    Open(String),
}

/// What a step's page is called in the interface files.
fn object(step: Step) -> &'static str {
    match step {
        Step::Password => "own_password",
        other => other.id(),
    }
}

/// Puts in what the extensions that are on have for this run.
pub fn extend(app: &mut Setup, all: &[Extension]) {
    let on: Vec<_> = all
        .iter()
        .filter(|e| e.overlay.for_setup() && e.may(&app.settings, SETUP))
        .collect();
    add_pages(app, &on);
    for (e, change) in on
        .iter()
        .flat_map(|e| e.overlay.setup_changes.iter().map(move |c| (*e, c)))
    {
        let Some(step) = app.find(&change.page) else {
            eprintln!("{}: there is no page {}", e.id, change.page);
            continue;
        };
        if change.hide {
            match step {
                // As with `vendor.conf`: a run without the language page starts with another.
                Step::Welcome => {
                    let first = app.pages.iter_mut().find(|s| **s == step);
                    if let Some(first) = first {
                        *first = Step::Intro;
                    }
                }
                _ => app.pages.retain(|s| *s != step),
            }
            continue;
        }
        let objects = match step {
            Step::Account => ["account/page_local", "account/page_enterprise"].as_slice(),
            _ => &[object(step)],
        };
        for object in objects {
            let header = format!("{object}/header");
            if let Some(icon) = &change.icon {
                app.ui.set(&header, "icon-name", icon.clone());
            }
            app.overlays.headers.push(Header {
                page: step.id(),
                header,
                title: change.title.clone(),
                about: change.description.clone(),
            });
        }
        let page = format!("{}/groups", object(step));
        if !app.ui.has(&page) && !change.groups.is_empty() {
            eprintln!("{}: nothing can be added to the page {}", e.id, change.page);
            continue;
        }
        add_groups(app, e, step.id(), &page, &change.groups);
    }
    crate::gis::fill_page_headers(&mut app.ui);
    if !app.pages.contains(&app.step)
        && let Some(first) = app.pages.first()
    {
        app.step = *first;
    }
    app.show_step();
}

fn add_pages(app: &mut Setup, on: &[&Extension]) {
    let mode = app.mode();
    let now = |page: &SetupPage| match page.when {
        When::Both => true,
        When::FirstLogin => mode == Mode::ExistingUser,
        When::NewComputer => mode == Mode::NewUser,
    };
    // In the order they come in, each after what it names and what came there before it.
    let mut order: Vec<(usize, &Extension, &SetupPage)> = Vec::new();
    for (e, page) in on
        .iter()
        .flat_map(|e| e.overlay.setup_pages.iter().map(move |p| (*e, p)))
    {
        let taken = Step::find(&page.id).is_some() || order.iter().any(|o| o.2.id == page.id);
        if taken || app.ui.has(&page.id) {
            eprintln!("{}: there is a page called {} already", e.id, page.id);
            continue;
        }
        let after = page.after.as_deref().unwrap_or(Step::Assistant.id());
        let theirs = order.iter().position(|o| o.2.id == after);
        match theirs {
            Some(at) => order.insert(at + 1, (order[at].0, e, page)),
            None => {
                let anchor = Step::find(after).unwrap_or(Step::Assistant);
                order.push((anchor.place().0, e, page));
            }
        }
    }
    for (nth, (anchor, e, page)) in order.into_iter().enumerate() {
        if !now(page) {
            continue;
        }
        let id = kept(&page.id);
        let step = Step::Extra(Extra {
            id,
            title: kept(&page.title),
            place: (anchor, nth + 1),
        });
        let holder = format!("{id}-page");
        app.ui.append("setup_pages", "GtkStackPage", &holder);
        app.ui.set(&holder, "name", id);
        app.ui.append(&holder, "OverlayPage", id);
        let header = format!("{id}/header");
        app.ui.set(&header, "title", page.title.clone());
        app.ui.set(&header, "subtitle", page.description.clone());
        let icon = match page.icon.as_str() {
            "" => "application-x-addon-symbolic",
            own => own,
        };
        app.ui.set(&header, "icon-name", icon);
        add_groups(app, e, id, &format!("{id}/groups"), &page.groups);
        app.pages.push(step);
    }
    app.pages.sort_by_key(|s| s.place());
}

fn add_groups(app: &mut Setup, e: &Extension, page: &'static str, to: &str, groups: &[Group]) {
    for group in groups {
        let id = name(app);
        app.ui.append(to, "AdwPreferencesGroup", &id);
        // Libadwaita reads these as markup, which an extension's text is not.
        app.ui.set(&id, "title", escaped(&group.title));
        app.ui.set(&id, "description", escaped(&group.description));
        for row in &group.rows {
            add_row(app, e, page, &id, row);
        }
    }
}

fn escaped(text: &str) -> String {
    gio::glib::markup_escape_text(text).into()
}

fn name(app: &mut Setup) -> String {
    app.overlays.made += 1;
    format!("overlay-{}", app.overlays.made)
}

fn add_row(app: &mut Setup, e: &Extension, page: &'static str, group: &str, row: &Row) {
    let key = e.key(row);
    let shown = key.and_then(|key| Some((key, control(&app.settings, key, row)?)));
    // A setting that isn't installed has no row.
    if row.key.is_some() && shown.is_none() {
        return;
    }
    let id = name(app);
    let action = match &row.uri {
        Some(uri) => Some(Action::Open(uri.clone())),
        None if !row.run.is_empty() => Some(Action::Run(row.run.clone())),
        None => None,
    };
    let class = match (&shown, &action) {
        (Some((_, Control::Switch)), _) => "AdwSwitchRow",
        (Some((_, Control::Combo { .. })), _) => "AdwComboRow",
        (Some((_, Control::Number { .. })), _) => "AdwSpinRow",
        (Some((_, Control::Entry)), _) => "AdwEntryRow",
        (None, Some(_)) => "OverlayLink",
        (None, None) => "AdwActionRow",
    };
    app.ui.append(group, class, &id);
    for (property, value) in [
        ("title", escaped(&row.title)),
        ("subtitle", escaped(&row.subtitle)),
        ("icon-name", row.icon.clone()),
    ] {
        app.ui.set(&id, property, value);
    }
    if let Some(action) = action {
        app.overlays.actions.insert(id.clone(), action);
    }
    let Some((key, control)) = shown else {
        return;
    };
    match &control {
        Control::Combo { choices, .. } => {
            app.ui
                .set_strings(&id, choices.iter().map(|(_, label)| label.clone()));
        }
        Control::Number {
            min,
            max,
            step,
            digits,
            ..
        } => {
            app.ui.set(&id, "lower", *min);
            app.ui.set(&id, "upper", *max);
            app.ui.set(&id, "step-increment", *step);
            app.ui.set(&id, "digits", *digits as f64);
        }
        Control::Switch | Control::Entry => {}
    }
    app.ui.set(&id, "sensitive", app.settings.is_writable(key));
    app.overlays.settings.push(Setting {
        page,
        row: id,
        key,
        control,
        was: None,
    });
}

/// The title an extension gives one of this app's pages.
pub fn title(app: &Setup, step: Step) -> Option<&str> {
    let ours = app.overlays.headers.iter().filter(|h| h.page == step.id());
    ours.filter_map(|h| h.title.as_deref()).next_back()
}

/// Has the page that is open say what extensions want, after whatever its own code set.
pub fn relabel(app: &mut Setup) {
    let page = app.step.id();
    for h in app.overlays.headers.iter().filter(|h| h.page == page) {
        if let Some(title) = &h.title {
            app.ui
                .set(&format!("{}/title", h.header), "label", title.clone());
        }
        if let Some(about) = &h.about {
            let object = format!("{}/subtitle", h.header);
            app.ui.set(&object, "label", about.clone());
            app.ui.set(&object, "visible", !about.is_empty());
        }
    }
}

impl Setting {
    /// Shows the setting, and gives what is shown then.
    fn load(&self, ui: &mut Ui, s: &Settings) -> Option<Shown> {
        match &self.control {
            Control::Switch => ui.set(&self.row, "active", s.bool(self.key)),
            Control::Entry => ui.set(&self.row, "text", s.string(self.key)),
            Control::Number { .. } => ui.set(&self.row, "value", s.number(self.key)),
            Control::Combo { choices, number } => {
                let value = if *number {
                    s.number(self.key).to_string()
                } else {
                    s.string(self.key)
                };
                let at = choices.iter().position(|(v, _)| *v == value);
                // None of them, when it is something else: then none is written either.
                ui.set(&self.row, "selected", at.map_or(-1.0, |at| at as f64));
            }
        }
        self.shown(ui)
    }

    fn shown(&self, ui: &Ui) -> Option<Shown> {
        Some(match &self.control {
            Control::Switch => Shown::On(ui.bool(&self.row, "active")),
            Control::Entry => Shown::Text(ui.string(&self.row, "text")),
            Control::Number { .. } => Shown::Number(ui.number(&self.row, "value")),
            Control::Combo { choices, .. } => {
                let at = ui.number(&self.row, "selected");
                let at = (at >= 0.0).then_some(at as usize)?;
                Shown::Text(choices.get(at)?.0.clone())
            }
        })
    }

    fn save(&self, s: &Settings, shown: &Shown) -> bool {
        match shown {
            Shown::On(on) => s.set_bool(self.key, *on),
            Shown::Number(n) => s.set_number(self.key, *n),
            Shown::Text(text) => match self.control {
                Control::Combo { number: true, .. } => {
                    text.parse().is_ok_and(|n| s.set_number(self.key, n))
                }
                _ => s.set_string(self.key, text),
            },
        }
    }
}

/// Shows the settings of the page that opens. One that was open keeps what was set there.
pub fn enter(app: &mut Setup) {
    let page = app.step.id();
    for setting in &mut app.overlays.settings {
        if setting.page == page && setting.was.is_none() {
            setting.was = setting.load(&mut app.ui, &app.settings);
        }
    }
}

/// Writes what was changed on the page that Next leaves.
pub fn apply(app: &mut Setup) {
    if app.mock {
        return;
    }
    let page = app.step.id();
    for setting in &mut app.overlays.settings {
        if setting.page != page {
            continue;
        }
        let Some(shown) = setting.shown(&app.ui) else {
            continue;
        };
        if setting.was.as_ref() == Some(&shown) {
            continue;
        }
        if setting.save(&app.settings, &shown) {
            setting.was = Some(shown);
        } else {
            eprintln!("Couldn’t set {} {}", setting.key.schema, setting.key.name);
        }
    }
}

/// A row that starts something was pressed.
pub fn activated(app: &mut Setup, signal: &Signal, ev: &mut Event<'_>) {
    let Some(action) = app.overlays.actions.get(&signal.object).cloned() else {
        return;
    };
    app.background(
        ev,
        move || match &action {
            Action::Run(words) => tuna_overlay::run(words),
            Action::Open(uri) => {
                gio::AppInfo::launch_default_for_uri(uri, gio::AppLaunchContext::NONE)
                    .map_err(|e| e.to_string())
            }
        },
        |_, result, ev| {
            if let Err(why) = result {
                eprintln!("Couldn’t open what an extension has here: {why}");
                ev.toast(i18n::tr("Couldn’t open this"));
            }
        },
    );
}

#[cfg(test)]
mod tests {
    use adw::testing::Tester;

    use super::*;
    use crate::tests::start_with_extensions;

    const ANIMATIONS: Key = Key::new("org.gnome.desktop.interface", "enable-animations");
    const SCHEME: Key = Key::new("org.gnome.desktop.interface", "color-scheme");

    fn walk(t: &mut Tester<Setup>) -> Vec<&'static str> {
        let mut seen = vec![t.app().step().id()];
        for _ in 0..30 {
            let button = ["setup_forward", "setup_skip"];
            let Some(button) = button.into_iter().find(|b| t.has(b)) else {
                break;
            };
            t.click(button);
            if t.app().finished() {
                break;
            }
            seen.push(t.app().step().id());
        }
        seen
    }

    #[test]
    fn pages_come_where_they_say() {
        let mut t = start_with_extensions(
            Mode::ExistingUser,
            r#"
            [[setup-page]]
            id = "last"
            title = "Last"
            [[setup-page]]
            id = "one"
            title = "One"
            after = "privacy"
            [[setup-page]]
            id = "two"
            title = "Two"
            after = "one"
            [[setup-page]]
            id = "elsewhere"
            title = "Elsewhere"
            when = "new-computer"
            [[setup-change]]
            page = "phone"
            hide = true
            "#,
        );
        assert_eq!(
            walk(&mut t),
            [
                "privacy",
                "one",
                "two",
                "accounts",
                "tailscale",
                "assistant",
                "last",
                "done"
            ]
        );
        t.act(|s, ev| s.back(ev));
        t.act(|s, ev| s.go(s.find("two").expect("a page"), ev));
        assert!(t.reads("Two") && t.has("setup_back"));
        t.click("setup_back");
        assert_eq!(t.app().step().id(), "one");
    }

    #[test]
    fn next_writes_what_was_changed_and_nothing_else() {
        let mut t = start_with_extensions(
            Mode::ExistingUser,
            r#"
            [[setup-page]]
            id = "looks"
            title = "Looks"
            description = "How it looks"
            after = "privacy"
            [[setup-page.group]]
            title = "Movement"
            [[setup-page.group.row]]
            title = "Animations"
            schema = "org.gnome.desktop.interface"
            key = "enable-animations"
            [[setup-page.group.row]]
            title = "Scheme"
            schema = "org.gnome.desktop.interface"
            key = "color-scheme"
            [[setup-page.group.row]]
            title = "Not there"
            schema = "org.example.missing"
            key = "nothing"
            "#,
        );
        let s = t.app().settings.clone();
        if !s.has(ANIMATIONS) {
            return println!("not checked: the settings aren't installed");
        }
        t.click("setup_forward");
        assert_eq!(t.app().step().id(), "looks");
        assert!(t.reads("How it looks") && t.reads("Movement") && t.reads("Scheme"));
        assert!(!t.reads("Not there"));
        let was = s.bool(ANIMATIONS);
        t.click("overlay-2");
        assert_eq!(s.bool(ANIMATIONS), was);
        t.click("setup_forward");
        assert_eq!(s.bool(ANIMATIONS), !was);
        assert!(!s.is_set(SCHEME));
    }

    #[test]
    fn pages_of_the_app_are_renamed_and_get_more_groups() {
        let mut t = start_with_extensions(
            Mode::ExistingUser,
            r#"
            [[setup-change]]
            page = "privacy"
            title = "Your Data"
            description = "Said by the extension"
            [[setup-change.group]]
            title = "More"
            [[setup-change.group.row]]
            title = "This & <b>that</b>"
            "#,
        );
        assert!(t.reads("Your Data") && t.reads("Said by the extension"));
        assert!(t.reads("More") && t.reads("This & <b>that</b>"));
        assert_eq!(t.app().ui.string("setup_title", "label"), "Your Data");
        t.act(|s, _| s.relocalize());
        assert!(t.reads("Your Data"));
    }

    #[test]
    fn pages_that_write_their_own_header_are_renamed_too() {
        for (page, title) in [(Step::Software, "Shops"), (Step::Account, "You")] {
            let mut t = start_with_extensions(
                Mode::NewUser,
                &format!(
                    "[[setup-change]]\npage = \"{}\"\ntitle = \"{title}\"\n\
                     description = \"Said instead\"\n",
                    page.id()
                ),
            );
            t.act(|s, ev| s.go(page, ev));
            assert!(t.reads(title) && t.reads("Said instead"), "{title}");
        }
    }

    #[test]
    fn every_page_that_says_so_takes_groups() {
        for mode in [Mode::NewUser, Mode::ExistingUser] {
            let t = start_with_extensions(mode, "");
            for step in &t.app().pages {
                let fixed = matches!(step, Step::Timezone | Step::Done);
                let groups = format!("{}/groups", object(*step));
                assert_eq!(t.app().ui.has(&groups), !fixed, "{}", step.id());
            }
        }
    }

    #[test]
    fn a_run_without_the_language_page_starts_with_the_welcome_page() {
        let t = start_with_extensions(
            Mode::NewUser,
            "[[setup-change]]\npage = \"welcome\"\nhide = true\n",
        );
        assert_eq!(t.app().step(), Step::Intro);
    }
}
