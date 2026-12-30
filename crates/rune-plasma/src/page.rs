use rune::{Align, El, col, el, row, text};

use crate::button::forget_letters;
use crate::scroll::{height, scroll_view};
use crate::style::{Style, units};
use crate::{App, Build};

/// The root of a view: an empty column in the colours of a window. Start with it, before the
/// widgets in it.
pub fn window<A: App>(b: &mut Build<'_, A>) -> El {
    forget_letters();
    let s = Style::of(&b.look);
    b.foreground(s.text);
    b.focus_ring(1.0, 0.0, s.focus_border());
    b.press_on_return();
    col().w_full().h_full().fill(s.window)
}

/// Text that wraps.
pub fn label<A: App>(b: &Build<'_, A>, words: impl Into<String>) -> El {
    let s = Style::of(&b.look);
    text(words.into()).font(s.body()).color(s.text).wrap()
}

/// `Kirigami.Heading` of `level` 1 to 5.
pub fn heading<A: App>(b: &Build<'_, A>, level: u8, words: impl Into<String>) -> El {
    let s = Style::of(&b.look);
    let e = text(words.into()).font(s.heading(level)).color(s.text);
    e.wrap().role("heading").level(level.into())
}

/// A line across a card.
pub fn separator<A: App>(b: &Build<'_, A>) -> El {
    let s = Style::of(&b.look);
    let line = el().w_full().h(1.0).fill(s.separator());
    row().w_full().px(units::LARGE_SPACING).child(line)
}

/// The strip at the top of a window: a small line, and the title of the page unless the page
/// shows its own.
pub fn page_header<A: App>(b: &Build<'_, A>, small: &str, title: Option<&str>) -> El {
    let s = Style::of(&b.look);
    let small = text(small.to_owned()).font(s.body()).color(s.disabled_text);
    let mut words = col()
        .w_full()
        .padding(units::LARGE_SPACING)
        .gap(units::SMALL_SPACING)
        .items_center()
        .child(small.truncate());
    if let Some(title) = title {
        words = words.child(heading(b, 1, title).align(Align::Center));
    }
    let line = el().w_full().h(1.0).fill(s.header_line());
    col().w_full().fill(s.header).child(words).child(line)
}

/// `content` in the middle of a page, no wider than `width`, with a scroll bar when it is
/// taller than the page.
pub fn centered_page<A: App>(b: &Build<'_, A>, key: &str, width: f32, content: El) -> El {
    let content = content.w_full().max_w(width);
    let room = height(key).unwrap_or(0.0);
    let page = col().w_full().min_h(room).center().child(content);
    scroll_view(b, key, page)
}
