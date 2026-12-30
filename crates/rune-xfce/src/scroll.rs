//! What is taller than its place.

use std::cell::RefCell;
use std::collections::HashMap;

use rune::{El, OverscrollBehavior, ScrollSpec, col, el};
use rune_desktop::{App, Build};

use crate::style::Style;

thread_local! {
    /// The offset, the room that is left to scroll and the height of what is seen, by key.
    static AT: RefCell<HashMap<String, [f32; 3]>> = RefCell::default();
}

/// `content` in a place it can be scrolled in, with GTK's thin bar over its side
/// (`GtkScrolledWindow`). It takes the height it gets. With `follow` it stays at the end while
/// `content` grows, until someone scrolls up.
pub fn scrolled<A: App>(b: &Build<'_, A>, key: &str, follow: bool, content: El) -> El {
    let own = key.to_owned();
    let view = col()
        .key(key.to_owned())
        .w_full()
        .min_h(0.0)
        .grow(1.0)
        .shrink()
        .scroll(ScrollSpec {
            stick_bottom: follow,
        })
        .overscroll_behavior(OverscrollBehavior::None)
        .on_scroll_offset_handler(move |_, at, tx| {
            let now = [at.offset[1], at.max[1], at.viewport[1]];
            let before = AT.with_borrow_mut(|all| all.insert(own.clone(), now));
            if before == Some(now) {
                tx.live_only();
            }
        })
        .child(content);
    let mut place = col().w_full().min_h(0.0).grow(1.0).shrink().child(view);
    let at = AT.with_borrow(|all| all.get(key).copied());
    if let Some([offset, max, seen]) = at.filter(|at| at[1] > 0.5) {
        const EDGE: f32 = 2.0;
        let track = seen - 2.0 * EDGE;
        let length = (track * seen / (seen + max)).clamp(40.0f32.min(track), track);
        let top = EDGE + (track - length) * (offset / max).clamp(0.0, 1.0);
        let s = Style::of(b);
        place = place.child(
            el().pin(None, Some(top), Some(EDGE), None)
                .size(5.0, length)
                .radius(2.5)
                .fill(s.fg)
                .border(1.0, s.base)
                .opacity(0.4)
                .a11y_hidden(),
        );
    }
    place
}
