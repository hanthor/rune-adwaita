use rune::{Align, El, col, text};

use crate::app::{App, Build};
use crate::button::Button;

/// A big icon, a title and an explanation (`AdwStatusPage`).
pub struct StatusPage<A> {
    icon: String,
    title: String,
    description: Option<String>,
    buttons: Vec<Button<A>>,
    compact: bool,
}

impl<A: App> StatusPage<A> {
    /// A status page with a symbolic icon.
    pub fn new(icon: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            icon: icon.into(),
            title: title.into(),
            description: None,
            buttons: Vec::new(),
            compact: false,
        }
    }

    /// Text under the title.
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// The way forward, usually a [`Button::pill`]. More of them go under each other.
    pub fn button(mut self, button: Button<A>) -> Self {
        self.buttons.push(button);
        self
    }

    /// Takes less room, for sidebars and cards (`.compact`).
    pub fn compact(mut self) -> Self {
        self.compact = true;
        self
    }

    pub(crate) fn build(self, b: &Build<'_, A>) -> El {
        let s = b.style;
        let line = |t: String| text(t).wrap().align(Align::Center).w_full();
        let (title, icon, gap) = if self.compact {
            (s.title_2(), 96.0, 24.0)
        } else {
            (s.title_1(), 128.0, 36.0)
        };
        let mut labels = col().w_full().gap(12.0);
        labels = labels.child(line(self.title).role("heading").font(title));
        if let Some(description) = self.description {
            labels = labels.child(line(description).font(s.label(crate::LabelStyle::Paragraph)));
        }
        let page = col()
            .w_full()
            .max_w(624.0)
            .self_center()
            .grow(1.0)
            .center()
            .gap(gap);
        let page = page.px(12.0).py(gap);
        // libadwaita leaves the icon out, room and all, when there is none.
        let page = if self.icon.is_empty() {
            page
        } else {
            page.child(crate::icon::thin(&self.icon, icon, s.dimmed()))
        };
        let page = page.child(labels);
        if self.buttons.is_empty() {
            return page;
        }
        let buttons = self.buttons.into_iter().map(|button| button.build(b));
        page.child(col().items_center().gap(12.0).children(buttons))
    }
}

impl<A: App> crate::Widget<A> for StatusPage<A> {
    fn build(self: Box<Self>, b: &mut Build<'_, A>) -> El {
        (*self).build(b)
    }
}
