//! The surfaces of a window.

use rune::{Color, El, OverscrollBehavior, ScrollSpec, col, row, text};
use rune_desktop::{App, Build};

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

/// Shows as much of `content` as there is room for, and scrolls to the rest.
pub fn scroll(key: &str, content: El) -> El {
    viewport(key, ScrollSpec::default(), content)
}

/// Like [`scroll`], and stays at the end as `content` grows.
pub fn scroll_end(key: &str, content: El) -> El {
    viewport(key, ScrollSpec::stick_bottom(), content)
}

fn viewport(key: &str, spec: ScrollSpec, content: El) -> El {
    col()
        .key(key.to_owned())
        .w_full()
        .grow(1.0)
        .shrink()
        .flex_basis(0.0)
        .min_h(0.0)
        .scroll(spec)
        .overscroll_behavior(OverscrollBehavior::None)
        .child(content)
}
