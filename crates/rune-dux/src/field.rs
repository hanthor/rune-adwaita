use std::rc::Rc;

use rune::{Color, El, col, row, text};
use rune_desktop::{Action, App, Build, Callback, Event, icon};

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
    labelled: bool,
    search: bool,
    reveal: Option<(bool, String, Action<A>)>,
    on_enter: Option<Action<A>>,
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
            labelled: false,
            search: false,
            reveal: None,
            on_enter: None,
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

    /// Shows the label in the field, over what is typed.
    pub fn labelled(mut self) -> Self {
        self.labelled = true;
        self
    }

    /// Makes it a round field with a magnifier.
    pub fn search(mut self) -> Self {
        self.search = true;
        self
    }

    /// Makes it a password, shown or as dots, with an eye at its end that runs `f`. `words` say
    /// what the eye does. Its key is `KEY-show`.
    pub fn password(
        mut self,
        shown: bool,
        words: impl Into<String>,
        f: impl Fn(&mut A, &mut Event<'_>) + 'static,
    ) -> Self {
        self.reveal = Some((shown, words.into(), Rc::new(f)));
        self
    }

    /// Runs `f` when Enter is pressed in it.
    pub fn on_enter(mut self, f: impl Fn(&mut A, &mut Event<'_>) + 'static) -> Self {
        self.on_enter = Some(Rc::new(f));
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
            .label(self.label.clone())
            .invalid(self.error)
            .no_focus_ring();
        if !self.placeholder.is_empty() {
            input = input.placeholder(self.placeholder, t.text_variant);
        }
        if self.secret {
            input = input.secure();
        }
        if let Some((shown, ..)) = &self.reveal {
            input = input.secure().revealed(*shown);
        }
        if let Some(f) = self.on_enter {
            input = input.on_submit(b.press(move |app, ev| f(app, ev)));
        }
        if self.search {
            input = input.role("searchbox");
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
        let height = match self.labelled {
            true => LIST_ITEM.max(t.sp(31.0) + SPACE_XXS + 2.0 * SPACE_S),
            false => FIELD.max(t.sp(17.0) + 2.0 * SPACE_S),
        };
        let radius = match (self.search, self.labelled) {
            (true, _) => height / 2.0,
            (_, true) => RADIUS_M,
            _ => RADIUS_XS,
        };
        if self.labelled {
            let name = text(self.label).font(t.small()).nowrap().truncate();
            let name = name.color(if self.error { t.error } else { t.text_variant });
            let both = col().w_full().shrink().min_w(0.0).gap(SPACE_XXS);
            input = both.child(name.a11y_hidden()).child(input);
        }
        let mut field = row()
            .w_full()
            .h(height)
            .items_center()
            .gap(SPACE_S)
            .px(if self.search { SPACE_L } else { SPACE_M })
            .pb(1.0)
            .radius(radius)
            .fill(t.surface_high)
            .border(1.0, edge)
            .focus_ring_for(self.key.clone(), 2.0, -2.0, focused)
            .focus_ring_always();
        if self.search {
            let sign = "system-search-symbolic";
            field = field.child(icon::symbolic(sign, t.sp(16.0), t.text_variant));
        }
        field = field.child(input);
        let Some((shown, words, press)) = self.reveal else {
            return field;
        };
        let eye = match shown {
            true => "view-conceal-symbolic",
            false => "view-reveal-symbolic",
        };
        let hover = t.states(t.surface_high, t.text).0;
        let button = row()
            .key(format!("{}-show", self.key))
            .role("button")
            .label(words.clone())
            .help(words)
            .size(32.0, 32.0)
            .radius(16.0)
            .center()
            .fill(Color::TRANSPARENT)
            .hover(hover)
            .child(icon::symbolic(eye, t.sp(16.0), t.text_variant))
            .on_press(b.press(move |app, ev| press(app, ev)));
        field.child(button)
    }
}
