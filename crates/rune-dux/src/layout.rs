//! The surfaces of a window.

use std::cell::RefCell;
use std::collections::HashMap;

use rune::{Color, El, OverscrollBehavior, ScrollSpec, col, el, row, text};
use rune_desktop::{App, Build, icon};

use crate::theme::*;

/// The whole window.
pub fn page<A: App>(b: &mut Build<'_, A>) -> El {
    let t = Theme::new(b.look);
    b.foreground(t.text);
    b.focus_ring(1.5, 3.0, t.primary);
    b.press_on_return();
    col().w_full().h_full().fill(t.surface)
}

/// A panel (`DankCard`), with a title in the primary colour unless `title` is empty.
pub fn card<A: App>(b: &Build<'_, A>, title: &str, content: impl IntoIterator<Item = El>) -> El {
    let t = Theme::new(b.look);
    let mut card = col()
        .w_full()
        .padding(SPACE_M)
        .gap(SPACE_XS)
        .radius(RADIUS_M)
        .fill(t.surface_high)
        .role("group");
    if !title.is_empty() {
        let title = title.to_owned();
        card = card.label(title.clone());
        card = card.child(
            text(title)
                .font(t.label())
                .color(t.primary)
                .wrap()
                .role("heading"),
        );
    }
    card.children(content)
}

/// The symbolic icon `name` in a circle `size` wide, tinted with `color` or the primary colour.
pub fn icon_circle<A: App>(b: &Build<'_, A>, name: &str, size: f32, color: Option<Color>) -> El {
    let t = Theme::new(b.look);
    let (fill, content) = match color {
        Some(color) => (color.alpha(0.16), color),
        None => (t.primary_container, t.on_primary_container),
    };
    let circle = row().size(size, size).radius(size / 2.0).center();
    circle
        .fill(fill)
        .a11y_hidden()
        .child(icon::symbolic(name, (size * 0.5).round(), content))
}

/// A fact: a picture, what it is about, and what it is.
pub fn tile<A: App>(b: &Build<'_, A>, picture: El, name: &str, value: &str) -> El {
    let t = Theme::new(b.look);
    let name = text(name.to_owned()).font(t.small()).color(t.text_variant);
    let value = text(value.to_owned()).font(t.label()).color(t.text);
    let lines = col()
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .gap(SPACE_XXS)
        .child(name.wrap().w_full())
        .child(value.wrap_anywhere().w_full().selectable(true));
    row()
        .w_full()
        .min_h(LIST_ITEM)
        .items_center()
        .gap(SPACE_M)
        .px(SPACE_M)
        .py(SPACE_S)
        .radius(RADIUS_M)
        .fill(t.surface_container)
        .role("group")
        .child(picture)
        .child(lines)
}

/// Something to know about, on a tint of `color`.
pub fn notice(color: Color, content: El) -> El {
    row()
        .w_full()
        .padding(SPACE_M)
        .radius(RADIUS_M)
        .fill(color.alpha(0.12))
        .role("group")
        .child(content)
}

/// Shows as much of `content` as there is room for, and scrolls to the rest, with a thin bar
/// over the side that says how much there is.
pub fn scroll<A: App>(b: &Build<'_, A>, key: &str, content: El) -> El {
    viewport(b, key, ScrollSpec::default(), content)
}

/// Like [`scroll`], and stays at the end as `content` grows.
pub fn scroll_end<A: App>(b: &Build<'_, A>, key: &str, content: El) -> El {
    viewport(b, key, ScrollSpec::stick_bottom(), content)
}

thread_local! {
    /// The offset, the room that is left to scroll and the height of what is seen, by key.
    static AT: RefCell<HashMap<String, [f32; 3]>> = RefCell::default();
}

fn viewport<A: App>(b: &Build<'_, A>, key: &str, spec: ScrollSpec, content: El) -> El {
    let fill = |e: El| e.w_full().grow(1.0).shrink().flex_basis(0.0).min_h(0.0);
    let own = key.to_owned();
    let view = fill(col().key(key.to_owned()))
        .scroll(spec)
        .overscroll_behavior(OverscrollBehavior::None)
        .on_scroll_offset_handler(move |_, at, tx| {
            let now = [at.offset[1], at.max[1], at.viewport[1]];
            let before = AT.with_borrow_mut(|all| all.insert(own.clone(), now));
            if before == Some(now) {
                tx.live_only();
            }
        })
        .child(content);
    let place = fill(col()).child(view);
    let at = AT.with_borrow(|all| all.get(key).copied());
    let Some([offset, max, seen]) = at.filter(|at| at[1] > 0.5) else {
        return place;
    };
    let track = seen - 2.0 * SPACE_S;
    let length = (track * seen / (seen + max)).clamp(32.0f32.min(track), track);
    let top = SPACE_S + (track - length) * (offset / max).clamp(0.0, 1.0);
    place.child(
        el().pin(None, Some(top), Some(3.0), None)
            .size(4.0, length)
            .radius(2.0)
            .fill(Theme::new(b.look).outline.alpha(0.6))
            .a11y_hidden(),
    )
}
