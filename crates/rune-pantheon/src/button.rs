use std::rc::Rc;

use rune::{Color, El, row, text};

use crate::icon::symbolic;
use crate::style::{CONTROL_RADIUS, Style, blend};
use crate::{Action, App, Build, Event};

/// How much a button stands out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonStyle {
    /// A raised button.
    #[default]
    Regular,
    /// No background until hovered.
    Flat,
    /// The affirmative action (`.suggested-action`).
    Suggested,
    /// An action that destroys something (`.destructive-action`).
    Destructive,
}

/// The parts of a raised button that differ between its styles.
struct Paint {
    fill: Color,
    border: Color,
    fg: Color,
}

impl ButtonStyle {
    fn paint(self, s: &Style, enabled: bool) -> Paint {
        match self {
            _ if !enabled => Paint {
                fill: Color::BLACK.alpha(0.03),
                border: s.border,
                fg: s.insensitive(),
            },
            Self::Regular | Self::Flat => Paint {
                fill: s.control,
                border: s.border,
                fg: s.fg,
            },
            Self::Suggested => Paint {
                fill: s.selected_bg,
                border: blend(Color::BLACK, s.accent, 0.9).alpha(0.5),
                fg: s.selected_fg,
            },
            Self::Destructive => Paint {
                fill: s.destructive,
                border: Color::BLACK.alpha(0.2),
                fg: Color::WHITE,
            },
        }
    }
}

/// A push button with a label or an icon.
pub struct Button<A> {
    key: String,
    label: String,
    icon: Option<String>,
    style: ButtonStyle,
    min_width: f32,
    enabled: bool,
    default: bool,
    first: bool,
    on_press: Action<A>,
}

impl<A: App> Button<A> {
    /// A button reading `label`. `key` must be unique in the window.
    pub fn new(key: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            icon: None,
            style: ButtonStyle::Regular,
            min_width: 24.0,
            enabled: true,
            default: false,
            first: false,
            on_press: Rc::new(|_, _| {}),
        }
    }

    /// A flat button showing a symbolic icon. `label` is its tooltip and accessible name.
    pub fn icon(key: impl Into<String>, icon: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            icon: Some(icon.into()),
            style: ButtonStyle::Flat,
            ..Self::new(key, label)
        }
    }

    /// Sets the style.
    pub fn style(mut self, style: ButtonStyle) -> Self {
        self.style = style;
        self
    }

    /// The least width.
    pub fn min_width(mut self, width: f32) -> Self {
        self.min_width = width;
        self
    }

    /// Whether it can be pressed.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Enter presses it, wherever in the window the focus is.
    pub fn default(mut self, default: bool) -> Self {
        self.default = default;
        self
    }

    /// Has the focus when the dialog it is in opens.
    pub fn first(mut self) -> Self {
        self.first = true;
        self
    }

    /// Runs `f` when pressed.
    pub fn on_press(mut self, f: impl Fn(&mut A, &mut Event<'_>) + 'static) -> Self {
        self.on_press = Rc::new(f);
        self
    }

    /// The element.
    pub fn build(self, b: &Build<'_, A>) -> El {
        let s = Style::new(b.look);
        let paint = self.style.paint(&s, self.enabled);
        let mut e = row()
            .key(self.key)
            .center()
            .min_w(self.min_width)
            .radius(CONTROL_RADIUS);
        e = match self.style {
            ButtonStyle::Flat => e.hover(s.tint(0.05)).press(s.tint(0.1)),
            _ => {
                let mut e = e.fill(paint.fill).border(1.0, paint.border);
                if self.enabled {
                    e = s.lifted(s.raised(s.lit(e)));
                    e = e
                        .hover(blend(s.background, s.fg, 0.03).alpha(0.4))
                        .press(Color::BLACK.alpha(0.05));
                }
                e
            }
        };
        e = match &self.icon {
            Some(icon) => {
                let e = e.px(4.0).py(4.0).help(self.label.clone());
                let faded = if self.enabled { 1.0 } else { 0.5 };
                e.child(symbolic(icon, 16.0, paint.fg).opacity(faded))
            }
            None => {
                let label = text(self.label.clone()).font(s.button()).color(paint.fg);
                e.px(8.0).py(5.0).child(label.a11y_hidden())
            }
        };
        e = e.role("button").label(self.label).disabled(!self.enabled);
        if !self.enabled {
            return e;
        }
        if self.default {
            e = e.default_button();
        }
        if self.first {
            e = e.autofocus();
        }
        let on_press = self.on_press;
        e.focusable(true)
            .focus_border(s.accent)
            .on_press(b.press(move |app, ev| on_press(app, ev)))
    }
}

/// A web address that opens in the browser (`GtkLinkButton`).
pub struct LinkButton {
    key: String,
    label: String,
    url: String,
}

impl LinkButton {
    /// A link reading `label`. `key` must be unique in the window.
    pub fn new(key: impl Into<String>, label: impl Into<String>, url: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            url: url.into(),
        }
    }

    /// The element.
    pub fn build<A: App>(self, b: &Build<'_, A>) -> El {
        let s = Style::new(b.look);
        let label = text(self.label.clone()).font(s.body()).color(s.selected_fg);
        row()
            .key(self.key)
            .px(8.0)
            .py(5.0)
            .radius(CONTROL_RADIUS)
            .focusable(true)
            .href(self.url)
            .label(self.label)
            .child(label.a11y_hidden())
    }
}

#[cfg(test)]
mod tests {
    use crate::rune::{El, Key, col};
    use crate::testing::Tester;
    use crate::{App, Build, Button, ButtonStyle, window};

    #[derive(Default)]
    struct Demo {
        pressed: u32,
        advanced: u32,
        off: bool,
    }

    impl App for Demo {
        fn view(&self, b: &mut Build<'_, Self>) -> El {
            let plain = Button::new("plain", "Plain").on_press(|a: &mut Self, _| a.pressed += 1);
            let next = Button::new("next", "Next")
                .style(ButtonStyle::Suggested)
                .default(true)
                .enabled(!self.off)
                .on_press(|a: &mut Self, _| a.advanced += 1);
            let page = col().child(plain.build(b)).child(next.build(b));
            window(b, "Buttons", page)
        }
    }

    #[test]
    fn the_keyboard_presses_the_focused_and_the_default_button() {
        let mut t = Tester::new(Demo::default(), (300.0, 200.0));
        t.press(Key::Enter);
        assert_eq!((t.app().pressed, t.app().advanced), (0, 1));
        t.act(|_, ev| ev.focus("plain"));
        t.press(Key::Enter);
        t.press(Key::Text(" ".into()));
        assert_eq!((t.app().pressed, t.app().advanced), (2, 1));
    }

    #[test]
    fn a_disabled_button_does_nothing() {
        let off = true;
        let mut t = Tester::new(
            Demo {
                off,
                ..Default::default()
            },
            (300.0, 200.0),
        );
        t.click("next");
        t.press(Key::Enter);
        assert_eq!(t.app().advanced, 0);
        assert!(t.reads("Next"));
    }
}
