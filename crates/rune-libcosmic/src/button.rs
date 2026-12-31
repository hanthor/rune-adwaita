use std::rc::Rc;

use rune::{Color, Cursor, El, row, text};
use rune_desktop::{Action, App, Build, Event};

use crate::style::{Style, space};

/// How a [`Button`] looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonKind {
    /// An ordinary button.
    Standard,
    /// The one to press next.
    Suggested,
    /// One that destroys something.
    Destructive,
    /// Accent text with no fill.
    Text,
    /// Accent text at the size of its label, for a web page.
    Link,
}

/// A button of `cosmic::widget::button`. Without [`on_press`](Self::on_press) it is disabled.
pub struct Button<A> {
    key: String,
    label: String,
    kind: ButtonKind,
    icon: Option<String>,
    autofocus: bool,
    on_press: Option<Action<A>>,
}

impl<A: App> Button<A> {
    fn new(key: impl Into<String>, label: impl Into<String>, kind: ButtonKind) -> Self {
        let (key, label) = (key.into(), label.into());
        Self {
            key,
            label,
            kind,
            icon: None,
            autofocus: false,
            on_press: None,
        }
    }

    /// An ordinary button. `key` must be unique in the window.
    pub fn standard(key: impl Into<String>, label: impl Into<String>) -> Self {
        Self::new(key, label, ButtonKind::Standard)
    }

    /// The button to press next.
    pub fn suggested(key: impl Into<String>, label: impl Into<String>) -> Self {
        Self::new(key, label, ButtonKind::Suggested)
    }

    /// A button that destroys something.
    pub fn destructive(key: impl Into<String>, label: impl Into<String>) -> Self {
        Self::new(key, label, ButtonKind::Destructive)
    }

    /// Accent text with no fill.
    pub fn text(key: impl Into<String>, label: impl Into<String>) -> Self {
        Self::new(key, label, ButtonKind::Text)
    }

    /// Accent text at the size of its label, for a web page.
    pub fn link(key: impl Into<String>, label: impl Into<String>) -> Self {
        Self::new(key, label, ButtonKind::Link)
    }

    /// A symbolic icon before the label (`leading_icon`).
    pub fn icon(mut self, name: impl Into<String>) -> Self {
        self.icon = Some(name.into());
        self
    }

    /// Has the focus when its page or dialog opens.
    pub fn autofocus(mut self) -> Self {
        self.autofocus = true;
        self
    }

    /// Runs `f` when it is pressed.
    pub fn on_press(mut self, f: impl Fn(&mut A, &mut Event<'_>) + 'static) -> Self {
        self.on_press = Some(Rc::new(f));
        self
    }

    /// Disables it again unless `live`: it shows, dimmed, that it will be there.
    pub fn live(mut self, live: bool) -> Self {
        if !live {
            self.on_press = None;
        }
        self
    }

    /// The element.
    pub fn build(self, b: &Build<'_, A>) -> El {
        let s = Style::of(b.look);
        let fg = colors(self.kind, &s).3;
        self.build_in(b, fg)
    }

    /// The element with its label in `fg`.
    pub(crate) fn build_in(self, b: &Build<'_, A>, fg: Color) -> El {
        let s = Style::of(b.look);
        let (fill, hover, press, _) = colors(self.kind, &s);
        let live = self.on_press.is_some() && b.enabled;
        let label = text(self.label.clone()).font(s.label()).truncate();
        // The disabled colours: half of each.
        let half = |c: Color| c.alpha(c.a * 0.5);
        let ink = if live { fg } else { half(fg) };
        let label = label.color(ink);
        let px = if self.kind == ButtonKind::Link {
            0.0
        } else {
            space::S
        };
        let e = row().key(self.key).h(32.0).px(px).center().radius(16.0);
        let e = e.role("button").label(self.label).disabled(!live);
        let e = match self.icon {
            Some(name) => e
                .gap(space::XXS)
                .child(rune_desktop::icon::symbolic(&name, 16.0, ink)),
            None => e,
        };
        let e = e.child(label.a11y_hidden());
        let e = if self.autofocus && live {
            e.autofocus()
        } else {
            e
        };
        match self.on_press.filter(|_| live) {
            Some(f) => e
                .fill(fill)
                .hover_fill(hover)
                .press_fill(press)
                .cursor(Cursor::Pointer)
                .focusable(true)
                .on_press(b.press(move |app, ev| f(app, ev))),
            None => e.fill(half(fill)),
        }
    }
}

/// Fill, hover, press and text.
fn colors(kind: ButtonKind, s: &Style) -> (Color, Color, Color, Color) {
    let c = Color::srgba;
    let filled = |c: Color| (c, s.hovered(c), s.pressed(c));
    match kind {
        ButtonKind::Standard if s.dark => (c(0x9E9E9E40), c(0x63636366), c(0x2B2B2B9F), s.fg),
        ButtonKind::Standard => (c(0x2E2E2E40), c(0x2B2B2B66), c(0x6868689F), s.fg),
        ButtonKind::Suggested => {
            let (fill, hover, press) = filled(s.accent);
            (fill, hover, press, s.on_accent)
        }
        ButtonKind::Destructive => {
            let (fill, hover, press) = filled(s.destructive);
            (fill, hover, press, s.on_accent)
        }
        ButtonKind::Text => {
            let press = s.neutral(2).alpha(0.5);
            (Color::TRANSPARENT, c(0x63636333), press, s.accent)
        }
        ButtonKind::Link => {
            let none = Color::TRANSPARENT;
            (none, none, none, s.accent)
        }
    }
}
