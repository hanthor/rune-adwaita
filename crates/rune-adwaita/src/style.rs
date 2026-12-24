//! Colours, type and metrics, from libadwaita 1.10's stylesheet
//! (`src/stylesheet/_colors.scss`, `_common.scss` and `widgets/`).

use crate::widgets::LabelStyle;
use rune::{Color, Cx, El, Shadow, TextStyle};

/// GNOME's interface font is 11 pt, which is 14⅔ px at 96 dpi.
const BASE: f32 = 11.0 * 96.0 / 72.0;

/// `$button_radius`.
pub const BUTTON_RADIUS: f32 = 9.0;
/// `$card_radius`.
pub const CARD_RADIUS: f32 = 12.0;
/// `$menu_radius`.
pub const MENU_RADIUS: f32 = 9.0;
/// `$popover_radius`.
pub const POPOVER_RADIUS: f32 = MENU_RADIUS + 6.0;
/// `$alert_radius`.
pub const ALERT_RADIUS: f32 = 18.0;
/// A flat header bar: 46 px.
pub const HEADER_HEIGHT: f32 = 46.0;
/// The width preference groups are clamped to (`AdwPreferencesPage`).
pub const PAGE_CLAMP: f32 = 600.0;
/// The width of a page inside a pane this wide, easing towards [`PAGE_CLAMP`] as `AdwClamp` does.
pub fn clamped(pane: f32) -> f32 {
    const TIGHTEN: f32 = 400.0;
    let span = 3.0 * (PAGE_CLAMP - TIGHTEN);
    let progress = ((pane - TIGHTEN) / span).clamp(0.0, 1.0);
    let eased = 1.0 - (1.0 - progress).powi(3);
    if pane <= TIGHTEN {
        pane
    } else {
        // GTK's sizes are whole numbers.
        (TIGHTEN + (PAGE_CLAMP - TIGHTEN) * eased).floor()
    }
}

/// Below this width a split view shows one pane at a time, as GNOME Settings does.
pub const COLLAPSE_WIDTH: f32 = 550.0;

/// Part of the way from one opaque colour to another, as `color-mix(in srgb, …)` does it.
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

/// The system accent colours (`AdwAccentColor`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[allow(missing_docs)]
pub enum Accent {
    #[default]
    Blue,
    Teal,
    Green,
    Yellow,
    Orange,
    Red,
    Pink,
    Purple,
    Slate,
}

impl Accent {
    /// Every accent, in the order GNOME Settings shows them.
    pub const ALL: [Accent; 9] = [
        Accent::Blue,
        Accent::Teal,
        Accent::Green,
        Accent::Yellow,
        Accent::Orange,
        Accent::Red,
        Accent::Pink,
        Accent::Purple,
        Accent::Slate,
    ];

    /// The background colour, the same in light and dark.
    pub fn color(self) -> Color {
        Color::srgb(match self {
            Accent::Blue => 0x3584e4,
            Accent::Teal => 0x2190a4,
            Accent::Green => 0x3a944a,
            Accent::Yellow => 0xc88800,
            Accent::Orange => 0xed5b00,
            Accent::Red => 0xe62d42,
            Accent::Pink => 0xd56199,
            Accent::Purple => 0x9141ac,
            Accent::Slate => 0x6f8396,
        })
    }

    /// The nick `org.gnome.desktop.interface accent-color` stores.
    pub fn nick(self) -> &'static str {
        match self {
            Accent::Blue => "blue",
            Accent::Teal => "teal",
            Accent::Green => "green",
            Accent::Yellow => "yellow",
            Accent::Orange => "orange",
            Accent::Red => "red",
            Accent::Pink => "pink",
            Accent::Purple => "purple",
            Accent::Slate => "slate",
        }
    }

    /// The accent stored as `nick`.
    pub fn from_nick(nick: &str) -> Option<Accent> {
        Self::ALL.into_iter().find(|a| a.nick() == nick)
    }

    /// The name people see.
    pub fn name(self) -> &'static str {
        match self {
            Accent::Blue => "Blue",
            Accent::Teal => "Teal",
            Accent::Green => "Green",
            Accent::Yellow => "Yellow",
            Accent::Orange => "Orange",
            Accent::Red => "Red",
            Accent::Pink => "Pink",
            Accent::Purple => "Purple",
            Accent::Slate => "Slate",
        }
    }
}

/// Which window buttons to draw, and on which side
/// (`org.gnome.desktop.wm.preferences button-layout`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ButtonLayout {
    /// Draw a minimize button.
    pub minimize: bool,
    /// Draw a maximize button.
    pub maximize: bool,
    /// Draw a close button.
    pub close: bool,
    /// Put them at the start of the header bar.
    pub at_start: bool,
}

impl Default for ButtonLayout {
    fn default() -> Self {
        Self {
            minimize: false,
            maximize: false,
            close: true,
            at_start: false,
        }
    }
}

impl ButtonLayout {
    /// Reads GNOME's `start:end` syntax, e.g. `appmenu:minimize,maximize,close`.
    pub fn parse(layout: &str) -> Self {
        let (start, end) = layout.split_once(':').unwrap_or((layout, ""));
        let has = |side: &str, name: &str| side.split(',').any(|b| b.trim() == name);
        let any = |name| has(start, name) || has(end, name);
        Self {
            minimize: any("minimize"),
            maximize: any("maximize"),
            close: any("close"),
            at_start: has(start, "close"),
        }
    }
}

/// What the user asked of every app. Starts as the system reports it; an app can change it in
/// [`crate::App::preferences`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Preferences {
    /// Dark style.
    pub dark: bool,
    /// More contrast.
    pub high_contrast: bool,
    /// The accent's background colour.
    pub accent: Color,
    /// Text size, 1 being the default.
    pub text_scale: f32,
    /// Less motion.
    pub reduced_motion: bool,
    /// The window buttons.
    pub buttons: ButtonLayout,
}

impl Preferences {
    /// What the system reports.
    pub fn system<S>(cx: &Cx<S>) -> Self {
        // Rune answers with macOS's blue when the desktop has no accent.
        let accent = cx.accent();
        let unset = rune::SystemAccent::DEFAULT.accent(cx.system_dark()) == accent;
        Self {
            dark: cx.system_dark(),
            high_contrast: cx.system_increased_contrast(),
            accent: if unset { Accent::Blue.color() } else { accent },
            text_scale: cx.system_text_scale().clamp(0.5, 3.0),
            reduced_motion: cx.system_reduced_motion(),
            buttons: ButtonLayout::default(),
        }
    }
}

/// The resolved look for one frame.
#[derive(Clone, Copy, Debug)]
#[allow(missing_docs)]
pub struct Style {
    pub prefs: Preferences,
    /// How bold ordinary text is.
    pub(crate) weight: f32,
    pub window_bg: Color,
    pub fg: Color,
    pub sidebar_bg: Color,
    pub sidebar_border: Color,
    pub card_bg: Color,
    pub card_shade: Color,
    pub dialog_bg: Color,
    pub popover_bg: Color,
    /// Suggested actions, switches and sliders.
    pub accent_bg: Color,
    pub accent_fg: Color,
    /// Accent-coloured text, readable on the window background.
    pub accent: Color,
    pub destructive: Color,
    pub warning: Color,
    pub success: Color,
    pub active_toggle_bg: Color,
    pub toast_bg: Color,
}

impl Style {
    /// The look `prefs` ask for.
    pub fn new(prefs: Preferences) -> Self {
        let ink = |a: f32| Color::srgb(0x000006).alpha(a);
        let white = Color::WHITE;
        let d = prefs.dark;
        let pick = |light: u32, dark: u32| Color::srgb(if d { dark } else { light });
        Style {
            prefs,
            weight: 400.0,
            window_bg: pick(0xfafafb, 0x222226),
            fg: if d { white } else { ink(0.8) },
            sidebar_bg: pick(0xebebed, 0x2e2e32),
            sidebar_border: ink(if d { 0.36 } else { 0.07 }),
            card_bg: if d { white.alpha(0.08) } else { white },
            card_shade: ink(if d { 0.36 } else { 0.07 }),
            dialog_bg: pick(0xfafafb, 0x36363a),
            popover_bg: pick(0xffffff, 0x36363a),
            accent_bg: prefs.accent,
            accent_fg: white,
            accent: standalone(prefs.accent, d),
            destructive: standalone(pick(0xe01b24, 0xc01c28), d),
            warning: standalone(pick(0xe5a50a, 0xcd9309), d),
            success: standalone(pick(0x2ec27e, 0x26a269), d),
            active_toggle_bg: if d { white.alpha(0.2) } else { white },
            toast_bg: Color::srgb(0x505053),
        }
    }

    /// `color-mix(in srgb, currentColor N%, transparent)`.
    pub fn tint(&self, amount: f32) -> Color {
        self.fg.alpha(self.fg.a * amount)
    }

    /// Behind a banner.
    pub fn banner_bg(&self) -> Color {
        blend(self.window_bg, Color::srgb(0x7d7d83), 0.3)
    }

    /// `--view-bg-color`.
    pub fn view_bg(&self) -> Color {
        Color::srgb(if self.prefs.dark { 0x1d1d20 } else { 0xffffff })
    }

    /// `.dimmed`.
    pub fn dimmed(&self) -> Color {
        self.tint(if self.prefs.high_contrast { 0.9 } else { 0.55 })
    }

    /// `--border-color`.
    pub fn border(&self) -> Color {
        self.tint(if self.prefs.high_contrast { 0.5 } else { 0.15 })
    }

    /// What dims a window under a dialog.
    pub(crate) fn scrim(&self) -> Color {
        Color::srgb(0x000006).alpha(if self.prefs.dark { 0.5 } else { 0.14 })
    }

    /// Lines between rows.
    pub fn separator(&self) -> Color {
        if self.prefs.high_contrast {
            self.border()
        } else {
            self.card_shade
        }
    }

    /// Shows the focus of the field `key` around `e`, the frame it is in.
    pub(crate) fn field_ring(&self, e: El, key: &str) -> El {
        e.focus_ring_for(key, 2.0, -2.0, self.focus())
            .focus_ring_always()
    }

    /// Focus outline.
    pub fn focus(&self) -> Color {
        self.accent
            .alpha(if self.prefs.high_contrast { 0.8 } else { 0.5 })
    }

    /// The fill of a switch, slider or progress trough.
    pub fn trough(&self) -> Color {
        self.tint(if self.prefs.high_contrast { 0.3 } else { 0.15 })
    }

    /// `points` grown with the user's text size.
    pub fn sp(&self, points: f32) -> f32 {
        points * self.prefs.text_scale
    }

    fn type_(&self, scale: f32, weight: f32, line: f32) -> TextStyle {
        let size = BASE * scale * self.prefs.text_scale;
        TextStyle {
            line_height: (size * line).round(),
            // Pango leaves the font's own size axis alone.
            // Pango sets a font's size axis in points, 72 to the inch rather than 96.
            optical_size: rune::OpticalSize::Fixed(size * 0.75),
            ..TextStyle::new(size, weight)
        }
    }

    /// Ordinary text.
    pub fn body(&self) -> TextStyle {
        self.type_(1.0, self.weight, 1.22)
    }
    /// Longer texts, such as descriptions, with more room between the lines (`.body`).
    pub fn paragraph(&self) -> TextStyle {
        let body = self.body();
        TextStyle {
            line_height: body.size * 1.4,
            ..body
        }
    }
    /// Group titles, button labels and window titles.
    pub fn heading(&self) -> TextStyle {
        self.type_(1.0, 700.0, 1.22)
    }
    /// Row subtitles (`font-size: smaller`).
    pub fn smaller(&self) -> TextStyle {
        self.type_(1.0 / 1.2, 400.0, 1.25)
    }
    /// `.title-1`.
    pub fn title_1(&self) -> TextStyle {
        self.type_(1.81, 800.0, 1.22)
    }
    /// `.title-2`.
    pub fn title_2(&self) -> TextStyle {
        self.type_(1.36, 800.0, 1.22)
    }
    /// Numbers that line up.
    pub fn numeric(&self) -> TextStyle {
        TextStyle {
            features: "'tnum' 1",
            ..self.body()
        }
    }

    /// Any of the standard text styles.
    pub fn label(&self, style: LabelStyle) -> TextStyle {
        match style {
            LabelStyle::Body => self.body(),
            LabelStyle::Paragraph => self.type_(1.0, 400.0, 1.4),
            LabelStyle::Title1 => self.title_1(),
            LabelStyle::Title2 => self.title_2(),
            LabelStyle::Title3 => self.type_(1.36, 700.0, 1.22),
            LabelStyle::Title4 => self.type_(1.18, 700.0, 1.22),
            LabelStyle::Heading => self.heading(),
            LabelStyle::Caption => self.type_(0.82, 400.0, 1.4),
            LabelStyle::CaptionHeading => self.type_(0.82, 700.0, 1.25),
            LabelStyle::Numeric => self.numeric(),
            LabelStyle::Monospace => TextStyle {
                family: rune::Family::Mono,
                ..self.body()
            },
        }
    }

    /// `.card`: surface, outline and elevation.
    pub fn card(&self, e: El) -> El {
        let ink = |a: f32| Color::srgb(0x000006).alpha(a);
        let ring = if self.prefs.high_contrast {
            self.border()
        } else {
            ink(0.03)
        };
        e.radius(CARD_RADIUS)
            .fill(self.card_bg)
            .box_shadow(shadow(0.0, 0.0, 1.0, ring))
            .box_shadow(shadow(1.0, 3.0, 1.0, ink(0.07)))
            .box_shadow(shadow(2.0, 6.0, 2.0, ink(0.03)))
            .shadow_outside()
    }

    /// A popover's surface.
    pub fn popover(&self, e: El) -> El {
        let ring = if self.prefs.high_contrast {
            self.border()
        } else {
            Color::BLACK.alpha(0.05)
        };
        e.radius(POPOVER_RADIUS)
            .fill(self.popover_bg)
            .box_shadow(shadow(0.0, 0.0, 1.0, ring))
            .box_shadow(shadow(1.0, 5.0, 1.0, Color::BLACK.alpha(0.09)))
            .box_shadow(shadow(2.0, 14.0, 3.0, Color::BLACK.alpha(0.05)))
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

/// `oklab(from c min(l, 0.5) a b)`, or `max(l, 0.85)` on dark.
pub fn standalone(c: Color, dark: bool) -> Color {
    let [l, a, b, alpha] = c.to_oklab();
    Color::from_oklab_mapped([if dark { l.max(0.85) } else { l.min(0.5) }, a, b, alpha])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn button_layouts() {
        assert_eq!(
            ButtonLayout::parse("appmenu:close"),
            ButtonLayout::default()
        );
        let all = ButtonLayout::parse("appmenu:minimize,maximize,close");
        assert!(all.minimize && all.maximize && all.close && !all.at_start);
        assert!(ButtonLayout::parse("close,minimize:").at_start);
        assert!(!ButtonLayout::parse("").close);
    }

    #[test]
    fn clamp_eases_to_its_maximum() {
        assert_eq!(clamped(360.0), 360.0);
        assert_eq!(clamped(2000.0), 600.0);
        // As measured in a libadwaita window: 558 + 2 × 12 of margin.
        assert_eq!(clamped(734.0), 582.0);
    }

    #[test]
    fn colours_mix_as_in_css() {
        // `color-mix(in srgb, #7d7d83 30%, #fafafb)`, as GTK draws it.
        let mixed = blend(Color::srgb(0xfafafb), Color::srgb(0x7d7d83), 0.3);
        assert_eq!(mixed, Color::srgb(0xd5d5d7));
    }

    #[test]
    fn accents_round_trip() {
        for a in Accent::ALL {
            assert_eq!(Accent::from_nick(a.nick()), Some(a));
        }
        assert_eq!(Accent::from_nick("beige"), None);
    }
}
