//! Colours, type and metrics, from elementary's stylesheet 8.2 (`src/gtk-4.0`) and Granite 7.9
//! (`lib/Styles`).

use rune::{Color, El, OpticalSize, Shadow, TextStyle};
use rune_desktop::SystemLook;

/// 9 pt at 96 dpi, the interface font of elementary OS and the stylesheet's `rem`.
const REM: f32 = 12.0;

/// How high the header bar is (`.default-decoration`).
pub const HEADER_HEIGHT: f32 = 26.0;
/// `$window_radius`.
pub(crate) const WINDOW_RADIUS: f32 = 6.0;
/// The corners of buttons and entries.
pub(crate) const CONTROL_RADIUS: f32 = 3.0;

/// The resolved look for one frame.
#[derive(Clone, Copy, Debug)]
pub struct Style {
    /// What the system asks for.
    pub look: SystemLook,
    /// Behind the window's content.
    pub background: Color,
    /// Behind lists, texts and entries.
    pub view: Color,
    /// Behind buttons.
    pub control: Color,
    /// The header bar, at its bottom.
    pub titlebar: Color,
    /// Text.
    pub fg: Color,
    /// Lines around controls.
    pub border: Color,
    /// Lines around windows and popovers.
    pub toplevel_border: Color,
    /// The accent colour.
    pub accent: Color,
    /// Behind what is selected, and the suggested action.
    pub selected_bg: Color,
    /// Text on [`selected_bg`](Self::selected_bg).
    pub selected_fg: Color,
    /// The destructive action.
    pub destructive: Color,
    /// Text about something wrong.
    pub error: Color,
    /// Symbolic warning icons.
    pub warning: Color,
    /// Light falling on edges.
    highlight: Color,
}

impl Style {
    /// The look the system asks for.
    pub fn new(look: SystemLook) -> Self {
        let hex = Color::srgb;
        let blueberry = blend(hex(0x64baff), hex(0x3689e6), 0.25);
        let accent = look.accent.unwrap_or(blueberry);
        let (white, black) = (Color::WHITE, Color::BLACK);
        let strong = look.high_contrast;
        if look.dark {
            Style {
                look,
                background: hex(0x333333),
                view: blend(hex(0x333333), hex(0x4d4d4d), 0.25),
                control: blend(hex(0x333333), hex(0x4d4d4d), 0.5),
                titlebar: blend(hex(0x1a1a1a), hex(0x333333), 0.65),
                fg: white,
                border: if strong {
                    white.alpha(0.6)
                } else {
                    black.alpha(0.3)
                },
                toplevel_border: black.alpha(0.75),
                accent,
                selected_bg: shade(accent, 0.85).alpha(0.5),
                selected_fg: blend(shade(accent, 1.1), white, 0.75),
                destructive: hex(0xc6262e),
                error: hex(0xed5353),
                warning: hex(0xf9c440),
                highlight: white.alpha(0.2),
            }
        } else {
            Style {
                look,
                background: hex(0xfafafa),
                view: white,
                control: hex(0xfafafa),
                titlebar: blend(hex(0xd4d4d4), hex(0xfafafa), 0.3),
                fg: hex(0x333333),
                border: black.alpha(if strong { 0.6 } else { 0.2 }),
                toplevel_border: black.alpha(0.2),
                accent,
                selected_bg: accent.alpha(0.25),
                selected_fg: shade(accent, 0.5),
                destructive: hex(0xc6262e),
                error: hex(0xc6262e),
                warning: blend(hex(0xf9c440), hex(0xd48e15), 0.5),
                highlight: white,
            }
        }
    }

    /// `rgba($fg-color, amount)`.
    pub fn tint(&self, amount: f32) -> Color {
        self.fg.alpha(self.fg.a * amount)
    }

    /// `.dim-label`.
    pub fn dim(&self) -> Color {
        self.tint(if self.look.high_contrast { 1.0 } else { 0.75 })
    }

    /// Text of what can't be used.
    pub fn insensitive(&self) -> Color {
        blend(self.fg, self.background, 0.5)
    }

    /// The outline around what has the keyboard's focus.
    pub fn focus(&self) -> Color {
        self.accent
            .alpha(if self.look.high_contrast { 0.8 } else { 0.3 })
    }

    pub(crate) fn light(&self, part: f32) -> Color {
        self.highlight.alpha(self.highlight.a * part)
    }

    fn type_(&self, size: f32, weight: f32, line: f32) -> TextStyle {
        let size = size * self.look.text_scale;
        TextStyle {
            line_height: (line * self.look.text_scale).round(),
            // Pango sets a font's size axis in points.
            optical_size: OpticalSize::Fixed(size * 0.75),
            ..TextStyle::new(size, weight)
        }
    }

    /// Ordinary text.
    pub fn body(&self) -> TextStyle {
        self.type_(REM, 400.0, 15.0)
    }

    /// Text of a push button.
    pub fn button(&self) -> TextStyle {
        self.type_(REM, 500.0, 15.0)
    }

    /// Bold text, such as the window's title.
    pub fn bold(&self) -> TextStyle {
        self.type_(REM, 700.0, 15.0)
    }

    /// Code and logs.
    pub fn mono(&self) -> TextStyle {
        self.type_(REM, 400.0, 15.0).mono()
    }

    /// What a page says under its title.
    pub fn large(&self) -> TextStyle {
        self.type_(1.2 * REM, 400.0, 19.0)
    }

    /// Pango's `<small>`.
    pub fn small(&self) -> TextStyle {
        self.type_(REM / 1.2, 400.0, 13.0)
    }

    /// The title of a page (`header.title-2`).
    pub fn title_2(&self) -> TextStyle {
        self.type_(24.0, 600.0, 30.0)
            .tracking(-0.05 * REM * self.look.text_scale)
    }

    /// The title of a placeholder (`.title-1`).
    pub fn title_1(&self) -> TextStyle {
        self.type_(32.0, 700.0, 39.0)
            .tracking(-0.035 * 32.0 * self.look.text_scale)
    }

    /// What a placeholder says under its title.
    pub(crate) fn description(&self) -> TextStyle {
        self.type_(1.3 * REM, 400.0, 20.0)
            .tracking(-0.05 * 1.3 * REM * self.look.text_scale)
    }

    /// The question of a dialog (`.title` in a message dialog).
    pub(crate) fn primary(&self) -> TextStyle {
        self.type_(1.22 * REM, 500.0, 18.0)
    }

    /// Lines of light on the edges of something raised (`outset-highlight`).
    pub(crate) fn raised(&self, e: El) -> El {
        e.box_shadow(inset(0.0, -1.0, self.light(0.2)))
            .box_shadow(inset(0.0, 1.0, self.light(0.3)))
            .box_shadow(inset(1.0, 0.0, self.light(0.07)))
            .box_shadow(inset(-1.0, 0.0, self.light(0.07)))
    }

    /// The shade under a button.
    pub(crate) fn lifted(&self, e: El) -> El {
        let ink = |a| Color::BLACK.alpha(if self.look.dark { 2.0 * a } else { a });
        e.box_shadow(shadow(1.0, 1.0, 0.0, ink(0.07)))
            .box_shadow(shadow(1.0, 2.0, 0.0, ink(0.08)))
    }

    /// The shade under a check mark or a progress bar.
    pub(crate) fn lifted_little(&self, e: El) -> El {
        e.box_shadow(shadow(1.0, 1.0, 0.0, Color::BLACK.alpha(0.05)))
    }

    /// The shade inside something sunken (`inset-shadow`).
    pub(crate) fn sunken(&self, e: El) -> El {
        let ink = Color::BLACK.alpha(0.05);
        e.box_shadow(Shadow {
            blur: 1.0,
            ..inset(0.0, 1.0, ink)
        })
        .box_shadow(Shadow {
            blur: 1.0,
            spread: 1.0,
            ..inset(0.0, 0.0, ink)
        })
        .box_shadow(shadow(1.0, 0.0, 0.0, self.light(0.3)))
    }

    /// The light that falls on a control from above.
    pub(crate) fn lit(&self, e: El) -> El {
        e.linear_gradient(
            std::f32::consts::PI,
            [(0.0, self.light(0.2)), (1.0, self.light(0.0))],
        )
    }

    /// Puts `content` on a surface of its own (`.card`), cut off at its round corners.
    pub fn card(&self, content: El) -> El {
        let inside = rune::col()
            .w_full()
            .min_h(0.0)
            .grow(1.0)
            .shrink()
            .clip_rounded(WINDOW_RADIUS - 1.0);
        let e = rune::col().w_full().min_h(0.0).px(1.0).py(1.0);
        let e = e.radius(WINDOW_RADIUS).fill(self.view);
        self.lifted(e.border(1.0, self.border))
            .child(inside.child(content))
    }

    /// A popover's surface.
    pub(crate) fn popover(&self, e: El) -> El {
        self.raised(
            e.radius(WINDOW_RADIUS)
                .fill(self.view)
                .box_shadow(shadow(0.0, 0.0, 1.0, self.toplevel_border))
                .box_shadow(shadow(3.0, 4.0, 0.0, Color::BLACK.alpha(0.15)))
                .box_shadow(shadow(3.0, 3.0, -3.0, Color::BLACK.alpha(0.35))),
        )
    }

    /// A dialog's surface.
    pub(crate) fn dialog(&self, e: El) -> El {
        self.raised(
            e.radius(WINDOW_RADIUS)
                .fill(self.background)
                .box_shadow(shadow(0.0, 0.0, 1.0, self.toplevel_border))
                .box_shadow(shadow(3.0, 8.0, 2.0, Color::BLACK.alpha(0.1)))
                .box_shadow(shadow(5.0, 5.0, -3.0, Color::BLACK.alpha(0.4)))
                .box_shadow(shadow(8.0, 5.0, 1.0, Color::BLACK.alpha(0.1))),
        )
    }
}

pub(crate) fn shadow(y: f32, blur: f32, spread: f32, color: Color) -> Shadow {
    Shadow {
        x: 0.0,
        y,
        blur,
        spread,
        color,
        inset: false,
    }
}

fn inset(x: f32, y: f32, color: Color) -> Shadow {
    Shadow {
        x,
        inset: true,
        ..shadow(y, 0.0, 0.0, color)
    }
}

/// Sass's and GTK's `mix`: part of the way between two opaque colours.
pub(crate) fn blend(from: Color, to: Color, part: f32) -> Color {
    let [a, b] = [from, to].map(encoded);
    let mix = |i: usize| ((a[i] * (1.0 - part) + b[i] * part) * 255.0).round() as u8;
    Color::srgb_u8(mix(0), mix(1), mix(2))
}

/// GTK's `shade`: scales how light and how colourful `c` is.
fn shade(c: Color, factor: f32) -> Color {
    let [r, g, b] = encoded(c);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let (light, span) = ((max + min) / 2.0, max - min);
    let colourful = match span {
        0.0 => 0.0,
        _ if light <= 0.5 => span / (max + min),
        _ => span / (2.0 - max - min),
    };
    let light2 = (light * factor).clamp(0.0, 1.0);
    let colourful2 = (colourful * factor).clamp(0.0, 1.0);
    let span2 = colourful2 * (1.0 - (2.0 * light2 - 1.0).abs());
    // The hue stays, so every channel keeps its place between the least and the most.
    let place = |v: f32| match span {
        0.0 => light2,
        _ => light2 + ((v - light) / span) * span2,
    };
    let byte = |v: f32| (place(v) * 255.0).round().clamp(0.0, 255.0) as u8;
    Color::srgb_u8(byte(r), byte(g), byte(b))
}

fn encoded(c: Color) -> [f32; 3] {
    [c.r, c.g, c.b].map(|c| {
        if c <= 0.003_130_8 {
            c * 12.92
        } else {
            1.055 * c.powf(1.0 / 2.4) - 0.055
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) const LOOK: SystemLook = SystemLook {
        dark: false,
        high_contrast: false,
        reduced_motion: false,
        text_scale: 1.0,
        accent: None,
    };

    #[test]
    fn colours_are_those_gtk_draws() {
        let s = Style::new(LOOK);
        // Read off a window that GTK drew with the stylesheet.
        assert_eq!(s.accent, Color::srgb(0x59aef9));
        assert_eq!(s.titlebar, Color::srgb(0xdfdfdf));
        assert_eq!(s.insensitive(), Color::srgb(0x979797));
    }

    #[test]
    fn shading_keeps_greys_grey() {
        assert_eq!(shade(Color::srgb(0x808080), 0.5), Color::srgb(0x404040));
        assert_eq!(shade(Color::srgb(0x59aef9), 1.0), Color::srgb(0x59aef9));
    }

    #[test]
    fn the_system_changes_the_look() {
        let dark = Style::new(SystemLook { dark: true, ..LOOK });
        assert_eq!(dark.fg, Color::WHITE);
        let pink = Color::srgb(0xde3e80);
        let accent = Some(pink);
        assert_eq!(Style::new(SystemLook { accent, ..LOOK }).accent, pink);
        let text_scale = 2.0;
        let large = Style::new(SystemLook { text_scale, ..LOOK });
        assert_eq!((large.body().size, large.body().line_height), (24.0, 30.0));
    }
}
