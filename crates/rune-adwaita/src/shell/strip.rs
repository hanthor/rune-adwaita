//! Tuna Desktop's scrolling layout: where the user is on the strip of columns, in the top bar and
//! in a map over the windows, and the card of its tour.

use rune::*;

use super::{
    FG, bold, floating_color, glass, line, look, outlined, pick, pressable, tint, type_scale,
};
use crate::shell::behind;

/// How wide a [`panel_strip`] is, without the space around it.
pub const PANEL_STRIP: f32 = 64.0;

/// The part of the strip that is in view, on a track for all of it: `start` and `width` are in
/// points of [`PANEL_STRIP`]. The strip goes from left to right in every language.
pub fn panel_strip(label: &str, start: f32, width: f32) -> El {
    const HEIGHT: f32 = 6.0;
    let part = el()
        .absolute(start, 0.0)
        .size(width, HEIGHT)
        .radius(HEIGHT / 2.0)
        .fill(FG);
    el().key("strip")
        .role("img")
        .label(label.to_owned())
        .dir(Direction::Ltr)
        .size(PANEL_STRIP, HEIGHT)
        .shrink_by(0.0)
        .mx(6.0)
        .radius(HEIGHT / 2.0)
        .fill(tint(pick(0.35, 0.5)))
        .child(part)
}

/// The name of the workspace in the top bar, as long as some 20 letters.
pub fn panel_name(name: &str) -> El {
    let words = line(name, bold()).max_w(180.0 * look().text_scale);
    words.key("workspace-name").mx(6.0)
}

/// The colour the user gave the workspace, before its [`panel_name`].
pub fn panel_swatch(color: Color) -> El {
    el().size(10.0, 10.0)
        .shrink_by(0.0)
        .ml(6.0)
        .radius(5.0)
        .fill(color)
        .a11y_hidden()
}

/// What a [`strip_map`] adds to its content on every side.
pub const MAP_EDGE: f32 = 13.0;

/// The whole strip, `width` by `height`, in a pill. Its `columns` are [`map_column`]s, and `view`
/// is where the part in view begins and how wide that is.
pub fn strip_map(
    label: &str,
    (width, height): (f32, f32),
    columns: impl IntoIterator<Item = El>,
    view: (f32, f32),
) -> El {
    let frame = el()
        .absolute(view.0, 0.0)
        .size(view.1, height)
        .radius(10.0)
        .border(2.0, tint(pick(0.8, 1.0)));
    let strip = el()
        .dir(Direction::Ltr)
        .size(width, height)
        .children(columns)
        .child(frame);
    let pill = el()
        .key("strip-map")
        .role("img")
        .label(label.to_owned())
        .padding(MAP_EDGE)
        .radius(24.0)
        .fill(floating_color())
        .border(1.0, tint(pick(0.02, 0.4)))
        .child(strip);
    behind(pill, glass().osds)
}

/// A column of a [`strip_map`], `[x, y, width, height]` in it, with the icons of its windows. The
/// `selected` one has the user's colour.
pub fn map_column(
    [x, y, width, height]: [f32; 4],
    gap: f32,
    selected: Option<Color>,
    icons: impl IntoIterator<Item = El>,
) -> El {
    col()
        .absolute(x, y)
        .size(width, height)
        .gap(gap)
        .items_center()
        .justify_center()
        .radius(6.0)
        .fill(selected.unwrap_or(tint(pick(0.15, 0.3))))
        .children(icons)
}

/// How wide a [`tour_card`] is.
pub const TOUR_CARD: f32 = 300.0;

/// A card beside the windows that says what to try on them.
pub fn tour_card() -> El {
    let card = col()
        .key("tour")
        .w(TOUR_CARD)
        .padding(19.0)
        .gap(9.0)
        .radius(18.0)
        .fill(floating_color())
        .border(1.0, tint(pick(0.1, 0.5)));
    behind(card, glass().osds)
}

fn words(content: &str, style: TextStyle) -> El {
    text(content.to_owned())
        .font(style)
        .color(FG)
        .w_full()
        .wrap()
}

/// The heading of a [`tour_card`].
pub fn tour_title(title: &str) -> El {
    words(title, type_scale(1.2, 800.0)).key("title")
}

/// What a [`tour_card`] asks for.
pub fn tour_prompt(content: &str) -> El {
    words(content, bold()).key("prompt")
}

/// Something less important on a [`tour_card`].
pub fn tour_note(content: &str) -> El {
    words(content, type_scale(0.9, 400.0)).color(tint(pick(0.8, 1.0)))
}

/// A button of a [`tour_card`]. `label` is for who can't see what it belongs to.
pub fn tour_button(key: &str, label: &str, content: &str) -> El {
    let button = pressable(row(), key, label)
        .h(bold().line_height.max(25.0) + 12.0)
        .px(18.0)
        .items_center()
        .radius(9.0)
        .fill(tint(pick(0.1, 0.22)))
        .hover_fill(tint(pick(0.13, 0.24)))
        .focus_ring(2.0, -2.0, Color::srgb(0x79a0d0))
        .child(line(content, bold()).a11y_hidden());
    outlined(button)
}

/// The row of [`tour_button`]s at the end of a [`tour_card`].
pub fn tour_buttons(buttons: impl IntoIterator<Item = El>) -> El {
    let row = row().key("buttons").w_full().justify_end();
    row.gap(6.0).children(buttons)
}
