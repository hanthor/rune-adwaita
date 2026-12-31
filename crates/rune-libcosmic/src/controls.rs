use rune::{Cursor, El, LoopSpec, col, el, row, text};
use rune_desktop::{App, Build, Event};

use crate::style::{RADIUS, Style, space};

/// A symbolic icon of the icon theme in the text colour.
pub fn icon<A: App>(b: &Build<'_, A>, name: &str, size: f32) -> El {
    rune_desktop::icon::symbolic(name, size, Style::of(b.look).fg)
}

/// A line across a column.
pub fn divider<A: App>(b: &Build<'_, A>) -> El {
    el().w_full().h(1.0).fill(Style::of(b.look).divider)
}

/// A box around `content` (`theme::Container::Card`).
pub fn card<A: App>(b: &Build<'_, A>, content: El) -> El {
    let e = col().w_full().padding(space::S).radius(RADIUS);
    e.fill(Style::of(b.look).component).child(content)
}

/// How far something is, from 0 to 1, or with `None` that it goes on.
/// `label` says what, for a screen reader.
pub fn progress<A: App>(b: &Build<'_, A>, key: &str, label: &str, fraction: Option<f32>) -> El {
    let s = Style::of(b.look);
    let track = row().key(key.to_owned()).w_full().h(4.0).radius(2.0);
    let track = track.fill(s.neutral(5)).clip_rounded(2.0);
    let track = track.role("progressbar").label(label.to_owned());
    match fraction {
        Some(done) => {
            let done = done.clamp(0.0, 1.0);
            let bar = el().w(0.0).grow(done).h(4.0).fill(s.accent);
            let track = track.range_value(done.into(), 0.0, 1.0);
            track.child(bar).child(el().w(0.0).grow(1.0 - done))
        }
        None => {
            let bar = el().absolute(0.0, 0.0).w_frac(0.4).h(4.0).fill(s.accent);
            // Wide enough to cross any window: the clip hides the rest.
            let across = LoopSpec::slide(2.0, [-b.width * 0.4, 0.0], [b.width, 0.0]);
            track.child(bar.key("bar").looping(across))
        }
    }
}

/// A check box with its label.
pub fn checkbox<A: App>(
    b: &Build<'_, A>,
    key: &str,
    label: &str,
    checked: bool,
    toggled: impl Fn(&mut A, bool, &mut Event<'_>) + 'static,
) -> El {
    let s = Style::of(b.look);
    let mark = row().size(16.0, 16.0).radius(4.0).center().a11y_hidden();
    let mark = if checked {
        let check = rune_desktop::icon::symbolic("object-select-symbolic", 12.0, s.on_accent);
        mark.fill(s.accent).child(check)
    } else {
        mark.fill(s.hollow()).border(1.0, s.neutral(8))
    };
    let words = text(label.to_owned()).font(s.body()).color(s.fg).wrap();
    let e = row().key(key.to_owned()).gap(space::XXS);
    let e = e.items_center().radius(4.0).child(mark);
    let e = e.child(words.shrink().a11y_hidden());
    let e = e.role("checkbox").label(label.to_owned()).checked(checked);
    let e = e.focusable(true).cursor(Cursor::Pointer);
    let e = e.on_press(b.press(move |app, ev| toggled(app, !checked, ev)));
    // Only as wide as its label, whatever it is in.
    row().child(e)
}

/// A radio button without a label of its own, for the start of a row. `label` is for a screen
/// reader.
pub fn radio<A: App>(
    b: &Build<'_, A>,
    key: &str,
    label: &str,
    chosen: bool,
    pressed: impl Fn(&mut A, &mut Event<'_>) + 'static,
) -> El {
    let s = Style::of(b.look);
    let e = row().key(key.to_owned()).size(16.0, 16.0).radius(8.0);
    let e = e.center().role("radio").label(label.to_owned());
    let e = e.checked(chosen).focusable(true).cursor(Cursor::Pointer);
    let e = if chosen {
        let dot = el().size(8.0, 8.0).radius(4.0).fill(s.on_accent);
        e.fill(s.accent).child(dot)
    } else {
        e.fill(s.hollow()).border(1.0, s.neutral(8))
    };
    e.on_press(b.press(pressed))
}

/// A switch without a label of its own, for the end of a row. `label` is for a screen reader.
pub fn toggler<A: App>(
    b: &Build<'_, A>,
    key: &str,
    label: &str,
    on: bool,
    toggled: impl Fn(&mut A, bool, &mut Event<'_>) + 'static,
) -> El {
    let s = Style::of(b.look);
    let handle = el().size(20.0, 20.0).radius(10.0).fill(s.neutral(2));
    let e = row().key(key.to_owned()).size(48.0, 24.0).radius(12.0);
    let e = e.items_center().padding(2.0).role("switch");
    let e = e.label(label.to_owned()).checked(on).focusable(true);
    let e = if on {
        e.fill(s.accent).child(el().grow(1.0)).child(handle)
    } else {
        e.fill(s.neutral(6)).child(handle)
    };
    let e = e.cursor(Cursor::Pointer);
    e.on_press(b.press(move |app, ev| toggled(app, !on, ev)))
}
