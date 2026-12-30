use std::rc::Rc;

use rune::{CaretStyle, El, el, row};

use crate::icon::symbolic;
use crate::style::{CONTROL_RADIUS, Style};
use crate::{Action, App, Build, Callback, Event};

/// An icon at the end of an entry that does something.
struct EndIcon<A> {
    key: String,
    icon: &'static str,
    label: String,
    on_press: Action<A>,
}

/// A one-line text field (`GtkEntry`, `GtkSearchEntry`, `GtkPasswordEntry`).
pub struct Entry<A> {
    key: String,
    label: String,
    value: String,
    placeholder: String,
    search: bool,
    secret: Option<bool>,
    enabled: bool,
    wrong: bool,
    end: Option<EndIcon<A>>,
    on_change: Callback<A, String>,
    on_submit: Option<Action<A>>,
}

impl<A: App> Entry<A> {
    /// A field showing `value`. `key` must be unique in the window; `label` is its accessible
    /// name.
    pub fn new(key: impl Into<String>, label: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            value: value.into(),
            placeholder: String::new(),
            search: false,
            secret: None,
            enabled: true,
            wrong: false,
            end: None,
            on_change: Rc::new(|_, _, _| {}),
            on_submit: None,
        }
    }

    /// What it shows while it is empty.
    pub fn placeholder(mut self, text: impl Into<String>) -> Self {
        self.placeholder = text.into();
        self
    }

    /// A search field, with a magnifier.
    pub fn search(mut self) -> Self {
        self.search = true;
        self
    }

    /// Makes it a field for a password, which is hidden for now or not.
    pub fn secret(mut self, hidden: bool) -> Self {
        self.secret = Some(hidden);
        self
    }

    /// Whether it can be used.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// What was typed can't be used (`.error`).
    pub fn wrong(mut self, wrong: bool) -> Self {
        self.wrong = wrong;
        self
    }

    /// Puts a button with a symbolic icon at the end, such as one that shows a password.
    pub fn end_icon(
        mut self,
        key: impl Into<String>,
        icon: &'static str,
        label: impl Into<String>,
        f: impl Fn(&mut A, &mut Event<'_>) + 'static,
    ) -> Self {
        self.end = Some(EndIcon {
            key: key.into(),
            icon,
            label: label.into(),
            on_press: Rc::new(f),
        });
        self
    }

    /// Runs `f` with the text at every change.
    pub fn on_change(mut self, f: impl Fn(&mut A, String, &mut Event<'_>) + 'static) -> Self {
        self.on_change = Rc::new(f);
        self
    }

    /// Runs `f` when Enter is pressed in it.
    pub fn on_submit(mut self, f: impl Fn(&mut A, &mut Event<'_>) + 'static) -> Self {
        self.on_submit = Some(Rc::new(f));
        self
    }

    /// The element. It takes the width it is given.
    pub fn build(self, b: &Build<'_, A>) -> El {
        let s = Style::new(b.look);
        let font = s.body();
        let on_change = self.on_change;
        // Rune keeps a field that was once secret so. One that shows a password is another field.
        let key = match self.secret {
            Some(false) => format!("{}-shown", self.key),
            _ => self.key,
        };
        // An icon makes it a point higher. GTK then rounds the place of the text down, and Rune up.
        let high = self.search || self.end.is_some();
        let mut field = b
            .field(&key, &self.value, font, move |app, text, ev| {
                on_change(app, text, ev);
            })
            .label(self.label)
            .placeholder(self.placeholder, s.tint(0.75))
            .color(if self.enabled { s.fg } else { s.insensitive() })
            .disabled(!self.enabled)
            .grow(1.0)
            .shrink()
            .min_w(0.0)
            .caret_style(CaretStyle {
                width: 1.0,
                ..CaretStyle::default()
            })
            .offset(0.0, if high { -1.0 } else { 0.0 });
        if self.secret == Some(true) {
            field = field.secure();
        }
        if let Some(f) = self.on_submit {
            field = field.on_submit(b.press(move |app, ev| f(app, ev)));
        }
        let edge = if self.wrong { s.error } else { s.border };
        let mut e = row()
            .items_center()
            .w_full()
            .min_h(font.line_height + 10.0)
            .radius(CONTROL_RADIUS)
            .fill(if self.enabled { s.view } else { s.tint(0.03) })
            .border(1.0, edge)
            .px(5.0)
            .gap(8.0);
        e = s.sunken(e);
        if self.search {
            e = e
                .min_h(26.0)
                .child(symbolic("edit-find-symbolic", 16.0, s.tint(0.7)));
        }
        e = e.child(field);
        if let Some(end) = self.end {
            let on_press = end.on_press;
            e = e.min_h(26.0).child(
                row()
                    .key(end.key)
                    .role("button")
                    .label(end.label.clone())
                    .help(end.label)
                    .focusable(true)
                    .on_press(b.press(move |app, ev| on_press(app, ev)))
                    .child(symbolic(end.icon, 16.0, s.tint(0.7)))
                    .opacity(if self.enabled { 1.0 } else { 0.5 })
                    .disabled(!self.enabled),
            );
        }
        // The border and the ring around it, which GTK shows for the pointer too.
        let line = el()
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .radius(CONTROL_RADIUS)
            .focus_ring_for(
                key.clone(),
                1.0,
                -1.0,
                if self.wrong { s.error } else { s.accent },
            )
            .focus_ring_always()
            .a11y_hidden();
        e.child(line)
            .focus_ring_for(key, 2.0, 0.0, s.focus())
            .focus_ring_always()
    }
}

#[cfg(test)]
mod tests {
    use crate::rune::{El, col};
    use crate::testing::Tester;
    use crate::{App, Build, Entry, window};

    #[derive(Default)]
    struct Login {
        password: String,
        shown: bool,
    }

    impl App for Login {
        fn view(&self, b: &mut Build<'_, Self>) -> El {
            let entry = Entry::new("password", "Password", self.password.clone())
                .secret(!self.shown)
                .on_change(|a: &mut Self, text, _| a.password = text)
                .end_icon("show", "view-reveal-symbolic", "Show", |a: &mut Self, _| {
                    a.shown = !a.shown;
                });
            let page = col().w_full().child(entry.build(b));
            window(b, "Log in", page)
        }
    }

    #[test]
    fn a_password_is_read_out_only_when_it_shows() {
        let mut t = Tester::new(Login::default(), (300.0, 200.0));
        t.click("password");
        t.type_text("hunter2");
        assert_eq!(t.app().password, "hunter2");
        assert!(!t.reads("hunter2"));
        t.click("show");
        assert!(t.reads("hunter2"));
    }
}
