//! One line of text to type.

use std::rc::Rc;

use rune::{Color, El, col, row};
use rune_desktop::{Action, App, Build, Callback, Event, icon};

use crate::style::Style;

enum Kind {
    Text,
    Search,
    Password(bool),
}

/// A field for a line of text (`GtkEntry`, `GtkSearchEntry`).
pub struct Entry<A> {
    key: String,
    label: String,
    value: String,
    placeholder: String,
    kind: Kind,
    enabled: bool,
    invalid: bool,
    autofocus: bool,
    toggle: (String, Action<A>),
    on_change: Callback<A, String>,
    on_enter: Option<Action<A>>,
}

impl<A: App> Entry<A> {
    /// A field that shows `value`. `label` is read, not shown. `key` must be unique in the
    /// window.
    pub fn new(key: impl Into<String>, label: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            value: value.into(),
            placeholder: String::new(),
            kind: Kind::Text,
            enabled: true,
            invalid: false,
            autofocus: false,
            toggle: (String::new(), Rc::new(|_, _| {})),
            on_change: Rc::new(|_, _, _| {}),
            on_enter: None,
        }
    }

    /// Looks for something: with a magnifier, and a button that empties the field.
    pub fn search(mut self) -> Self {
        self.kind = Kind::Search;
        self
    }

    /// Hides what is typed unless `shown`. The button in it has this tooltip and runs `f`.
    pub fn password(
        mut self,
        shown: bool,
        tooltip: impl Into<String>,
        f: impl Fn(&mut A, &mut Event<'_>) + 'static,
    ) -> Self {
        self.kind = Kind::Password(shown);
        self.toggle = (tooltip.into(), Rc::new(f));
        self
    }

    /// What an empty field says.
    pub fn placeholder(mut self, words: impl Into<String>) -> Self {
        self.placeholder = words.into();
        self
    }

    /// Whether it can be used.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Whether what is typed is wrong. The app says why next to the field.
    pub fn invalid(mut self, invalid: bool) -> Self {
        self.invalid = invalid;
        self
    }

    /// Has the focus when its page or dialog opens.
    pub fn autofocus(mut self) -> Self {
        self.autofocus = true;
        self
    }

    /// Runs `f` with the text at every change.
    pub fn on_change(mut self, f: impl Fn(&mut A, String, &mut Event<'_>) + 'static) -> Self {
        self.on_change = Rc::new(f);
        self
    }

    /// Runs `f` when Enter is pressed.
    pub fn on_enter(mut self, f: impl Fn(&mut A, &mut Event<'_>) + 'static) -> Self {
        self.on_enter = Some(Rc::new(f));
        self
    }

    /// Draws the field.
    pub fn build(self, b: &mut Build<'_, A>) -> El {
        let s = Style::of(b);
        let was = b.enabled;
        b.enabled = was && self.enabled;
        let enabled = b.enabled;
        let change = self.on_change.clone();
        let mut field = b
            .field(&self.key, &self.value, s.body(), move |app, text, ev| {
                change(app, text, ev)
            })
            .color(if enabled { s.text } else { s.insensitive_fg })
            .caret(s.text, s.selected)
            .placeholder(self.placeholder, s.insensitive_fg)
            .label(self.label)
            .invalid(self.invalid)
            .grow(1.0)
            .shrink()
            .min_w(0.0);
        if self.autofocus {
            field = field.autofocus();
        }
        if let Some(f) = self.on_enter {
            field = field.on_submit(b.press(move |app, ev| f(app, ev)));
        }
        let tint = |on: bool| {
            if on {
                s.fg.alpha(0.8)
            } else {
                s.insensitive_fg
            }
        };
        let mut e = row()
            .w_full()
            .h(s.sp(34.0))
            .items_center()
            .gap(6.0)
            .px(9.0)
            // GTK rounds the middle up.
            .pb(1.0)
            .radius(5.0)
            .fill(if enabled { s.base } else { s.insensitive_bg })
            .border(1.0, if self.invalid { s.error } else { s.borders })
            .focus_ring_for(self.key.clone(), 2.0, -2.0, s.focus_border)
            .focus_ring_always();
        // An icon that can be pressed.
        let button = |key: String, name: &str, words: String, f: Action<A>, b: &Build<'_, A>| {
            col()
                .key(key)
                .role("button")
                .label(words.clone())
                .help(words)
                .center()
                .size(16.0, 24.0)
                .hover_fill(Color::TRANSPARENT)
                .on_press(b.press(move |app, ev| f(app, ev)))
                .child(icon::symbolic(name, 16.0, tint(enabled)))
        };
        match self.kind {
            Kind::Text => e = e.child(field),
            Kind::Search => {
                e = e
                    .child(icon::symbolic("edit-find-symbolic", 16.0, tint(enabled)))
                    .child(field.role("searchbox"));
                if !self.value.is_empty() {
                    let change = self.on_change;
                    let clear: Action<A> = Rc::new(move |app, ev| change(app, String::new(), ev));
                    let key = format!("{}-clear", self.key);
                    let sign = "edit-clear-symbolic";
                    e = e.child(button(key, sign, "Clear".into(), clear, b));
                }
            }
            Kind::Password(shown) => {
                let name = if shown {
                    "view-conceal-symbolic"
                } else {
                    "view-reveal-symbolic"
                };
                let field = field.secure().revealed(shown);
                let (words, f) = self.toggle;
                let key = format!("{}-show", self.key);
                e = e.child(field).child(button(key, name, words, f, b));
            }
        }
        b.enabled = was;
        e
    }
}
