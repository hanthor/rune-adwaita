use std::rc::Rc;

use rune::{Cursor, El, col, el, row, text};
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
    prefix: Option<El>,
    badge: String,
    enabled: bool,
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
            prefix: None,
            badge: String::new(),
            enabled: true,
            selected,
            on_press: Rc::new(f),
        }
    }

    /// Small text below the title.
    pub fn detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into()).filter(|d| !d.is_empty());
        self
    }

    /// A picture before the title.
    pub fn prefix(mut self, picture: El) -> Self {
        self.prefix = Some(picture);
        self
    }

    /// A word in a pill at the end, unless that is empty.
    pub fn badge(mut self, badge: impl Into<String>) -> Self {
        self.badge = badge.into();
        self
    }

    /// Whether it can be chosen. The arrow keys pass over one that can't.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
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
            let quiet = s.fg.alpha(0.75);
            words = words.child(s.text(detail.clone(), s.caption()).color(quiet));
        }
        let mark = match r.selected {
            true => tick(b),
            false => el().w(16.0),
        };
        let round = |on: bool| if on { RADIUS } else { 0.0 };
        let (top, bottom) = (round(i == 0), round(i == last));
        let mut content = row().w_full().items_center().gap(space::S);
        content = content.children(r.prefix.map(El::a11y_hidden));
        content = content.child(words.a11y_hidden());
        if !r.badge.is_empty() {
            let badge = text(r.badge.clone()).font(s.caption()).color(s.fg);
            let pill = row().px(space::XXS).py(2.0).radius(RADIUS + 2.0);
            content = content.child(pill.fill(s.fg.alpha(0.12)).child(badge).a11y_hidden());
        }
        let content = content.child(mark);
        let content = if r.enabled {
            content
        } else {
            content.opacity(0.5)
        };
        let e = row_item(content).key(r.key);
        let e = e.corners([top, top, bottom, bottom]).role("option");
        let e = e.label(r.title).a11y_selected(r.selected);
        let e = e.fill(if r.selected { s.selected } else { s.component });
        let more = [r.detail.unwrap_or_default(), r.badge];
        let more = more.into_iter().filter(|more| !more.is_empty());
        let e = match more.collect::<Vec<_>>().join(", ") {
            none if none.is_empty() => e,
            more => e.description(more),
        };
        if !r.enabled {
            return e.disabled(true);
        }
        let e = e.press_fill(crate::style::blend(s.component, s.neutral(2), 0.5));
        let f = r.on_press;
        e.cursor(Cursor::Pointer)
            .focusable(true)
            .focus_ring(1.0, -1.0, s.accent)
            .on_press(b.press(move |app, ev| f(app, ev)))
    });
    let list = list_column(b, rows.collect());
    list.role("listbox").label(label.to_owned()).focus_group()
}

/// The mark of the chosen row. Not every icon theme has the one of COSMIC.
fn tick<A: App>(b: &Build<'_, A>) -> El {
    let names = ["emblem-ok-symbolic", "object-select-symbolic"];
    let found = names
        .into_iter()
        .find(|name| rune_desktop::icon::lookup(name).is_some());
    icon(b, found.unwrap_or(names[1]), 16.0)
}
