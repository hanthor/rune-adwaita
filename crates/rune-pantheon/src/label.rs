use rune::{Align, Color, El, col, row, text};

use crate::style::Style;
use crate::{App, Build, icon};

/// Text that wraps.
pub struct Label {
    text: String,
    dim: bool,
    small: bool,
    large: bool,
    mono: bool,
    short: bool,
    selectable: bool,
    centered: bool,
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
            large: false,
            mono: false,
            short: false,
            selectable: false,
            centered: false,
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

    /// Larger, for what a page says under its title.
    pub fn large(mut self) -> Self {
        self.large = true;
        self
    }

    /// Code.
    pub fn mono(mut self) -> Self {
        self.mono = true;
        self
    }

    /// A word or two in one line, no wider than they are.
    pub fn short(mut self) -> Self {
        self.short = true;
        self
    }

    /// People can select it and copy it.
    pub fn selectable(mut self) -> Self {
        self.selectable = true;
        self
    }

    /// Puts each line in the middle.
    pub fn centered(mut self) -> Self {
        self.centered = true;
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

    /// The element. It takes the width it is given, unless it is [`short`](Self::short).
    pub fn build<A: App>(self, b: &Build<'_, A>) -> El {
        let s = Style::new(b.look);
        let font = match (self.small, self.mono) {
            (true, true) => s.small().mono(),
            (true, false) => s.small(),
            (false, true) => s.mono(),
            (false, false) if self.large => s.large(),
            (false, false) => s.body(),
        };
        let color = match (self.color, self.dim) {
            (Some(color), _) => color(&s),
            (None, true) => s.dim(),
            (None, false) => s.fg,
        };
        let words = text(self.text).font(font).color(color);
        if self.short {
            return words;
        }
        let words = words.wrap();
        let words = words
            .selectable(self.selectable)
            .align(align(self.centered));
        match self.icon {
            // Pango rounds the ascent of code up.
            None if self.mono => words.w_full().offset(0.0, 1.0),
            None => words.w_full(),
            Some(name) => row()
                .w_full()
                .items_center()
                .gap(6.0)
                .child(icon::colorful(name, 16.0, &s))
                .child(words.min_h(16.0).grow(1.0).shrink()),
        }
    }
}

/// The title of a page or of a part of one (`GraniteHeaderLabel`).
pub struct HeaderLabel {
    label: String,
    title: bool,
    centered: bool,
}

fn align(centered: bool) -> Align {
    match centered {
        true => Align::Center,
        false => Align::Start,
    }
}

impl HeaderLabel {
    /// The title of a part of a page.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            title: false,
            centered: false,
        }
    }

    /// The title of a page (`.title-2`).
    pub fn title(label: impl Into<String>) -> Self {
        Self {
            title: true,
            ..Self::new(label)
        }
    }

    /// Puts each line in the middle.
    pub fn centered(mut self) -> Self {
        self.centered = true;
        self
    }

    /// The element.
    pub fn build<A: App>(self, b: &Build<'_, A>) -> El {
        let s = Style::new(b.look);
        let label = text(self.label).wrap().role("heading");
        let label = label.align(align(self.centered));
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
