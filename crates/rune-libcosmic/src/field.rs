use std::rc::Rc;

use rune::{El, row};
use rune_desktop::{App, Build, Callback, Event};

use crate::style::{RADIUS, Style, blend, space};

/// A text field of one line (`text_input`, and `secure_input` with [`secret`](Self::secret)).
pub struct TextField<A> {
    key: String,
    label: String,
    value: String,
    placeholder: String,
    width: Option<f32>,
    hidden: Option<bool>,
    on_input: Callback<A, String>,
}

impl<A: App> TextField<A> {
    /// A field with `value` in it. `key` must be unique in the window; `label` is for a screen
    /// reader.
    pub fn new(key: impl Into<String>, label: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            value: value.into(),
            placeholder: String::new(),
            width: None,
            hidden: None,
            on_input: Rc::new(|_, _, _| {}),
        }
    }

    /// What it shows while it is empty.
    pub fn placeholder(mut self, words: impl Into<String>) -> Self {
        self.placeholder = words.into();
        self
    }

    /// How wide it is. As wide as there is room for by default.
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// For a password: with a lock, never copied or read aloud, and dots for its characters
    /// while `hidden`.
    pub fn secret(mut self, hidden: bool) -> Self {
        self.hidden = Some(hidden);
        self
    }

    /// Runs `f` with the text when it changes.
    pub fn on_input(mut self, f: impl Fn(&mut A, String, &mut Event<'_>) + 'static) -> Self {
        self.on_input = Rc::new(f);
        self
    }

    /// The element.
    pub fn build(self, b: &Build<'_, A>) -> El {
        let s = Style::of(b.look);
        let f = self.on_input;
        let input = b.field(&self.key, &self.value, s.label(), move |app, text, ev| {
            f(app, text, ev)
        });
        let hint = blend(s.background, s.fg, 0.88);
        let input = input
            .label(self.label)
            .placeholder(self.placeholder, hint)
            .color(s.fg)
            .caret_color(s.accent)
            .selection_color(s.accent.alpha(0.4))
            .grow(1.0)
            .shrink();
        let e = row().items_center().px(space::XXS).radius(RADIUS);
        let e = e.fill(s.hollow());
        let line = s.neutral(8).alpha(0.2);
        let e = e.border(2.0, line).hover_border(s.accent);
        let e = e
            .focus_ring_for(self.key, 2.0, -2.0, s.accent)
            .focus_ring_always();
        let e = match self.width {
            Some(width) => e.w(width),
            None => e.w_full(),
        };
        match self.hidden {
            Some(hidden) => {
                let lock = rune_desktop::icon::symbolic("system-lock-screen-symbolic", 16.0, s.fg);
                let input = input.secure().revealed(!hidden);
                e.h(32.0 * s.text_scale)
                    .child(row().padding(space::XXS).mr(space::XXS).child(lock))
                    .child(input)
            }
            // COSMIC's line is 1.4 times its text.
            None => e.h(35.6 * s.text_scale).child(input),
        }
    }
}
