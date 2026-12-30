use std::rc::Rc;

use rune::{El, row};
use rune_desktop::{App, Build, Callback, Event};

use crate::theme::*;

/// A one-line text field (`DankTextField`). `key` is the key of the input itself.
pub struct TextField<A> {
    key: String,
    label: String,
    value: String,
    placeholder: String,
    secret: bool,
    mono: bool,
    error: bool,
    described_by: Option<String>,
    on_change: Callback<A, String>,
}

impl<A: App> TextField<A> {
    /// A field showing `value`. `label` is its accessible name.
    pub fn new(key: impl Into<String>, label: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            value: value.into(),
            placeholder: String::new(),
            secret: false,
            mono: false,
            error: false,
            described_by: None,
            on_change: Rc::new(|_, _, _| {}),
        }
    }

    /// Shown while it is empty.
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    /// Whether to show dots in place of what is typed.
    pub fn secret(mut self, secret: bool) -> Self {
        self.secret = secret;
        self
    }

    /// Writes in the font for code.
    pub fn mono(mut self) -> Self {
        self.mono = true;
        self
    }

    /// Whether what it has is wrong. `why` is the key of the text saying so.
    pub fn error(mut self, error: bool, why: &str) -> Self {
        self.error = error;
        self.described_by = error.then(|| why.to_owned());
        self
    }

    /// Runs `f` with the new text at every change.
    pub fn on_change(mut self, f: impl Fn(&mut A, String, &mut Event<'_>) + 'static) -> Self {
        self.on_change = Rc::new(f);
        self
    }

    /// Draws it, as wide as there is room for.
    pub fn build(self, b: &Build<'_, A>) -> El {
        let t = Theme::new(b.look);
        let font = if self.mono {
            t.mono(t.body())
        } else {
            t.body()
        };
        let on_change = self.on_change;
        let mut input = b
            .field(&self.key, &self.value, font, move |app, typed, ev| {
                on_change(app, typed, ev)
            })
            .w_full()
            .color(if b.enabled { t.text } else { t.disabled_text() })
            .caret(t.primary, t.primary.alpha(0.4))
            .label(self.label)
            .invalid(self.error)
            .no_focus_ring();
        if !self.placeholder.is_empty() {
            input = input.placeholder(self.placeholder, t.text_variant);
        }
        if self.secret {
            input = input.secure();
        }
        if let Some(why) = self.described_by {
            input = input.described_by(why);
        }
        let edge = if self.error {
            t.error
        } else {
            t.outline_variant
        };
        let focused = if self.error { t.error } else { t.primary };
        row()
            .w_full()
            .h(FIELD.max(t.sp(17.0) + 2.0 * SPACE_S))
            .items_center()
            .px(SPACE_M)
            .pb(1.0)
            .radius(RADIUS_XS)
            .fill(t.surface_high)
            .border(1.0, edge)
            .focus_ring_for(self.key, 2.0, -2.0, focused)
            .focus_ring_always()
            .child(input)
    }
}
