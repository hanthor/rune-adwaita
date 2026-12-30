use rune::{Color, El, col, row, text};

use crate::style::Style;
use crate::{App, Build, icon};

/// Text that wraps.
pub struct Label {
    text: String,
    dim: bool,
    small: bool,
    mono: bool,
    selectable: bool,
    color: Option<fn(&Style) -> Color>,
    icon: Option<&'static str>,
}

impl Label {
    /// Ordinary text.
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            dim: false,
            small: false,
            mono: false,
            selectable: false,
            color: None,
            icon: None,
        }
    }

    /// Less important (`.dim-label`).
    pub fn dim(mut self) -> Self {
        self.dim = true;
        self
    }

    /// Smaller.
    pub fn small(mut self) -> Self {
        self.small = true;
        self
    }

    /// Code.
    pub fn mono(mut self) -> Self {
        self.mono = true;
        self
    }

    /// People can select it and copy it.
    pub fn selectable(mut self) -> Self {
        self.selectable = true;
        self
    }

    /// Something is wrong (`.error`).
    pub fn error(mut self) -> Self {
        self.color = Some(|s| s.error);
        self
    }

    /// Puts a status icon such as `dialog-warning` before it.
    pub fn status_icon(mut self, name: &'static str) -> Self {
        self.icon = Some(name);
        self
    }

    /// The element. It takes the width it is given.
    pub fn build<A: App>(self, b: &Build<'_, A>) -> El {
        let s = Style::new(b.look);
        let font = match (self.small, self.mono) {
            (true, true) => s.small().mono(),
            (true, false) => s.small(),
            (false, true) => s.mono(),
            (false, false) => s.body(),
        };
        let color = match (self.color, self.dim) {
            (Some(color), _) => color(&s),
            (None, true) => s.dim(),
            (None, false) => s.fg,
        };
        let words = text(self.text).font(font).color(color).wrap();
        let words = words.selectable(self.selectable);
        match self.icon {
            // Pango rounds the ascent of code up.
            None if self.mono => words.w_full().offset(0.0, 1.0),
            None => words.w_full(),
            Some(name) => row()
                .w_full()
                .items_center()
                .gap(6.0)
                .child(icon::status(name, 16.0, &s))
                .child(words.min_h(16.0).grow(1.0).shrink()),
        }
    }
}

/// The title of a page or of a part of one (`GraniteHeaderLabel`).
pub struct HeaderLabel {
    label: String,
    title: bool,
}

impl HeaderLabel {
    /// The title of a part of a page.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            title: false,
        }
    }

    /// The title of a page (`.title-2`).
    pub fn title(label: impl Into<String>) -> Self {
        Self {
            title: true,
            ..Self::new(label)
        }
    }

    /// The element.
    pub fn build<A: App>(self, b: &Build<'_, A>) -> El {
        let s = Style::new(b.look);
        let label = text(self.label).wrap().role("heading");
        match self.title {
            true => label
                .font(s.title_2())
                .color(s.tint(0.9))
                .w_full()
                .offset(0.0, 1.0),
            false => col()
                .w_full()
                .py(6.0)
                .child(label.font(s.bold()).color(s.tint(0.9))),
        }
    }
}
