//! A list to pick one row from.

use std::rc::Rc;

use rune::edit::Key;
use rune::{El, col, row, text};
use rune_desktop::{App, Build, Callback, Event, Shell};

use crate::scroll::scrolled;
use crate::style::Style;

/// Rows of which one is selected (`GtkListBox` in a `GtkScrolledWindow`). The arrow keys, Home
/// and End move the selection.
pub struct ListBox<A> {
    key: String,
    label: String,
    rows: Vec<(String, String)>,
    current: Option<String>,
    on_select: Callback<A, String>,
}

impl<A: App> ListBox<A> {
    /// A list of rows, each an id for handlers and the words it shows. `label` is read, not
    /// shown. `key` must be unique in the window; a row has the key `KEY-ID`.
    pub fn new(
        key: impl Into<String>,
        label: impl Into<String>,
        rows: impl IntoIterator<Item = (String, String)>,
    ) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            rows: rows.into_iter().collect(),
            current: None,
            on_select: Rc::new(|_, _, _| {}),
        }
    }

    /// The id of the selected row.
    pub fn current(mut self, id: impl Into<String>) -> Self {
        self.current = Some(id.into());
        self
    }

    /// Runs `f` with the id of the row that was picked.
    pub fn on_select(mut self, f: impl Fn(&mut A, String, &mut Event<'_>) + 'static) -> Self {
        self.on_select = Rc::new(f);
        self
    }

    /// Draws the list. It takes the height there is.
    pub fn build(self, b: &Build<'_, A>) -> El {
        let s = Style::of(b);
        let height = s.body().line_px() + 16.0;
        let key = self.key;
        let rows = Rc::new(self.rows);
        let at = rows
            .iter()
            .position(|(id, _)| Some(id) == self.current.as_ref());
        let current = at;
        let press = {
            let rows = rows.clone();
            let select = self.on_select.clone();
            Rc::new(move |shell: &mut Shell<A>, at: usize, tx: &mut rune::Tx| {
                shell.act(tx, |app, ev| select(app, rows[at].0.clone(), ev));
            })
        };
        let named = {
            let (rows, key) = (rows.clone(), key.clone());
            move |at: usize| format!("{key}-{}", rows[at].0)
        };
        let one = {
            let (rows, press) = (rows.clone(), press.clone());
            move |at: usize| {
                let selected = Some(at) == current;
                let press = press.clone();
                let words = rows[at].1.clone();
                let ink = if selected { rune::Color::WHITE } else { s.text };
                let e = row()
                    .w_full()
                    .h(height)
                    .items_center()
                    .px(8.0)
                    .role("option")
                    .label(words.clone())
                    .checked(selected)
                    .on_press(move |shell: &mut Shell<A>, tx: &mut rune::Tx| press(shell, at, tx))
                    .child(text(words).font(s.body()).color(ink).a11y_hidden());
                if selected {
                    e.fill(s.selected)
                } else {
                    e.hover(s.fg.alpha(0.05))
                }
            }
        };
        let count = rows.len();
        let mut list = col().w_full();
        for at in 0..count {
            list = list.child(one(at).key(named(at)));
        }
        let view = format!("{key}-view");
        scrolled(b, &view, false, list)
            .key(key)
            .role("listbox")
            .label(self.label)
            .fill(s.base)
            .focusable(true)
            .on_key(move |shell: &mut Shell<A>, k, tx| {
                if count == 0 {
                    return false;
                }
                let next = match (&k.key, at) {
                    (Key::Home, _) | (Key::Down, None) => 0,
                    (Key::End, _) | (Key::Up, None) => count - 1,
                    (Key::Down, Some(at)) => (at + 1).min(count - 1),
                    (Key::Up, Some(at)) => at.saturating_sub(1),
                    _ => return false,
                };
                press(shell, next, tx);
                tx.scroll_into_view(named(next));
                true
            })
    }
}
