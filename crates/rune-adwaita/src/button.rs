use std::rc::Rc;

use rune::{Color, El, row, text};

use crate::app::{Action, App, Build, Event};
use crate::icon::symbolic;
use crate::style::{BUTTON_RADIUS, Style, blend};

/// How much a button stands out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonStyle {
    /// A raised button.
    #[default]
    Regular,
    /// No background until hovered, as in header bars.
    Flat,
    /// The affirmative action.
    Suggested,
    /// An action that destroys something.
    Destructive,
}

impl ButtonStyle {
    /// Fill, hover, press and text colours.
    fn colors(self, s: &Style) -> (Color, Color, Color, Color) {
        match self {
            Self::Regular => (s.tint(0.1), s.tint(0.15), s.tint(0.3), s.fg),
            Self::Flat => (Color::TRANSPARENT, s.tint(0.07), s.tint(0.16), s.fg),
            Self::Suggested => (
                s.accent_bg,
                blend(s.accent_bg, Color::WHITE, 0.1),
                blend(s.accent_bg, Color::BLACK, 0.2),
                s.accent_fg,
            ),
            Self::Destructive => {
                let c = s.destructive;
                (c.alpha(0.15), c.alpha(0.2), c.alpha(0.35), c)
            }
        }
    }

    pub(crate) fn paint(self, e: El, s: &Style) -> (El, Color) {
        let (fill, hover, press, fg) = self.colors(s);
        let e = e.fill(fill).hover(hover).press(press);
        (
            if s.prefs.high_contrast {
                e.border(1.0, s.border())
            } else {
                e
            },
            fg,
        )
    }
}

/// A push button with a label, an icon, or both.
pub struct Button<A> {
    key: String,
    label: String,
    icon: Option<String>,
    show_label: bool,
    style: ButtonStyle,
    pill: bool,
    circular: bool,
    min_width: f32,
    enabled: bool,
    on_press: Action<A>,
}

impl<A: App> Button<A> {
    /// A button reading `label`. `key` must be unique in the window.
    pub fn new(key: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            icon: None,
            show_label: true,
            style: ButtonStyle::Regular,
            pill: false,
            circular: false,
            min_width: 34.0,
            enabled: true,
            on_press: Rc::new(|_, _| {}),
        }
    }

    /// A flat icon button. `label` is its tooltip and accessible name.
    pub fn icon(key: impl Into<String>, icon: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            icon: Some(icon.into()),
            show_label: false,
            style: ButtonStyle::Flat,
            ..Self::new(key, label)
        }
    }

    /// Sets the style.
    pub fn style(mut self, style: ButtonStyle) -> Self {
        self.style = style;
        self
    }

    /// Puts an icon before the label.
    pub fn with_icon(mut self, icon: impl Into<String>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    /// Large and round, for the one action of an empty page.
    pub fn pill(mut self) -> Self {
        self.pill = true;
        self
    }

    /// The least width, to match another button.
    pub fn min_width(mut self, width: f32) -> Self {
        self.min_width = width.max(34.0);
        self
    }

    /// Round, for an icon (`.circular`).
    pub fn circular(mut self) -> Self {
        self.circular = true;
        self
    }

    /// Whether it can be pressed.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Runs `f` when pressed.
    pub fn on_press(mut self, f: impl Fn(&mut A, &mut Event<'_>) + 'static) -> Self {
        self.on_press = Rc::new(f);
        self
    }

    #[cfg(feature = "blueprint")]
    pub(crate) fn set_icon(&mut self, icon: String) {
        self.icon = Some(icon).filter(|i| !i.is_empty());
    }

    pub(crate) fn build(self, b: &Build<'_, A>) -> El {
        let s = &b.style;
        let (px, py) = match (self.show_label, self.pill) {
            (false, _) => (0.0, 0.0),
            (_, true) => (32.0, 10.0),
            (true, false) if self.icon.is_some() => (12.0, 5.0),
            (true, false) => (17.0, 5.0),
        };
        let e = row()
            .key(self.key)
            .center()
            .gap(6.0)
            .px(px)
            .py(py)
            .min_h(if self.pill { 44.0 } else { 34.0 })
            .min_w(self.min_width);
        let e = e.radius(if self.pill || self.circular {
            999.0
        } else {
            BUTTON_RADIUS
        });
        let (mut e, fg) = self.style.paint(e, s);
        if let Some(name) = &self.icon {
            e = e.child(symbolic(name, 16.0, fg));
        }
        if self.show_label {
            e = e.child(
                text(self.label.clone())
                    .font(s.heading())
                    .color(fg)
                    .a11y_hidden(),
            );
        } else {
            e = e.help(self.label.clone());
        }
        let on_press = self.on_press;
        let e = e.role("button").label(self.label).disabled(!self.enabled);
        if self.enabled {
            e.focusable(true)
                .on_press(b.press(move |app, ev| on_press(app, ev)))
        } else {
            e.opacity(0.5)
        }
    }
}
