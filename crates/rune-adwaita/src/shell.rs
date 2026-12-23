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

use rune::{Color, El, Pixels, Shadow, Spring, TextStyle, col, el, row, text};

use crate::icon::{lookup, symbolic};

/// How high the top bar is.
pub const PANEL_HEIGHT: f32 = 32.0;
/// The gap GNOME keeps between a menu and the edges of the screen. [`menu`] has it around it.
pub const MENU_MARGIN: f32 = 6.0;
/// The room around a [`banner`], for its shadow.
pub const BANNER_MARGIN: f32 = 4.0;
/// The size of a [`quick_toggle`].
pub const QUICK_TOGGLE: (f32, f32) = (176.0, 48.0);
/// Between the parts of quick settings, and around them.
pub const QUICK_GAP: f32 = 12.0;
/// See [`QUICK_GAP`].
pub const QUICK_PADDING: f32 = 18.0;
/// The size of a [`round_button`].
pub const ROUND_BUTTON: f32 = 38.0;
/// The height of an [`osd`].
pub const OSD_HEIGHT: f32 = 58.0;
/// The width of a [`calendar`].
pub const CALENDAR_WIDTH: f32 = 280.0;

const FG: Color = Color::WHITE;
/// Text over the wallpaper is a little less than white (`$system_fg_color`).
const OVERVIEW_FG: u32 = 0xfafafb;
const MENU: u32 = 0x36363a;
const MENU_BORDER: u32 = 0x424247;
const BUTTON: u32 = 0x48484b;
const BUTTON_HOVER: u32 = 0x525256;
const DASH: u32 = 0x38383b;
const OSD: u32 = 0x2e2e33;
const BANNER: u32 = 0x54545a;
const BLUE: u32 = 0x3584e4;

/// White over what is below.
pub fn tint(amount: f32) -> Color {
    FG.alpha(amount)
}

/// 11 points of the interface font, which other sizes are relative to.
const EM: f32 = 11.0 * 96.0 / 72.0;

fn type_(em: f32, weight: f32) -> TextStyle {
    // How far Adwaita Sans goes above and below its baseline.
    const UP: f32 = 0.96875;
    const DOWN: f32 = 0.2412;
    let size = EM * em;
    TextStyle {
        // Whole pixels for each, as Pango has it.
        line_height: (size * UP).ceil() + (size * DOWN).ceil(),
        optical_size: rune::OpticalSize::Fixed(size * 0.75),
        ..TextStyle::new(size, weight)
    }
}

/// Ordinary text.
pub fn body() -> TextStyle {
    type_(1.0, 400.0)
}
/// Titles, buttons and the top bar.
pub fn bold() -> TextStyle {
    TextStyle {
        features: "'tnum' 1",
        ..type_(1.0, 700.0)
    }
}
/// Subtitles, times and days (9 points).
pub fn small(weight: f32) -> TextStyle {
    type_(0.818, weight)
}
/// The date and big notes (15 points).
pub fn large(weight: f32) -> TextStyle {
    type_(1.364, weight)
}

/// One line of `style`, cut short with an ellipsis.
pub fn line(content: impl Into<String>, style: TextStyle) -> El {
    text(content.into()).font(style).color(FG).truncate()
}

/// Something that is pressed: its role and name for screen readers.
fn pressable(e: El, key: impl Into<String>, label: impl Into<String>) -> El {
    let e = e.key(key.into()).role("button").label(label.into());
    e.focusable(true)
}

/// Marks what the keyboard is on as GNOME Shell does. Call it in the view of each surface.
pub fn focus_ring<S>(cx: &mut rune::Cx<S>) {
    cx.focus_ring(3.0, -3.0, Color::srgb(0x79a0d0).alpha(0.8));
}

// The top bar.

/// The top bar: three equal parts keep the middle one in the middle. Give it no more than that.
pub fn panel() -> El {
    row().w_full().h(PANEL_HEIGHT).items_center()
}

/// A side of the [`panel`]; end the second one with `justify_end`.
pub fn panel_side() -> El {
    row().grow(1.0).flex_basis(0.0).min_w(0.0).items_center()
}

/// A button of the top bar: a pill that shows under the pointer and while its menu is open.
/// GNOME pads the clock and Activities by 12 points and the others by 9.
pub fn panel_button(key: &str, label: &str, padding: f32, open: bool) -> El {
    let (rest, hover) = if open { (0.28, 0.32) } else { (0.0, 0.17) };
    let height = PANEL_HEIGHT - 6.0;
    pressable(row(), key, label)
        .h(height)
        .mx(3.0)
        .px(padding)
        .items_center()
        .radius(height / 2.0)
        .fill(tint(rest))
        .hover_fill(tint(hover))
}

/// Text in a [`panel_button`].
pub fn panel_text(content: impl Into<String>) -> El {
    line(content, bold()).a11y_hidden()
}

/// A status icon in a [`panel_button`].
pub fn panel_icon(name: &str) -> El {
    symbolic(name, 16.0, FG).mx(4.0)
}

/// The Activities button's picture: a dot per workspace, and a pill for the `active` one.
pub fn workspace_dots(count: usize, active: usize) -> El {
    const DOT: f32 = 8.0;
    let wide = match count {
        0..=2 => 3.625,
        3..=5 => 3.25,
        _ => 2.75,
    };
    row()
        .gap(5.0)
        .items_center()
        .a11y_hidden()
        .children((0..count).map(|i| {
            let on = i == active;
            // Each has the room of a whole dot; the small ones are drawn in its middle.
            let size = if on { DOT } else { DOT * 0.75 };
            el().key(format!("dot-{i}"))
                .size(if on { DOT * wide } else { size }, size)
                .mx((DOT - size) / 2.0)
                .radius(size / 2.0)
                .fill(tint(if on { 1.0 } else { 0.5 }))
                .motion(Spring::snappy(0.25, 0.0))
        }))
}

// Menus.

/// How big the surface of a [`menu`] with room for `content` and `padding` is.
pub fn menu_size(content: (f32, f32), padding: f32) -> (f32, f32) {
    let more = 2.0 * (padding + 1.0 + MENU_MARGIN);
    (content.0 + more, content.1 + more)
}

/// The card of a menu, filling a surface of [`menu_size`] but for the margin.
pub fn menu(radius: f32, padding: f32, content: El) -> El {
    let card = col()
        .grow(1.0)
        .w_full()
        .min_h(0.0)
        .padding(padding + 1.0)
        .radius(radius)
        .fill(Color::srgb(MENU))
        .border(1.0, Color::srgb(MENU_BORDER))
        .box_shadow(Shadow {
            y: 2.0,
            blur: 4.0,
            color: Color::BLACK.alpha(0.2),
            ..Shadow::default()
        })
        .child(content);
    col().w_full().h_full().padding(MENU_MARGIN).child(card)
}

/// Whether the parts of quick settings are on, as their fill at rest and under the pointer.
fn button_fill(on: bool, accent: Option<Color>) -> (Color, Color) {
    match on {
        true => {
            let accent = accent.unwrap_or(Color::srgb(BLUE));
            (accent, accent.mix(FG, 0.08))
        }
        false => (Color::srgb(BUTTON), Color::srgb(BUTTON_HOVER)),
    }
}

/// A toggle of quick settings. `accent` is GNOME's blue when it is `None`.
pub fn quick_toggle(key: &str, title: &str, icon: &str, on: bool, accent: Option<Color>) -> El {
    let (fill, hover) = button_fill(on, accent);
    pressable(row(), key, title)
        .role("switch")
        .checked(on)
        .size(QUICK_TOGGLE.0, QUICK_TOGGLE.1)
        .pl(15.0)
        .pr(12.0)
        .gap(9.0)
        .items_center()
        .radius(QUICK_TOGGLE.1 / 2.0)
        .fill(fill)
        .hover_fill(hover)
        .child(symbolic(icon, 16.0, FG))
        .child(line(title, bold()).a11y_hidden())
}

/// A button of quick settings' first row, such as Settings.
pub fn round_button(key: &str, label: &str, icon: &str) -> El {
    let (fill, hover) = button_fill(false, None);
    pressable(col(), key, label)
        .size(ROUND_BUTTON, ROUND_BUTTON)
        .items_center()
        .justify_center()
        .radius(ROUND_BUTTON / 2.0)
        .fill(fill)
        .hover_fill(hover)
        .child(symbolic(icon, 16.0, FG))
}

/// An icon and a text in the first row of quick settings, for the battery.
pub fn quick_pill(key: &str, label: &str, icon: &str, title: &str) -> El {
    row()
        .key(key.to_owned())
        .label(label.to_owned())
        .h(ROUND_BUTTON)
        .pl(15.0)
        .pr(12.0)
        .gap(9.0)
        .items_center()
        .radius(ROUND_BUTTON / 2.0)
        .fill(Color::srgb(BUTTON))
        .child(symbolic(icon, 16.0, FG))
        .child(line(title, bold()).a11y_hidden())
}

/// A day shown by a [`calendar`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Day {
    /// Its number.
    pub number: u8,
    /// It is today.
    pub today: bool,
    /// It is on a weekend.
    pub weekend: bool,
    /// It belongs to the month before or after.
    pub other_month: bool,
}

/// A month: its `title`, a letter per weekday and rows of seven `days`. `previous` and `next`
/// are the buttons on either side of the title, made by [`calendar_pager`]. `accent` is GNOME's
/// blue when it is `None`.
pub fn calendar(
    title: &str,
    weekdays: [&str; 7],
    days: &[Day],
    accent: Option<Color>,
    [previous, next]: [El; 2],
) -> El {
    let accent = accent.unwrap_or(Color::srgb(BLUE));
    const CELL: f32 = CALENDAR_WIDTH / 7.0;
    let head = row()
        .w_full()
        .h(ROUND_BUTTON)
        .items_center()
        .child(previous)
        .child(row().grow(1.0).justify_center().child(line(title, bold())))
        .child(next);
    let names = weekdays.into_iter().enumerate().map(|(i, name)| {
        let name = line(name, small(700.0)).color(tint(0.5));
        col()
            .key(format!("weekday-{i}"))
            .size(CELL, 29.0)
            .items_center()
            .justify_center()
            .child(name)
    });
    let weeks = days.chunks(7).enumerate().map(|(w, week)| {
        row().children(week.iter().enumerate().map(|(d, day)| {
            let color = match day {
                Day { today: true, .. } => FG,
                Day {
                    other_month: true, ..
                } => tint(0.5),
                Day { weekend: true, .. } => Color::srgb(0x9b9b9d),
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
            col()
                .key(format!("day-{w}-{d}"))
                .size(CELL - 4.0, CELL - 4.0)
                .mx(2.0)
                .my(2.0)
                // Text of an odd height goes to the upper of the two middles.
                .pb(1.0)
                .items_center()
                .justify_center()
                .radius(CELL / 2.0)
                .fill(if day.today {
                    accent
                } else {
                    Color::TRANSPARENT
                })
                .child(line(format!("{:02}", day.number), style).color(color))
        }))
    });
    col()
        .key("calendar")
        .role("group")
        .label(title.to_owned())
        .w(CALENDAR_WIDTH)
        .child(head)
        .child(row().children(names))
        .children(weeks)
}

/// A button that turns the pages of a [`calendar`].
pub fn calendar_pager(key: &str, label: &str, icon: &str) -> El {
    pressable(col(), key, label)
        .size(ROUND_BUTTON, ROUND_BUTTON)
        .items_center()
        .justify_center()
        .radius(ROUND_BUTTON / 2.0)
        .hover_fill(Color::srgb(0x444448))
        .child(symbolic(icon, 16.0, FG))
}

/// What a list of notifications shows when there are none.
pub fn placeholder(icon: &str, title: &str) -> El {
    col()
        .grow(1.0)
        .w_full()
        .items_center()
        .justify_center()
        .child(symbolic(icon, 96.0, tint(0.45)).mb(12.0))
        .child(line(title, large(700.0)).color(tint(0.45)))
}

/// A small filled button, such as Clear. Greyed when it isn't `enabled`.
pub fn text_button(key: &str, label: &str, enabled: bool) -> El {
    let button = pressable(row(), key, label)
        .h(28.0)
        .px(24.0)
        .items_center()
        .radius(14.0)
        .disabled(!enabled)
        .fill(Color::srgb(if enabled { 0x47474b } else { 0x404043 }));
    let (button, color) = match enabled {
        true => (button.hover_fill(Color::srgb(0x515155)), FG),
        false => (button, tint(0.5)),
    };
    button.child(line(label, bold()).color(color).a11y_hidden())
}

/// A part of the date menu with a title, such as Add World Clocks. Give it a width.
pub fn section(key: &str, title: &str) -> El {
    pressable(col(), key, title)
        .padding(13.0)
        .pb(19.0)
        .radius(12.0)
        .fill(Color::srgb(0x3f3f44))
        .hover_fill(Color::srgb(0x4b4b50))
        .child(line(title, bold()).a11y_hidden())
}

// Notifications.

/// What a [`message`] says.
#[derive(Clone, Copy, Debug, Default)]
pub struct Message<'a> {
    /// The app it is from, and its symbolic icon.
    pub source: &'a str,
    /// See `source`.
    pub icon: &'a str,
    /// When it came, such as Just now.
    pub time: &'a str,
    /// The first line.
    pub title: &'a str,
    /// The rest, which may be empty.
    pub body: &'a str,
}

/// A notification's card. `picture` is 48 points square and goes before the text, and `close` is
/// the button in its corner. Buttons go below, as children.
pub fn message(m: Message<'_>, picture: Option<El>, close: El) -> El {
    let Message {
        source,
        icon,
        time,
        title,
        body,
    } = m;
    let secondary = Color::srgb(0xb2b2b4);
    let head = row()
        .w_full()
        .h(34.0)
        .pl(6.0)
        .pr(3.0)
        .gap(6.0)
        .items_center()
        .child(symbolic(icon, 16.0, secondary))
        .child(line(source, bold()).color(secondary))
        .child(line(time, small(400.0)).color(secondary).grow(1.0))
        .child(close);
    let mut words = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(4.0)
        .child(line(title, bold()));
    if !body.is_empty() {
        let body = text(body.to_owned());
        words = words.child(body.font(self::body()).color(FG).max_lines(6));
    }
    let content = row()
        .w_full()
        .px(6.0)
        .pt(7.0)
        .pb(5.0)
        .gap(12.0)
        .items_center();
    let content = match picture {
        Some(picture) => content.child(picture),
        None => content,
    };
    col()
        .w_full()
        .padding(7.0)
        .radius(16.0)
        .fill(Color::srgb(BANNER))
        .child(head)
        .child(content.child(words))
}

/// The picture of a notification that only has a symbolic icon.
pub fn message_icon(icon: &str) -> El {
    col()
        .size(48.0, 48.0)
        .items_center()
        .justify_center()
        .radius(24.0)
        .fill(tint(0.07))
        .child(symbolic(icon, 32.0, FG))
}

/// A round button in a [`message`]'s corner.
pub fn message_button(key: &str, label: &str, icon: &str) -> El {
    pressable(col(), key, label)
        .size(28.0, 28.0)
        .items_center()
        .justify_center()
        .radius(14.0)
        .fill(tint(0.15))
        .hover_fill(tint(0.25))
        .child(symbolic(icon, 16.0, FG))
}

/// Floats a [`message`] over windows. Its surface is [`BANNER_MARGIN`] bigger all around.
pub fn banner(message: El) -> El {
    let shadow = Shadow {
        y: 2.0,
        blur: 4.0,
        spread: 2.0,
        color: Color::BLACK.alpha(0.2),
        ..Shadow::default()
    };
    col()
        .w_full()
        .padding(BANNER_MARGIN)
        .child(message.box_shadow(shadow))
}

// The overview.

/// The search entry. Give it an icon and a text field; `active` while it has text.
pub fn search_entry(active: bool) -> El {
    let entry = row().h(40.0).px(9.0).gap(12.0).items_center().radius(20.0);
    match active {
        true => entry
            .fill(Color::srgb(0x43454d))
            .border(2.0, Color::srgb(0x86b5ef).alpha(0.8)),
        false => entry
            .fill(Color::srgb(0x404045))
            .hover_fill(Color::srgb(0x4a4a50)),
    }
}

/// The colour of text over the overview.
pub fn overview_text() -> Color {
    Color::srgb(OVERVIEW_FG)
}

/// The colour of a [`search_entry`]'s icon and text.
pub fn search_color(active: bool) -> Color {
    Color::srgb(OVERVIEW_FG).alpha(if active { 1.0 } else { 0.7 })
}

/// An app's icon with nothing around it; a stand-in when there is none.
pub fn app_icon(picture: Option<&Pixels>, size: f32) -> El {
    match picture {
        Some(pixels) => el().size(size, size).pixels(pixels).a11y_hidden(),
        None => symbolic("application-x-executable-symbolic", size, tint(0.7)),
    }
}

/// An app in the grid (64 point icons) and in search results (96), with its name below.
pub fn app_tile(key: &str, name: &str, picture: Option<&Pixels>, icon: f32, selected: bool) -> El {
    // 12 points of padding, and room for a line of text 6 points below the icon.
    let size = icon + 25.0 + 24.0;
    pressable(col(), key, name)
        .size(size, size)
        .padding(12.0)
        .gap(7.0)
        .items_center()
        .radius(24.0)
        .fill(if selected {
            Color::srgb(0x35353b)
        } else {
            Color::TRANSPARENT
        })
        .hover_fill(tint(0.1))
        // The margin keeps the icon on whole pixels, as the room beside it is odd.
        .child(app_icon(picture, icon).mr(1.0))
        .child(
            row().max_w(size - 24.0).child(
                line(name, body())
                    .color(Color::srgb(OVERVIEW_FG))
                    .a11y_hidden(),
            ),
        )
}

/// The dash's icons, and the room each has.
pub const DASH_ICON: f32 = 64.0;
/// See [`DASH_ICON`].
pub const DASH_ITEM: f32 = DASH_ICON + 12.0 + 4.0;

/// How big a [`dash`] with this many items is.
pub fn dash_size(items: usize, separator: bool) -> (f32, f32) {
    let line = if separator { 9.0 } else { 0.0 };
    (
        items as f32 * DASH_ITEM + line + 20.0,
        DASH_ICON + 12.0 + 24.0,
    )
}

/// The dash: a row of [`dash_item`]s.
pub fn dash() -> El {
    row()
        .h(DASH_ICON + 12.0 + 24.0)
        .px(10.0)
        .items_center()
        .radius(28.0)
        .fill(Color::srgb(DASH))
}

/// Between favourite apps and those that are only running.
pub fn dash_separator() -> El {
    el().size(1.0, 64.0)
        .mx(4.0)
        .fill(Color::srgb(OVERVIEW_FG).alpha(0.1))
}

/// An item of the [`dash`]: `icon` is [`DASH_ICON`] big. A dot marks a `running` app.
pub fn dash_item(key: &str, label: &str, icon: El, running: bool, on: bool) -> El {
    const SIDE: f32 = DASH_ICON + 12.0;
    let item = pressable(col(), key, label)
        .size(SIDE, SIDE)
        .mx(2.0)
        .items_center()
        .justify_center()
        .radius(16.0)
        .fill(tint(if on { 0.1 } else { 0.0 }))
        .hover_fill(tint(if on { 0.13 } else { 0.06 }))
        .child(icon);
    if !running {
        return item;
    }
    let dot = el()
        .size(5.0, 5.0)
        .radius(2.5)
        .fill(Color::srgb(OVERVIEW_FG));
    item.child(dot.absolute((SIDE - 5.0) / 2.0, SIDE - 2.0))
}

/// The size of the app icon over a window in the overview.
pub const WINDOW_ICON: f32 = 64.0;
/// The size of [`window_close`], which goes in the middle of the window's corner.
pub const WINDOW_CLOSE: f32 = 32.0;
/// The height of a [`window_caption`].
pub const WINDOW_CAPTION: f32 = 33.0;

/// Where a window's icon goes: 70% of it is over the bottom edge of `[x, y, w, h]`.
pub fn window_icon_at([x, y, w, h]: [f32; 4]) -> (f32, f32) {
    (x + (w - WINDOW_ICON) / 2.0, y + h - WINDOW_ICON * 0.7)
}

/// The title of the window under the pointer. It goes 6 points below its icon.
pub fn window_caption(title: &str) -> El {
    row()
        .h(WINDOW_CAPTION)
        .px(13.0)
        .items_center()
        .radius(WINDOW_CAPTION / 2.0)
        .fill(Color::BLACK.alpha(0.9))
        .border(1.0, tint(0.1))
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
    pressable(col(), key, label)
        .size(WINDOW_CLOSE, WINDOW_CLOSE)
        .items_center()
        .justify_center()
        .radius(WINDOW_CLOSE / 2.0)
        .fill(Color::srgb(0x3f3f46).alpha(0.98))
        .hover_fill(Color::srgb(0x505059).alpha(0.98))
        .box_shadow(Shadow {
            y: 2.0,
            blur: 4.0,
            color: Color::BLACK.alpha(0.2),
            ..Shadow::default()
        })
        .child(symbolic(icon, 24.0, overview_text()))
}

// Over windows.

/// The pill of the on-screen display: a 32 point icon, a text, or what you add.
pub fn osd(key: &str, label: &str) -> El {
    row()
        .key(key.to_owned())
        .role("status")
        .label(label.to_owned())
        .h(OSD_HEIGHT)
        .px(19.0)
        .gap(12.0)
        .items_center()
        .radius(OSD_HEIGHT / 2.0)
        .fill(Color::srgb(OSD))
        .border(1.0, tint(0.02))
}

/// Where the active workspace is among `count`, shown for a moment after switching.
pub fn workspace_switcher(count: usize, active: usize) -> El {
    let label = format!("Workspace {} of {count}", active + 1);
    osd("workspace-switcher", &label).children((0..count).map(|i| {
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
    }))
}

/// The card behind the windows or apps that Alt+Tab goes through.
pub fn switcher() -> El {
    col()
        .padding(13.0)
        .items_center()
        .radius(28.0)
        .fill(Color::srgb(OSD))
        .border(1.0, tint(0.02))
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
    col()
        .key(key.to_owned())
        .label(label.to_owned())
        .size(size, size)
        .padding(6.0)
        .items_center()
        .radius(16.0)
        .fill(tint(if selected { 0.2 } else { 0.0 }))
        .child(app_icon(picture, icon))
        .child(
            row()
                .max_w(size - 12.0)
                .child(line(name, body()).a11y_hidden()),
        )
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
                panel_button("activities", "Activities", 12.0, false).child(workspace_dots(2, 0)),
            ))
            .child(panel_button("clock", "Date and Time", 12.0, false).child(panel_text("13:37")))
            .child(
                panel_side().justify_end().child(
                    panel_button("system", "System", 9.0, true)
                        .on_press(|d: &mut Demo| d.opened += 1)
                        .child(panel_icon("x")),
                ),
            );
        let toggle = quick_toggle("dark", "Dark Style", "x", d.dark, None)
            .on_press(|d: &mut Demo| d.dark = !d.dark);
        col().size(1280.0, 800.0).child(bar).child(toggle)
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
    fn sizes_match_the_parts() {
        // Three favourites and Show Apps, as GNOME Shell lays them out.
        assert_eq!(dash_size(4, false), (340.0, 100.0));
        assert_eq!(menu_size((364.0, 158.0), QUICK_PADDING), (414.0, 208.0));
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
}
