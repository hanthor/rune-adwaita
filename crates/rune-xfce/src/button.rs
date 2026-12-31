//! Buttons.

use std::rc::Rc;

use rune::{Color, El, col, row, text};
use rune_desktop::{Action, App, Build, Event, icon};

use crate::style::{Style, drop, shaded};

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Normal,
    Suggested,
    Destructive,
}

/// Something to press (`GtkButton`).
pub struct Button<A> {
    key: String,
    label: String,
    icon: Option<String>,
    kind: Kind,
    enabled: bool,
    wide: bool,
    autofocus: bool,
    on_press: Action<A>,
}

/// The colours of a button: the border at the top and the bottom, the background at the top and
/// the bottom, the text and its shadow, the light line inside.
struct Paint {
    border: (Color, Color),
    fill: (Color, Color),
    ink: Color,
    text_shadow: (f32, Color),
    shine: Color,
}

impl Kind {
    fn paint(self, s: &Style) -> Paint {
        let dark = s.look.dark;
        let c = |light, dark_| Color::srgb(if dark { dark_ } else { light });
        let black = Color::BLACK;
        match self {
            Kind::Normal => Paint {
                border: (s.borders, s.alt_borders),
                fill: (c(0xf6f5f4, 0x353535), c(0xedebe9, 0x323232)),
                ink: s.fg,
                text_shadow: if dark {
                    (-1.0, black.alpha(0.83))
                } else {
                    (1.0, Color::WHITE.alpha(0.77))
                },
                shine: Color::WHITE.alpha(if dark { 0.02 } else { 1.0 }),
            },
            Kind::Suggested => Paint {
                border: (c(0x1b6acb, 0x0f3b71), c(0x15539e, 0x092444)),
                fill: (c(0x3584e4, 0x15539e), c(0x2379e2, 0x155099)),
                ink: Color::WHITE,
                text_shadow: (-1.0, black.alpha(if dark { 0.76 } else { 0.56 })),
                shine: Color::WHITE.alpha(if dark { 0.02 } else { 0.2 }),
            },
            Kind::Destructive => Paint {
                border: (c(0xb2161d, 0x851015), c(0x851015, 0x570b0e)),
                fill: (c(0xe01b24, 0xb2161d), c(0xce1921, 0xae151c)),
                ink: Color::WHITE,
                text_shadow: (-1.0, black.alpha(if dark { 0.8 } else { 0.61 })),
                shine: Color::WHITE.alpha(if dark { 0.02 } else { 0.1 }),
            },
        }
    }
}

impl<A: App> Button<A> {
    /// A button with words on it. `key` must be unique in the window.
    pub fn new(key: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            icon: None,
            kind: Kind::Normal,
            enabled: true,
            wide: false,
            autofocus: false,
            on_press: Rc::new(|_, _| {}),
        }
    }

    /// Shows a symbolic icon instead of the words, which become its tooltip.
    pub fn icon(mut self, name: impl Into<String>) -> Self {
        self.icon = Some(name.into());
        self
    }

    /// The button to press to go on (`.suggested-action`).
    pub fn suggested(mut self) -> Self {
        self.kind = Kind::Suggested;
        self
    }

    /// The button destroys something (`.destructive-action`).
    pub fn destructive(mut self) -> Self {
        self.kind = Kind::Destructive;
        self
    }

    /// Whether it can be pressed.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// As wide as there is room.
    pub fn wide(mut self) -> Self {
        self.wide = true;
        self
    }

    /// Has the focus when its dialog opens.
    pub fn autofocus(mut self) -> Self {
        self.autofocus = true;
        self
    }

    /// Runs `f` when it is pressed.
    pub fn on_press(mut self, f: impl Fn(&mut A, &mut Event<'_>) + 'static) -> Self {
        self.on_press = Rc::new(f);
        self
    }

    /// Draws the button.
    pub fn build(self, b: &Build<'_, A>) -> El {
        let s = Style::of(b);
        let enabled = self.enabled && b.enabled;
        let paint = self.kind.paint(&s);
        let mut e = row()
            .key(self.key)
            .role("button")
            .label(self.label.clone())
            .center()
            .min_h(34.0)
            .radius(5.0);
        if self.wide {
            e = e.w_full();
        }
        if enabled {
            e = shaded(e, [(0.0, paint.fill.0), (0.95, paint.fill.1)])
                .border_gradient(1.0, paint.border.0, paint.border.1)
                .box_shadow(drop(2.0, Color::BLACK.alpha(0.07), false))
                .hover(Color::WHITE.alpha(if s.look.dark { 0.03 } else { 0.25 }))
                .press(Color::BLACK.alpha(if s.look.dark { 0.45 } else { 0.13 }))
                .focusable(true)
                .on_press(b.press(move |app, ev| (self.on_press)(app, ev)));
        } else {
            e = e
                .fill(s.insensitive_bg)
                .border(1.0, s.borders)
                .disabled(true);
        }
        if self.autofocus {
            e = e.autofocus();
        }
        let ink = if enabled { paint.ink } else { s.insensitive_fg };
        if let Some(name) = self.icon {
            return e
                .min_w(36.0)
                .help(self.label)
                .child(icon::symbolic(&name, 16.0, ink));
        }
        let words = text(self.label).font(s.body()).color(ink).a11y_hidden();
        let words = match enabled {
            true => words.text_shadow(0.0, paint.text_shadow.0, 0.0, paint.text_shadow.1),
            false => words,
        };
        // The light line is under the border, which Rune draws over what is inside.
        let shine = row()
            .pin(Some(2.0), Some(1.0), Some(2.0), None)
            .h(1.0)
            .fill(if enabled {
                paint.shine
            } else {
                Color::TRANSPARENT
            })
            .a11y_hidden();
        // GTK rounds the middle up.
        e.px(17.0).pb(1.0).child(shine).child(words)
    }
}

/// Words that open a page in the browser (`GtkLinkButton`).
pub struct LinkButton {
    label: String,
    url: String,
}

impl LinkButton {
    /// A link to `url`.
    pub fn new(label: impl Into<String>, url: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            url: url.into(),
        }
    }

    /// Draws the link.
    pub fn build<A: App>(self, b: &Build<'_, A>) -> El {
        let s = Style::of(b);
        let line = rune::Span::new(0, self.label.len()).underline(s.link);
        let words = rune::rich(self.label.clone(), vec![line])
            .font(s.body())
            .color(s.link)
            .a11y_hidden();
        col()
            .key(format!("link-{}", self.url))
            .w_full()
            .min_h(34.0)
            .center()
            .href(self.url)
            .label(self.label)
            .focusable(true)
            .child(words)
    }
}
