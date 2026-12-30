use std::borrow::Cow;
use std::rc::Rc;

use rune::edit::Key;
use rune::{Color, El, GrowthSpec, ScrollSpec, col, el, row, text};

use crate::icon::icon;
use crate::message::placeholder;
use crate::scroll::with_bar;
use crate::style::{Style, units};
use crate::{App, Build, Callback, Event, Shell};

const ROW: f32 = 32.0;

/// Scrolls the list called `list` so that the row `id` is in the middle.
pub fn center_row(ev: &mut Event<'_>, list: &str, id: &str) {
    ev.tx
        .scroll_center_in_instant(list.to_owned(), row_key(list, id));
}

fn row_key(list: &str, id: &str) -> String {
    format!("{list}-{id}")
}

fn keys<A>(
    list: String,
    rows: Rc<[(String, String)]>,
) -> impl for<'a> Fn(&'a Shell<A>, usize) -> Cow<'a, str> {
    move |_, i| Cow::Owned(row_key(&list, &rows[i].0))
}

/// A framed list of names to choose one from. It builds only the rows on screen, so it can have
/// thousands.
pub struct PickerList<A> {
    key: String,
    label: String,
    rows: Rc<[(String, String)]>,
    current: String,
    empty: String,
    on_choose: Callback<A, String>,
}

impl<A: App> PickerList<A> {
    /// A list called `label` with `rows`, each an id and a name. `key` must be unique in the
    /// window; that of a row is `key-id`.
    pub fn new(
        key: impl Into<String>,
        label: impl Into<String>,
        rows: impl Into<Rc<[(String, String)]>>,
        current: impl Into<String>,
    ) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            rows: rows.into(),
            current: current.into(),
            empty: String::new(),
            on_choose: Rc::new(|_, _, _| {}),
        }
    }

    /// What it says when there are no rows.
    pub fn empty(mut self, message: impl Into<String>) -> Self {
        self.empty = message.into();
        self
    }

    /// Runs `f` with the id of a row that is clicked or reached with the arrow keys.
    pub fn on_choose(mut self, f: impl Fn(&mut A, String, &mut Event<'_>) + 'static) -> Self {
        self.on_choose = Rc::new(f);
        self
    }

    /// Draws the list in all the room there is.
    pub fn build(self, b: &Build<'_, A>) -> El {
        let s = Style::of(&b.look);
        let frame = row()
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .padding(1.0)
            .fill(s.view)
            .border(1.0, s.frame_border());
        if self.rows.is_empty() {
            return frame
                .center()
                .child(placeholder(b, "edit-none", &self.empty));
        }
        let rows = self.rows;
        let at = rows.iter().position(|(id, _)| *id == self.current);
        let count = rows.len();
        let (shown, choose) = (rows.clone(), self.on_choose.clone());
        let press = Rc::new(move |s: &mut Shell<A>, id: String, tx: &mut rune::Tx| {
            s.act(tx, |app, ev| choose(app, id, ev));
        });
        let build = move |_: &Shell<A>, i: usize| {
            let (id, name) = shown[i].clone();
            let (on, press) = (at == Some(i), press.clone());
            let fg = if on { s.highlighted_text } else { s.text };
            let fill = if on { s.highlight } else { Color::TRANSPARENT };
            let inner = row()
                .w_full()
                .h(ROW - 2.0)
                .px(8.0)
                .items_center()
                .gap(units::MEDIUM_SPACING)
                .fill(fill);
            let inner = match on {
                true => inner.child(icon("checkmark", units::ICON_SMALL_MEDIUM, fg)),
                false => inner.hover(s.highlight.alpha(0.2)),
            };
            let label = text(name.clone()).font(s.body()).color(fg).truncate();
            // The bigger icon makes the row that is on taller.
            let above = if on { 3.0 } else { 1.0 };
            el().w_full()
                .h(ROW - 2.0 + 2.0 * above)
                .px(2.0)
                .py(above)
                .role("option")
                .label(name)
                .a11y_selected(on)
                .position_in_set(i + 1, count)
                .on_press(move |s: &mut Shell<A>, tx: &mut rune::Tx| press(s, id.clone(), tx))
                .child(inner.child(label.a11y_hidden()))
        };
        let (own, choose) = (self.key.clone(), self.on_choose);
        let names = keys(own.clone(), rows.clone());
        let stack = col().key(format!("{own}-rows")).w_full().py(3.0);
        let stack = stack.growth(GrowthSpec::default()).instant_changes();
        let view = col()
            .key(self.key.clone())
            .grow(1.0)
            .min_w(0.0)
            .h_full()
            .role("listbox")
            .label(self.label)
            .focusable(true)
            .focus_ring(1.0, 0.0, s.focus_border())
            .scroll(ScrollSpec::default())
            .overscroll_behavior(rune::OverscrollBehavior::None)
            .on_key(move |shell: &mut Shell<A>, key, tx| {
                let last = count - 1;
                let to = match (&key.key, at) {
                    (Key::Up, at) => at.map_or(0, |i| i.saturating_sub(1)),
                    (Key::Down, at) => at.map_or(0, |i| (i + 1).min(last)),
                    (Key::PageUp, at) => at.map_or(0, |i| i.saturating_sub(10)),
                    (Key::PageDown, at) => at.map_or(0, |i| (i + 10).min(last)),
                    (Key::Home, _) => 0,
                    (Key::End, _) => last,
                    _ => return false,
                };
                let id = rows[to].0.clone();
                tx.scroll_into_view_in(own.clone(), row_key(&own, &id));
                shell.act(tx, |app, ev| choose(app, id, ev));
                true
            })
            .child(stack.virtual_rows(count, ROW, names, build));
        frame.child(with_bar(b, &self.key, view))
    }
}
