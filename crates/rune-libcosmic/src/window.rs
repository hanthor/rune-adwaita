use rune::{El, Tx, col, el, row};
use rune_desktop::{App, Build, Event, Shell};

use crate::button::Button;
use crate::controls::divider;
use crate::style::{Style, blend, space};

/// What libcosmic keeps free at the end of a page, about the width of its scroll bar.
const SCROLL_BAR: f32 = 7.0;

/// How tall a [`header_bar`] is, for [`rune_desktop::Application::titlebar`].
pub const HEADER_HEIGHT: f32 = 47.0;

/// The whole window: its header over its content, with COSMIC's edge.
pub fn window<A: App>(b: &mut Build<'_, A>, header: El, content: El) -> El {
    let s = Style::of(b.look);
    b.foreground(s.fg);
    b.focus_ring(1.0, 1.0, s.accent);
    b.press_on_return();
    let e = col().w_full().h_full().fill(s.background);
    let e = if b.maximized {
        e
    } else {
        // The edge is around the content, not over it.
        e.padding(1.0).radius(12.0).border(1.0, s.divider)
    };
    e.child(header)
        .child(col().w_full().grow(1.0).shrink().min_h(0.0).child(content))
}

/// The bar at the top of a window: `start` and `end` with the window's buttons after them.
/// It drags the window.
pub fn header_bar<A: App>(b: &Build<'_, A>, start: Vec<El>, end: Vec<El>) -> El {
    let s = Style::of(b.look);
    let color = header_color(b, &s);
    let button = |key: &str, icon: &str, label: &str| {
        let icon = rune_desktop::icon::symbolic(icon, 16.0, color.unwrap_or(s.accent));
        let e = row().key(key.to_owned()).size(32.0, 32.0).radius(16.0);
        let e = e.center().role("button").label(label.to_owned());
        let e = e.hover_fill(s.neutral(5).alpha(0.2));
        e.press_fill(s.neutral(2).alpha(0.5)).child(icon)
    };
    let (icon, label) = match b.maximized {
        true => ("window-restore-symbolic", "Restore"),
        false => ("window-maximize-symbolic", "Maximize"),
    };
    let minimize = button("window-minimize", "window-minimize-symbolic", "Minimize")
        .on_press(|_: &mut Shell<A>, tx: &mut Tx| tx.minimize());
    let maximize = button("window-maximize", icon, label)
        .on_press(|_: &mut Shell<A>, tx: &mut Tx| tx.toggle_maximized());
    let close = button("window-close", "window-close-symbolic", "Close").on_press(b.close());
    let bar = row().w_full().h(HEADER_HEIGHT).items_center();
    let bar = bar.gap(space::XXS).px(7.0).pt(7.0).pb(8.0).window_drag();
    bar.children(start)
        .child(el().grow(1.0))
        .children(end)
        .children([minimize, maximize, close])
}

/// The colour of text and icons in the header of a window without the focus.
fn header_color<A: App>(b: &Build<'_, A>, s: &Style) -> Option<rune::Color> {
    (!b.focused).then(|| blend(s.background, s.fg, 0.5))
}

impl<A: App> Button<A> {
    /// The element for a [`header_bar`]: dimmed while the window has no focus.
    pub fn build_in_header(self, b: &Build<'_, A>) -> El {
        let s = Style::of(b.look);
        let fg = header_color(b, &s).unwrap_or(s.fg);
        self.build_in(b, fg)
    }
}

impl Style {
    /// Text for a [`header_bar`]. Unlike the buttons, it keeps its colour without the focus.
    pub fn header_text(&self, words: impl Into<String>) -> El {
        self.text(words, self.caption())
    }
}

/// A question that takes the place of the page until it is answered: a title, `body` in the
/// middle and the answers at the end of the foot. Escape runs `dismiss`.
pub fn question<A: App>(
    b: &Build<'_, A>,
    title: &str,
    body: El,
    answers: Vec<El>,
    dismiss: impl Fn(&mut A, &mut Event<'_>) + 'static,
) -> El {
    let s = Style::of(b.look);
    let heading = s.text(title, s.title2()).role("heading");
    let body = col().w_full().grow(1.0).center().child(body);
    let foot = row().w_full().justify_end().gap(space::S).children(answers);
    col()
        .key("question")
        .role("dialog")
        .label(title.to_owned())
        .w_full()
        .h_full()
        .padding(space::L)
        .pr(space::L + SCROLL_BAR)
        .gap(space::S)
        .child(heading)
        .child(divider(b))
        .child(body)
        .child(divider(b))
        .child(foot)
        .on_escape(b.press(dismiss))
}
