use rune::{Align, Color, El, LiveRegion, col, row, text};

use crate::icon::icon;
use crate::style::{Style, blend, units};
use crate::{App, Build, Button};

/// What an [`InlineMessage`] is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageKind {
    /// Good to know.
    Information,
    /// Something went well.
    Positive,
    /// Something needs care.
    Warning,
    /// Something went wrong.
    Error,
}

/// `Kirigami.InlineMessage`: a coloured box with an icon and text, inside a page.
pub struct InlineMessage<A> {
    kind: MessageKind,
    text: String,
    header: bool,
    actions: Vec<Button<A>>,
}

impl<A: App> InlineMessage<A> {
    /// A message.
    pub fn new(kind: MessageKind, text: impl Into<String>) -> Self {
        Self {
            kind,
            text: text.into(),
            header: false,
            actions: Vec::new(),
        }
    }

    /// Draws it as a strip with one line under it, as at the top of a page.
    pub fn header(mut self) -> Self {
        self.header = true;
        self
    }

    /// Adds a button.
    pub fn action(mut self, button: Button<A>) -> Self {
        self.actions.push(button);
        self
    }

    /// Draws the message.
    pub fn build(self, b: &Build<'_, A>) -> El {
        let s = Style::of(&b.look);
        let (color, name) = match self.kind {
            MessageKind::Information => (s.highlight, "data-information"),
            MessageKind::Positive => (s.positive, "data-success"),
            MessageKind::Warning => (s.neutral, "data-warning"),
            MessageKind::Error => (s.negative, "data-error"),
        };
        let live = match self.kind {
            MessageKind::Error => LiveRegion::Assertive,
            _ => LiveRegion::Polite,
        };
        let words = text(self.text).font(s.body()).color(s.text).wrap();
        let line = row()
            .w_full()
            .min_h(units::ICON_SMALL_MEDIUM)
            .items_center()
            .gap(units::LARGE_SPACING)
            .child(icon(name, units::ICON_SMALL_MEDIUM, s.text))
            .child(words.grow(1.0).shrink().min_w(0.0).live_region(live));
        let pad = if self.header {
            9.0
        } else {
            units::LARGE_SPACING
        };
        let mut e = col()
            .w_full()
            .px(units::LARGE_SPACING)
            .py(pad)
            .gap(units::SMALL_SPACING)
            .fill(s.message_fill(color))
            .child(line);
        if !self.actions.is_empty() {
            let buttons = self.actions.into_iter().map(|a| a.build(b));
            let row = row().w_full().justify_end().gap(units::SMALL_SPACING);
            e = e.child(row.children(buttons));
        }
        if self.header {
            return e.pb(pad + 1.0).border_sides([0.0, 0.0, 1.0, 0.0], color);
        }
        e.radius(units::CORNER_RADIUS).border(1.0, color)
    }
}

/// `Kirigami.PlaceholderMessage`: why there is nothing here.
pub fn placeholder<A: App>(b: &Build<'_, A>, name: &str, message: &str) -> El {
    let s = Style::of(&b.look);
    let color: Color = blend(s.window, s.text, 0.65);
    let words = text(message.to_owned()).font(s.heading(2)).color(color);
    col()
        .center()
        .gap(units::GRID_UNIT)
        .px(units::GRID_UNIT)
        .child(icon(name, units::ICON_HUGE, color))
        .child(
            words
                .wrap()
                .align(Align::Center)
                .live_region(LiveRegion::Polite),
        )
}
