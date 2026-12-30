use std::rc::Rc;

use rune::{Cursor, El, col, el, row};
use rune_desktop::{Action, App, Build, Event};

use crate::controls::{divider, icon};
use crate::style::{RADIUS, Style, space};

/// Rows with a line between them, in one box (`list_column`).
pub fn list_column<A: App>(b: &Build<'_, A>, rows: Vec<El>) -> El {
    let s = Style::of(b.look);
    let mut list = col().w_full().radius(RADIUS).fill(s.component);
    for (i, row) in rows.into_iter().enumerate() {
        if i > 0 {
            list = list.child(divider(b));
        }
        list = list.child(row);
    }
    list
}

/// A row of a [`list_column`] around `content`.
pub fn row_item(content: El) -> El {
    let e = row().w_full().items_center().gap(space::XS);
    // iced rounds the middle of a row down, and Rune up.
    let e = e.min_h(48.0).px(space::M).pt(7.5).pb(8.5);
    e.child(content)
}

/// A row with a title and, below it, small text unless that is empty.
pub fn described_row<A: App>(b: &Build<'_, A>, title: String, detail: String) -> El {
    let s = Style::of(b.look);
    let mut words = col().grow(1.0).shrink().min_w(0.0);
    words = words.child(s.text(title, s.body()));
    if !detail.is_empty() {
        words = words.child(s.text(detail, s.caption()));
    }
    row_item(words)
}

/// A row with a title, a description unless that is empty, and `control` at the end
/// (`settings::item`).
pub fn settings_item<A: App>(
    b: &Build<'_, A>,
    title: &str,
    description: Option<String>,
    control: El,
) -> El {
    let s = Style::of(b.look);
    let mut words = col().grow(1.0).shrink().min_w(0.0).gap(2.0);
    words = words.child(s.text(title, s.body()));
    if let Some(line) = description {
        words = words.child(s.text(line, s.caption()));
    }
    row_item(words).child(control)
}

/// A title over a list (`settings::section`).
pub fn section<A: App>(b: &Build<'_, A>, title: &str, rows: Vec<El>) -> El {
    let s = Style::of(b.look);
    let title = s.text(title, s.heading()).role("heading");
    let e = col().w_full().gap(space::XXS).child(title);
    e.child(list_column(b, rows))
}

/// A row of a [`pick_list`].
pub struct PickRow<A> {
    key: String,
    title: String,
    detail: Option<String>,
    selected: bool,
    on_press: Action<A>,
}

impl<A: App> PickRow<A> {
    /// A row that reads `title`. `key` must be unique in the window.
    pub fn new(
        key: impl Into<String>,
        title: impl Into<String>,
        selected: bool,
        f: impl Fn(&mut A, &mut Event<'_>) + 'static,
    ) -> Self {
        Self {
            key: key.into(),
            title: title.into(),
            detail: None,
            selected,
            on_press: Rc::new(f),
        }
    }

    /// Small text below the title.
    pub fn detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into()).filter(|d| !d.is_empty());
        self
    }
}

/// A list to choose one row of. Tab reaches the chosen row and the arrow keys go through the
/// others; `label` says what is chosen, for a screen reader.
pub fn pick_list<A: App>(b: &Build<'_, A>, label: &str, rows: Vec<PickRow<A>>) -> El {
    let s = Style::of(b.look);
    let last = rows.len().saturating_sub(1);
    let rows = rows.into_iter().enumerate().map(|(i, r)| {
        let mut words = col().grow(1.0).shrink().min_w(0.0).gap(space::XXXS);
        words = words.child(s.text(r.title.clone(), s.body()));
        if let Some(detail) = &r.detail {
            words = words.child(s.text(detail.clone(), s.caption()));
        }
        let mark = match r.selected {
            true => icon(b, "emblem-ok-symbolic", 16.0),
            false => el().w(16.0),
        };
        let round = |on: bool| if on { RADIUS } else { 0.0 };
        let (top, bottom) = (round(i == 0), round(i == last));
        let e = row_item(words.a11y_hidden())
            .key(r.key)
            .gap(space::S)
            .child(mark);
        let e = e.corners([top, top, bottom, bottom]).role("option");
        let e = e.label(r.title).a11y_selected(r.selected);
        let e = e.fill(if r.selected { s.selected } else { s.component });
        let e = e.press_fill(crate::style::blend(s.component, s.neutral(2), 0.5));
        let e = match r.detail {
            Some(detail) => e.description(detail),
            None => e,
        };
        let f = r.on_press;
        e.cursor(Cursor::Pointer)
            .focusable(true)
            .focus_ring(1.0, -1.0, s.accent)
            .on_press(b.press(move |app, ev| f(app, ev)))
    });
    let list = list_column(b, rows.collect());
    list.role("listbox").label(label.to_owned()).focus_group()
}
