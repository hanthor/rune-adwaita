use rune::{Align, El, col, text};

use crate::app::{App, Build};
use crate::button::Button;

/// A big icon, a title and an explanation (`AdwStatusPage`).
pub struct StatusPage<A> {
    icon: String,
    title: String,
    description: Option<String>,
    button: Option<Button<A>>,
}

impl<A: App> StatusPage<A> {
    /// A status page with a symbolic icon.
    pub fn new(icon: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            icon: icon.into(),
            title: title.into(),
            description: None,
            button: None,
        }
    }

    /// Text under the title.
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// The way forward, usually a [`Button::pill`].
    pub fn button(mut self, button: Button<A>) -> Self {
        self.button = Some(button);
        self
    }

    pub(crate) fn build(self, b: &Build<'_, A>) -> El {
        let s = b.style;
        let line = |t: String| text(t).wrap().align(Align::Center).w_full();
        let mut labels = col().w_full().gap(12.0);
        labels = labels.child(line(self.title).role("heading").font(s.title_1()));
        if let Some(description) = self.description {
            labels = labels.child(line(description).font(s.label(crate::LabelStyle::Paragraph)));
        }
        let page = col()
            .w_full()
            .max_w(624.0)
            .self_center()
            .grow(1.0)
            .center()
            .gap(36.0);
        let page = page.px(12.0).py(36.0);
        let page = page
            .child(crate::icon::thin(&self.icon, 128.0, s.dimmed()))
            .child(labels);
        match self.button {
            Some(button) => page.child(button.build(b)),
            None => page,
        }
    }
}

impl<A: App> crate::Widget<A> for StatusPage<A> {
    fn build(self: Box<Self>, b: &mut Build<'_, A>) -> El {
        (*self).build(b)
    }
}
