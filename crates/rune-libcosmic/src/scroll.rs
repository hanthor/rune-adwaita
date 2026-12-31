use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;

use rune::{El, Live, Phase, ScrollPos, ScrollSpec, col, el};
use rune_desktop::{App, Build};
use rune_headless::scroll_bar::{
    TrackPressAction, classify_track_press, offset_along, thumb_along,
};

use crate::style::Style;

const WIDTH: f32 = 8.0;
/// What the bar keeps free at its ends.
const INSET: f32 = 8.0;
const LEAST: f32 = 16.0;

/// What the scroll bar of a view keeps between frames.
struct Bar {
    at: Cell<ScrollPos>,
    thumb: Live<[f32; 4]>,
    shown: Live<f32>,
}

impl Default for Bar {
    fn default() -> Self {
        Self {
            at: Cell::default(),
            thumb: Live::new([0.0; 4]),
            shown: Live::new(0.0),
        }
    }
}

impl Bar {
    fn moved(&self, at: ScrollPos) {
        self.at.set(at);
        let thumb = thumb_along(at, at.viewport[1] - 2.0 * INSET, LEAST, 1, 0.0);
        self.thumb.set([0.0, thumb.offset, WIDTH, thumb.length]);
        self.shown.set(if at.max[1] > 0.5 { 1.0 } else { 0.0 });
    }
}

/// `content` in a view that takes the height there is and scrolls, with COSMIC's scroll bar over
/// its edge while there is more than fits. `content` is never shorter than the view. `key` must be unique in the window.
pub fn scrollable<A: App>(b: &Build<'_, A>, key: &str, content: El) -> El {
    let s = Style::of(b.look);
    let bars = rune::runtime_slot(HashMap::<String, Rc<Bar>>::new, None);
    let bar = bars.borrow_mut().entry(key.to_owned()).or_default().clone();
    let follow = bar.clone();
    let view = col()
        .key(key.to_owned())
        .w_full()
        .h_full()
        .scroll(ScrollSpec::default())
        .overscroll_behavior(rune::OverscrollBehavior::None)
        .on_scroll_offset(move |at| follow.moved(at))
        .child(content.grow(1.0));
    let thumb = el().absolute(0.0, 0.0).size(WIDTH, 0.0).radius(WIDTH / 2.0);
    let thumb = thumb.fill(s.neutral(6).alpha(0.7)).live_rect(&bar.thumb);
    let track = el()
        .pin(None, Some(INSET), Some(0.0), Some(INSET))
        .w(WIDTH)
        .radius(WIDTH / 2.0)
        .fill(s.component.alpha(0.7))
        .live_opacity(&bar.shown)
        .a11y_hidden()
        .child(thumb);
    let (key, dragged) = (key.to_owned(), bar);
    let track = track.on_drag_any(move |drag, tx| {
        let at = dragged.at.get();
        let height = at.viewport[1] - 2.0 * INSET;
        let to = |top: f32| offset_along(at, height, top, LEAST, 1, 0.0);
        let y = match drag.phase {
            Phase::Down => {
                let thumb = thumb_along(at, height, LEAST, 1, 0.0);
                match classify_track_press(drag.y, thumb, true, to) {
                    TrackPressAction::GrabThumb { offset, grab }
                    | TrackPressAction::Jump { offset, grab } => {
                        drag.data = grab;
                        offset
                    }
                    TrackPressAction::Page { .. } => return,
                }
            }
            _ => to(drag.y - drag.data),
        };
        tx.scroll_to_instant(key.clone(), 0.0, y);
    });
    let e = el().w_full().grow(1.0).shrink().min_h(0.0);
    e.child(view).child(track)
}
