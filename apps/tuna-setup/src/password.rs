//! The password pages: the account's own, and the parent's where parental controls are on.

mod quality;

use std::sync::Arc;

use adw::rune::{self, El};
use adw::ui::{Painted, Signal, Ui};

use crate::i18n::{tr, trf};
use crate::{Setup, Step};

pub trait Backend: Send + Sync {
    /// libpwquality's score for the password, and the length it asks for.
    fn score(&self, password: &str, username: &str) -> (quality::Score, usize);
}

struct System;

pub fn system() -> Arc<dyn Backend> {
    Arc::new(System)
}

impl Backend for System {
    fn score(&self, password: &str, username: &str) -> (quality::Score, usize) {
        quality::score(password, username)
    }
}

/// Scores by length alone: five for each character, from eight on.
#[cfg(test)]
struct Fake;

#[cfg(test)]
impl Backend for Fake {
    fn score(&self, password: &str, _: &str) -> (quality::Score, usize) {
        let length = password.len() as quality::Score;
        (if length < 8 { -14 } else { length * 5 }, 8)
    }
}

#[cfg(test)]
pub fn fake() -> Arc<dyn Backend> {
    Arc::new(Fake)
}

/// One of the two pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Own,
    Parent,
}

impl Page {
    fn shown(app: &Setup) -> Self {
        match app.step() {
            Step::ParentPassword => Self::Parent,
            _ => Self::Own,
        }
    }

    fn of(self, object: &str) -> String {
        match self {
            Self::Own => format!("own_password/{object}"),
            Self::Parent => format!("parent_password/{object}"),
        }
    }
}

#[derive(Default)]
pub struct State {
    own_matches: bool,
    parent_matches: bool,
    /// Counts what is typed, so that only the last of the waits checks it.
    typed: u64,
}

impl State {
    fn matches(&mut self, page: Page) -> &mut bool {
        match page {
            Page::Own => &mut self.own_matches,
            Page::Parent => &mut self.parent_matches,
        }
    }
}

pub fn wire(ui: &mut Ui) {
    for page in [Page::Own, Page::Parent] {
        for entry in ["password_entry", "confirm_entry"] {
            let entry = page.of(entry);
            ui.connect(&entry, "notify::text", "password_changed");
            ui.connect(&entry, "leave", "password_left");
            ui.connect(&entry, "entry-activated", "password_confirm");
        }
    }
}

/// The bar under the field, in the colours of GNOME Initial Setup's stylesheet.
pub fn paint_strength(p: &Painted<'_>) -> El {
    let most = p.number("max-value", 1.0);
    let level = p.number("value", 0.0);
    let s = &p.style;
    let colour = match level as u8 {
        0 | 1 => s.destructive,
        2 => s.warning,
        _ => s.success,
    };
    let share = (level / most).clamp(0.0, 1.0) as f32;
    let bar = |grow: f32| rune::el().w(0.0).grow(grow).h(8.0).radius(4.0);
    rune::row()
        .w_full()
        .h(8.0)
        .radius(4.0)
        .fill(s.trough())
        .role("meter")
        .range_value(level, 0.0, most)
        .child(bar(share).fill(colour))
        .child(bar(1.0 - share))
}

/// Alt+C, the mnemonic of GNOME Initial Setup's Confirm Password.
pub fn focus_confirm(app: &mut Setup, ev: &mut adw::Event<'_>) {
    let page = Page::shown(app);
    if let Some(key) = app.ui.key(&page.of("confirm_entry")) {
        ev.tx.focus(format!("{key}-entry"), true);
    }
}

pub fn enter(app: &mut Setup, ev: &mut adw::Event<'_>, parent: bool) {
    let page = if parent { Page::Parent } else { Page::Own };
    show_header(app, page);
    // The name of the account may have changed since.
    validate(app, page);
    if let Some(key) = app.ui.key(&page.of("password_entry")) {
        ev.tx.focus(format!("{key}-entry"), true);
    }
}

fn show_header(app: &mut Setup, page: Page) {
    let name = crate::account::full_name(app);
    let (title, subtitle) = match page {
        Page::Own => (
            trf("Set a Password for %s", &name),
            tr("Be careful not to lose your password."),
        ),
        Page::Parent => (
            tr("Set a Parent Password"),
            trf(
                "This password will control access to the parental controls for %s.",
                &name,
            ),
        ),
    };
    app.ui.set(&page.of("header/title"), "label", title);
    app.ui.set(&page.of("header/subtitle"), "label", subtitle);
    app.ui.set(&page.of("header/subtitle"), "visible", true);
    let icon = page.of("header/icon");
    app.ui.set(&icon, "visible", page == Page::Parent);
    app.ui.set(&page.of("avatar"), "visible", page == Page::Own);
    match page {
        Page::Own => crate::account::show_avatar(app, &page.of("avatar")),
        Page::Parent => {
            let name = "org.freedesktop.MalcontentControl-symbolic";
            app.ui.set(&icon, "icon-name", name);
        }
    }
}

fn mark(app: &mut Setup, entry: &str, wrong: bool) {
    if wrong {
        app.ui.add_css_class(entry, "error");
    } else {
        app.ui.remove_css_class(entry, "error");
    }
}

fn validate(app: &mut Setup, page: Page) {
    app.password.typed += 1;
    let (entry, confirm) = (page.of("password_entry"), page.of("confirm_entry"));
    let password = app.ui.string(&entry, "text");
    let again = app.ui.string(&confirm, "text");
    let username = crate::account::username(app);
    let (score, min_length) = app.services.password.score(&password, &username);
    let level = quality::level(score, &password);
    app.ui
        .set(&page.of("password_strength"), "value", f64::from(level));
    let hint = quality::hint(score, &password, min_length);
    app.ui.set(&page.of("password_explanation"), "label", hint);
    if !password.is_empty() {
        mark(app, &entry, level <= 1);
    }

    let both = !password.is_empty() && !again.is_empty();
    let same = password == again;
    if both {
        mark(app, &confirm, !same);
    }
    let explanation = if both && !same {
        tr("The passwords do not match.")
    } else {
        String::new()
    };
    app.ui
        .set(&page.of("confirm_explanation"), "label", explanation);
    // A weak password is told so, and allowed.
    *app.password.matches(page) = both && same;
}

/// The password typed on a page.
fn typed(app: &Setup, page: Page) -> String {
    app.ui.string(&page.of("password_entry"), "text")
}

pub fn own(app: &Setup) -> String {
    typed(app, Page::Own)
}

pub fn parents(app: &Setup) -> String {
    typed(app, Page::Parent)
}

pub fn complete(app: &Setup) -> bool {
    app.password.own_matches
}

pub fn parent_complete(app: &Setup) -> bool {
    app.password.parent_matches
}

pub fn signal(app: &mut Setup, signal: &Signal, ev: &mut adw::Event<'_>) -> bool {
    let page = Page::shown(app);
    match signal.handler.as_str() {
        "password_changed" => {
            let entry = page.of(&signal.object);
            mark(app, &entry, false);
            if signal.object == "password_entry" {
                mark(app, &page.of("confirm_entry"), false);
            }
            *app.password.matches(page) = false;
            app.password.typed += 1;
            let typed = app.password.typed;
            crate::account::later(app, move |s, _| {
                if s.password.typed == typed {
                    validate(s, page);
                }
            });
        }
        "password_left" => validate(app, page),
        "password_confirm" => {
            validate(app, page);
            app.advance(ev);
        }
        _ => return false,
    }
    true
}

#[cfg(test)]
mod tests {
    use adw::rune::edit::Key;
    use adw::testing::Tester;

    use super::*;
    use crate::Mode;
    use crate::tests::start_in;

    fn page(step: Step) -> Tester<Setup> {
        let mut t = start_in(Mode::NewUser, step);
        t.act(move |s, ev| {
            s.ui.set("fullname_row", "text", "Ada");
            enter(s, ev, step == Step::ParentPassword);
        });
        t
    }

    fn fill(t: &mut Tester<Setup>, page: Page, first: &str, second: &str) {
        for (entry, text) in [("password_entry", first), ("confirm_entry", second)] {
            let key = t.app().ui.key(&page.of(entry)).unwrap();
            t.click(&format!("{key}-entry"));
            t.type_text(text);
        }
    }

    fn says(t: &Tester<Setup>, object: &str) -> String {
        t.app().ui.string(&Page::Own.of(object), "label")
    }

    fn next(t: &Tester<Setup>) -> bool {
        t.app().ui.bool("setup_forward", "sensitive")
    }

    #[test]
    fn alt_c_moves_to_the_confirm_field() {
        let mut t = start_in(Mode::NewUser, Step::Password);
        t.act(|s, ev| {
            focus_confirm(s, ev);
        });
        t.type_text("abc");
        assert_eq!(
            t.app().ui.string("own_password/confirm_entry", "text"),
            "abc"
        );
    }

    #[test]
    fn the_first_field_has_the_focus_and_the_page_names_the_person() {
        let mut t = page(Step::Password);
        t.type_text("tuna");
        assert_eq!(own(t.app()), "tuna");
        assert!(t.reads("Set a Password for Ada"));
    }

    #[test]
    fn next_waits_for_two_equal_passwords() {
        let mut t = page(Step::Password);
        assert!(!next(&t));
        fill(&mut t, Page::Own, "long enough", "long enoug");
        assert!(!next(&t), "nothing is allowed while someone types");
        t.click("password_entry-entry");
        assert_eq!(
            says(&t, "confirm_explanation"),
            "The passwords do not match."
        );
        assert!(
            t.app()
                .ui
                .has_css_class("own_password/confirm_entry", "error")
        );
        assert!(!next(&t));
        t.click("confirm_entry-entry");
        t.type_text("h");
        assert_eq!(
            t.app().ui.string("own_password/confirm_entry", "text"),
            "long enough"
        );
        t.click("password_entry-entry");
        assert_eq!(says(&t, "confirm_explanation"), "");
        assert!(
            !t.app()
                .ui
                .has_css_class("own_password/confirm_entry", "error")
        );
        assert!(next(&t));
    }

    #[test]
    fn a_weak_password_is_marked_and_allowed() {
        let mut t = page(Step::Password);
        fill(&mut t, Page::Own, "abc", "abc");
        t.click("password_entry-entry");
        assert!(
            t.app()
                .ui
                .has_css_class("own_password/password_entry", "error")
        );
        assert_eq!(
            t.app().ui.number("own_password/password_strength", "value"),
            1.0
        );
        assert!(says(&t, "password_explanation").contains("weak password"));
        assert!(next(&t));
    }

    #[test]
    fn enter_goes_on_when_the_passwords_match() {
        let mut t = page(Step::Password);
        fill(&mut t, Page::Own, "long enough", "other");
        t.press(Key::Enter);
        assert_eq!(t.app().step(), Step::Password);
        let mut t = page(Step::Password);
        fill(&mut t, Page::Own, "long enough", "long enough");
        t.press(Key::Enter);
        assert_eq!(t.app().step(), Step::Done);
    }

    #[test]
    fn the_parent_has_a_password_of_their_own() {
        let mut t = page(Step::ParentPassword);
        assert!(t.reads("Set a Parent Password"));
        assert!(t.reads("the parental controls for Ada."));
        fill(&mut t, Page::Parent, "parent's own", "parent's own");
        t.press(Key::Enter);
        assert_eq!(parents(t.app()), "parent's own");
        assert_eq!(own(t.app()), "");
        assert!(!complete(t.app()) && parent_complete(t.app()));
    }
}
