//! What says how far along something is, and what the keyboard does.

use rune::{El, GridTrack, el, row, text};
use rune_desktop::{App, Build};

use crate::theme::*;

/// A bar that is `fraction` full.
pub fn progress_bar<A: App>(b: &Build<'_, A>, label: &str, fraction: f32) -> El {
    let t = Theme::new(b.look);
    let fraction = fraction.clamp(0.0, 1.0);
    row()
        .w_full()
        .h(8.0)
        .radius(4.0)
        .fill(t.surface_highest)
        .role("progressbar")
        .label(label.to_owned())
        .a11y_value(format!("{:.0}%", fraction * 100.0))
        .grid_columns(&[
            GridTrack::new(0.0, fraction),
            GridTrack::new(0.0, 1.0 - fraction),
        ])
        .child(
            el().grid_place(0, 1, 0, 1)
                .h(8.0)
                .radius(4.0)
                .fill(t.primary),
        )
}

/// A dot for each of `count` steps. The one at `at` is wide, and the ones after it are dim.
pub fn step_dots<A: App>(b: &Build<'_, A>, at: usize, count: usize) -> El {
    let t = Theme::new(b.look);
    row()
        .gap(SPACE_S)
        .items_center()
        .a11y_hidden()
        .children((0..count).map(|i| {
            el().size(if i == at { 24.0 } else { 8.0 }, 8.0)
                .radius(4.0)
                .fill(if i <= at {
                    t.primary
                } else {
                    t.surface_highest
                })
        }))
}

/// A key, and what it does.
pub fn key_hint<A: App>(b: &Build<'_, A>, key: &str, what: &str) -> El {
    let t = Theme::new(b.look);
    let word = |s: &str| text(s.to_owned()).color(t.text_variant).nowrap();
    row()
        .gap(SPACE_XS)
        .items_center()
        .child(
            row()
                .px(SPACE_S + ROUNDED)
                .py(SPACE_XS)
                .radius(RADIUS_XS)
                .fill(t.surface_high)
                .child(word(key).font(t.mono(t.small()))),
        )
        .child(word(what).font(t.small()))
}
