//! The app grid's pages and folders, the menu of an app, and what the dash shows while it is used.

use rune::*;

use super::{
    DashLook, body, line, menu_colors, outlined, outlined_if, overview_text, pick, pressable, ring,
    separator, tint, type_scale,
};
use crate::icon::symbolic;

/// A folder in the app grid: `picture` is `icon` points big, as is an app's in
/// [`app_tile`](super::app_tile).
pub fn folder_tile(key: &str, name: &str, picture: El, icon: f32) -> El {
    let size = icon + 25.0 + 24.0;
    let style = super::glass().overview;
    let (fill, hover) = pick((0x353539, 0x444447), (0x353535, 0x3e3e3e));
    let (fill, hover) = (Color::srgb(fill), Color::srgb(hover));
    let color = style.map_or(overview_text(), |s| s.text);
    let tile = pressable(col(), key, name)
        .size(size, size)
        .padding(12.0)
        .gap(7.0)
        .items_center()
        .radius(24.0)
        .fill(style.map_or(fill, |s| s.fill))
        .hover_fill(style.map_or(hover, |s| s.hover))
        .child(picture.mr(1.0))
        .child(
            row()
                .max_w(size - 24.0)
                .child(line(name, body()).color(color).a11y_hidden()),
        );
    outlined(tile)
}

/// The height of a [`page_dot`] with the space around it.
pub const PAGE_DOT: f32 = 28.0;

/// One of the dots under pages: the page that is shown has a bigger and brighter one. `part` is how
/// much of its page is seen, which it gets to with `motion`.
pub fn page_dot(key: &str, label: &str, on: bool, part: f32, motion: Anim) -> El {
    const OFF: (f32, f32) = (128.0 / 255.0, 2.0 / 3.0);
    let between = |off: f32| off + (1.0 - off) * part.clamp(0.0, 1.0);
    let dot = el()
        .size(10.0, 10.0)
        .radius(5.0)
        .fill(overview_text())
        .opacity(between(OFF.0))
        .opacity_motion(motion)
        .scale(between(OFF.1))
        .scale_motion(motion);
    let button = pressable(col(), key, label)
        .size(34.0, PAGE_DOT)
        .items_center()
        .pt(6.0)
        .child(dot);
    match on {
        true => button.current(Current::Page),
        false => button,
    }
}

/// The round arrow at the side of pages.
pub fn page_arrow(key: &str, label: &str, icon: &str) -> El {
    let arrow = pressable(col(), key, label)
        .size(60.0, 60.0)
        .items_center()
        .justify_center()
        .radius(30.0)
        .fill(Color::srgb(pick(0x222226, 0x000000)))
        .hover_fill(Color::srgb(pick(0x2f2f34, 0x313131)))
        .child(symbolic(icon, 16.0, overview_text()));
    outlined_if(false, arrow)
}

/// The size of a [`folder_card`].
pub const FOLDER_CARD: (f32, f32) = (722.0, 720.0);

/// The dialog of an open folder.
pub fn folder_card(name: &str) -> El {
    let card = col()
        .key("folder")
        .role("dialog")
        .label(name.to_owned())
        .size(FOLDER_CARD.0, FOLDER_CARD.1)
        .radius(64.0)
        .fill(Color::srgb(pick(0x38383b, 0x252525)))
        .border(pick(1.0, 2.0), overview_text().alpha(pick(0.1, 0.4)));
    super::behind(card, super::glass().folder)
}

/// What the name of a folder is written in.
pub fn folder_name() -> TextStyle {
    type_scale(1.818, 800.0)
}

/// Around the field that changes it.
pub fn folder_entry() -> El {
    row()
        .size(332.0, 51.0)
        .px(9.0)
        .items_center()
        .radius(8.0)
        .fill(Color::srgb(pick(0x404045, 0x232323)))
        .border(2.0, ring())
}

/// The button beside a folder's name.
pub fn folder_button(key: &str, label: &str, icon: &str) -> El {
    let button = pressable(col(), key, label)
        .size(40.0, 40.0)
        .items_center()
        .justify_center()
        .radius(20.0)
        .fill(Color::srgb(pick(0x49494c, 0x535353)))
        .hover_fill(Color::srgb(pick(0x58585e, 0x5b5b5b)))
        .child(symbolic(icon, 16.0, overview_text()));
    outlined(button)
}

/// The menu of an app, to put [`app_menu_row`]s in.
pub fn app_menu(label: &str) -> El {
    let (fill, border) = menu_colors();
    col()
        .key("app-menu")
        .role("menu")
        .label(label.to_owned())
        .padding(7.0)
        .radius(20.0)
        .fill(fill)
        .border(1.0, border)
        .shadow(2.0, 4.0, Color::srgb(0).alpha(0.2))
}

/// A row of an [`app_menu`], as high as a [`window_menu_row`](super::window_menu_row).
pub fn app_menu_row(key: &str, label: &str) -> El {
    pressable(row(), key, label)
        .role("menuitem")
        .w_full()
        .h(super::window_menu_row_height())
        .px(12.0)
        .items_center()
        .radius(12.0)
        .hover_fill(Color::srgb(pick(0x535359, 0x4d4d4d)))
        .focus_fill(Color::srgb(pick(0x535359, 0x4d4d4d)))
        .no_focus_ring()
        .child(line(label, body()).a11y_hidden())
}

/// A line between rows with a name in front, as high as a
/// [`window_menu_line`](super::window_menu_line).
pub fn app_menu_heading(label: &str) -> El {
    row()
        .w_full()
        .h(super::WINDOW_MENU_LINE)
        .px(12.0)
        .gap(12.0)
        .items_center()
        .child(line(label, type_scale(1.0, 700.0)).color(tint(0.5)))
        .child(el().grow(1.0).h(1.0).fill(separator()))
}

/// The room the dash makes for an app that is dragged over it. GNOME 51 paints nothing there, but
/// Blur my Shell's styles do.
pub fn dash_room(look: DashLook) -> El {
    let (width, height) = look.turned(look.icon, look.icon / 2.0);
    let mark = el().size(width, height).radius(8.0);
    let mark = match super::glass::dash_style() {
        Some(_) => mark.fill(super::dash_text().alpha(0.2)),
        None => mark,
    };
    col()
        .key("dash-room")
        .size(look.item(), look.item())
        .items_center()
        .justify_center()
        .child(mark)
}

/// The height of a [`dash_label`].
pub const DASH_LABEL: f32 = 33.0;

/// The name over an item of the dash.
pub fn dash_label(name: &str) -> El {
    row()
        .h(DASH_LABEL)
        .px(13.0)
        .items_center()
        .radius(DASH_LABEL / 2.0)
        .fill(Color::BLACK.alpha(pick(0.9, 1.0)))
        .border(1.0, tint(pick(0.1, 0.4)))
        .child(line(name, body()))
}
