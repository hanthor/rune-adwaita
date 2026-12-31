//! A list to pick one row from.

use std::rc::Rc;

use rune::edit::Key;
use rune::{Color, El, col, row, text};
use rune_desktop::{App, Build, Callback, Event, Shell};

use crate::scroll::scrolled;
use crate::style::Style;

/// A row of a [`ListBox`].
pub struct ListRow {
    id: String,
    label: String,
    prefix: Option<El>,
    detail: String,
    badge: String,
    enabled: bool,
}

impl ListRow {
    /// A row with these words. Handlers get its `id`.
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            prefix: None,
            detail: String::new(),
            badge: String::new(),
            enabled: true,
        }
    }

    /// Puts something before the words, a picture mostly.
    pub fn prefix(mut self, prefix: El) -> Self {
        self.prefix = Some(prefix);
        self
    }

    /// Says more in a second line.
    pub fn detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = detail.into();
        self
    }

    /// A word at the end of the row.
    pub fn badge(mut self, badge: impl Into<String>) -> Self {
        self.badge = badge.into();
        self
    }

    /// Whether it can be picked.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
}

impl From<(String, String)> for ListRow {
    fn from((id, label): (String, String)) -> Self {
        Self::new(id, label)
    }
}

/// Rows of which one is selected (`GtkListBox` in a `GtkScrolledWindow`). The arrow keys, Home
/// and End move the selection.
pub struct ListBox<A> {
    key: String,
    label: String,
    rows: Vec<ListRow>,
    current: Option<String>,
    fits: bool,
    on_select: Callback<A, String>,
}

impl<A: App> ListBox<A> {
    /// A list of rows, each a [`ListRow`] or an id for handlers and the words it shows. `label`
    /// is read, not shown. `key` must be unique in the window; a row has the key `KEY-ID`.
    pub fn new(
        key: impl Into<String>,
        label: impl Into<String>,
        rows: impl IntoIterator<Item = impl Into<ListRow>>,
    ) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            rows: rows.into_iter().map(Into::into).collect(),
            current: None,
            fits: false,
            on_select: Rc::new(|_, _, _| {}),
        }
    }

    /// The id of the selected row.
    pub fn current(mut self, id: impl Into<String>) -> Self {
        self.current = Some(id.into());
        self
    }

    /// Makes it as high as its rows are, for a few in a page that scrolls itself.
    pub fn fits(mut self) -> Self {
        self.fits = true;
        self
    }

    /// Runs `f` with the id of the row that was picked.
    pub fn on_select(mut self, f: impl Fn(&mut A, String, &mut Event<'_>) + 'static) -> Self {
        self.on_select = Rc::new(f);
        self
    }

    /// Draws the list. It takes the height there is, or that of its rows when it
    /// [`fits`](Self::fits).
    pub fn build(self, b: &Build<'_, A>) -> El {
        let s = Style::of(b);
        let key = self.key;
        let ids: Vec<_> = self.rows.iter().map(|row| row.id.clone()).collect();
        let at = ids.iter().position(|id| Some(id) == self.current.as_ref());
        let free = self.rows.iter().enumerate().filter(|(_, row)| row.enabled);
        let free: Vec<_> = free.map(|(at, _)| at).collect();
        let named: Vec<_> = ids.iter().map(|id| format!("{key}-{id}")).collect();
        let press = {
            let select = self.on_select;
            Rc::new(move |shell: &mut Shell<A>, at: usize, tx: &mut rune::Tx| {
                shell.act(tx, |app, ev| select(app, ids[at].clone(), ev));
            })
        };
        let mut list = col().w_full();
        for (index, one) in self.rows.into_iter().enumerate() {
            let press = press.clone();
            let line = line(&s, one, Some(index) == at, move |shell, tx| {
                press(shell, index, tx);
            });
            list = list.child(line.key(named[index].clone()));
        }
        let place = match self.fits {
            true => col().w_full().child(list),
            false => scrolled(b, &format!("{key}-view"), false, list),
        };
        place
            .key(key)
            .role("listbox")
            .label(self.label)
            .fill(s.base)
            .focusable(true)
            .on_key(move |shell: &mut Shell<A>, k, tx| {
                let (Some(first), Some(last)) = (free.first(), free.last()) else {
                    return false;
                };
                let next = match (&k.key, at) {
                    (Key::Home, _) | (Key::Down, None) => first,
                    (Key::End, _) | (Key::Up, None) => last,
                    (Key::Down, Some(at)) => free.iter().find(|i| **i > at).unwrap_or(last),
                    (Key::Up, Some(at)) => free.iter().rfind(|i| **i < at).unwrap_or(first),
                    _ => return false,
                };
                press(shell, *next, tx);
                tx.scroll_into_view(named[*next].clone());
                true
            })
    }
}

fn line<A: App>(
    s: &Style,
    one: ListRow,
    selected: bool,
    press: impl Fn(&mut Shell<A>, &mut rune::Tx) + 'static,
) -> El {
    let (ink, quiet) = match (selected, one.enabled) {
        (true, _) => (Color::WHITE, Color::WHITE.alpha(0.8)),
        (_, true) => (s.text, s.dimmed()),
        _ => (s.ink(false), s.ink(false)),
    };
    let words = |words: String, ink: Color, style| {
        let words = text(words).font(style).color(ink);
        words.wrap().a11y_hidden()
    };
    let more = [&one.detail, &one.badge].map(String::as_str);
    let label = more
        .iter()
        .fold(one.label.clone(), |all, more| match *more {
            "" => all,
            more => format!("{all}, {more}"),
        });
    let mut lines = col()
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .child(words(one.label, ink, s.body()));
    let tall = one.prefix.is_some() || !one.detail.is_empty();
    if !one.detail.is_empty() {
        lines = lines.child(words(one.detail, quiet, s.small()));
    }
    let mut e = row()
        .w_full()
        .min_h(s.body().line_px() + 16.0)
        .items_center()
        .gap(12.0)
        .px(if tall { 12.0 } else { 8.0 })
        .py(if tall { 8.0 } else { 0.0 })
        .role("option")
        .label(label)
        .checked(selected);
    if let Some(prefix) = one.prefix {
        let prefix = prefix.a11y_hidden();
        e = e.child(if one.enabled {
            prefix
        } else {
            prefix.opacity(0.5)
        });
    }
    e = e.child(lines);
    if !one.badge.is_empty() {
        let badge = text(one.badge).font(s.small()).color(quiet);
        let badge = row()
            .px(8.0)
            .py(2.0)
            .radius(3.0)
            .fill(quiet.alpha(0.12))
            .child(badge);
        e = e.child(badge.a11y_hidden());
    }
    if !one.enabled {
        return e.disabled(true);
    }
    let e = e.on_press(press);
    if selected {
        e.fill(s.selected)
    } else {
        e.hover(s.fg.alpha(0.05))
    }
}
