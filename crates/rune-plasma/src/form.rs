use std::rc::Rc;

use rune::{El, col, el, row, text};

use crate::controls::{check_box, radio_button, switch};
use crate::icon::icon;
use crate::page::separator;
use crate::style::{Style, units};
use crate::{App, Build, ComboBox, Event};

/// Space around the content of a row.
const PAD: f32 = 12.0;

/// `FormCard`: a card with rows.
pub struct FormCard {
    rows: Vec<El>,
    width: f32,
    lines: bool,
}

impl FormCard {
    /// An empty card, no wider than `width`.
    pub fn new(width: f32) -> Self {
        Self {
            rows: Vec::new(),
            width,
            lines: true,
        }
    }

    /// Adds a row, with a line between it and the one before.
    pub fn row(mut self, row: El) -> Self {
        self.rows.push(row);
        self
    }

    /// Leaves out the lines between rows.
    pub fn no_lines(mut self) -> Self {
        self.lines = false;
        self
    }

    /// Draws the card.
    pub fn build<A: App>(self, b: &Build<'_, A>) -> El {
        let s = Style::of(&b.look);
        // A window narrower than the card has it from side to side.
        let radius = if b.width - 4.0 * units::GRID_UNIT < self.width {
            0.0
        } else {
            units::CORNER_RADIUS
        };
        let mut e = col()
            .w_full()
            .max_w(self.width)
            .self_center()
            .padding(1.0)
            .radius(radius)
            .fill(s.view)
            .border(1.0, s.card_border());
        for (i, row) in self.rows.into_iter().enumerate() {
            if self.lines && i > 0 {
                e = e.child(separator(b));
            }
            e = e.child(row);
        }
        e
    }
}

fn describe(s: &Style, words: &str) -> El {
    let e = text(words.to_owned()).font(s.body()).color(s.disabled_text);
    e.wrap().w_full()
}

/// A row that reads `title`, with `description` under it unless that is empty.
pub fn text_row<A: App>(b: &Build<'_, A>, title: &str, description: &str) -> El {
    let s = Style::of(&b.look);
    let title = text(title.to_owned()).font(s.body()).color(s.text);
    let e = col().w_full().padding(PAD).child(title.wrap().w_full());
    match description.is_empty() {
        true => e,
        false => e.child(describe(&s, description)),
    }
}

/// A row with `content` under its `label`: a text field, or anything as wide as the card.
pub fn wide_row<A: App>(b: &Build<'_, A>, label: &str, content: El) -> El {
    let s = Style::of(&b.look);
    let label = text(label.to_owned()).font(s.body()).color(s.text);
    let e = col().w_full().padding(PAD).gap(units::SMALL_SPACING);
    e.child(label.wrap().a11y_hidden()).child(content)
}

/// A row with a combo box under its label. `card` is how wide the card is.
pub fn combo_row<A: App>(b: &mut Build<'_, A>, label: &str, combo: ComboBox<A>, card: f32) -> El {
    let combo = combo.build(b, card - 2.0 * PAD - 6.0);
    wide_row(b, label, combo)
}

/// The mark and words of a row that turns something on.
fn choice<A: App>(b: &Build<'_, A>, mark: El, title: &str, description: &str) -> El {
    let s = Style::of(&b.look);
    let title = text(title.to_owned()).font(s.body()).color(s.text);
    let line = row().w_full().items_center().gap(units::LARGE_SPACING);
    let line = line.child(mark).child(title.wrap().shrink());
    let e = col()
        .w_full()
        .px(PAD)
        .pt(15.0)
        .pb(if description.is_empty() { 15.0 } else { 12.0 })
        .gap(7.0)
        .child(line);
    let e = match description.is_empty() {
        true => e,
        false => e.child(describe(&s, description)),
    };
    // What is said about the row is on the row.
    e.a11y_hidden()
}

/// `e` as something to press, called `title`.
fn pressed<A: App>(
    b: &Build<'_, A>,
    e: El,
    (title, description): (&str, &str),
    f: impl Fn(&mut A, &mut Event<'_>) + 'static,
) -> El {
    let s = Style::of(&b.look);
    let e = e.w_full().label(title).disabled(!b.enabled);
    let e = match description.is_empty() {
        true => e,
        false => e.description(description),
    };
    if !b.enabled {
        return e.opacity(0.5);
    }
    e.focusable(true)
        .hover(s.highlight.alpha(0.12))
        .press(s.highlight.alpha(0.25))
        .on_press(b.press(f))
}

/// A row with a check box.
pub fn check_row<A: App>(
    b: &Build<'_, A>,
    key: &str,
    (title, description): (&str, &str),
    on: bool,
    f: impl Fn(&mut A, bool, &mut Event<'_>) + 'static,
) -> El {
    let inside = choice(b, check_box(b, on), title, description);
    let e = el().key(key.to_owned()).role("checkbox").checked(on);
    pressed(b, e.child(inside), (title, description), move |app, ev| {
        f(app, !on, ev)
    })
}

/// A row with a switch at its end.
pub fn switch_row<A: App>(
    b: &Build<'_, A>,
    key: &str,
    (title, description): (&str, &str),
    on: bool,
    f: impl Fn(&mut A, bool, &mut Event<'_>) + 'static,
) -> El {
    let words = text_row(b, title, description).grow(1.0).shrink();
    let inside = row().w_full().items_center().pr(PAD).a11y_hidden();
    let inside = inside.child(words).child(switch(b, on));
    let e = el().key(key.to_owned()).role("switch").checked(on);
    pressed(b, e.child(inside), (title, description), move |app, ev| {
        f(app, !on, ev)
    })
}

/// A row that does something, with an icon and an arrow.
pub fn button_row<A: App>(
    b: &Build<'_, A>,
    key: &str,
    name: &str,
    (title, description): (&str, &str),
    f: impl Fn(&mut A, &mut Event<'_>) + 'static,
) -> El {
    let s = Style::of(&b.look);
    let words = text_row(b, title, description).grow(1.0).shrink();
    let inside = row().w_full().items_center().px(PAD).a11y_hidden();
    let inside = inside
        .child(icon(name, units::ICON_SMALL_MEDIUM, s.text))
        .child(words)
        .child(icon("go-next", units::ICON_SMALL, s.text));
    let e = el().key(key.to_owned()).role("button");
    pressed(b, e.child(inside), (title, description), f)
}

/// Rows with radio buttons, of which one is on. Each choice is an id, a title and a
/// description. The arrow keys go from one to the next and choose it.
pub fn radio_group<A: App>(
    b: &Build<'_, A>,
    key: &str,
    label: &str,
    choices: &[(String, String, String)],
    current: &str,
    f: impl Fn(&mut A, String, &mut Event<'_>) + 'static,
) -> El {
    let f = Rc::new(f);
    let known = choices.iter().any(|(id, ..)| id == current);
    let rows = choices
        .iter()
        .enumerate()
        .map(|(i, (id, title, description))| {
            let on = id == current;
            let inside = choice(b, radio_button(b, on), title, description);
            let e = el().key(format!("{key}-{id}")).role("radio").checked(on);
            let e = e.focus_selected(on || (!known && i == 0));
            let (f, id) = (f.clone(), id.clone());
            pressed(b, e.child(inside), (title, description), move |app, ev| {
                f(app, id.clone(), ev)
            })
        });
    col()
        .key(key.to_owned())
        .w_full()
        .role("radiogroup")
        .label(label)
        .focus_group()
        .focus_follows()
        .children(rows)
}
