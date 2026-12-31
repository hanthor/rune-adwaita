use std::path::PathBuf;

use rune::{Color, El, TextStyle, text};
use rune_desktop::SystemLook;

/// The interface and the monospace font of COSMIC.
pub const FAMILIES: (&str, &str) = ("Open Sans", "Noto Sans Mono");

/// COSMIC's icon theme, and where its icons are in it.
const ICONS: &str = "Cosmic";
const FOLDERS: &[&str] = &[
    "scalable/actions",
    "scalable/status",
    "scalable/devices",
    "scalable/places",
    "scalable/mimetypes",
    "scalable/emblems",
    "scalable/categories",
    "scalable/apps",
];

/// Whether COSMIC's own icon theme has `name`. Without it the icon of another theme is drawn,
/// which may not go with the rest.
pub fn has_icon(name: &str) -> bool {
    let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
    let home = var("XDG_DATA_HOME").map(PathBuf::from);
    let home = home.or_else(|| Some(PathBuf::from(var("HOME")?).join(".local/share")));
    let system = var("XDG_DATA_DIRS").unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    let mut places = home.into_iter().chain(std::env::split_paths(&system));
    places.any(|place| {
        let theme = place.join("icons").join(ICONS);
        FOLDERS
            .iter()
            .any(|folder| theme.join(folder).join(format!("{name}.svg")).is_file())
    })
}

/// Makes COSMIC's fonts available, whether or not they are installed, and finds its icons and
/// the emblems of Adwaita. Call it before the app runs.
pub fn init() {
    rune_desktop::icon::add_theme(ICONS, FOLDERS);
    rune_desktop::icon::add_theme("Adwaita", &["symbolic/emblems"]);
    for font in [
        include_bytes!("../fonts/OpenSans-Regular.ttf").as_slice(),
        include_bytes!("../fonts/OpenSans-Semibold.ttf"),
        include_bytes!("../fonts/OpenSans-Bold.ttf"),
        include_bytes!("../fonts/NotoSansMono-Regular.ttf"),
    ] {
        rune::text::add_static_font(font);
    }
}

/// The steps of `cosmic_theme::Spacing`.
pub mod space {
    /// 4 points.
    pub const XXXS: f32 = 4.0;
    /// 8 points.
    pub const XXS: f32 = 8.0;
    /// 12 points.
    pub const XS: f32 = 12.0;
    /// 16 points.
    pub const S: f32 = 16.0;
    /// 24 points.
    pub const M: f32 = 24.0;
    /// 32 points.
    pub const L: f32 = 32.0;
}

/// The corners of lists, cards and fields (`radius_s`).
pub const RADIUS: f32 = 8.0;

/// The colours and fonts of the COSMIC theme, for how the desktop looks now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    /// Whether the dark theme is on.
    pub dark: bool,
    /// How much larger text is than usual.
    pub text_scale: f32,
    /// The window.
    pub background: Color,
    /// Text and icons.
    pub fg: Color,
    /// The title of a focused window.
    pub title: Color,
    /// Lists and cards.
    pub component: Color,
    /// The chosen row of a list.
    pub selected: Color,
    /// Lines between things, and the window's edge.
    pub divider: Color,
    /// The accent, which the user may have chosen.
    pub accent: Color,
    /// Text on the accent.
    pub on_accent: Color,
    /// Good news.
    pub success: Color,
    /// Something to be careful with.
    pub warning: Color,
    /// Something that destroys, or that failed.
    pub destructive: Color,
    /// The palette's neutrals, from the window's side (0) to the text's (10).
    neutral: [Color; 11],
}

const NEUTRAL: [u32; 11] = [
    0x000000, 0x030303, 0x161616, 0x2E2E2E, 0x484848, 0x636363, 0x808080, 0x9E9E9E, 0xBEBEBE,
    0xDEDEDE, 0xFFFFFF,
];

impl Style {
    /// The theme for `look`.
    pub fn of(look: SystemLook) -> Self {
        let c = Color::srgb;
        let mut neutral = NEUTRAL.map(c);
        if look.dark {
            Self {
                dark: true,
                text_scale: look.text_scale,
                background: c(0x1B1B1B),
                fg: c(0xC0C0C0),
                title: c(0xE7E7E7),
                component: c(0x2E2E2E),
                selected: c(0x4A4A4A),
                divider: c(if look.high_contrast {
                    0x818181
                } else {
                    0x444444
                }),
                accent: look.accent.unwrap_or(c(0x63D0DF)),
                on_accent: c(0x030303),
                success: c(0x5EDB8C),
                warning: c(0xFFA37D),
                destructive: c(0xFFA09A),
                neutral,
            }
        } else {
            neutral.reverse();
            Self {
                dark: false,
                text_scale: look.text_scale,
                background: c(0xD7D7D7),
                fg: c(0x272727),
                title: c(0x121212),
                component: c(0xF5F5F5),
                selected: c(0xDEDEDE),
                divider: c(if look.high_contrast {
                    0x747474
                } else {
                    0xB0B0B0
                }),
                accent: look.accent.unwrap_or(c(0x00525A)),
                on_accent: c(0xFFFFFF),
                success: c(0x00572C),
                warning: c(0x792C00),
                destructive: c(0x890418),
                neutral,
            }
        }
    }

    /// Step `n` of the palette's neutrals: 0 is nearest to the window, 10 to the text.
    pub fn neutral(&self, n: usize) -> Color {
        self.neutral[n]
    }

    /// `color` with the pointer over it.
    pub fn hovered(&self, color: Color) -> Color {
        blend(color, Color::srgb(0x636363), 0.2)
    }

    /// `color` while it is pressed.
    pub fn pressed(&self, color: Color) -> Color {
        blend(color, self.neutral(2), 0.5)
    }

    /// The inside of fields and check boxes.
    pub(crate) fn hollow(&self) -> Color {
        Color::srgb(if self.dark { 0x272727 } else { 0xEBEBEB }).alpha(0.25)
    }

    fn font(&self, size: f32, line: f32, weight: f32) -> TextStyle {
        TextStyle::new(size * self.text_scale, weight).lh(line * self.text_scale)
    }

    /// The largest titles.
    pub fn title1(&self) -> TextStyle {
        self.font(35.0, 52.0, 600.0)
    }

    /// The title of a page.
    pub fn title2(&self) -> TextStyle {
        self.font(29.0, 43.0, 600.0)
    }

    /// The title of a section.
    pub fn heading(&self) -> TextStyle {
        self.font(14.0, 21.0, 700.0)
    }

    /// The title of a dialog.
    pub fn title3(&self) -> TextStyle {
        self.font(24.0, 36.0, 400.0)
    }

    /// Ordinary text.
    pub fn body(&self) -> TextStyle {
        self.font(14.0, 21.0, 400.0)
    }

    /// The label of a button.
    pub fn label(&self) -> TextStyle {
        self.font(14.0, 20.0, 400.0)
    }

    /// Small text.
    pub fn caption(&self) -> TextStyle {
        self.font(12.0, 17.0, 400.0)
    }

    /// Small text that stands out.
    pub fn caption_heading(&self) -> TextStyle {
        self.font(12.0, 17.0, 600.0)
    }

    /// Code, keys and logs.
    pub fn monotext(&self) -> TextStyle {
        self.font(14.0, 20.0, 400.0).mono()
    }

    /// `words` in one of the styles above, wrapped.
    pub fn text(&self, words: impl Into<String>, style: TextStyle) -> El {
        text(words.into()).font(style).color(self.fg).wrap()
    }
}

/// `part` of the way from one colour to another, as cosmic-theme mixes them.
pub(crate) fn blend(from: Color, to: Color, part: f32) -> Color {
    let encode = |c: f32| {
        if c <= 0.003_130_8 {
            c * 12.92
        } else {
            1.055 * c.powf(1.0 / 2.4) - 0.055
        }
    };
    let mix = |a: f32, b: f32| {
        let c = encode(a) * (1.0 - part) + encode(b) * part;
        (c * 255.0).round().clamp(0.0, 255.0) as u8
    };
    Color::srgb_u8(mix(from.r, to.r), mix(from.g, to.g), mix(from.b, to.b))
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

    /// The figures of cosmic-theme's compiled defaults.
    #[test]
    fn accent_states_are_those_of_cosmic_theme() {
        let near = |a: Color, b: u32| {
            let b = Color::srgb(b);
            [(a.r, b.r), (a.g, b.g), (a.b, b.b)]
                .iter()
                .all(|(a, b)| (a - b).abs() < 0.006)
        };
        for (dark, base, hover, press) in [
            (true, 0x63D0DF, 0x63BAC6, 0x3C737A),
            (false, 0x00525A, 0x14555C, 0x5F888C),
        ] {
            let s = Style::of(look(dark));
            assert!(near(s.accent, base));
            assert!(near(s.hovered(s.accent), hover), "{hover:x}");
            assert!(near(s.pressed(s.accent), press), "{press:x}");
        }
        let s = Style::of(look(true));
        assert!(near(s.hovered(s.destructive), 0xE0948F));
    }

    #[test]
    fn the_users_accent_and_text_size_count() {
        let accent = Some(Color::srgb(0xFF0000));
        let s = Style::of(SystemLook {
            accent,
            text_scale: 1.5,
            ..look(false)
        });
        assert_eq!(Some(s.accent), accent);
        assert_eq!(s.body().size, 21.0);
    }
}
