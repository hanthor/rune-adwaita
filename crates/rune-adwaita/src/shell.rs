//! The look of GNOME Shell 51, for desktop shells: the top bar, its menus, the overview and what
//! pops up over windows.
//!
//! These are pictures of parts, not widgets with state: each function returns an [`El`] with its
//! size, colours, role and label, and the shell adds what pressing it does. Unlike the rest of
//! this library they don't take a [`Style`](crate::Style), as GNOME Shell stays dark whatever
//! the style of apps is.
//!
//! ```no_run
//! use adw::shell;
//! use rune::{Cx, El, row};
//!
//! struct Bar { open: bool }
//!
//! fn bar(b: &Bar, _: &mut Cx<Bar>) -> El {
//!     shell::panel().child(
//!         shell::panel_button("clock", "Date and Time", 12.0, b.open)
//!             .on_press(|b: &mut Bar| b.open = !b.open)
//!             .child(shell::panel_text("13:37")),
//!     )
//! }
//! ```

use rune::{
    Align, Beat, Color, Curve, Edge, El, GridTrack, Pixels, ScreenEdge, Sequence, Shadow, Span,
    Spring, TextStyle, Transition, Vec2, col, el, rich, row, text,
};
use rune_headless::Slider;

use std::cell::Cell;

use crate::icon::{lookup, symbolic};

mod glass;
mod launcher;
mod lock;
mod motion;
mod scroll;
mod strip;
use glass::dash_style;
pub use glass::{Glass, OverviewStyle, behind, glass, set_glass};
pub use launcher::*;
pub use lock::*;
pub use motion::*;
use motion::{EASE_OUT_BACK, moving};
pub use scroll::*;
pub use strip::*;

/// What the user asks of every part, from GNOME's accessibility settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// The colours of GNOME Shell's high contrast style.
    pub high_contrast: bool,
    /// How much bigger text is than usual. Parts grow as far as their text needs it.
    pub text_scale: f32,
    /// Nothing moves or fades.
    pub still: bool,
    /// Things fade, but don't move or grow.
    pub fades_only: bool,
    /// How heavy ordinary text is, which is 400 unless the user's font is of another weight.
    /// Titles and the like keep theirs.
    pub weight: f32,
    /// Whether text is slanted.
    pub italic: bool,
    /// Lists that scroll have a bar that stays ([`scrolling`]).
    pub scroll_bars: bool,
    /// Switches say with a shape too whether they are on ([`switch_shape`]).
    pub shapes: bool,
}

/// The weight of ordinary text.
const ORDINARY: f32 = 400.0;

impl Default for Look {
    fn default() -> Self {
        Self {
            high_contrast: false,
            text_scale: 1.0,
            still: false,
            fades_only: false,
            weight: ORDINARY,
            italic: false,
            scroll_bars: false,
            shapes: false,
        }
    }
}

thread_local! {
    static LOOK: Cell<Look> = const { Cell::new(Look {
        high_contrast: false,
        text_scale: 1.0,
        still: false,
        fades_only: false,
        weight: ORDINARY,
        italic: false,
        scroll_bars: false,
        shapes: false,
    }) };
}

/// Makes parts look like this from now on, on this thread. Draw again after it.
pub fn set_look(look: Look) {
    let text_scale = match look.text_scale.is_finite() {
        // As far as GNOME's own setting goes.
        true => look.text_scale.clamp(0.5, 3.0),
        false => 1.0,
    };
    LOOK.set(Look { text_scale, ..look });
}

/// What [`set_look`] was last given on this thread.
pub fn look() -> Look {
    LOOK.get()
}

/// `normal`, or `high` with high contrast.
pub fn pick<T>(normal: T, high: T) -> T {
    if look().high_contrast { high } else { normal }
}

/// The line that high contrast draws around what can be told apart by its fill otherwise.
pub fn outlined(e: El) -> El {
    match look().high_contrast {
        true => e.border(1.0, tint(0.4)),
        false => e,
    }
}

/// The same for what has it only under the pointer, or while it is `on`.
pub fn outlined_if(on: bool, e: El) -> El {
    match on {
        true => outlined(e),
        false if look().high_contrast => e.border(1.0, Color::TRANSPARENT).hover_border(tint(0.4)),
        false => e,
    }
}

/// `base`, or what a text `lines` points high needs with `around` it.
fn room(base: f32, lines: f32, around: f32) -> f32 {
    base.max(lines + around)
}

/// How high the top bar is.
pub fn panel_height() -> f32 {
    room(32.0, bold().line_height, 9.0)
}
/// The gap GNOME keeps between a menu and the edges of the screen. [`menu`] has it around it.
pub const MENU_MARGIN: f32 = 6.0;
/// The room beside a [`banner`], for its shadow.
pub const BANNER_SIDES: f32 = 10.0;
/// The room above a [`banner`] and below it. The top bar is in the way of more above it.
pub const BANNER_ENDS: (f32, f32) = (4.0, 12.0);
/// The size of a [`quick_toggle`].
pub fn quick_toggle_size() -> (f32, f32) {
    let lines = bold().line_height + small(400.0).line_height;
    let width = 176.0 * look().text_scale.max(1.0);
    (width.round(), room(48.0, lines, 6.0))
}
/// Between the parts of quick settings, and around them.
pub const QUICK_GAP: f32 = 12.0;
/// See [`QUICK_GAP`].
pub const QUICK_PADDING: f32 = 18.0;
/// The size of a [`round_button`].
pub const ROUND_BUTTON: f32 = 38.0;
/// The height of an [`osd`].
pub fn osd_height() -> f32 {
    room(58.0, bold().line_height, 20.0)
}
/// The room a day of a [`calendar`] has. The date above needs a wider month for big text.
fn day_size() -> (f32, f32) {
    let width = (29.0 * look().text_scale).ceil();
    let height = room(40.0, small(700.0).line_height, 8.0);
    (width.max(height), height)
}
/// The width of a [`calendar`].
pub fn calendar_width() -> f32 {
    7.0 * day_size().0
}
/// The height of a [`calendar`].
pub fn calendar_height() -> f32 {
    calendar_head() + weekday_height() + 6.0 * day_size().1
}
/// What [`week_number`]s add to the width of a [`calendar`].
pub fn week_number_width() -> f32 {
    (37.0 * look().text_scale).ceil()
}
fn calendar_head() -> f32 {
    room(ROUND_BUTTON, bold().line_height, 0.0)
}
fn weekday_height() -> f32 {
    room(29.0, small(700.0).line_height, 6.0)
}

const FG: Color = Color::WHITE;
/// Text over the wallpaper is a little less than white (`$system_fg_color`).
const OVERVIEW_FG: u32 = 0xfafafb;
const AMBER: u32 = 0xcd9309;
const ACCENT: u32 = 0x3584e4;
const BLUE: u32 = 0x3584e4;
/// How bright GNOME leaves quick settings around an open menu.
const DIM: f32 = 0.6;

/// The fill of menus and dialogs, and the line around menus.
fn menu_colors() -> (Color, Color) {
    pick(
        (Color::srgb(0x36363a), Color::srgb(0x424247)),
        (Color::srgb(0x1a1a1a), tint(0.5)),
    )
}
/// The fill of the on-screen display and the switcher.
fn floating_color() -> Color {
    Color::srgb(pick(0x2e2e33, 0x000000))
}
/// Text that matters less, and lines between things.
fn faint(normal: f32) -> Color {
    tint(pick(normal, 1.0))
}
/// The colour of a line between things.
pub fn separator() -> Color {
    tint(pick(0.1, 0.5))
}
/// The line around what the keyboard is on.
fn ring() -> Color {
    Color::srgb(0x79a0d0).alpha(pick(0.8, 0.9))
}

/// White over what is below.
pub fn tint(amount: f32) -> Color {
    FG.alpha(amount)
}

/// 11 points of the interface font, which other sizes are relative to.
const EM: f32 = 11.0 * 96.0 / 72.0;

/// The interface font at `em` times its size of 11 points, spaced as Pango spaces it. The user's
/// weight takes the place of the ordinary one.
pub fn type_scale(em: f32, weight: f32) -> TextStyle {
    // How far Adwaita Sans goes above and below its baseline.
    const UP: f32 = 0.96875;
    const DOWN: f32 = 0.2412;
    let look = look();
    let size = EM * em * look.text_scale;
    let weight = if weight == ORDINARY {
        look.weight
    } else {
        weight
    };
    TextStyle {
        // Whole pixels for each, as Pango has it.
        line_height: (size * UP).ceil() + (size * DOWN).ceil(),
        optical_size: rune::OpticalSize::Fixed(size * 0.75),
        italic: look.italic,
        ..TextStyle::new(size, weight)
    }
}

/// Ordinary text.
pub fn body() -> TextStyle {
    type_scale(1.0, 400.0)
}
/// Titles, buttons and the top bar.
pub fn bold() -> TextStyle {
    TextStyle {
        features: "'tnum' 1",
        ..type_scale(1.0, 700.0)
    }
}
/// Subtitles, times and days (9 points).
pub fn small(weight: f32) -> TextStyle {
    type_scale(0.818, weight)
}
/// The date and big notes (15 points).
pub fn large(weight: f32) -> TextStyle {
    type_scale(1.364, weight)
}

/// One line of `style`, cut short with an ellipsis. A name in the middle of its place can take the
/// direction of its own letters with `dir_by_paragraph`, as Pango's do; elsewhere that would move it
/// to the other edge.
pub fn line(content: impl Into<String>, style: TextStyle) -> El {
    text(content.into()).font(style).color(FG).truncate()
}

/// `color` with some white over it, as CSS mixes them.
fn lighter(color: Color, amount: f32) -> Color {
    let hex = u32::from_str_radix(&color.hex()[1..7], 16).unwrap_or(BLUE);
    let mix = |shift: u32| {
        let c = (hex >> shift & 0xff) as f32;
        ((c + (255.0 - c) * amount).round() as u32) << shift
    };
    Color::srgb(mix(16) | mix(8) | mix(0))
}

/// Something that is pressed: its role and name for screen readers.
fn pressable(e: El, key: impl Into<String>, label: impl Into<String>) -> El {
    let e = e.key(key.into()).role("button").label(label.into());
    e.focusable(true)
}

/// Marks what the keyboard is on as GNOME Shell does, for as long as it is there; lets Enter press
/// it as Space does; and keeps things still for who wants that. Call it in the view of each
/// surface.
pub fn focus_ring<S>(cx: &mut rune::Cx<S>) {
    cx.focus_ring(3.0, -3.0, ring());
    if look().still || look().fades_only {
        cx.reduced_motion(true);
    }
    cx.press_on_return();
}

// The top bar.

/// How the top bar's parts move and light up under the pointer. Rune would take twice that.
fn panel_fade() -> Spring {
    match look().still {
        true => Spring::NONE,
        false => Spring::snappy(time(0.25), 0.0),
    }
}

/// St's ease-in-out-quad, which every CSS transition of GNOME Shell takes
/// (`st-theme-node-transition.c`). The bezier is within 0.9 byte levels of it.
const EASE_IN_OUT_QUAD: rune::Easing = rune::Easing::cubic(0.478, 0.034, 0.522, 0.966);

/// A colour under a part of the top bar that comes and goes in GNOME's 250 ms. It is a fade and
/// no change of the part's own colour, as that would be a spring: those are drawn for another
/// 150 ms, in which nothing changes.
fn panel_shade(key: &str, color: Color, radius: f32, shown: bool) -> El {
    el().key(key.to_owned())
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .radius(radius)
        .fill(color)
        .opacity(if shown { 1.0 } else { 0.0 })
        .opacity_motion(tween(0.25, EASE_IN_OUT_QUAD))
        .a11y_hidden()
}

/// The top bar: three equal parts keep the middle one in the middle. Give it no more than that,
/// after [`panel_black`].
pub fn panel() -> El {
    row()
        .w_full()
        .h(panel_height())
        .items_center()
        .motion(panel_fade())
}

/// The black of the [`panel`], its first child: `shown` but in the overview, where the bar is over
/// the wallpaper. With [`Glass::panel`] another one takes its place, and either fades.
pub fn panel_black(shown: bool) -> El {
    let Glass {
        panel, panel_tint, ..
    } = glass();
    let black = panel_shade("black", Color::BLACK, 0.0, shown && !panel);
    let over = panel_shade("glass", panel_tint, 0.0, shown && panel);
    let over = behind(over, (shown && panel).then_some(panel_tint));
    el().absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .a11y_hidden()
        .child(black)
        .child(over)
}

/// The near black of the [`panel`] over the shade of an open folder, after [`panel_black`].
pub fn panel_dim(shown: bool) -> El {
    panel_shade("dim", Color::srgb(0x070708), 0.0, shown)
}

/// A side of the [`panel`]; end the second one with `justify_end`.
pub fn panel_side() -> El {
    row().grow(1.0).flex_basis(0.0).min_w(0.0).items_center()
}

/// A button of the top bar: a pill that shows under the pointer and while its menu is open.
/// GNOME pads the clock and Activities by 12 points and the others by 9.
pub fn panel_button(key: &str, label: &str, padding: f32, open: bool) -> El {
    // Less over a blur, where white text needs what is behind it to stay dark.
    let (under, down, both) = match glass().panel {
        true => (0.12, 0.18, 0.22),
        false => (0.17, 0.28, 0.32),
    };
    // White over what is there already: `both` in all when it is open.
    let hover = if open {
        1.0 - (1.0 - both) / (1.0 - down)
    } else {
        under
    };
    let height = panel_height() - 6.0;
    pressable(row(), key, label)
        .h(height)
        .mx(3.0)
        .px(padding)
        .items_center()
        .radius(height / 2.0)
        .hover_fill(tint(hover))
        .motion(panel_fade())
        .child(panel_shade("open", tint(down), height / 2.0, open))
}

/// Text in a [`panel_button`].
pub fn panel_text(content: impl Into<String>) -> El {
    line(content, bold()).a11y_hidden()
}

/// A status icon in a [`panel_button`].
pub fn panel_icon(name: &str) -> El {
    symbolic(name, 16.0, FG).mx(4.0)
}

/// The dot on an icon in the top bar that says something new came, such as a copy.
pub fn panel_badge(on: bool) -> El {
    el().key("badge")
        .pin(None, None, Some(3.0), Some(0.0))
        .size(6.0, 6.0)
        .radius(3.0)
        .fill(Color::srgb(0x26a269))
        .opacity(if on { 1.0 } else { 0.0 })
        .opacity_motion(tween(0.6, EASE_OUT_QUAD))
        .a11y_hidden()
}

/// A [`panel_icon`] of this colour, for something that asks for attention.
pub fn panel_tinted(name: &str, tint: Color) -> El {
    symbolic(name, 16.0, tint).mx(4.0)
}

/// GNOME Shell's colour for what watches or listens.
const PRIVACY: u32 = 0xff7800;

/// A status icon in a [`panel_button`], for something that watches or listens.
pub fn panel_alert(name: &str) -> El {
    symbolic(name, 16.0, Color::srgb(PRIVACY)).mx(4.0)
}

/// A filled button of the top bar, for something that is going on.
fn panel_stop(key: &str, label: &str, fill: u32, hover: u32) -> El {
    let height = panel_height() - 6.0;
    pressable(row(), key, label)
        .h(height)
        .mx(3.0)
        .px(9.0)
        .gap(6.0)
        .items_center()
        .radius(height / 2.0)
        .fill(Color::srgb(fill))
        .hover_fill(Color::srgb(hover))
        .motion(panel_fade())
}

/// The button of the top bar that stops others from seeing the screen.
pub fn panel_stop_sharing(key: &str, label: &str) -> El {
    let icon = |name| symbolic(name, 16.0, FG);
    panel_stop(key, label, PRIVACY, 0xff8c26)
        .child(icon("screen-shared-symbolic"))
        .child(icon("screencast-stop-symbolic"))
}

/// The button of the top bar that ends a recording of the screen, with how long that has taken.
pub fn panel_stop_recording(key: &str, label: &str, time: &str) -> El {
    panel_stop(key, label, 0xc01c28, 0xdc1624)
        .child(line(time, bold()).color(Color::WHITE).a11y_hidden())
        .child(symbolic("screencast-stop-symbolic", 16.0, Color::WHITE))
}

/// How long the pill of [`workspace_dots`] takes to the next one, and dots to come.
pub const DOTS_MOVE: f32 = 0.25;
const DOTS_COME: f32 = 0.5;

/// The Activities button's picture: a dot per workspace, and a pill for the active one. `position`
/// is that one, or between two of them during a swipe. They get there with `motion`.
pub fn workspace_dots(count: usize, position: f32, motion: Curve) -> El {
    const DOT: f32 = 8.0;
    const GAP: f32 = 5.0;
    let wide = match count {
        0..=2 => 3.625,
        3..=5 => 3.25,
        _ => 2.75,
    };
    let come = tween(DOTS_COME, EASE_OUT_CUBIC);
    let mut x = 0.0;
    let dots = (0..count).map(|i| {
        let open = (1.0 - (i as f32 - position).abs()).max(0.0);
        // Each has the room of a whole dot; the small ones are drawn in its middle.
        let width = DOT * (1.0 + (wide - 1.0) * open);
        let dot = el()
            .key(format!("dot-{i}"))
            .absolute(x, 0.0)
            .size(width, DOT)
            .frame_motion(motion)
            .radius(DOT / 2.0)
            .fill(FG)
            .opacity(0.5 + 0.5 * open)
            .opacity_motion(motion)
            .scale(0.75 + 0.25 * open)
            .scale_motion(motion);
        x += width + GAP;
        dot.transition(moving(Transition::scale(0.0).allow_small_scale()))
            .transition_motion(come, come)
    });
    let dots: Vec<El> = dots.collect();
    // The dots move in it, and it stays: the bar isn't laid out again for them.
    let width = count.saturating_sub(1) as f32 * (DOT + GAP) + DOT * wide;
    el().size(if count > 0 { width } else { 0.0 }, DOT)
        .a11y_hidden()
        .children(dots)
}

// Menus.

/// How big the surface of a [`menu`] with room for `content` and `padding` is.
pub fn menu_size(content: (f32, f32), padding: f32) -> (f32, f32) {
    let more = 2.0 * (padding + 1.0 + MENU_MARGIN);
    (content.0 + more, content.1 + more)
}

/// The card of a menu, filling a surface of [`menu_size`] but for the margin.
pub fn menu(radius: f32, padding: f32, content: El) -> El {
    menu_over(glass().menus, radius, padding, content)
}

/// The [`menu`] of the clock.
pub fn calendar_menu(radius: f32, padding: f32, content: El) -> El {
    menu_over(glass().calendar, radius, padding, content)
}

/// The [`menu`] of quick settings.
pub fn quick_settings_menu(radius: f32, padding: f32, content: El) -> El {
    menu_over(glass().quick_settings, radius, padding, content)
}

fn menu_over(glass: Option<Color>, radius: f32, padding: f32, content: El) -> El {
    let (fill, border) = menu_colors();
    menu_card((fill, glass), border, radius, padding, content)
}

fn menu_card(
    (fill, glass): (Color, Option<Color>),
    border: Color,
    radius: f32,
    padding: f32,
    content: El,
) -> El {
    let card = col()
        .grow(1.0)
        .w_full()
        .min_h(0.0)
        .padding(padding + 1.0)
        .radius(radius)
        .fill(fill)
        .border(1.0, border)
        .box_shadow(Shadow {
            y: 2.0,
            blur: 4.0,
            color: Color::BLACK.alpha(0.2),
            ..Shadow::default()
        })
        .child(content);
    let card = behind(card, glass);
    col().w_full().h_full().padding(MENU_MARGIN).child(card)
}

/// Whether the parts of quick settings are on, as their fill at rest and under the pointer.
fn button_fill(on: bool, accent: Option<Color>) -> (Color, Color) {
    match on {
        true => {
            let accent = lighter(accent.unwrap_or(Color::srgb(BLUE)), pick(0.0, 0.13));
            (accent, lighter(accent, 0.08))
        }
        false => pick(
            (Color::srgb(0x48484b), Color::srgb(0x525256)),
            (Color::srgb(0x4a4a4a), Color::srgb(0x545454)),
        ),
    }
}

/// What a [`quick_toggle`] says.
#[derive(Clone, Copy, Debug)]
pub struct QuickToggle<'a> {
    /// Must be unique in the surface.
    pub key: &'a str,
    /// Its name.
    pub title: &'a str,
    /// Its state in words, such as the network that is connected.
    pub subtitle: Option<&'a str>,
    /// A symbolic icon's name.
    pub icon: &'a str,
    /// Whether it is on.
    pub on: bool,
    /// The icon's colour, for one that asks for attention. It is white otherwise.
    pub tint: Option<Color>,
}

fn quick_content(t: &QuickToggle<'_>, end: f32) -> El {
    let e = pressable(row(), t.key, t.title)
        .role("switch")
        .checked(t.on);
    let mut words = col().grow(1.0).min_w(0.0).child(line(t.title, bold()));
    if let Some(subtitle) = t.subtitle {
        // GNOME's two lines are a point closer than their fonts make them.
        let subtitle = line(subtitle, small(400.0)).mt(-1.0).mb(-1.0);
        words = words.pt(1.0).child(subtitle);
    }
    let e = match t.subtitle {
        Some(subtitle) => e.description(subtitle.to_owned()),
        None => e,
    };
    e.h(quick_toggle_size().1)
        .pl(15.0)
        .pr(end)
        .gap(9.0)
        .items_center()
        .child(symbolic(t.icon, 16.0, t.tint.unwrap_or(FG)))
        .child(words.a11y_hidden())
}

/// A toggle of quick settings. `accent` is GNOME's blue when it is `None`.
pub fn quick_toggle(t: &QuickToggle<'_>, accent: Option<Color>) -> El {
    let (fill, hover) = button_fill(t.on, accent);
    let (width, height) = quick_toggle_size();
    let e = quick_content(t, 12.0)
        .w(width)
        .radius(height / 2.0)
        .fill(fill)
        .hover_fill(hover);
    if t.on { e } else { outlined(e) }
}

/// The two halves of a [`quick_toggle`] with a menu: the toggle, and the arrow that opens the
/// menu. Join them with [`quick_joined`] once they do something.
pub fn quick_halves(t: &QuickToggle<'_>, open: bool, accent: Option<Color>) -> (El, El) {
    let (fill, hover) = button_fill(t.on, accent);
    let toggle = quick_content(t, 9.0)
        .grow(1.0)
        .min_w(0.0)
        .fill(fill)
        .hover_fill(hover);
    let (fill, hover) = match t.on {
        true => (lighter(fill, 0.15), lighter(fill, 0.21)),
        false => pick(
            (Color::srgb(0x5a5a5e), Color::srgb(0x646468)),
            (Color::srgb(0x767676), Color::srgb(0x808080)),
        ),
    };
    let label = format!("{} Menu", t.title);
    let arrow = pressable(row(), format!("{}-menu", t.key), label)
        .expanded(open)
        .size(36.0, quick_toggle_size().1)
        .items_center()
        .justify_center()
        .fill(fill)
        .hover_fill(hover)
        .child(symbolic("go-next-symbolic", 16.0, FG));
    (toggle, arrow)
}

/// Joins [`quick_halves`] into one pill.
pub fn quick_joined((toggle, arrow): (El, El), on: bool, accent: Option<Color>) -> El {
    let (fill, _) = button_fill(on, accent);
    let between = match on {
        true => lighter(fill, 0.3),
        false => lighter(fill, 0.25),
    };
    let (width, height) = quick_toggle_size();
    let joined = row()
        .size(width, height)
        .clip_rounded(height / 2.0)
        .child(toggle)
        .child(el().w(1.0).h_full().fill(between))
        .child(arrow);
    if !look().high_contrast || on {
        return joined;
    }
    // Over the halves, which fill it to its edge.
    let line = el()
        .absolute(0.0, 0.0)
        .size(width, height)
        .radius(height / 2.0)
        .border(1.0, tint(0.4))
        .a11y_hidden();
    el().size(width, height).child(joined).child(line)
}

/// Darkens what is around the [`quick_menu`] that is open.
pub fn dimmed(e: El) -> El {
    e.brightness(DIM)
}

/// The same for what is in quick settings, which darkens and lights up again as a menu opens and
/// closes.
pub fn dimming(e: El, on: bool) -> El {
    e.brightness(if on { DIM } else { 1.0 })
        .brightness_motion(tween(SUBMENU, EASE_OUT_QUAD))
}

/// The card of a [`menu`] with everything on it [`dimmed`] but one part.
pub fn dimmed_menu(radius: f32, padding: f32, content: El) -> El {
    let (fill, border) = pick(
        (Color::srgb(0x202023), Color::srgb(0x28282b)),
        (Color::srgb(0x101010), tint(0.3)),
    );
    let fill = (fill, glass().quick_settings_dimmed);
    menu_card(fill, border, radius, padding, content)
}

/// How high a row of a [`quick_menu`] is.
pub fn quick_row_height() -> f32 {
    body().line_height + 18.0
}

/// How high a [`quick_menu`] is with `rows` of [`quick_row_height`], `lines` and `more` points of
/// something else.
pub fn quick_menu_height(rows: usize, lines: usize, more: f32) -> f32 {
    let head = room(42.0, large(700.0).line_height, 0.0);
    2.0 * 13.0 + head + 12.0 + rows as f32 * quick_row_height() + lines as f32 * 19.0 + more
}

/// The menu of a [`quick_toggle`], under its row: a heading, then `content`.
pub fn quick_menu(title: &str, icon: &str, on: bool, accent: Option<Color>, content: El) -> El {
    let (accent, _) = button_fill(true, accent);
    let round = col()
        .size(42.0, 42.0)
        .items_center()
        .justify_center()
        .radius(21.0)
        .fill(if on { accent } else { tint(0.2) })
        .child(symbolic(icon, 24.0, FG));
    let head = row()
        .pb(12.0)
        .gap(12.0)
        .items_center()
        .child(round)
        .child(line(title, large(700.0)).role("heading"));
    let card = col()
        .w_full()
        .padding(13.0)
        .radius(24.0)
        .fill(Color::srgb(pick(0x48484b, 0x383838)))
        .child(head)
        .child(content);
    outlined(card)
}

/// A line between the parts of a [`quick_menu`].
pub fn quick_separator() -> El {
    el().h(1.0).mx(12.0).my(9.0).fill(separator())
}

/// A row of a [`quick_menu`]. Add what goes before and after its text with [`quick_label`].
pub fn quick_row(key: &str, label: &str) -> El {
    pressable(row(), key, label)
        .role("menuitem")
        .h(quick_row_height())
        .px(12.0)
        .gap(6.0)
        .items_center()
        .radius(12.0)
        .hover_fill(tint(0.1))
}

/// The text of a [`quick_row`], which takes the room that is left.
pub fn quick_label(text: &str) -> El {
    let text = line(text, body()).grow(1.0).min_w(0.0).pt(1.0);
    text.a11y_hidden()
}

/// What pressing a [`quick_row`] does, at its end.
pub fn quick_hint(text: &str) -> El {
    line(text, body()).color(faint(0.5)).pt(1.0).a11y_hidden()
}

/// The mark of the [`quick_row`] in use.
pub fn quick_check() -> El {
    symbolic("object-select-symbolic", 16.0, FG)
}

/// What a switch has beside its knob for who can't tell the colours apart, in a square this big: a
/// line when it is on, a ring when it is off, and nothing unless the [`Look`] asks for shapes.
pub fn switch_shape(on: bool, size: f32) -> El {
    let space = row()
        .size(size, size)
        .shrink_by(0.0)
        .items_center()
        .justify_center();
    if !look().shapes {
        return space;
    }
    let length = (size / 2.0).round();
    space.child(match on {
        true => el().size(2.0, length).radius(1.0).fill(FG),
        false => el()
            .size(length, length)
            .radius(length / 2.0)
            .border(2.0, FG),
    })
}

/// The switch at the end of a [`quick_row`], which handles the pressing.
pub fn quick_switch(on: bool, accent: Option<Color>) -> El {
    let knob = el().size(20.0, 20.0).radius(10.0).fill(FG);
    let track = row()
        .size(46.0, 26.0)
        .shrink_by(0.0)
        .padding(3.0)
        .radius(13.0)
        .fill(match on {
            true => button_fill(true, accent).0,
            false => tint(0.2),
        })
        .a11y_hidden();
    let shape = switch_shape(on, 20.0);
    outlined(match on {
        true => track.child(shape).child(knob),
        false => track.child(knob).child(shape),
    })
}

/// A Wi-Fi network's icon, with a small padlock when it asks for a password.
pub fn network_icon(name: &str, locked: bool) -> El {
    let icon = row().items_end().child(symbolic(name, 16.0, FG));
    if !locked {
        return icon;
    }
    icon.child(symbolic("network-wireless-encrypted-symbolic", 8.0, FG).mb(-11.0))
}

/// The height of a [`quick_slider`].
pub const QUICK_SLIDER: f32 = 34.0;

/// A slider of quick settings, from 0 to `limit`: an icon and a track as wide as what is left.
/// `change` gets every new value, and whether the pointer is done with it.
pub fn quick_slider<S: 'static>(
    key: &str,
    label: &str,
    (value, limit): (f64, f64),
    accent: Option<Color>,
    change: impl Fn(&mut S, f64, bool) + 'static,
) -> El {
    const KNOB: f32 = 20.0;
    const TRACK: f32 = 4.0;
    let (accent, _) = button_fill(true, accent);
    let at = (value / limit).clamp(0.0, 1.0);
    let at = if at.is_finite() { at as f32 } else { 0.0 };
    let bar = |key: &str| {
        el().key(key.to_owned())
            .h(TRACK)
            .mt((QUICK_SLIDER - TRACK) / 2.0)
            .radius(TRACK / 2.0)
            .a11y_hidden()
    };
    let visual = el()
        .w_full()
        .h(QUICK_SLIDER)
        .grid_columns(&[
            GridTrack::new(0.0, at),
            GridTrack::fixed(KNOB),
            GridTrack::new(0.0, 1.0 - at),
        ])
        .child(
            bar("trough")
                .grid_place(0, 3, 0, 1)
                .mx(KNOB / 2.0)
                .fill(tint(pick(0.15, 0.4))),
        )
        .child(
            bar("fill")
                .grid_place(0, 2, 0, 1)
                .mx(KNOB / 2.0)
                .fill(accent),
        )
        .child(
            el().key("knob")
                .grid_place(1, 1, 0, 1)
                .size(KNOB, KNOB)
                .mt((QUICK_SLIDER - KNOB) / 2.0)
                .radius(KNOB / 2.0)
                .fill(Color::srgb(0xd3d3d3))
                .a11y_hidden(),
        );
    Slider::new_f64(key, value)
        .range_f64(0.0..=limit)
        .keyboard_step_f64(limit / 20.0)
        .label(label)
        .knob_size(KNOB)
        .on_change_f64(move |s: &mut S, v, done| change(s, v, done))
        .content(visual)
        .build()
}

/// A small round button without a fill, beside a [`quick_slider`], with `padding` around its icon.
pub fn quick_flat(key: &str, label: &str, icon: &str, padding: f32) -> El {
    pressable(col(), key, label)
        .padding(padding)
        .radius(8.0 + padding)
        .hover_fill(tint(0.1))
        .child(symbolic(icon, 16.0, FG))
}

/// A button of quick settings' first row, such as Settings.
pub fn round_button(key: &str, label: &str, icon: &str) -> El {
    round_button_in(key, label, icon, FG)
}

/// A [`round_button`] with its icon in `color`, for one that is filled with a colour.
pub fn round_button_in(key: &str, label: &str, icon: &str, color: Color) -> El {
    let (fill, hover) = button_fill(false, None);
    let button = pressable(row(), key, label)
        .size(ROUND_BUTTON, ROUND_BUTTON)
        .items_center()
        .justify_center()
        .radius(ROUND_BUTTON / 2.0)
        .fill(fill)
        .hover_fill(hover)
        .child(symbolic(icon, 16.0, color));
    outlined(button)
}

/// A button with text in the first row of quick settings, called `label` by screen readers.
pub fn quick_button(key: &str, label: &str, text: &str) -> El {
    boxy(key, label, text, ROUND_BUTTON)
}

/// The square-cornered buttons of quick settings' editor.
fn boxy(key: &str, label: &str, text: &str, height: f32) -> El {
    let (fill, hover) = button_fill(false, None);
    let button = pressable(row(), key, label)
        .h(height)
        .px(17.0)
        .items_center()
        .radius(5.0)
        .fill(fill)
        .hover_fill(hover)
        .child(line(text, bold()).a11y_hidden());
    outlined(button)
}

fn quick_edit_height() -> f32 {
    room(34.0, body().line_height, 10.0)
}
const EDIT_GAP: f32 = 8.0;

/// The room a [`quick_editor`] needs across.
pub fn quick_editor_width() -> f32 {
    (371.0 * look().text_scale).ceil()
}

/// How high a [`quick_editor`] with this many titles and rows is.
pub fn quick_editor_height(titles: usize, rows: usize) -> f32 {
    let lines = titles as f32 * bold().line_height + rows as f32 * quick_edit_height();
    lines + (titles + rows).saturating_sub(1) as f32 * EDIT_GAP
}

/// Groups of [`quick_edit_row`]s, each under its title.
pub fn quick_editor(groups: impl IntoIterator<Item = (&'static str, Vec<El>)>) -> El {
    let mut all = col().w_full().gap(EDIT_GAP);
    for (title, rows) in groups {
        all = all
            .child(line(title, bold()).role("heading"))
            .children(rows);
    }
    all
}

/// Whether a toggle is shown, and the buttons that move it.
pub fn quick_edit_row(check: El, buttons: [El; 2]) -> El {
    row()
        .h(quick_edit_height())
        .items_center()
        .gap(6.0)
        .child(check.grow(1.0).min_w(0.0))
        .children(buttons)
}

/// The check box of a [`quick_edit_row`].
pub fn quick_edit_check(key: &str, label: &str, on: bool) -> El {
    let text = line(label, body()).min_w(0.0);
    check(key, label, on, text).h(quick_edit_height()).pl(4.0)
}

/// A button of a [`quick_edit_row`]. One that can't do anything now keeps the keyboard.
pub fn quick_edit_button(key: &str, label: &str, text: &str, enabled: bool) -> El {
    let button = boxy(key, label, text, quick_edit_height());
    match enabled {
        true => button,
        false => button.aria_disabled(true).opacity(0.5),
    }
}

/// An icon and a text in the first row of quick settings, for the battery.
pub fn quick_pill(key: &str, label: &str, icon: &str, title: &str) -> El {
    quick_pill_with(key, label, symbolic(icon, 16.0, FG), title, FG)
}

/// A [`quick_pill`] with a picture of its own and its text in `color`.
pub fn quick_pill_with(key: &str, label: &str, picture: El, title: &str, color: Color) -> El {
    let pill = row()
        .key(key.to_owned())
        .label(label.to_owned())
        .h(ROUND_BUTTON)
        .pl(15.0)
        .pr(12.0)
        .gap(9.0)
        .items_center()
        .radius(ROUND_BUTTON / 2.0)
        .fill(button_fill(false, None).0)
        .child(picture)
        .child(line(title, bold()).color(color).a11y_hidden());
    outlined(pill)
}

/// A day shown by a [`calendar`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Day {
    /// Its number.
    pub number: u8,
    /// Its full date, which screen readers say after the number.
    pub label: String,
    /// It is today.
    pub today: bool,
    /// It is on a weekend.
    pub weekend: bool,
    /// It belongs to the month before or after.
    pub other_month: bool,
    /// It is the one that more is shown of.
    pub selected: bool,
    /// Something happens on it.
    pub events: bool,
}

/// The number of a week beside its days, called `name` by screen readers.
fn week_number(key: String, number: &str, name: &str) -> El {
    let style = TextStyle {
        features: "'tnum' 1",
        ..small(700.0)
    };
    let quiet = Color::srgb(pick(0x9b9b9d, 0xffffff));
    let (_, high) = day_size();
    let number = line(number, style).color(quiet);
    col()
        .key(key)
        .role("rowheader")
        .label(name.to_owned())
        .w(week_number_width() - 12.0)
        .h(high - 12.0)
        .mx(6.0)
        .my(6.0)
        .radius(4.0)
        .fill(quiet.alpha(0.2))
        .items_center()
        .justify_center()
        .child(number.a11y_hidden())
}

/// A month: its `title`, the letter and name of each weekday, and rows of seven `days`, whose
/// buttons `press` is given with their place among them. `weeks` has the number of each row and
/// what it is called; without any, the calendar is narrower by [`week_number_width`]. `previous`
/// and `next` are the buttons on either side of the title, made by [`calendar_pager`]. `accent` is
/// GNOME's blue when it is `None`.
pub fn calendar(
    title: &str,
    weekdays: [(&str, &str); 7],
    days: &[Day],
    weeks: &[(String, String)],
    accent: Option<Color>,
    [previous, next]: [El; 2],
    press: impl Fn(usize, El) -> El,
) -> El {
    let accent = accent.unwrap_or(Color::srgb(BLUE));
    let (wide, high) = day_size();
    let round = high - 4.0;
    let head = row()
        .w_full()
        .h(calendar_head())
        .items_center()
        .child(previous)
        .child(row().grow(1.0).justify_center().child(line(title, bold())))
        .child(next);
    let names = weekdays.into_iter().enumerate().map(|(i, (letter, name))| {
        let letter = line(letter, small(700.0)).color(faint(0.5));
        col()
            .key(format!("weekday-{i}"))
            .role("columnheader")
            .label(name.to_owned())
            .size(wide, weekday_height())
            .items_center()
            .justify_center()
            .child(letter.a11y_hidden())
    });
    let cell = |at: usize, day: &Day| {
        let color = match day {
            Day { today: true, .. } => FG,
            Day {
                other_month: true, ..
            } => faint(0.5),
            Day { weekend: true, .. } => Color::srgb(pick(0x9b9b9d, 0xffffff)),
            _ => FG,
        };
        let weight = if day.other_month && !day.today {
            400.0
        } else {
            700.0
        };
        let style = TextStyle {
            features: "'tnum' 1",
            ..small(weight)
        };
        let fill = match day {
            Day { today: true, .. } => accent,
            Day { selected: true, .. } => Color::srgb(pick(0x48484c, 0x4a4a4a)),
            _ => Color::TRANSPARENT,
        };
        let number = format!("{:02}", day.number);
        let e = pressable(col(), format!("day-{at}"), number.clone())
            .description(day.label.clone())
            .size(round, round)
            .mx((wide - round) / 2.0)
            .my(2.0)
            // Text of an odd height goes to the upper of the two middles.
            .pb(1.0)
            .items_center()
            .justify_center()
            .radius(round / 2.0)
            .fill(fill)
            .a11y_selected(day.selected);
        let e = match day.today || day.selected {
            true => e,
            false => e.hover_fill(Color::srgb(pick(0x444448, 0x4a4a4a))),
        };
        let e = match day.events {
            true => e.child(
                el().absolute((round - 4.5) / 2.0, round - 6.75)
                    .size(4.5, 4.5)
                    .radius(2.25)
                    .fill(faint(0.858)),
            ),
            false => e,
        };
        let number = line(number, style).color(color);
        press(at, e.child(number.a11y_hidden()))
    };
    let numbered = match weeks.is_empty() {
        true => 0.0,
        false => week_number_width(),
    };
    let rows = days.chunks(7).enumerate().map(|(w, week)| {
        let number = weeks.get(w);
        let number = number.map(|(n, name)| week_number(format!("week-{w}"), n, name));
        let week = week.iter().enumerate();
        row()
            .children(number)
            .children(week.map(|(d, day)| cell(w * 7 + d, day)))
    });
    col()
        .key("calendar")
        .role("group")
        .label(title.to_owned())
        .w(calendar_width() + numbered)
        .child(head)
        .child(row().pl(numbered).children(names))
        .child(col().directional_focus().children(rows))
}

/// A button that turns the pages of a [`calendar`].
pub fn calendar_pager(key: &str, label: &str, icon: &str) -> El {
    pressable(col(), key, label)
        .size(ROUND_BUTTON, ROUND_BUTTON)
        .items_center()
        .justify_center()
        .radius(ROUND_BUTTON / 2.0)
        .hover_fill(Color::srgb(pick(0x444448, 0x4a4a4a)))
        .child(symbolic(icon, 16.0, FG))
}

/// What a list of notifications shows when there are none.
pub fn placeholder(icon: &str, title: &str) -> El {
    col()
        .grow(1.0)
        .w_full()
        .items_center()
        .justify_center()
        .child(symbolic(icon, 96.0, faint(0.45)).mb(12.0))
        .child(line(title, large(700.0)).color(faint(0.45)))
}

/// A line between two columns of a [`menu`].
pub fn column_separator() -> El {
    el().w(1.0).h_full().fill(separator())
}

/// A small filled button, such as Clear. Greyed when it isn't `enabled`.
pub fn text_button(key: &str, label: &str, enabled: bool) -> El {
    let button = pressable(row(), key, label)
        .h(room(28.0, bold().line_height, 6.0))
        .px(24.0)
        .items_center()
        .radius(room(28.0, bold().line_height, 6.0) / 2.0)
        .disabled(!enabled)
        .fill(Color::srgb(match enabled {
            true => pick(0x47474b, 0x4a4a4a),
            false => pick(0x404043, 0x272727),
        }));
    let (button, color) = match enabled {
        true => (
            outlined(button).hover_fill(Color::srgb(pick(0x515155, 0x545454))),
            FG,
        ),
        false => (button, tint(0.5)),
    };
    button.child(line(label, bold()).color(color).a11y_hidden())
}

const SECTION_PADDING: f32 = 13.0;

/// A part of the date menu: a card with a title, something short at the end of its line, and what
/// it shows below that. A title that `asks` for something is as bright as text.
pub fn section(key: &str, title: &str, asks: bool, aside: Option<&str>, content: Option<El>) -> El {
    let color = if asks { FG } else { secondary() };
    let name = line(title, bold()).color(color);
    let aside = aside.map(|text| line(text, body()).color(secondary()));
    let head = row()
        .w_full()
        .gap(6.0)
        .child(name.grow(1.0))
        .children(aside);
    let e = pressable(col(), key, title)
        .w_full()
        .padding(SECTION_PADDING)
        .pt(SECTION_PADDING + 1.0)
        .pb(SECTION_PADDING - 1.0)
        .radius(12.0)
        .fill(Color::srgb(pick(0x3f3f44, 0x383838)))
        .hover_fill(Color::srgb(pick(0x49494f, 0x414141)))
        .child(head.a11y_hidden());
    outlined(match content {
        Some(content) => e.child(content.mt(6.0).a11y_hidden()),
        None => e.pb(SECTION_PADDING + 4.0),
    })
}

/// How high a [`section`] is whose content is this high, with 6 points over each of its rows.
pub fn section_height(rows: f32) -> f32 {
    let rows = if rows == 0.0 { 5.0 } else { rows };
    2.0 * SECTION_PADDING + bold().line_height + rows
}

// Notifications.

/// The colour of a [`message`]'s first line, and of other things that matter less.
pub fn secondary() -> Color {
    Color::srgb(pick(0xb2b2b4, 0xffffff))
}

/// What a [`message`] says.
#[derive(Default)]
pub struct Message<'a> {
    /// The app it is from.
    pub source: &'a str,
    /// The app's icon, 16 points square.
    pub icon: Option<El>,
    /// When it came, such as Just now.
    pub time: &'a str,
    /// Buttons at the end of the first line, made by [`message_button`].
    pub buttons: Vec<El>,
    /// 48 points square, before the text.
    pub picture: Option<El>,
    /// The first line of the text.
    pub title: &'a str,
    /// How many lines the title may take.
    pub title_lines: usize,
    /// The rest of the text: see [`message_text`].
    pub body: Option<El>,
    /// After the text, such as the buttons of a media player.
    pub end: Option<El>,
}

/// The text of a [`message`], at most `lines` lines of it.
pub fn message_text(content: impl Into<String>, spans: Vec<Span>, lines: usize) -> El {
    rich(content.into(), spans)
        .font(body())
        .color(FG)
        .max_lines(lines)
}

/// A notification's card. More rows, such as its buttons, go below as children.
pub fn message(m: Message<'_>) -> El {
    let time = line(m.time, small(400.0)).color(secondary()).pb(1.0);
    let head = row()
        .w_full()
        .h(room(34.0, bold().line_height, 6.0))
        .pl(6.0)
        .pr(3.0)
        .gap(6.0)
        .items_center()
        .children(m.icon)
        .child(line(m.source, bold()).color(secondary()))
        .child(time.grow(1.0))
        .children(m.buttons);
    let title = message_text(m.title, Vec::new(), m.title_lines.max(1)).font(bold());
    // A media player's cover has room around it, and its lines are closer to each other.
    let player = m.end.is_some();
    let words = col().grow(1.0).min_w(0.0).child(title).children(m.body);
    let words = match player {
        true => words.ml(18.0),
        false => words.gap(4.0).pt(1.0),
    };
    let picture = m.picture.map(|e| match player {
        true => e.my(6.0).ml(6.0),
        false => e.mb(1.0),
    });
    let content = row()
        .w_full()
        .px(6.0)
        .pt(6.0)
        .pb(if player { 6.0 } else { 5.0 })
        .gap(6.0)
        .items_start()
        .children(picture)
        .child(match player {
            true => words.mt(7.0),
            false => words,
        })
        .children(m.end.map(|e| e.self_center()));
    let card = col()
        .w_full()
        .padding(7.0)
        .radius(16.0)
        .fill(Color::srgb(pick(0x54545a, 0x262626)))
        .child(head)
        .child(content);
    outlined(card)
}

/// How far the corners of a [`message`] in a list are round.
pub const MESSAGE_RADIUS: f32 = 18.0;

/// The picture of a notification that only has a symbolic icon.
pub fn message_icon(icon: &str) -> El {
    col()
        .size(48.0, 48.0)
        .items_center()
        .justify_center()
        .radius(24.0)
        .fill(tint(0.07))
        .child(symbolic(icon, 16.0, FG))
}

/// The picture of what a media player plays. Without a `cover`, a note.
pub fn message_cover(cover: Option<&Pixels>) -> El {
    let tile = col()
        .size(48.0, 48.0)
        .items_center()
        .justify_center()
        .radius(8.0)
        .clip_rounded(8.0);
    match cover {
        Some(cover) => tile.child(app_icon(Some(cover), 48.0)),
        None => tile
            .fill(tint(0.07))
            .child(symbolic("audio-x-generic-symbolic", 32.0, FG)),
    }
}

/// A button of a media player, such as Pause.
pub fn message_control(key: &str, label: &str, icon: &str, enabled: bool) -> El {
    let button = pressable(col(), key, label)
        .h(36.0)
        .px(19.0)
        .items_center()
        .justify_center()
        .radius(8.0)
        .disabled(!enabled);
    match enabled {
        true => button
            .hover_fill(Color::srgb(pick(0x5c5c61, 0x454545)))
            .child(symbolic(icon, 16.0, FG)),
        false => button.child(symbolic(icon, 16.0, Color::srgb(0xa8a8aa))),
    }
}

/// A [`message_button`] that nothing is drawn of. It has its place, can be pressed, and assistive
/// technology has it.
pub fn message_button_unseen(key: &str, label: &str) -> El {
    pressable(col(), key, label)
        .size(28.0, 28.0)
        .items_center()
        .justify_center()
        .radius(14.0)
}

/// A round button in a [`message`]'s corner.
pub fn message_button(key: &str, label: &str, icon: &str) -> El {
    let button = message_button_unseen(key, label)
        .fill(tint(pick(0.15, 0.26)))
        .hover_fill(tint(pick(0.25, 0.39)))
        .child(symbolic(icon, 16.0, FG));
    outlined(button)
}

/// Several notifications as one: the newest over the edges of the `count` there are.
pub fn message_stack(top: El, count: usize) -> El {
    // How far each edge is in from the sides, and out below the one above it.
    let edges = [
        (6.0, 10.0, pick(0x45454a, 0x202020)),
        (12.0, 17.0, pick(0x3d3d42, 0x1d1d1d)),
    ];
    let edges = &edges[..count.saturating_sub(1).min(edges.len())];
    let room = edges.last().map_or(0.0, |(_, out, _)| *out);
    let under = edges.iter().rev().map(|(inset, out, color)| {
        let edge = el()
            .pin(Some(*inset), Some(0.0), Some(*inset), Some(room - out))
            .radius(MESSAGE_RADIUS)
            .fill(Color::srgb(*color));
        outlined(edge)
    });
    col().w_full().pb(room).children(under).child(top)
}

/// The first row of an open group of notifications: whose they are, and `end`.
pub fn message_group(title: &str, end: impl IntoIterator<Item = El>) -> El {
    row()
        .w_full()
        .padding(6.0)
        .items_center()
        .child(line(title, large(800.0)).mx(4.0).grow(1.0))
        .children(end)
}

/// How many notifications a conversation has.
pub fn message_count(count: usize) -> El {
    col()
        .mx(6.0)
        .px(8.0)
        .radius(12.0)
        .fill(tint(0.1))
        .child(line(count.to_string(), bold()))
}

/// How high a [`message_entry`] and a [`message_action`] are.
fn message_row() -> f32 {
    room(34.0, bold().line_height, 8.0)
}

/// The field for an answer to a notification, which goes in it.
pub fn message_entry() -> El {
    let entry = row()
        .grow(1.0)
        .h(message_row())
        .px(9.0)
        .items_center()
        .radius(8.0)
        .fill(tint(0.1))
        .focus_within_ring(2.0, -2.0, ring());
    outlined(entry)
}

/// A button in the last row of a [`message`], such as Reply.
pub fn message_action(key: &str, label: &str, enabled: bool) -> El {
    let button = pressable(row(), key, label)
        .h(message_row())
        .px(17.0)
        .items_center()
        .radius(6.0)
        .disabled(!enabled)
        .fill(tint(if enabled { pick(0.1, 0.2) } else { 0.05 }))
        .hover_fill(tint(pick(0.15, 0.3)))
        .child(
            line(label, bold())
                .color(tint(if enabled { 1.0 } else { 0.5 }))
                .a11y_hidden(),
        );
    match enabled {
        true => outlined(button),
        false => button,
    }
}

/// The last row of a [`banner`]'s message, 11 points from its edges.
pub fn banner_actions(row: El) -> El {
    col().w_full().padding(4.0).child(row)
}

/// A [`message_action`] in the [`banner_actions`], which share their width.
pub fn banner_action(key: &str, label: &str) -> El {
    message_action(key, label, true)
        .h(room(31.0, bold().line_height, 8.0))
        .grow(1.0)
        .w(0.0)
        .px(4.0)
        .radius(9.0)
        .justify_center()
}

/// Floats a [`message`] over windows. Its surface is [`BANNER_SIDES`] wider on each side, and higher
/// by [`BANNER_ENDS`].
pub fn banner(message: El) -> El {
    // GNOME's CSS says `0 2px 4px 2px`, but its blur goes on for longer than Rune's and GTK's.
    // These are the numbers of Tuna's GTK shell, which were fitted to it.
    let shadow = Shadow {
        y: 2.0,
        blur: 6.0,
        spread: 4.0,
        color: Color::BLACK.alpha(0.2),
        ..Shadow::default()
    };
    let message = behind(message.box_shadow(shadow), glass().banners);
    let (above, below) = BANNER_ENDS;
    col()
        .w_full()
        .px(BANNER_SIDES)
        .pt(above)
        .pb(below)
        .child(message)
}

// The overview.

/// The search entry. Give it an icon and a text field; `active` while it has text.
pub fn search_entry(active: bool) -> El {
    let height = room(40.0, body().line_height, 14.0);
    let entry = row()
        .h(height)
        .px(9.0)
        .gap(12.0)
        .items_center()
        .radius(height / 2.0);
    let style = glass().overview;
    match active {
        true => {
            let fill = Color::srgb(pick(0x43454d, 0x323438));
            let ring = Color::srgb(0x86b5ef).alpha(0.8);
            let ring = style.and_then(|s| s.rings).map_or(ring, |[ring, _]| ring);
            entry
                .fill(style.map_or(fill, |s| s.typing))
                .border(2.0, ring)
        }
        false => {
            let fill = Color::srgb(pick(0x404045, 0x2e2e2e));
            let hover = Color::srgb(pick(0x4a4a50, 0x383838));
            outlined(entry)
                .fill(style.map_or(fill, |s| s.fill))
                .hover_fill(style.map_or(hover, |s| s.hover))
        }
    }
}

/// The colour of text over the overview.
pub fn overview_text() -> Color {
    Color::srgb(pick(OVERVIEW_FG, 0xffffff))
}

/// The colour of a [`search_entry`]'s icon and text.
pub fn search_color(active: bool) -> Color {
    match glass().overview {
        Some(style) => style.text,
        None => overview_text().alpha(if active { 1.0 } else { 0.7 }),
    }
}

/// The colour of icons without colours of their own in the [`dash`], and of its marks.
pub fn dash_text() -> Color {
    dash_style().map_or(overview_text(), |s| s.text)
}

/// An app's icon with nothing around it; a stand-in when there is none.
pub fn app_icon(picture: Option<&Pixels>, size: f32) -> El {
    match picture {
        Some(pixels) => el().size(size, size).pixels(pixels).a11y_hidden(),
        None => symbolic("application-x-executable-symbolic", size, tint(0.7)),
    }
}

/// How big an [`app_tile`] with an icon of this size is: 12 points of padding, and room for a line
/// of text 6 points below the icon.
pub fn app_tile_size(icon: f32) -> f32 {
    icon + 30.0 + body().line_height
}

/// An app in the grid (64 point icons) and in search results (96), with its name below.
pub fn app_tile(key: &str, name: &str, picture: Option<&Pixels>, icon: f32, selected: bool) -> El {
    let size = app_tile_size(icon);
    let tile = pressable(col(), key, name)
        .size(size, size)
        .padding(12.0)
        .gap(7.0)
        .items_center()
        .radius(24.0)
        .fill(if selected {
            Color::srgb(pick(0x35353b, 0x4d4d4d))
        } else {
            Color::TRANSPARENT
        })
        .hover_fill(tint(0.1))
        // The margin keeps the icon on whole pixels, as the room beside it is odd.
        .child(app_icon(picture, icon).mr(1.0))
        .child(
            row().max_w(size - 24.0).child(
                line(name, body())
                    .color(overview_text())
                    .a11y_hidden()
                    .dir_by_paragraph(),
            ),
        );
    if selected {
        outlined(tile.a11y_selected(true))
    } else {
        tile
    }
}

/// The dash's icons, and the room each has.
pub const DASH_ICON: f32 = 64.0;
/// See [`DASH_ICON`].
pub const DASH_ITEM: f32 = DASH_ICON + DASH_AROUND;
/// Around an icon: the padding and the margin of its item.
const DASH_AROUND: f32 = 12.0 + 4.0;

/// How a dash looks: GNOME's own by default, or as a dock at an edge of the screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DashLook {
    /// How big its icons are.
    pub icon: f32,
    /// The edge of the screen it is at.
    pub edge: ScreenEdge,
    /// Along the whole edge, without corners.
    pub flat: bool,
}

impl Default for DashLook {
    fn default() -> Self {
        Self {
            icon: DASH_ICON,
            edge: ScreenEdge::Bottom,
            flat: false,
        }
    }
}

impl DashLook {
    /// It goes down a side of the screen.
    pub fn vertical(&self) -> bool {
        matches!(self.edge, ScreenEdge::Left | ScreenEdge::Right)
    }

    /// The room each item has.
    pub fn item(&self) -> f32 {
        self.icon + DASH_AROUND
    }

    /// How long the [`dash`] with this many items is, and how thick.
    pub fn size(&self, items: usize, separator: bool) -> (f32, f32) {
        let line = if separator { 9.0 } else { 0.0 };
        (
            items as f32 * self.item() + line + 20.0,
            self.icon + 12.0 + 24.0,
        )
    }

    /// `along` the dash and across it, as width and height or x and y.
    pub fn turned(&self, along: f32, across: f32) -> (f32, f32) {
        match self.vertical() {
            true => (across, along),
            false => (along, across),
        }
    }
}

/// The dash: a line of [`dash_item`]s.
pub fn dash(look_: DashLook) -> El {
    let thick = look_.size(0, false).1;
    let dash = match look_.vertical() {
        true => col().w(thick).py(10.0),
        false => row().h(thick).px(10.0),
    };
    let dash = dash
        .items_center()
        .radius(if look_.flat { 0.0 } else { 28.0 })
        .fill(Color::srgb(pick(0x38383b, 0x252525)));
    let dash = match dash_style() {
        Some(style) => behind(dash, Some(style.fill)),
        None => behind(dash, glass().dash),
    };
    match look().high_contrast {
        true => dash.border(2.0, tint(0.4)),
        false => dash,
    }
}

/// Between favourite apps and those that are only running.
pub fn dash_separator(look: DashLook) -> El {
    let (width, height) = look.turned(1.0, look.icon);
    let part = if dash_style().is_some() {
        0.2
    } else {
        pick(0.1, 0.5)
    };
    let line = el().size(width, height).fill(dash_text().alpha(part));
    match look.vertical() {
        true => line.my(4.0),
        false => line.mx(4.0),
    }
}

/// What marks a running app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    /// A round one.
    Dot,
    /// A square one.
    Square,
    /// A short line.
    Dash,
    /// Several of them are one bar with gaps.
    Segment,
    /// One line over the whole icon.
    Solid,
}

impl Mark {
    /// How long and how thick one is.
    fn size(self) -> (f32, f32) {
        match self {
            Self::Dot | Self::Square => (5.0, 5.0),
            Self::Dash | Self::Segment => (10.0, 3.0),
            Self::Solid => (32.0, 3.0),
        }
    }
}

/// An item of the [`dash`]: `icon` is as big as the look says. The marks are at the edge of the
/// screen.
pub fn dash_item(
    look: DashLook,
    key: &str,
    label: &str,
    icon: El,
    (mark, count): (Mark, usize),
    on: bool,
) -> El {
    let side = look.icon + 12.0;
    let [hover, checked] = dash_style().map_or([tint(0.06), tint(0.1)], |s| s.items);
    let over = if dash_style().is_some() {
        checked
    } else {
        tint(0.13)
    };
    let item = pressable(col(), key, label)
        .size(side, side)
        .items_center()
        .justify_center()
        .radius(16.0)
        .fill(if on { checked } else { Color::TRANSPARENT })
        .hover_fill(if on { over } else { hover })
        .child(icon);
    let item = match look.vertical() {
        true => item.my(2.0),
        false => item.mx(2.0),
    };
    if count == 0 {
        return item;
    }
    let (long, thick) = mark.size();
    let (width, height) = look.turned(long, thick);
    let radius = if mark == Mark::Dot { 2.5 } else { 0.0 };
    let one = || el().size(width, height).radius(radius).fill(dash_text());
    let line = if look.vertical() { col() } else { row() };
    let length = count as f32 * (long + 2.0) - 2.0;
    let across = match look.edge {
        ScreenEdge::Bottom | ScreenEdge::Right => side - thick,
        ScreenEdge::Top | ScreenEdge::Left => 0.0,
    };
    let (x, y) = look.turned((side - length) / 2.0, across);
    let marks = (0..count).map(|_| one());
    // The edge of the screen stays where it is, whatever the direction.
    let line = line.gap(2.0).children(marks).absolute(x, y);
    item.child(line.unmirrored())
}

/// What an app says on its icon in the [`dash`].
#[derive(Clone, Copy, Debug, Default)]
pub struct DashMarks<'a> {
    /// A count in few letters.
    pub badge: Option<&'a str>,
    /// How much of something is done, from 0 to 1.
    pub progress: Option<f32>,
    /// It wants to be looked at.
    pub urgent: bool,
}

/// The icon of a [`dash_item`] of this `size` with its marks, as Dash to Dock draws them. Say them in the label of
/// the item too.
pub fn dash_marked(icon: El, size: f32, marks: DashMarks<'_>) -> El {
    let edge = size * 0.05;
    let mut icon = el().size(size, size).child(icon);
    if marks.urgent {
        let urgent = dash_style().and_then(|s| s.rings);
        let urgent = urgent.map_or(Color::srgb(0xffa348).alpha(0.9), |[_, urgent]| urgent);
        icon = icon.radius(8.0).box_shadow(Shadow {
            spread: 2.0,
            color: urgent,
            ..Shadow::default()
        });
    }
    if let Some(done) = marks.progress {
        let (width, height) = (size - 2.0 * edge - 1.0, 11.0);
        // Its ends are round, however little is done.
        let room = width - 4.0;
        let done = (done.clamp(0.0, 1.0) * room).ceil();
        let part = (done > 0.0).then(|| {
            el().size(done.max(height - 4.0), height - 4.0)
                .radius(height / 2.0)
                .fill(Color::srgb(0xcccccc))
                .border(1.0, Color::srgb(0xe6e6e6))
        });
        let bar = row()
            .size(width, height)
            .px(1.0)
            .items_center()
            .radius(height / 2.0)
            .linear_gradient(
                std::f32::consts::FRAC_PI_2,
                [(0.4, Color::srgb(0x404040)), (0.9, Color::srgb(0x595959))],
            )
            .border(1.0, Color::srgb(0xcccccc).alpha(0.3))
            .children(part);
        icon = icon.child(bar.absolute(edge + 0.5, size - edge - height - 0.5));
    }
    if let Some(count) = marks.badge {
        // Dash to Dock's size for an icon this big.
        let style = type_scale(0.9 * size / 48.0, 700.0);
        let em = style.size;
        let badge = row()
            .px(em * 0.5)
            .py(em * 0.2)
            .radius(em)
            .fill(Color::srgb(0xff0000))
            .child(line(count, style).color(Color::WHITE));
        let side = row().w(size - 2.0).justify_end().child(badge);
        icon = icon.child(side.absolute(0.0, 2.0));
    }
    icon.a11y_hidden()
}

/// The size of the app icon over a window in the overview.
pub const WINDOW_ICON: f32 = 64.0;
/// The size of [`window_close`], which goes in the middle of the window's corner.
pub const WINDOW_CLOSE: f32 = 32.0;
/// The height of a [`window_caption`].
pub fn window_caption_height() -> f32 {
    body().line_height + 14.0
}

/// Where a window's icon goes: 70% of it is over the bottom edge of `[x, y, w, h]`.
pub fn window_icon_at([x, y, w, h]: [f32; 4]) -> (f32, f32) {
    (x + (w - WINDOW_ICON) / 2.0, y + h - WINDOW_ICON * 0.7)
}

/// The title of the window under the pointer. It goes 6 points below its icon.
pub fn window_caption(title: &str) -> El {
    row()
        .h(window_caption_height())
        .px(13.0)
        .items_center()
        .radius(window_caption_height() / 2.0)
        .fill(Color::BLACK.alpha(pick(0.9, 1.0)))
        .border(1.0, tint(pick(0.1, 0.4)))
        .child(line(title, body()))
}

/// The close button of the window under the pointer.
pub fn window_close(key: &str, label: &str) -> El {
    // GNOME Shell brings its own, which themes don't have.
    let own = "preview-close-symbolic";
    let icon = if lookup(own).is_some() {
        own
    } else {
        "window-close-symbolic"
    };
    let button = pressable(col(), key, label)
        .size(WINDOW_CLOSE, WINDOW_CLOSE)
        .items_center()
        .justify_center()
        .radius(WINDOW_CLOSE / 2.0)
        .fill(Color::srgb(pick(0x3f3f46, 0x1f1f1f)).alpha(0.98))
        .hover_fill(Color::srgb(pick(0x505059, 0x313131)).alpha(0.98))
        .box_shadow(Shadow {
            y: 2.0,
            blur: 4.0,
            color: Color::BLACK.alpha(0.2),
            ..Shadow::default()
        })
        .child(symbolic(icon, 24.0, overview_text()));
    match look().high_contrast {
        true => button.border(2.0, tint(0.4)),
        false => button,
    }
}

// Over windows.

/// The pill of the on-screen display: a 32 point icon, a text, or what you add.
pub fn osd(key: &str, label: &str) -> El {
    behind(osd_pill(key, label), glass().osds)
}

fn osd_pill(key: &str, label: &str) -> El {
    osd_shape(row(), key, label)
        .min_h(osd_height())
        .px(19.0)
        .py(13.0)
}

fn osd_shape(pill: El, key: &str, label: &str) -> El {
    pill.key(key.to_owned())
        .role("status")
        .label(label.to_owned())
        .gap(12.0)
        .items_center()
        .radius(osd_height() / 2.0)
        .fill(floating_color())
        .border(pick(1.0, 2.0), tint(pick(0.02, 0.4)))
}

/// A bar in an [`osd`], filled from 0 to 1.
pub fn osd_level(level: f32) -> El {
    osd_level_of(level, 1.0)
}

/// The same for a level that may go over 1, up to `limit`: what is over it is red, after a gap.
pub fn osd_level_of(level: f32, limit: f32) -> El {
    let (width, height) = (160.0, 6.0);
    let limit = limit.max(1.0);
    let level = level.clamp(0.0, limit);
    // The round ends are outside of the scale.
    let at = |level: f32| height / 2.0 + (width - height) * level / limit;
    let bar = |from: f32, to: f32, color| {
        el().absolute(from, 0.0)
            .size((to - from).max(0.0), height)
            .fill(color)
    };
    let end = at(level) + height / 2.0;
    let round = height / 2.0;
    let track = el()
        .size(width, height)
        .radius(round)
        .fill(tint(pick(0.2, 0.4)));
    if level <= 0.0 {
        return track;
    }
    if limit == 1.0 {
        return track.child(bar(0.0, end, FG).radius(round));
    }
    let (before, after) = (at(1.0) - 1.5, at(1.0) + 1.5);
    let gap = bar(before, after, floating_color());
    if level <= 1.0 {
        let end = if level < 1.0 { end.min(before) } else { before };
        return track.child(bar(0.0, end, FG).radius(round)).child(gap);
    }
    let over = Color::srgb(0xc01c28);
    track
        .child(bar(0.0, before + round, FG).radius(round))
        .child(bar(after - round, end, over).radius(round))
        .child(gap)
}

/// The size of a window that is being resized, in the columns and rows of a terminal, for its middle.
pub fn resize_popup(size: &str) -> El {
    let pill = row()
        .key("resize-popup")
        .role("status")
        .label(size.to_owned())
        .padding(13.0)
        .radius(body().line_height / 2.0 + 13.0)
        .fill(floating_color())
        .border(pick(1.0, 2.0), tint(pick(0.02, 0.4)))
        .child(line(size, body()).a11y_hidden());
    behind(pill, glass().resize)
}

/// The number that tells a monitor from the others, for a corner of it.
pub fn monitor_label(label: &str) -> El {
    // Three times the size of the shell's text.
    let style = type_scale(3.0, 700.0);
    let card = row()
        .key("monitor-label")
        .role("status")
        .label(label.to_owned())
        .mt(32.0)
        .ml(32.0)
        .px(24.0)
        .py(12.0)
        .radius(12.0)
        .fill(floating_color())
        .child(line(label, style).a11y_hidden());
    match look().high_contrast {
        true => card.border(2.0, tint(0.4)),
        false => card,
    }
}

/// Where the active workspace is among `count`, shown for a moment after switching.
pub fn workspace_switcher(count: usize, active: usize) -> El {
    osd_pill("workspace-switcher", &workspace_label(count, active))
        .children(workspace_slots(count, active))
}

/// The same for workspaces that are one above the other.
pub fn workspace_switcher_stacked(count: usize, active: usize) -> El {
    osd_shape(col(), "workspace-switcher", &workspace_label(count, active))
        .px(13.0)
        .py(19.0)
        .children(workspace_slots(count, active))
}

fn workspace_label(count: usize, active: usize) -> String {
    format!("Workspace {} of {count}", active + 1)
}

fn workspace_slots(count: usize, active: usize) -> impl Iterator<Item = El> {
    (0..count).map(move |i| {
        let (size, shade) = if i == active {
            (32.0 / 3.0, 1.0)
        } else {
            (16.0 / 3.0, 0.5)
        };
        let dot = el().size(size, size).radius(size / 2.0).fill(tint(shade));
        col()
            .key(format!("slot-{i}"))
            .size(32.0, 32.0)
            .items_center()
            .justify_center()
            .child(dot)
    })
}

/// The card behind the windows or apps that Alt+Tab goes through.
pub fn switcher() -> El {
    behind(window_switcher(), glass().switchers)
}

/// The same without the blur.
pub fn window_switcher() -> El {
    col()
        .role("list")
        .padding(13.0)
        .items_center()
        .radius(28.0)
        .fill(floating_color())
        .border(pick(1.0, 2.0), tint(pick(0.02, 0.4)))
        .box_shadow(Shadow {
            y: 8.0,
            blur: 8.0,
            color: Color::BLACK.alpha(0.2),
            ..Shadow::default()
        })
}

/// Between the items of a [`switcher`].
pub const SWITCHER_GAP: f32 = 12.0;

/// How big a [`switcher_item`] with an icon of this size is.
pub fn switcher_item_size(icon: f32) -> f32 {
    icon + 12.0 + body().line_height
}

/// An item of the [`switcher`]: an app's icon and its name.
pub fn switcher_item(
    key: &str,
    label: &str,
    name: &str,
    picture: Option<&Pixels>,
    icon: f32,
    selected: bool,
) -> El {
    let size = switcher_item_size(icon);
    let item = col()
        .key(key.to_owned())
        .role("listitem")
        .a11y_selected(selected)
        .label(label.to_owned())
        .size(size, size)
        .padding(6.0)
        .items_center()
        .radius(16.0)
        .fill(tint(if selected { pick(0.2, 0.3) } else { 0.0 }))
        .child(app_icon(picture, icon))
        .child(
            row()
                .max_w(size - 12.0)
                .child(line(name, body()).a11y_hidden().dir_by_paragraph()),
        );
    if selected { outlined(item) } else { item }
}

/// The items of a [`switcher`] in a row, of which `size` is seen. The rest is `scroll`
/// points to the left.
pub fn switcher_row(size: (f32, f32), scroll: f32, items: impl IntoIterator<Item = El>) -> El {
    let quad = tween(FADE, EASE_OUT_QUAD);
    let row = row()
        .gap(SWITCHER_GAP)
        .items_start()
        .absolute(0.0, 0.0)
        .offset(-scroll, 0.0)
        .offset_motion(quad)
        .children(items);
    el().size(size.0, size.1).clip_soft(0.0).child(row)
}

/// What says that an app has several windows, for below its [`switcher_item`] of this size.
pub fn switcher_arrow(item: f32, selected: bool) -> El {
    symbolic(
        "switcher-arrow-symbolic",
        8.0,
        tint(if selected { 1.0 } else { 0.8 }),
    )
    .absolute((item / 2.0).floor() - 4.0, item + 4.0)
}

/// An item of the [`switcher`] for a window, with room for its picture and a line of text under
/// that when it has a `title`.
pub fn switcher_window(
    key: &str,
    label: &str,
    (width, height): (f32, f32),
    title: Option<&str>,
    selected: bool,
) -> El {
    let around = if title.is_some() { 8.0 } else { 6.0 };
    let picture = el().size(width, height);
    let item = col()
        .key(key.to_owned())
        .role("listitem")
        .a11y_selected(selected)
        .label(label.to_owned())
        .padding(around)
        .items_center()
        .radius(16.0)
        .fill(tint(if selected { pick(0.2, 0.3) } else { 0.0 }))
        .child(picture);
    let item = match title {
        Some(title) => item.gap(6.0).child(switcher_title(title, width)),
        None => item,
    };
    if selected { outlined(item) } else { item }
}

/// A line of text in the [`switcher`], in the middle of its `width`.
pub fn switcher_title(title: &str, width: f32) -> El {
    let line = line(title, body()).a11y_hidden();
    let height = body().line_height;
    row()
        .size(width, height)
        .justify_center()
        .child(row().max_w(width).child(line))
}

// Dialogs over the whole session.

/// The dark vignette behind a dialog, on a screen `width` by `height`.
pub fn modal_shade(width: f32, height: f32) -> El {
    // An ellipse through the corners.
    let radius = [width, height].map(|side| side * std::f32::consts::FRAC_1_SQRT_2);
    let dark = |amount| Color::srgb(0).alpha(amount);
    let shade = el().absolute(0.0, 0.0).size(width, height).radial_gradient(
        [0.5, 0.5],
        radius,
        [(0.0, dark(0.5)), (1.0, dark(0.854))],
    );
    behind(shade, glass().backdrops.then_some(Color::TRANSPARENT))
}

/// How wide a [`modal_card`] is. Bigger text makes it wider.
fn modal_width(width: f32) -> f32 {
    width * look().text_scale.max(1.0) + 48.0
}

/// A dialog's card. `width` is without its padding.
pub fn modal_card(label: &str, width: f32) -> El {
    let card = col()
        .key("dialog")
        .role("alertdialog")
        .label(label.to_owned())
        .w(modal_width(width))
        .padding(24.0)
        .pt(36.0)
        .radius(18.0)
        .fill(menu_colors().0);
    behind(card, glass().dialogs)
}

/// The title of a [`modal_card`].
pub fn modal_title(title: &str) -> El {
    text(title.to_owned())
        .font(large(800.0))
        .color(FG)
        .align(Align::Center)
        .w_full()
        .wrap()
}

/// A paragraph under the [`modal_title`].
pub fn modal_text(content: &str, style: TextStyle) -> El {
    let words = text(content.to_owned()).font(style).color(FG);
    // GTK breaks lines a little before the edge.
    col()
        .w_full()
        .px(6.0)
        .mt(18.0)
        .child(words.align(Align::Center).w_full().wrap())
}

/// The row of equally wide [`modal_button`]s at the end.
pub fn modal_buttons(buttons: impl IntoIterator<Item = El>) -> El {
    let share = |b: El| b.grow(1.0).flex_basis(0.0);
    row()
        .w_full()
        .mt(24.0)
        .gap(12.0)
        .children(buttons.into_iter().map(share))
}

/// Rows to choose one of in a dialog, each a [`modal_radio`].
pub fn modal_radios(label: &str, rows: impl IntoIterator<Item = El>) -> El {
    let mut list = col()
        .role("radiogroup")
        .label(label.to_owned())
        .w_full()
        .mt(23.0)
        .radius(12.0)
        .fill(tint(0.08));
    for (i, row) in rows.into_iter().enumerate() {
        if i > 0 {
            list = list.child(el().w_full().h(1.0).fill(Color::srgb(0x2d2d31)));
        }
        list = list.child(row);
    }
    list
}

/// One of [`modal_radios`]: what it is, and what comes of it.
pub fn modal_radio(key: &str, title: &str, detail: &str, on: bool) -> El {
    let dot = el().size(8.0, 8.0).radius(4.0).fill(FG);
    let mark = col()
        .size(20.0, 20.0)
        .items_center()
        .justify_center()
        .radius(10.0)
        .children(on.then_some(dot));
    let mark = match on {
        true => mark.fill(Color::srgb(ACCENT)),
        false => mark.border(2.0, tint(pick(0.15, 0.5))),
    };
    let words = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(2.0)
        .child(line(title, body()))
        .child(line(detail, small(400.0)).color(secondary()));
    pressable(row(), key, title)
        .role("radio")
        .description(detail.to_owned())
        .checked(on)
        .w_full()
        .px(12.0)
        .py(10.0)
        .gap(4.0)
        .items_center()
        .radius(12.0)
        .hover_fill(tint(0.07))
        .child(mark)
        .child(words.a11y_hidden())
}

/// A [`modal_button`] for what can't be undone.
pub fn modal_destructive(key: &str, label: &str) -> El {
    let red = Color::srgb(0xff938c);
    labelled_button(true, key, label, red)
        .fill(red.alpha(0.15))
        .hover_fill(red.alpha(0.25))
        .focus_ring(2.0, -2.0, red)
}

/// A button of [`modal_buttons`].
pub fn modal_button(key: &str, label: &str) -> El {
    modal_button_if(true, key, label)
}

/// A [`modal_button`] that can only be pressed when `enabled`.
pub fn modal_button_if(enabled: bool, key: &str, label: &str) -> El {
    labelled_button(enabled, key, label, tint(if enabled { 1.0 } else { 0.5 }))
}

fn labelled_button(enabled: bool, key: &str, label: &str, color: Color) -> El {
    let ring = Color::srgb(0x79a0d0);
    let button = pressable(row(), key, label)
        .h(room(43.0, bold().line_height, 14.0))
        .px(12.0)
        .items_center()
        .justify_center()
        .radius(9.0)
        .fill(tint(pick(0.1, 0.22)))
        .hover_fill(tint(pick(0.13, 0.24)))
        // Together with the fill below it, a tint of the ring.
        .focus_fill(Color::srgb(0x32424a).alpha(0.5))
        .focus_ring(2.0, -2.0, ring)
        .disabled(!enabled)
        .child(line(label, bold()).color(color).a11y_hidden());
    if enabled { outlined(button) } else { button }
}

/// One of several things to choose from in a dialog: a picture over its name.
pub fn modal_choice(key: &str, label: &str, picture: El) -> El {
    let choice = pressable(col(), key, label)
        .grow(1.0)
        .px(12.0)
        .py(17.0)
        .gap(6.0)
        .items_center()
        .radius(12.0)
        .hover_fill(tint(0.1))
        .focus_fill(tint(0.1))
        .child(picture.a11y_hidden())
        .child(line(label, bold()).a11y_hidden());
    outlined(choice)
}

/// The box around a dialog's text field, which goes in it.
pub fn modal_entry() -> El {
    let entry = row()
        .w_full()
        .h(room(43.0, bold().line_height, 14.0))
        .px(9.0)
        .items_center()
        .radius(8.0)
        .fill(Color::srgb(pick(0x404045, 0x2e2e2e)))
        .focus_within_ring(2.0, -2.0, ring());
    outlined(entry)
}

/// What went wrong with an answer in a dialog, or something to know. Empty, it only takes its room.
pub fn modal_note(content: &str, problem: bool) -> El {
    let color = if problem { Color::srgb(AMBER) } else { FG };
    let note = text(content.to_owned())
        .font(small(400.0))
        .color(color)
        .align(Align::Center)
        .w_full()
        .wrap()
        .padding(9.0)
        .my(4.0)
        .role("status");
    match content.is_empty() {
        true => note.opacity(0.0),
        false => note.radius(8.0).fill(color.alpha(0.1)),
    }
}

/// Whose password a dialog asks for.
pub fn modal_user(name: &str, administrator: bool) -> El {
    let color = if administrator {
        Color::srgb(AMBER)
    } else {
        FG
    };
    let name = line(name, type_scale(1.182, 400.0)).color(color);
    col()
        .w_full()
        .mt(18.0)
        .mb(6.0)
        .gap(8.0)
        .items_center()
        .child(avatar(96.0))
        .child(name)
}

/// A check box of a dialog.
pub fn modal_check(key: &str, label: &str, on: bool) -> El {
    let text = text(label.to_owned()).font(body()).color(FG).wrap();
    check(key, label, on, text)
}

fn check(key: &str, label: &str, on: bool, text: El) -> El {
    let mark = symbolic("object-select-symbolic", 14.0, FG);
    let mark = col()
        .size(20.0, 20.0)
        .items_center()
        .justify_center()
        .radius(6.0)
        .children(on.then_some(mark));
    let mark = match on {
        true => mark.fill(Color::srgb(ACCENT)),
        false => mark.border(2.0, tint(pick(0.15, 0.5))),
    };
    pressable(row(), key, label)
        .role("checkbox")
        .checked(on)
        .gap(4.0)
        .items_center()
        .radius(6.0)
        .child(mark)
        .child(text.a11y_hidden())
}

/// The menu of a window's title bar, to put [`window_menu_row`]s in.
pub fn window_menu(label: &str) -> El {
    col()
        .key("window-menu")
        .role("menu")
        .label(label.to_owned())
        .padding(7.0)
        .radius(20.0)
        .fill(menu_colors().0)
        .border(1.0, menu_colors().1)
        .shadow(2.0, 4.0, Color::srgb(0).alpha(0.2))
}

/// A row of a [`window_menu`], with a check mark when it is `checked`.
pub fn window_menu_row(key: &str, label: &str, enabled: bool, checked: bool) -> El {
    let ornament = match checked {
        true => symbolic("object-select-symbolic", 16.0, tint(1.0)),
        false => el().size(16.0, 16.0),
    };
    let item = pressable(row(), key, label);
    let item = match checked {
        true => item.role("menuitemcheckbox").checked(true),
        false => item.role("menuitem"),
    };
    item.disabled(!enabled)
        .w_full()
        .h(window_menu_row_height())
        .pl(6.0)
        .pr(12.0)
        .gap(6.0)
        .items_center()
        .radius(12.0)
        .hover_fill(Color::srgb(pick(0x535359, 0x4d4d4d)))
        .focus_fill(Color::srgb(pick(0x535359, 0x4d4d4d)))
        .no_focus_ring()
        .child(ornament)
        .child(
            line(label, body())
                .color(tint(if enabled { 1.0 } else { 0.5 }))
                .a11y_hidden(),
        )
}

/// The height of a [`window_menu_row`].
pub fn window_menu_row_height() -> f32 {
    body().line_height + 18.0
}
/// The height of a [`window_menu_line`].
pub const WINDOW_MENU_LINE: f32 = 19.0;

/// Between groups of rows of a [`window_menu`].
pub fn window_menu_line() -> El {
    let line = el().w_full().h(1.0).fill(separator());
    col()
        .w_full()
        .h(WINDOW_MENU_LINE)
        .px(12.0)
        .justify_center()
        .child(line)
}

// A window of the shell's own, over everything.

/// The card a window of the shell is on, such as the list of keyboard shortcuts.
pub fn window_card(label: &str) -> El {
    let (fill, border) = menu_colors();
    let card = col()
        .key("dialog")
        .role("dialog")
        .label(label.to_owned())
        .radius(15.0)
        .fill(fill);
    match look().high_contrast {
        true => card.border(1.0, border),
        false => card,
    }
}

/// A line across a [`window_card`], or down it.
pub fn rule(down: bool) -> El {
    let line = el().fill(tint(0.1)).shrink_by(0.0);
    match down {
        true => line.w(1.0).h_full(),
        false => line.h(1.0).w_full(),
    }
}

// How things come and go: at once with [`Look::still`], and with [`Look::fades_only`] they only
// fade. Only what comes after a surface's first frame moves, and only in a `Tx::animated` change
// or one that a key or click made.

/// The box around a text field in a [`window_card`], which goes in it.
pub fn field() -> El {
    row()
        .h(34.0)
        .px(9.0)
        .gap(6.0)
        .items_center()
        .radius(9.0)
        .fill(tint(0.1))
        .focus_within_ring(2.0, -2.0, Color::srgb(BLUE).alpha(0.5))
}

/// A page to choose at the side of a [`window_card`].
pub fn sidebar_row(key: &str, label: &str, icon: &str, on: bool) -> El {
    let row = pressable(row(), key, label)
        .role("tab")
        .a11y_selected(on)
        .w_full()
        .h(36.0)
        .px(12.0)
        .gap(12.0)
        .items_center()
        .shrink_by(0.0)
        .radius(6.0)
        .hover_fill(tint(if on { 0.13 } else { 0.07 }));
    let row = if on { row.fill(tint(0.1)) } else { row };
    row.child(symbolic(icon, 16.0, FG))
        .child(line(label, body()).a11y_hidden())
}

/// Rows on a card, with a line between them.
pub fn boxed_list(key: &str, label: &str, rows: impl IntoIterator<Item = El>) -> El {
    let rows = rows.into_iter().enumerate();
    col()
        .key(key.to_owned())
        .role("list")
        .label(label.to_owned())
        .w_full()
        .radius(12.0)
        .fill(tint(0.08))
        .children(rows.flat_map(|(i, row)| {
            [(i > 0).then(|| rule(false)), Some(row)]
                .into_iter()
                .flatten()
        }))
}

/// A key of the keyboard, `lit` when it is one that is asked for.
pub fn keycap(name: &str, lit: bool) -> El {
    let fill = if lit { Color::srgb(BLUE) } else { tint(0.1) };
    row()
        .min_w(34.0)
        .h(26.0)
        .px(7.0)
        .items_center()
        .justify_center()
        .shrink_by(0.0)
        .radius(6.0)
        .fill(fill)
        .child(line(name, small(700.0)))
}

/// A [`keycap`] to press, which is `on` once it was.
pub fn keycap_toggle(key: &str, label: &str, name: &str, on: bool, lit: bool) -> El {
    pressable(row(), key, label)
        .checked(on)
        .padding(2.0)
        .radius(8.0)
        .child(keycap(name, lit).a11y_hidden())
}

/// A few words about a row, on a rounded ground.
pub fn chip(icon: Option<&str>, words: &str) -> El {
    row()
        .h(22.0)
        .px(8.0)
        .gap(6.0)
        .items_center()
        .shrink_by(0.0)
        .radius(11.0)
        .fill(match icon {
            Some(_) => tint(0.07),
            None => Color::srgb(BLUE).alpha(0.25),
        })
        .children(icon.map(|icon| symbolic(icon, 16.0, FG)))
        .child(line(words, small(400.0)))
}

/// How long dialogs, the on-screen display and other [`fading`] things take.
pub const FADE: f32 = 0.1;
/// How long a [`dropping`] banner takes.
pub const DROP: f32 = 0.2;
/// How long an [`unfolding`] menu takes.
pub const UNFOLD: f32 = 0.15;

/// How long the pages of a lock screen take to change places: see [`curtain`].
pub const CURTAIN: f32 = 0.3;

/// Dialogs and the like: they fade.
pub fn fading(e: El) -> El {
    fading_for(e, FADE)
}

/// The same in another time than GNOME's.
pub fn fading_for(e: El, seconds: f32) -> El {
    let quad = tween(seconds, EASE_OUT_QUAD);
    e.transition(Transition::opacity())
        .transition_motion(quad, quad)
}

/// The [`switcher`]: it is there at once, and fades when it goes.
pub fn fading_out(e: El) -> El {
    let quad = tween(FADE, EASE_OUT_QUAD);
    e.transition(Transition::asymmetric(
        Transition::none(),
        Transition::opacity(),
    ))
    .transition_motion(quad, quad)
}

/// A notification banner: down from above the edge, growing from 90%.
pub fn dropping(e: El) -> El {
    let back = tween(DROP, EASE_OUT_BACK);
    let quad = tween(DROP, EASE_OUT_QUAD);
    let away = Transition::move_edge(Edge::Top).combined(Transition::opacity());
    let small = Transition::asymmetric(Transition::scale(0.9), Transition::opacity());
    e.transition(moving(away.combined(small)))
        .transition_motion(back, quad)
        .transition_opacity_motion(quad, quad)
}

/// What a menu comes from and goes to: 96% of it, slightly higher up.
fn folded() -> Transition {
    let top = Vec2::new(0.5, 0.0);
    let small = Transition::scale_anchor(0.96, top).combined(Transition::offset(0.0, -6.0));
    moving(small.combined(Transition::opacity()))
}

/// A menu of the top bar: from 96% and slightly higher up.
pub fn unfolding(e: El) -> El {
    let quad = tween(UNFOLD, EASE_OUT_QUAD);
    e.transition(folded()).transition_motion(quad, quad)
}

/// The two pages of a lock screen, its clock and its question: each leaves the way it came,
/// `away` points off and shrinking, while the other takes its place.
pub fn curtain(e: El, away: f32) -> El {
    let quad = tween(CURTAIN, EASE_OUT_QUAD);
    let from = Transition::scale(0.3).combined(Transition::offset(0.0, away));
    e.transition(moving(from.combined(Transition::opacity())))
        .transition_motion(quad, quad)
}

/// Shakes `e` once more whenever `count` goes up, as GNOME does with the field after a wrong
/// password. Nothing moves at 0.
pub fn wiggling(e: El, count: u32) -> El {
    // The same sequence again would be the one that has ended. These differ too little to be seen.
    const PLAYS: [&[Beat]; 2] = [&wiggle(6.0), &wiggle(6.001)];
    match count {
        0 => e,
        _ if look().still => e,
        n => e.sequence(Sequence::new(PLAYS[n as usize % 2]).release()),
    }
}

const fn wiggle(by: f32) -> [Beat; 5] {
    const STEP: f64 = 0.065;
    [
        Beat::new(0.0),
        Beat::new(STEP).translate(-by, 0.0),
        Beat::new(2.0 * STEP).translate(by, 0.0),
        Beat::new(3.0 * STEP).translate(-by, 0.0),
        Beat::new(4.0 * STEP),
    ]
}

/// The field for a password: `field` with room at the ends, on glass, and `buttons` after it.
pub fn glass_entry(field: El, buttons: impl IntoIterator<Item = El>) -> El {
    row()
        .h(room(45.0, body().line_height, 14.0))
        .pl(17.0)
        .pr(8.0)
        .items_center()
        .radius(12.0)
        .fill(tint(0.11))
        .focus_within_ring(2.0, -2.0, tint(0.2))
        .child(field.grow(1.0))
        .children(buttons)
}

/// How a hidden answer looks in a [`glass_entry`]: Rune's dots are half the size of GNOME's and
/// further apart.
pub fn dots() -> TextStyle {
    TextStyle {
        size: EM * 2.3 * look().text_scale,
        tracking: -5.9 * look().text_scale,
        ..body()
    }
}

/// Somebody without a picture.
pub fn avatar(size: f32) -> El {
    col()
        .size(size, size)
        .items_center()
        .justify_center()
        .radius(size / 2.0)
        .fill(tint(0.13))
        .child(symbolic("avatar-default-symbolic", size * 0.625, FG))
}

#[cfg(test)]
mod tests {
    use rune::{Cx, Env, Runtime};

    use super::*;

    #[derive(Default)]
    struct Demo {
        dark: bool,
        opened: usize,
    }

    fn view(d: &Demo, _: &mut Cx<Demo>) -> El {
        let bar = panel()
            .child(panel_side().child(
                panel_button("activities", "Activities", 12.0, false).child(workspace_dots(
                    2,
                    0.0,
                    Curve::Instant,
                )),
            ))
            .child(panel_button("clock", "Date and Time", 12.0, false).child(panel_text("13:37")))
            .child(
                panel_side().justify_end().child(
                    panel_button("system", "System", 9.0, true)
                        .on_press(|d: &mut Demo| d.opened += 1)
                        .child(panel_icon("x")),
                ),
            );
        let look = QuickToggle {
            key: "dark",
            title: "Dark Style",
            subtitle: None,
            icon: "x",
            on: d.dark,
            tint: None,
        };
        let toggle = quick_toggle(&look, None).on_press(|d: &mut Demo| d.dark = !d.dark);
        col().size(1280.0, 800.0).child(bar).child(toggle)
    }

    #[test]
    fn ordinary_text_is_as_heavy_and_slanted_as_the_users_font() {
        set_look(Look {
            weight: 300.0,
            italic: true,
            ..Look::default()
        });
        let styles = [body(), small(400.0), bold(), type_scale(1.0, 800.0)];
        set_look(Look::default());
        assert_eq!(styles.map(|s| s.weight), [300.0, 300.0, 700.0, 800.0]);
        assert!(styles.iter().all(|s| s.italic));
        assert!(body().weight == 400.0 && !body().italic);
    }

    #[test]
    fn parts_can_be_pressed_and_read() {
        let mut rt = Runtime::new(Demo::default(), view, (1280.0, 800.0), Env::new(true, 1.0));
        rt.frame(0.0);
        rt.click("dark");
        rt.click("system");
        rt.frame(0.0);
        assert!(rt.state.dark);
        assert_eq!(rt.state.opened, 1);
        let read = rt.accessibility_json().to_string();
        assert!(
            read.contains("Dark Style") && read.contains("Date and Time"),
            "{read}"
        );
    }

    /// What `view` tells a screen reader.
    fn read(view: fn(&(), &mut Cx<()>) -> El) -> String {
        let mut rt = Runtime::new((), view, (1280.0, 800.0), Env::new(true, 1.0));
        rt.frame(0.0);
        rt.accessibility_json().to_string()
    }

    #[test]
    fn dialogs_have_a_name_and_buttons() {
        let read = read(|_, _| {
            let buttons = modal_buttons([modal_button("ok", "Log Out")]);
            modal_card("Leave?", 400.0)
                .child(modal_title("Leave?"))
                .child(buttons)
        });
        for part in ["Leave?", "Log Out", "dialog", "button"] {
            assert!(read.contains(part), "{part} is missing from {read}");
        }
    }

    #[test]
    fn window_menus_say_what_is_checked_and_what_is_off() {
        let read = read(|_, _| {
            window_menu("Window Menu")
                .child(window_menu_row("top", "Always on Top", true, true))
                .child(window_menu_line())
                .child(window_menu_row("move", "Move", false, false))
        });
        for part in ["Window Menu", "Always on Top", "disabled", "checked"] {
            assert!(read.contains(part), "{part} is missing from {read}");
        }
    }

    #[test]
    fn text_sizes_follow_the_interface_font() {
        assert_eq!(
            (small(400.0).size.round(), large(400.0).size.round()),
            (12.0, 20.0)
        );
    }

    #[test]
    fn lines_are_as_high_as_pangos() {
        let heights = [small(400.0), body(), large(400.0)].map(|t| t.line_height);
        assert_eq!(heights, [15.0, 19.0, 25.0]);
        assert_eq!(switcher_item_size(96.0), 127.0);
    }

    #[test]
    fn parts_follow_the_look() {
        let plain = (panel_height(), quick_toggle_size(), menu_colors().0);
        assert_eq!((plain.0, plain.1), (32.0, (176.0, 48.0)));
        assert_eq!((calendar_width(), calendar_height()), (280.0, 307.0));
        assert_eq!(week_number_width(), 37.0);
        assert_eq!((osd_height(), window_menu_row_height()), (58.0, 37.0));
        assert_eq!((quick_row_height(), app_tile_size(64.0)), (37.0, 113.0));
        assert_eq!(window_caption_height(), 33.0);
        assert_eq!((section_height(0.0), message_row()), (50.0, 34.0));
        set_look(Look {
            high_contrast: true,
            text_scale: 2.0,
            still: true,
            ..Look::default()
        });
        assert_eq!(body().size, 2.0 * EM);
        // Two lines, one above the other, still fit in a toggle.
        let lines = bold().line_height + small(400.0).line_height;
        assert!(quick_toggle_size().1 >= lines);
        assert!(panel_height() >= bold().line_height + 6.0);
        assert!(message_row() >= bold().line_height + 6.0);
        assert_eq!(section_height(0.0), 31.0 + bold().line_height);
        assert_eq!(secondary().hex(), FG.hex());
        assert_eq!(menu_colors().0.hex(), Color::srgb(0x1a1a1a).hex());
        set_look(Look {
            text_scale: f32::NAN,
            ..Look::default()
        });
        assert_eq!(look(), Look::default());
        assert_eq!((panel_height(), quick_toggle_size()), (plain.0, plain.1));
        assert_eq!(menu_colors().0.hex(), plain.2.hex());
    }

    #[test]
    fn sizes_match_the_parts() {
        // Three favourites and Show Apps, as GNOME Shell lays them out.
        assert_eq!(DashLook::default().size(4, false), (340.0, 100.0));
        let dock = DashLook {
            icon: 48.0,
            edge: ScreenEdge::Left,
            flat: false,
        };
        assert_eq!(dock.size(4, true), (285.0, 84.0));
        assert_eq!(dock.turned(285.0, 84.0), (84.0, 285.0));
        assert_eq!(menu_size((364.0, 158.0), QUICK_PADDING), (414.0, 208.0));
    }

    #[test]
    fn the_bar_fades_for_a_quarter_of_a_second_and_no_longer() {
        let view = |desktop: &bool, _: &mut Cx<bool>| {
            let button = panel_button("activities", "Activities", 12.0, !desktop);
            panel().child(panel_black(*desktop)).child(button)
        };
        let mut rt = Runtime::new(true, view, (1280.0, panel_height()), Env::new(true, 1.0));
        rt.frame(0.0);
        assert!(!rt.frame(0.02), "it moves at rest");
        for desktop in [false, true] {
            rt.update(|d, tx| {
                *d = desktop;
                tx.animated();
            });
            rt.frame(0.0);
            for at in 1..25 {
                assert!(rt.frame(0.01), "it ended after {at}0 ms");
            }
            assert!(!rt.frame(0.02), "it is still drawn when the fade is over");
        }
    }

    /// How far a part is off its place, and how much of it can be seen, 40 ms after it came.
    fn coming_in(look: Look, how: fn(El) -> El) -> (f32, f32) {
        set_look(look);
        type State = (bool, fn(El) -> El);
        fn view((here, how): &State, cx: &mut Cx<State>) -> El {
            focus_ring(cx);
            let part = el().size(100.0, 100.0).fill(Color::WHITE).key("part");
            col().children(here.then(|| how(part)))
        }
        let env = Env::new(true, 1.0);
        let mut rt = Runtime::new((false, how), view, (300.0, 300.0), env);
        rt.frame(0.0);
        rt.update(|state, tx| {
            state.0 = true;
            tx.animated();
        });
        rt.frame(0.0);
        rt.frame(0.04);
        set_look(Look::default());
        let part = rt
            .elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("part"));
        let part = part.expect("it is there");
        (part.rect[1].abs() + (1.0 - part.scale).abs(), part.opacity)
    }

    fn part<S: 'static>(rt: &Runtime<S>, key: &str) -> rune::ElementInfo {
        let mut all = rt.elements().into_iter();
        all.find(|e| e.key.as_deref() == Some(key))
            .expect("it is there")
    }

    #[test]
    fn a_part_of_quick_settings_opens_as_gnomes_and_turns_round_where_it_is() {
        let view = |open: &bool, _: &mut Cx<bool>| {
            let part = open.then(|| el().size(100.0, 100.0).key("rows"));
            col().child(submenu_place("place", part, 0.0))
        };
        let mut rt = Runtime::new(false, view, (300.0, 300.0), Env::new(true, 1.0));
        rt.frame(0.0);
        let mut turn = |open| {
            rt.update(move |o, tx| {
                *o = open;
                tx.animated();
            });
            rt.frame(0.0);
            rt.frame(0.05);
            part(&rt, "place").rect[3]
        };
        // The capture has 118 of 204 after 50 ms.
        let first = turn(true);
        assert!((first - 57.8).abs() < 2.0, "{first}");
        // What is in it goes first, and then its height from where it is.
        let back = turn(false);
        assert!(back >= first, "it jumps from {first} to {back}");
        rt.frame(0.2);
        let less = part(&rt, "place").rect[3];
        assert!(less > 0.0 && less < 100.0, "{less}");
        rt.frame(0.2);
        assert_eq!(part(&rt, "place").rect[3], 0.0);
    }

    #[test]
    fn a_message_shows_its_whole_text_by_degrees() {
        let view = |open: &bool, _: &mut Cx<bool>| {
            let all = el().size(100.0, 95.0).key("all");
            let line = el().size(100.0, 19.0).key("line");
            let rows = el().size(100.0, 40.0).key("rows");
            col()
                .child(expanding_text(line, all, *open, 95.0))
                .child(expanding_rows(rows, *open))
        };
        let mut rt = Runtime::new(false, view, (300.0, 300.0), Env::new(true, 1.0));
        rt.frame(0.0);
        let high = |rt: &Runtime<bool>| (part(rt, "text").rect[3], part(rt, "more").rect[3]);
        assert_eq!(high(&rt), (19.0, 0.0));
        let turn = |rt: &mut Runtime<bool>, open| {
            rt.update(move |o, tx| {
                *o = open;
                tx.animated();
            });
            rt.frame(0.0);
        };
        turn(&mut rt, true);
        rt.frame(0.1);
        let (text, more) = high(&rt);
        // Clutter's ease-out-quad is at 75% then.
        assert!(
            (text - 76.0).abs() < 2.0 && (more - 30.0).abs() < 2.0,
            "{text} {more}"
        );
        turn(&mut rt, false);
        let (now, _) = high(&rt);
        assert!((now - text).abs() < 1.0, "it jumps from {text} to {now}");
        rt.frame(0.1);
        // It is whole for as long as it moves.
        assert_eq!(part(&rt, "all").opacity, 1.0);
        rt.frame(0.12);
        assert_eq!(high(&rt), (19.0, 0.0));
        assert_eq!(
            (part(&rt, "all").opacity, part(&rt, "line").opacity),
            (0.0, 1.0)
        );
        set_look(Look {
            fades_only: true,
            ..Look::default()
        });
        turn(&mut rt, true);
        assert_eq!(high(&rt), (95.0, 40.0));
        set_look(Look::default());
    }

    #[test]
    fn a_popup_of_the_keyboard_comes_up_from_its_key() {
        let view = |here: &bool, _: &mut Cx<bool>| {
            let popup = || rising(el().size(100.0, 50.0).key("popup"), 10.0);
            col().children(here.then(popup))
        };
        let mut rt = Runtime::new(false, view, (300.0, 300.0), Env::new(true, 1.0));
        rt.frame(0.0);
        rt.update(|here, tx| {
            *here = true;
            tx.animated();
        });
        rt.frame(0.0);
        rt.frame(0.05);
        let now = part(&rt, "popup");
        assert!(now.scale > 0.96 && now.scale < 1.0, "{}", now.scale);
        assert!(now.opacity > 0.3 && now.opacity < 0.8, "{}", now.opacity);
        rt.frame(0.11);
        let there = part(&rt, "popup");
        assert_eq!((there.scale, there.opacity, there.rect[1]), (1.0, 1.0, 0.0));
    }

    #[test]
    fn the_dash_comes_back_slowly_at_first() {
        let view =
            |dim: &bool, _: &mut Cx<bool>| dash_dimmed(el().size(100.0, 100.0).key("part"), *dim);
        let mut rt = Runtime::new(false, view, (300.0, 300.0), Env::new(true, 1.0));
        rt.frame(0.0);
        let mut turn = |dim| {
            rt.update(move |d, tx| {
                *d = dim;
                tx.animated();
            });
            rt.frame(0.0);
            rt.frame(0.05);
            let seen = part(&rt, "part").opacity * 255.0;
            rt.frame(0.1);
            seen
        };
        // Those of the GNOME 51 capture after 50 ms.
        let (gone, back) = (turn(true), turn(false));
        assert!((gone - 174.0).abs() < 3.0, "{gone}");
        assert!((back - 148.0).abs() < 3.0, "{back}");
    }

    #[test]
    fn what_comes_only_fades_with_reduced_motion() {
        let fades = Look {
            fades_only: true,
            ..Look::default()
        };
        let still = Look {
            still: true,
            ..Look::default()
        };
        let ways: [fn(El) -> El; 7] = [
            fading,
            results_fading,
            dropping,
            unfolding,
            appearing,
            message_coming,
            |e| curtain(e, 100.0),
        ];
        for how in ways {
            let (off, seen) = coming_in(fades, how);
            assert_eq!(off, 0.0, "it moves");
            assert!(seen > 0.0 && seen < 1.0, "it doesn't fade: {seen}");
            assert_eq!(coming_in(still, how), (0.0, 1.0));
        }
        assert!(coming_in(Look::default(), unfolding).0 > 0.0);
    }

    #[test]
    fn the_clock_is_in_the_middle() {
        let mut rt = Runtime::new(Demo::default(), view, (1280.0, 800.0), Env::new(true, 1.0));
        rt.frame(0.0);
        assert_eq!(
            rt.find("clock").map(|(x, y)| (x.round(), y)),
            Some((640.0, 16.0))
        );
    }

    #[test]
    fn a_field_shakes_for_each_wrong_answer() {
        let view = |wrong: &u32, _: &mut Cx<u32>| {
            let part = el().size(40.0, 20.0).key("part");
            col().child(wiggling(part, *wrong))
        };
        let mut rt = Runtime::new(0, view, (100.0, 100.0), Env::new(true, 1.0));
        rt.frame(0.0);
        for wrong in 1..4 {
            rt.update(|n, _| *n = wrong);
            rt.frame(0.0);
            assert!(rt.frame(0.03), "nothing moves the {wrong}. time");
            for _ in 0..30 {
                rt.frame(1.0 / 30.0);
            }
            assert!(!rt.frame(0.03), "it doesn't stop");
        }
    }
}
