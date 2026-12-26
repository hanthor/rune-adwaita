//! What scrolls, and the bar that stays beside it for who turned GNOME's overlay scrolling off.
//! The bar is Rune's own, with GTK's sizes and colours.

use std::collections::HashMap;

use rune::*;
use rune_kit_core::{ScrollBar, ScrollBarStyle};

use super::{DashLook, look, pick, tint};

/// How much of a list's width the bar takes, with the space on both its sides.
pub const SCROLL_BAR: f32 = 20.0;
/// How thick the part that moves is, and the least it has of the bar's length.
const THUMB: (f32, f32) = (8.0, 40.0);

/// The lists of a surface that are longer than their room, with how far each is scrolled, of 1.
#[derive(Default)]
struct Long(HashMap<&'static str, Live<f32>>);

/// Makes a list scroll that has its size and children. `key` is its own in its surface, and `end`
/// the padding it has at its end.
///
/// With [`Look::scroll_bars`](super::Look::scroll_bars) it has a bar there while it is longer than
/// its room, and what is in it gets that much narrower.
pub fn scrolling(list: El, key: &'static str, end: f32) -> El {
    let list = list.key(key).scroll(ScrollSpec::default());
    if !look().scroll_bars {
        return list;
    }
    match is_long(key) {
        true => with_bar(list.pr(end + SCROLL_BAR), key, 1, style(SCROLL_BAR, 0.0)),
        false => with_bar(list, key, 1, style(SCROLL_BAR, 0.0)),
    }
}

/// The same for what can't get narrower: the bar goes in the middle of the `margin` at its end.
pub fn scrolling_beside(list: El, key: &'static str, margin: f32) -> El {
    let list = list.key(key).scroll(ScrollSpec::default());
    if !look().scroll_bars {
        return list;
    }
    let past = -(SCROLL_BAR + margin) / 2.0;
    with_bar(list, key, 1, style(SCROLL_BAR, 0.0).track_offset(0.0, past))
}

/// Makes a [`dash`](super::dash) scroll that has its size and items. Its bar goes in its padding.
pub fn scrolling_dash(dash: El, of: DashLook) -> El {
    let dash = match of.vertical() {
        true => dash.scroll(ScrollSpec::default()),
        false => dash.scroll_x().scroll_x_wheel(true),
    };
    if !look().scroll_bars {
        return dash;
    }
    // Not where its corners are round.
    let style = style(12.0, if of.flat { 0.0 } else { 20.0 });
    let key = "dash-items";
    match of.vertical() {
        true => with_bar(dash.key(key), key, 1, style),
        false => with_bar(dash.key(key), key, 0, style.horizontal()),
    }
}

fn is_long(key: &str) -> bool {
    runtime_slot(Long::default, None)
        .borrow()
        .0
        .contains_key(key)
}

/// `axis` is 1 for what goes down, and 0 for what goes sideways.
fn with_bar(list: El, key: &'static str, axis: usize, style: ScrollBarStyle) -> El {
    let long = runtime_slot(Long::default, None);
    // Rune's bar says nothing to assistive technology. GTK's does, without a name.
    let said = long.borrow().0.get(key).map(|at| {
        el().key("lasting-bar")
            .role("scrollbar")
            .range_value(0.0, 0.0, 1.0)
            .live_range_value(at)
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
    });
    let moved = move |_: StateAccess<'_>, pos: ScrollPos, tx: &mut Tx| {
        let lists = &mut long.borrow_mut().0;
        let at = pos.offset[axis] / pos.max[axis].max(1.0);
        // Only a bar that comes or goes needs the surface laid out again.
        let same = match (lists.get(key), pos.max[axis] >= 1.0) {
            (Some(live), true) => {
                live.set(at);
                true
            }
            (None, true) => lists.insert(key, Live::new(at)).is_some(),
            (_, false) => lists.remove(key).is_none(),
        };
        if same {
            tx.live_only();
        }
    };
    let list = list.on_scroll_offset_handler(moved);
    list.scroll_bar_styled(style).children(said)
}

/// A bar `thick` with the space on both sides, that ends so far from the ends of what scrolls.
fn style(thick: f32, ends: f32) -> ScrollBarStyle {
    let [rest, hover, press] = pick([0.2, 0.4, 0.6], [0.4, 0.6, 0.8]).map(tint);
    let around = (thick - THUMB.0) / 2.0;
    ScrollBarStyle::native(rest, hover)
        .thumb_press(press)
        .webkit_parts(thick, around, ends)
        .min_thumb(THUMB.1 + 2.0 * around)
        .inside()
        .always_visible()
}
