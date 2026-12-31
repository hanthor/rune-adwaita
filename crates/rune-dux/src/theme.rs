//! Colours, type and metrics: `Style.qml` and `Theme.qml` of DMS.

use rune::{Color, Family, TextStyle};
use rune_desktop::SystemLook;

/// The interface fonts of DMS, for [`rune_desktop::Application::families`].
pub const FONTS: &str = "\"Google Sans Flex\", Inter, sans-serif";
/// Its fonts for code.
pub const CODE_FONTS: &str = "\"Fira Code\", \"JetBrains Mono\", ui-monospace";

/// The gap between the two lines of a list item.
pub const SPACE_XXS: f32 = 2.0;
/// The gap between a title and what it names.
pub const SPACE_XS: f32 = 4.0;
/// The gap between related things.
pub const SPACE_S: f32 = 8.0;
/// The padding of a card, and the gap between cards.
pub const SPACE_M: f32 = 12.0;
/// The gap between unrelated things.
pub const SPACE_L: f32 = 16.0;
/// The margin of a window.
pub const SPACE_XL: f32 = 24.0;

/// Text fields and key caps.
pub const RADIUS_XS: f32 = 4.0;
/// A button while it is pressed.
pub const RADIUS_S: f32 = 8.0;
/// Cards.
pub const RADIUS_M: f32 = 12.0;
/// The ends of a grouped list.
pub const RADIUS_L: f32 = 16.0;

/// Dialogs, and what stands by itself.
pub const RADIUS_XL: f32 = 28.0;

/// An ordinary button.
pub const BUTTON_S: f32 = 40.0;
/// The one action of a page.
pub const BUTTON_M: f32 = 56.0;
/// A list item.
pub const LIST_ITEM: f32 = 56.0;
/// A text field.
pub const FIELD: f32 = 42.0;
/// Between the items of a group.
pub const LIST_GAP: f32 = 2.0;

/// How much of the content's colour is over something the pointer is on.
const HOVER: f32 = 0.08;
/// The same while it is pressed.
const PRESSED: f32 = 0.10;

/// The colours for one frame, by their Material 3 roles.
#[derive(Clone, Copy, Debug, PartialEq)]
#[allow(missing_docs)]
pub struct Theme {
    pub look: SystemLook,
    pub surface: Color,
    pub surface_low: Color,
    pub surface_container: Color,
    pub surface_high: Color,
    pub surface_highest: Color,
    pub text: Color,
    pub text_variant: Color,
    pub outline: Color,
    pub outline_variant: Color,
    pub primary: Color,
    pub on_primary: Color,
    pub primary_container: Color,
    pub on_primary_container: Color,
    pub secondary_container: Color,
    pub on_secondary_container: Color,
    pub error: Color,
    pub on_error: Color,
    pub warning: Color,
    pub success: Color,
}

impl Theme {
    /// The stock theme, dark or light. The accent of the system, where it has one, replaces the
    /// primary colour.
    pub fn new(look: SystemLook) -> Self {
        let pick = |light: u32, dark: u32| Color::srgb(if look.dark { dark } else { light });
        let mut theme = Self {
            look,
            surface: pick(0xfef7ff, 0x141218),
            surface_low: pick(0xf7f2fa, 0x1d1b20),
            surface_container: pick(0xf3edf7, 0x211f24),
            surface_high: pick(0xece6f0, 0x2b292f),
            surface_highest: pick(0xe6e0e9, 0x36343b),
            text: pick(0x1d1b20, 0xe6e0e9),
            text_variant: pick(0x49454f, 0xcac4cf),
            outline: pick(0x79747e, 0x948f99),
            outline_variant: pick(0xcac4d0, 0x49454f),
            primary: pick(0x6750a4, 0xd0bcff),
            on_primary: pick(0xffffff, 0x381e72),
            primary_container: pick(0xeaddff, 0x4f378b),
            on_primary_container: pick(0x21005d, 0xeaddff),
            secondary_container: pick(0xe8def8, 0x4a4458),
            on_secondary_container: pick(0x1d192b, 0xe8def8),
            error: pick(0xb3261e, 0xf2b8b5),
            on_error: pick(0xffffff, 0x601410),
            warning: pick(0x8a5000, 0xff9800),
            success: pick(0x2e7d32, 0x4caf50),
        };
        if look.high_contrast {
            theme.text_variant = theme.text;
            theme.outline_variant = theme.outline;
        }
        if let Some(accent) = look.accent {
            theme.primary = accent;
            theme.on_primary = if accent.luminance() > 0.4 {
                Color::BLACK
            } else {
                Color::WHITE
            };
            theme.primary_container = theme.surface.mix(accent, 0.35);
            theme.on_primary_container = theme.text;
            theme.secondary_container = theme.surface.mix(accent, 0.2);
            theme.on_secondary_container = theme.text;
        }
        theme
    }

    fn font(&self, size: f32, line: f32, weight: f32) -> TextStyle {
        let scale = self.look.text_scale;
        TextStyle::new(size * scale, weight).lh(line * scale)
    }

    /// Ordinary text.
    pub fn body(&self) -> TextStyle {
        self.font(14.0, 17.0, 400.0)
    }

    /// The labels of buttons, items and cards.
    pub fn label(&self) -> TextStyle {
        self.font(14.0, 17.0, 500.0)
    }

    /// Notes and the second lines of items.
    pub fn small(&self) -> TextStyle {
        self.font(12.0, 14.0, 400.0)
    }

    /// The line under a headline.
    pub fn large(&self) -> TextStyle {
        self.font(16.0, 19.0, 400.0)
    }

    /// The title of a page.
    pub fn title(&self) -> TextStyle {
        self.font(20.0, 24.0, 500.0)
    }

    /// The title of a page that greets or ends.
    pub fn headline(&self) -> TextStyle {
        self.font(28.0, 33.0, 500.0)
    }

    /// `style` in the font for code.
    pub fn mono(&self, style: TextStyle) -> TextStyle {
        style.family(Family::Mono)
    }

    /// `points` grown with the user's text size.
    pub fn sp(&self, points: f32) -> f32 {
        points * self.look.text_scale
    }

    /// The colour of something that can't be used.
    pub fn disabled_text(&self) -> Color {
        self.text.alpha(0.38)
    }

    /// Behind something that can't be used.
    pub fn disabled_fill(&self) -> Color {
        self.text.alpha(0.12)
    }

    /// `fill` under the pointer, and pressed, when what is on it is `content`.
    pub(crate) fn states(&self, fill: Color, content: Color) -> (Color, Color) {
        (blend(fill, content, HOVER), blend(fill, content, PRESSED))
    }
}

/// Added on both sides of a word in a box: Qt rounds the width of words up.
pub(crate) const ROUNDED: f32 = 0.25;

/// Part of the way from one opaque colour to another, in sRGB as Qt does it.
pub(crate) fn blend(from: Color, to: Color, part: f32) -> Color {
    use rune::Color as C;
    let [a, b] = [from, to].map(|c| c.premul_srgb(1.0));
    let mix = |i: usize| ((a[i] + (b[i] - a[i]) * part) * 255.0).round() as u8;
    C::srgb_u8(mix(0), mix(1), mix(2))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(dark: bool) -> SystemLook {
        SystemLook {
            dark,
            high_contrast: false,
            reduced_motion: false,
            text_scale: 1.0,
            accent: None,
        }
    }

    /// WCAG's contrast ratio.
    fn contrast(a: Color, b: Color) -> f32 {
        let (a, b) = (a.luminance() + 0.05, b.luminance() + 0.05);
        a.max(b) / a.min(b)
    }

    #[test]
    fn text_can_be_read_on_what_it_is_on() {
        for dark in [false, true] {
            let t = Theme::new(look(dark));
            for (text, fill) in [
                (t.text, t.surface),
                (t.text, t.surface_high),
                (t.text_variant, t.surface_high),
                (t.on_primary, t.primary),
                (t.on_primary_container, t.primary_container),
                (t.on_secondary_container, t.secondary_container),
                (t.on_error, t.error),
                (t.primary, t.surface_high),
                (t.warning, t.surface),
                (t.error, t.surface_high),
            ] {
                let contrast = contrast(text, fill);
                assert!(
                    contrast >= 4.5,
                    "{} on {}: {contrast}",
                    text.hex(),
                    fill.hex()
                );
            }
        }
    }

    #[test]
    fn states_are_between_the_fill_and_its_content() {
        let mixed = blend(Color::srgb(0x000000), Color::srgb(0xffffff), 0.4);
        assert_eq!(mixed, Color::srgb(0x666666));
    }

    #[test]
    fn the_accent_of_the_system_is_the_primary_colour() {
        let accent = Some(Color::srgb(0x3584e4));
        let t = Theme::new(SystemLook {
            accent,
            ..look(true)
        });
        assert_eq!(Some(t.primary), accent);
        assert!(contrast(t.on_primary, t.primary) >= 3.0);
    }
}
