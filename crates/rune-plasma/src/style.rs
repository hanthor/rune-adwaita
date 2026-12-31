use rune::{Color, TextStyle};
use rune_desktop::SystemLook;

/// `Kirigami.Units`, in points. They don't change with the font.
pub mod units {
    /// The base of large sizes such as windows and columns.
    pub const GRID_UNIT: f32 = 18.0;
    /// Between things that belong together.
    pub const SMALL_SPACING: f32 = 4.0;
    /// Between items of a toolbar.
    pub const MEDIUM_SPACING: f32 = 6.0;
    /// Between groups.
    pub const LARGE_SPACING: f32 = 8.0;
    /// Rounded corners.
    pub const CORNER_RADIUS: f32 = 5.0;
    /// Icons in buttons.
    pub const ICON_SMALL: f32 = 16.0;
    /// Icons in messages and lists.
    pub const ICON_SMALL_MEDIUM: f32 = 22.0;
    /// The icon of a page.
    pub const ICON_HUGE: f32 = 64.0;
    /// A logo.
    pub const ICON_ENORMOUS: f32 = 128.0;
}

/// Size of the general font, "Noto Sans, 10 pt" at 96 dpi.
const BODY: f32 = 10.0 * 96.0 / 72.0;

/// Breeze's colours, light or dark, and the fonts made from the general one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    /// What the system asks for.
    pub look: SystemLook,
    /// Behind a window.
    pub window: Color,
    /// Behind a header or toolbar.
    pub header: Color,
    /// Behind text fields, lists and cards.
    pub view: Color,
    /// Behind a button.
    pub button: Color,
    /// Text.
    pub text: Color,
    /// Text that matters less, or can't be used.
    pub disabled_text: Color,
    /// Selected things.
    pub highlight: Color,
    /// Text on [`highlight`](Self::highlight).
    pub highlighted_text: Color,
    /// Something is right.
    pub positive: Color,
    /// Something needs care.
    pub neutral: Color,
    /// Something is wrong, or destroys.
    pub negative: Color,
}

impl Style {
    /// The style for what the system asks for.
    pub fn of(look: &SystemLook) -> Self {
        let c = Color::srgb;
        let highlight = look.accent.unwrap_or(c(0x3daee9));
        let highlighted_text = if highlight.luminance() > 0.6 {
            c(0x232629)
        } else {
            c(0xfcfcfc)
        };
        let base = Self {
            look: *look,
            window: c(0xeff0f1),
            header: c(0xdee0e2),
            view: c(0xffffff),
            button: c(0xfcfcfd),
            text: c(0x232629),
            disabled_text: c(0x707d8a),
            highlight,
            highlighted_text,
            positive: c(0x27ae60),
            neutral: c(0xf67400),
            negative: c(0xda4453),
        };
        let mut s = match look.dark {
            false => base,
            true => Self {
                window: c(0x202326),
                header: c(0x292c30),
                view: c(0x141618),
                button: c(0x292c30),
                text: c(0xfcfcfc),
                disabled_text: c(0xa1a9b1),
                ..base
            },
        };
        if look.high_contrast {
            s.disabled_text = s.text;
        }
        s
    }

    /// `t` of the text colour over `under`, as Kirigami makes its lines.
    fn line(&self, under: Color, t: f32) -> Color {
        let t = if self.look.high_contrast { 0.7 } else { t };
        blend(under, self.text, t)
    }

    /// Around cards.
    pub fn card_border(&self) -> Color {
        self.line(self.window, 0.1)
    }

    /// Around buttons, fields and other controls.
    pub fn control_border(&self) -> Color {
        self.line(self.view, 0.34)
    }

    /// Around lists.
    pub fn frame_border(&self) -> Color {
        self.line(self.window, 0.205)
    }

    /// Around dialogs and popups.
    pub fn popup_border(&self) -> Color {
        self.line(self.window, 0.155)
    }

    /// Between rows of a card.
    pub fn separator(&self) -> Color {
        self.line(self.view, 0.105)
    }

    /// Under a header.
    pub fn header_line(&self) -> Color {
        self.line(self.header, 0.15)
    }

    /// Around the control with the focus.
    pub fn focus_border(&self) -> Color {
        blend(self.highlight, self.view, 0.15)
    }

    /// Behind a message in `color`.
    pub fn message_fill(&self, color: Color) -> Color {
        blend(self.view, color, 0.2)
    }

    fn sized(&self, scale: f32, line: f32) -> TextStyle {
        let zoom = self.look.text_scale;
        // Qt rounds the size of its fonts to whole pixels.
        TextStyle::new((BODY * scale * zoom).round(), 400.0).lh(line * zoom)
    }

    /// The general font.
    pub fn body(&self) -> TextStyle {
        self.sized(1.0, 18.0)
    }

    /// The general font in bold.
    pub fn bold(&self) -> TextStyle {
        TextStyle {
            weight: 700.0,
            ..self.body()
        }
    }

    /// A `Kirigami.Heading` of the primary type.
    pub fn primary(&self, level: u8) -> TextStyle {
        TextStyle {
            weight: 600.0,
            ..self.heading(level)
        }
    }

    /// The fixed-width font.
    pub fn mono(&self) -> TextStyle {
        self.sized(1.0, 16.0).mono()
    }

    /// `Kirigami.Heading` of `level` 1 to 5.
    pub fn heading(&self, level: u8) -> TextStyle {
        match level {
            1 => self.sized(1.35, 25.0),
            2 => self.sized(1.2, 22.0),
            3 => self.sized(1.15, 21.0),
            4 => self.sized(1.1, 20.0),
            _ => self.body(),
        }
    }
}

/// `t` of `over` on `under`, mixed as the screen shows them.
pub(crate) fn blend(under: Color, over: Color, t: f32) -> Color {
    let ([ar, ag, ab, _], [br, bg, bb, _]) = (under.premul_srgb(1.0), over.premul_srgb(1.0));
    let mix = |a: f32, b: f32| ((a + (b - a) * t).clamp(0.0, 1.0) * 255.0).round() as u8;
    Color::srgb_u8(mix(ar, br), mix(ag, bg), mix(ab, bb))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contrast(a: Color, b: Color) -> f32 {
        let (a, b) = (a.luminance() + 0.05, b.luminance() + 0.05);
        a.max(b) / a.min(b)
    }

    #[test]
    fn text_can_be_read_in_both_styles() {
        for dark in [false, true] {
            let look = SystemLook {
                dark,
                high_contrast: false,
                reduced_motion: false,
                text_scale: 1.0,
                accent: None,
            };
            let s = Style::of(&look);
            for under in [s.window, s.view, s.header, s.button] {
                assert!(contrast(s.text, under) > 7.0);
            }
            assert!(contrast(s.disabled_text, s.view) > 4.0);
        }
    }

    #[test]
    fn colours_blend_as_shown() {
        let mixed = blend(Color::WHITE, Color::BLACK, 0.2);
        assert_eq!(mixed, Color::srgb(0xcccccc));
    }
}
