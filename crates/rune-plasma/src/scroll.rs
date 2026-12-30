use std::cell::RefCell;
use std::collections::HashMap;

use rune::{Color, Drag, El, OverscrollBehavior, Phase, ScrollPos, ScrollSpec, Tx, col, el, row};
use rune_headless::scroll_bar::{ThumbGeometry, offset_along, thumb_along};

use crate::icon::arrow;
use crate::style::{Style, blend};
use crate::{App, Build, Shell};

/// How wide a bar is.
const BAR: f32 = 14.0;
/// How tall the button at an end of a bar is.
const END: f32 = 14.0;
const LEAST_THUMB: f32 = 26.0;
/// How far a button scrolls.
const STEP: f32 = 60.0;

thread_local! {
    /// Where each view is, by its key. Rune says so after it laid the view out.
    static PLACES: RefCell<HashMap<String, ScrollPos>> = RefCell::default();
}

fn place(key: &str) -> Option<ScrollPos> {
    PLACES.with_borrow(|p| p.get(key).copied())
}

/// The height of the view called `key`, once it was laid out.
pub(crate) fn height(key: &str) -> Option<f32> {
    place(key).map(|p| p.viewport[1])
}

/// `content` in all the room there is, with a bar beside it when it is taller than that.
/// `key` names the view for `Tx::scroll_to` and the like.
pub fn scroll_view<A: App>(b: &Build<'_, A>, key: &str, content: El) -> El {
    scrolled(b, key, content, ScrollSpec::default())
}

/// A [`scroll_view`] that stays at its end while `content` grows, as a log does, until it is
/// scrolled up.
pub fn growing_view<A: App>(b: &Build<'_, A>, key: &str, content: El) -> El {
    scrolled(b, key, content, ScrollSpec::stick_bottom())
}

fn scrolled<A: App>(b: &Build<'_, A>, key: &str, content: El, spec: ScrollSpec) -> El {
    let view = col()
        .key(key.to_owned())
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .scroll(spec)
        .overscroll_behavior(OverscrollBehavior::None)
        .child(content);
    with_bar(b, key, view)
}

/// Puts the bar of the viewport `view` beside it.
pub(crate) fn with_bar<A: App>(b: &Build<'_, A>, key: &str, view: El) -> El {
    let own = key.to_owned();
    let view = view.on_scroll_offset_state(move |_: &mut Shell<A>, at, _| {
        PLACES.with_borrow_mut(|p| p.insert(own.clone(), at));
    });
    let e = row().grow(1.0).w_full().min_h(0.0).child(view);
    match place(key).filter(|p| p.max[1] > 0.5) {
        Some(at) => e.child(bar(&Style::of(&b.look), key, at)),
        None => e,
    }
}

fn bar(s: &Style, key: &str, at: ScrollPos) -> El {
    let track = (at.viewport[1] - 2.0 * END).max(0.0);
    let thumb = thumb_along(at, track, LEAST_THUMB, 1, 1.0);
    let line = s.frame_border();
    let (own, max) = (key.to_owned(), at.max[1]);
    let end = |up: bool| {
        let (own, to) = (own.clone(), at.offset[1] + if up { -STEP } else { STEP });
        row()
            .key(format!("{own}-{}", if up { "up" } else { "down" }))
            .size(BAR, END)
            .center()
            .fill(s.button)
            .hover(s.highlight.alpha(0.15))
            .press(s.highlight.alpha(0.3))
            .border_sides([1.0, 0.0, 1.0, 0.0], line)
            .child(arrow(up, blend(s.view, s.text, 0.62)))
            .on_press(move |tx: &mut Tx| tx.scroll_to(own.clone(), 0.0, to.clamp(0.0, max)))
    };
    let groove = el()
        .key(format!("{key}-track"))
        .size(BAR, track)
        .fill(blend(s.view, Color::BLACK, 0.047))
        .child(
            el().absolute(1.0, thumb.offset)
                .size(BAR - 1.0, thumb.length)
                .fill(s.button)
                .hover(s.highlight.alpha(0.15))
                .border_sides([1.0, 0.0, 1.0, 0.0], line),
        );
    let groove = groove.on_drag_any(drag(key.to_owned(), at, track, thumb));
    col()
        .key(format!("{key}-bar"))
        .size(BAR, at.viewport[1])
        .a11y_hidden()
        .children([end(true), groove, end(false)])
        .child(el().absolute(0.0, 0.0).size(1.0, at.viewport[1]).fill(line))
}

/// Moves the thumb along, or puts its middle where the track was pressed.
fn drag(
    key: String,
    at: ScrollPos,
    track: f32,
    thumb: ThumbGeometry,
) -> impl Fn(&mut Drag, &mut Tx) {
    move |d, tx| {
        if d.phase == Phase::Down {
            d.data = match thumb.contains(d.y) {
                true => d.y - thumb.offset,
                false => thumb.length / 2.0,
            };
        }
        let to = offset_along(at, track, d.y - d.data, LEAST_THUMB, 1, 1.0);
        tx.scroll_to_instant(key.clone(), 0.0, to);
    }
}
