//! Colours, fonts and metrics of GTK 3's own theme.

use std::f32::consts::PI;

use rune::{Color, El, Shadow, TextStyle, col};
use rune_desktop::{App, Build, SystemLook};

/// 10 points at 96 dots an inch.
const BASE: f32 = 10.0 * 96.0 / 72.0;

/// What widgets are drawn with. Colours have the names of the stylesheet.
#[derive(Clone, Copy, Debug)]
pub struct Style {
    /// What the system asks for.
    pub look: SystemLook,
    /// Behind everything.
    pub bg: Color,
    /// Text on `bg`.
    pub fg: Color,
    /// Behind lists and text (`base_color`).
    pub base: Color,
    /// Text on `base`.
    pub text: Color,
    /// Text of what can't be used.
    pub insensitive_fg: Color,
    /// The background of a control that can't be used.
    pub insensitive_bg: Color,
    /// Lines around things.
    pub borders: Color,
    /// The lower edge of a button, a little darker than `borders`.
    pub alt_borders: Color,
    /// The selection and everything that is on.
    pub selected: Color,
    /// The line around the focused field.
    pub focus_border: Color,
    /// A link.
    pub link: Color,
    /// Text about a mistake.
    pub error: Color,
}

impl Style {
    /// The style for what the system asks.
    pub fn new(look: SystemLook) -> Self {
        let c = |light, dark| Color::srgb(if look.dark { dark } else { light });
        let strong = look.high_contrast;
        let fg = c(0x2e3436, 0xeeeeec);
        let selected = look.accent.unwrap_or(c(0x3584e4, 0x15539e));
        Self {
            look,
            bg: c(0xf6f5f4, 0x353535),
            fg: if strong { c(0x000000, 0xffffff) } else { fg },
            base: c(0xffffff, 0x2d2d2d),
            text: c(0x000000, 0xffffff),
            insensitive_fg: c(0x929595, 0x919190),
            insensitive_bg: c(0xfaf9f8, 0x323232),
            borders: if strong { fg } else { c(0xcdc7c2, 0x1b1b1b) },
            alt_borders: if strong { fg } else { c(0xbfb8b1, 0x070707) },
            selected,
            focus_border: if look.dark {
                selected.mix(Color::WHITE, 0.25)
            } else {
                selected
            },
            link: c(0x1b6acb, 0x3584e4),
            error: c(0xcc0000, 0xff6b6b),
        }
    }

    /// The style of what `b` builds.
    pub fn of<A: App>(b: &Build<'_, A>) -> Self {
        Self::new(b.look)
    }

    /// `points` grown with the size of text.
    pub fn sp(&self, points: f32) -> f32 {
        points * self.look.text_scale
    }

    fn font(&self, size: f32, weight: f32) -> TextStyle {
        // GTK rounds what is above and below the line to whole pixels, each for itself. These
        // are the proportions of DejaVu Sans, and near those of the other usual fonts.
        let line = (size * 0.928).ceil() + (size * 0.236).ceil();
        TextStyle::new(size, weight).lh(line)
    }

    /// Text.
    pub fn body(&self) -> TextStyle {
        // GTK also rounds the advance of each letter: at this size for the most part down, and
        // up where the text is small.
        self.font(self.sp(BASE), 400.0).tracking(-0.18)
    }

    /// Text in bold (`<b>`).
    pub fn bold(&self) -> TextStyle {
        self.font(self.sp(BASE), 700.0)
    }

    /// The title of a page (`<big><b>`).
    pub fn title(&self) -> TextStyle {
        self.font(self.sp(BASE * 1.2), 700.0)
    }

    /// Text under something (`<small>`).
    pub fn small(&self) -> TextStyle {
        self.font(self.sp(BASE / 1.2), 400.0).tracking(0.15)
    }

    /// Text of a fixed width (`.monospace`).
    pub fn mono(&self) -> TextStyle {
        self.body().mono().tracking(0.0)
    }

    /// Small text of a fixed width (`<small><tt>`).
    pub fn small_mono(&self) -> TextStyle {
        self.small().mono().tracking(0.31)
    }

    /// `fg` where it says less (`.dim-label`).
    pub fn dimmed(&self) -> Color {
        if self.look.high_contrast {
            self.fg
        } else {
            self.fg.alpha(0.55)
        }
    }

    /// The colour of text on `bg` that can or can't be used.
    pub fn ink(&self, enabled: bool) -> Color {
        if enabled {
            self.fg
        } else {
            self.insensitive_fg
        }
    }

    /// The dashed line around the widget the keyboard is at.
    pub(crate) fn outline(&self) -> Color {
        self.fg
            .alpha(if self.look.high_contrast { 0.8 } else { 0.3 })
    }
}

/// A shadow inside or under a control, a pixel down.
pub(crate) fn drop(blur: f32, color: Color, inset: bool) -> Shadow {
    Shadow {
        x: 0.0,
        y: 1.0,
        blur,
        spread: 0.0,
        color,
        inset,
    }
}

/// From the top to the bottom.
pub(crate) fn shaded(e: El, stops: [(f32, Color); 2]) -> El {
    e.linear_gradient(PI, stops)
}

/// The root of an app's view: `content` on the background of a window, with the theme's text
/// colour and focus outline.
pub fn window<A: App>(b: &mut Build<'_, A>, content: El) -> El {
    let s = Style::of(b);
    b.foreground(s.fg);
    b.focus_ring(1.0, -3.0, s.outline());
    b.press_on_return();
    col().w_full().h_full().fill(s.bg).child(content)
}
