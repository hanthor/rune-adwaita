use std::rc::Rc;

use rune::{Color, El, GrowthSpec, Key, KeyEvent, Tx, col, row, text};
use rune_headless::{Placement, Select, SelectOption};

use crate::icon::{colorful, symbolic};
use crate::scroll::scrolled;
use crate::style::{CONTROL_RADIUS, Style};
use crate::{App, Build, Callback, Event, Shell};

/// A row of a [`ListBox`]: words, and what goes before, below and behind them.
#[derive(Clone)]
pub struct ListRow {
    id: String,
    label: String,
    icon: String,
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
            icon: String::new(),
            detail: String::new(),
            badge: String::new(),
            enabled: true,
        }
    }

    /// Puts an icon before the words, as [`crate::icon::colorful`] finds it.
    pub fn icon(mut self, name: impl Into<String>) -> Self {
        self.icon = name.into();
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

    fn is_tall(&self) -> bool {
        !self.icon.is_empty() || !self.detail.is_empty()
    }

    /// Everything on it, for those who can't see it.
    fn name(&self) -> String {
        let more = [&self.detail, &self.badge].into_iter();
        let more = more.filter(|words| !words.is_empty());
        more.fold(self.label.clone(), |all, words| format!("{all}, {words}"))
    }

    /// Without what happens when it is pressed. With `wraps` it gets as high as its words.
    fn build(&self, s: &Style, on: bool, wraps: bool) -> El {
        let (fg, quiet) = match (on, self.enabled) {
            (true, _) => (s.selected_fg, s.selected_fg),
            (_, true) => (s.fg, s.dim()),
            _ => (s.insensitive(), s.insensitive()),
        };
        let words = |words: &str, font, color| {
            let words = text(words.to_owned()).font(font).color(color);
            let words = if wraps {
                words.wrap()
            } else {
                words.truncate()
            };
            words.a11y_hidden()
        };
        let mut lines = col().grow(1.0).shrink().min_w(0.0).gap(1.0);
        let font = if self.is_tall() { s.button() } else { s.body() };
        lines = lines.child(words(&self.label, font, fg));
        if !self.detail.is_empty() {
            lines = lines.child(words(&self.detail, s.body(), quiet));
        }
        let mut e = row()
            .w_full()
            .items_center()
            .gap(12.0)
            .px(12.0)
            .fill(if on {
                s.selected_bg
            } else {
                Color::TRANSPARENT
            })
            .role("option")
            .label(self.name())
            .checked(on)
            .disabled(!self.enabled);
        if !self.icon.is_empty() {
            let icon = colorful(&self.icon, 32.0, s);
            e = e.child(icon.opacity(if self.enabled { 1.0 } else { 0.5 }));
        }
        e = e.child(lines);
        if !self.badge.is_empty() {
            let badge = row().px(6.0).py(2.0).radius(CONTROL_RADIUS);
            let badge = badge.fill(quiet.alpha(0.1 * quiet.a));
            e = e.child(badge.child(words(&self.badge, s.small(), quiet)));
        }
        if on {
            e = e.child(symbolic("object-select-symbolic", 16.0, fg));
        }
        match self.enabled && !on {
            true => e.hover(s.tint(0.05)),
            false => e,
        }
    }
}

impl From<(String, String)> for ListRow {
    fn from((id, label): (String, String)) -> Self {
        Self::new(id, label)
    }
}

/// A list to pick one row of (`GtkListBox`). Only the rows on screen are built, unless it
/// [`fits`](Self::fits).
pub struct ListBox<A> {
    key: String,
    label: String,
    rows: Rc<[ListRow]>,
    current: Option<String>,
    fits: bool,
    on_select: Callback<A, String>,
}

impl<A: App> ListBox<A> {
    /// A list of rows, each a [`ListRow`] or an id for handlers and the words it shows. `key`
    /// must be unique in the window, and a row has the key `KEY-ID`. `label` is read, not shown.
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

    /// The id of the picked row.
    pub fn current(mut self, id: impl Into<String>) -> Self {
        self.current = Some(id.into());
        self
    }

    /// Makes it as high as its rows, for a few in a page that scrolls itself.
    pub fn fits(mut self) -> Self {
        self.fits = true;
        self
    }

    /// Runs `f` with the id of the row that was picked.
    pub fn on_select(mut self, f: impl Fn(&mut A, String, &mut Event<'_>) + 'static) -> Self {
        self.on_select = Rc::new(f);
        self
    }

    /// The element. It takes the size it is given and scrolls, or is as high as its rows.
    pub fn build(self, b: &Build<'_, A>) -> El {
        let s = Style::new(b.look);
        let (key, rows, fits) = (self.key, self.rows, self.fits);
        let count = rows.len();
        let current = self.current;
        let at = rows
            .iter()
            .position(|row| Some(&row.id) == current.as_ref());
        let row_key = {
            let (key, rows) = (key.clone(), rows.clone());
            Rc::new(move |i: usize| format!("{key}-{}", rows[i].id))
        };
        let select = {
            let (rows, on_select) = (rows.clone(), self.on_select);
            Rc::new(move |shell: &mut Shell<A>, i: usize, tx: &mut Tx| {
                shell.act(tx, |app, ev| on_select(app, rows[i].id.clone(), ev));
            })
        };
        let high = |tall: bool| match tall {
            true => 2.0 * s.body().line_height + 20.0,
            false => s.body().line_height + 14.0,
        };
        let height = high(rows.iter().any(ListRow::is_tall));
        let one = {
            let (rows, select) = (rows.clone(), select.clone());
            move |i: usize| {
                let e = rows[i].build(&s, at == Some(i), fits);
                let e = e.position_in_set(i + 1, count);
                if !rows[i].enabled {
                    return e;
                }
                let select = select.clone();
                e.on_press(move |shell: &mut Shell<A>, tx: &mut Tx| select(shell, i, tx))
            }
        };
        let mut e = col()
            .key(key.clone())
            .w_full()
            .fill(s.view)
            .role("listbox")
            .label(self.label)
            .focusable(true)
            .focus_ring(2.0, -2.0, s.focus());
        if let Some(at) = at {
            e = e.active_descendant(row_key(at));
        }
        let page = (b.height / height / 2.0).max(1.0) as usize;
        let free: Vec<_> = (0..count).filter(|i| rows[*i].enabled).collect();
        let keys = row_key.clone();
        e = e.on_key(move |shell: &mut Shell<A>, key: &KeyEvent, tx: &mut Tx| {
            let from = at.and_then(|at| free.iter().position(|i| *i == at));
            let Some(to) = moved(&key.key, from, free.len(), page) else {
                return false;
            };
            select(shell, free[to], tx);
            tx.scroll_into_view(keys(free[to]));
            true
        });
        if fits {
            let rows = (0..count).map(|i| {
                let e = one(i).key(row_key(i)).py(7.0);
                e.min_h(high(rows[i].is_tall()))
            });
            return e.children(rows);
        }
        let content = col().w_full().growth(GrowthSpec::default()).virtual_rows(
            count,
            height,
            move |_: &Shell<A>, i| row_key(i).into(),
            move |_: &Shell<A>, i| one(i).h(height),
        );
        let view = scrolled(b, &format!("{key}-view"), false, content);
        e.min_h(0.0).shrink().grow(1.0).child(view)
    }
}

/// Where a key takes the picked row.
fn moved(key: &Key, from: Option<usize>, count: usize, page: usize) -> Option<usize> {
    let last = count.checked_sub(1)?;
    let to = match (key, from) {
        (Key::Home, _) => 0,
        (Key::End, _) => last,
        (Key::Down | Key::Up | Key::PageDown | Key::PageUp, None) => 0,
        (Key::Down, Some(i)) => i + 1,
        (Key::Up, Some(i)) => i.saturating_sub(1),
        (Key::PageDown, Some(i)) => i + page,
        (Key::PageUp, Some(i)) => i.saturating_sub(page),
        _ => return None,
    };
    Some(to.min(last))
}

/// A button that opens a list of choices (`GtkDropDown`).
pub struct DropDown<A> {
    key: String,
    label: String,
    choices: Vec<(String, String)>,
    current: Option<String>,
    enabled: bool,
    on_select: Callback<A, String>,
}

impl<A: App> DropDown<A> {
    /// A drop-down of (id, what people read). `label` is its accessible name.
    pub fn new(
        key: impl Into<String>,
        label: impl Into<String>,
        choices: impl IntoIterator<Item = (String, String)>,
    ) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            choices: choices.into_iter().collect(),
            current: None,
            enabled: true,
            on_select: Rc::new(|_, _, _| {}),
        }
    }

    /// The id of the current choice.
    pub fn current(mut self, id: impl Into<String>) -> Self {
        self.current = Some(id.into());
        self
    }

    /// Whether it can be used.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Runs `f` with the id that was picked.
    pub fn on_select(mut self, f: impl Fn(&mut A, String, &mut Event<'_>) + 'static) -> Self {
        self.on_select = Rc::new(f);
        self
    }

    /// The element.
    pub fn build(self, b: &mut Build<'_, A>) -> El {
        let s = Style::new(b.look);
        let shown = self
            .choices
            .iter()
            .find(|c| Some(&c.0) == self.current.as_ref());
        let shown = shown.map(|c| c.1.clone()).unwrap_or_default();
        let color = if self.enabled { s.fg } else { s.insensitive() };
        let mut trigger = row()
            .items_center()
            .w_full()
            .gap(6.0)
            .px(8.0)
            .py(5.0)
            .radius(CONTROL_RADIUS)
            .fill(if self.enabled {
                s.control
            } else {
                s.tint(0.03)
            })
            .border(1.0, s.border)
            .focus_border(s.accent);
        if self.enabled {
            trigger = s.lifted(s.raised(s.lit(trigger)));
        }
        let words = text(shown).font(s.body()).color(color).truncate();
        let trigger = trigger
            .child(words.grow(1.0).shrink().a11y_hidden())
            .child(symbolic("pan-down-symbolic", 16.0, color));
        let toggle = self.key.clone();
        let on_select = self.on_select;
        let options = self.choices.into_iter();
        let select = Select::new(self.key.clone())
            .label(self.label)
            .options(options.map(|(id, label)| SelectOption::new(id, label)))
            .current(self.current.as_deref())
            .open(b.is_popup(&self.key))
            .disabled(!self.enabled)
            .popup_autofocus(true)
            .trigger(trigger)
            .placement(Placement::BottomEnd)
            .gap(3.0)
            .surface(s.popover(col().min_w(150.0).max_h(400.0)))
            .rows_container(col().py(3.0))
            .render_option(move |o| {
                let check = if o.selected { s.fg } else { Color::TRANSPARENT };
                let words = text(o.label.to_owned()).font(s.body()).color(s.fg);
                row()
                    .items_center()
                    .gap(12.0)
                    .px(12.0)
                    .py(6.0)
                    .fill(match o.highlighted {
                        true => s.tint(0.15),
                        false => Color::TRANSPARENT,
                    })
                    .hover(s.tint(0.15))
                    .child(words.grow(1.0).a11y_hidden())
                    .child(symbolic("check-active-symbolic", 16.0, check))
            })
            .on_toggle_tx(b.press(move |_, ev| ev.set_popup(Some(&toggle))))
            .on_close_tx(b.press(|_, ev| ev.set_popup(None)))
            .on_choose(move |shell: &mut Shell<A>, id: &str, tx| {
                shell.act(tx, |app, ev| {
                    ev.set_popup(None);
                    on_select(app, id.to_owned(), ev);
                });
            });
        select.build(&mut b.overlays)
    }
}

#[cfg(test)]
mod tests {
    use crate::rune::{El, Key, col};
    use crate::testing::Tester;
    use crate::{App, Build, DropDown, ListBox, ListRow, window};

    struct Pick {
        row: String,
        disk: String,
        size: String,
    }

    impl App for Pick {
        fn view(&self, b: &mut Build<'_, Self>) -> El {
            let rows = (0..500).map(|i| (i.to_string(), format!("Row {i}")));
            let list = ListBox::new("rows", "Rows", rows)
                .current(&self.row)
                .on_select(|a: &mut Self, id, _| a.row = id)
                .build(b);
            let disk = |id: &str| ListRow::new(id, id).icon("drive-harddisk");
            let small = disk("small").badge("Too small").enabled(false);
            let disks = [disk("first").detail("1 TB"), small, disk("last")];
            let disks = ListBox::new("disks", "Disks", disks)
                .current(&self.disk)
                .fits()
                .on_select(|a: &mut Self, id, _| a.disk = id)
                .build(b);
            let sizes = [("s", "Small"), ("l", "Large")].map(|(i, l)| (i.into(), l.into()));
            let size = DropDown::new("size", "Size", sizes)
                .current(self.size.clone())
                .on_select(|a: &mut Self, id, _| a.size = id)
                .build(b);
            let page = col().w_full().h_full();
            window(b, "Pick", page.child(size).child(disks).child(list))
        }
    }

    fn pick() -> Tester<Pick> {
        let app = Pick {
            row: String::new(),
            disk: String::new(),
            size: "s".into(),
        };
        Tester::new(app, (400.0, 400.0))
    }

    #[test]
    fn keys_move_through_a_long_list() {
        let mut t = pick();
        t.click("rows-2");
        assert_eq!(t.app().row, "2");
        t.act(|_, ev| ev.focus("rows"));
        for (key, row) in [
            (Key::Down, "3"),
            (Key::Up, "2"),
            (Key::End, "499"),
            (Key::Down, "499"),
            (Key::Home, "0"),
        ] {
            t.press(key);
            assert_eq!(t.app().row, row);
            assert!(t.has(&format!("rows-{row}")), "row {row} is out of sight");
        }
        assert!(!t.has("rows-499"), "only what is seen is built");
    }

    #[test]
    fn what_cannot_be_picked_is_passed_over() {
        let mut t = pick();
        assert!(t.reads("first, 1 TB") && t.reads("small, Too small"));
        t.click("disks-small");
        assert_eq!(t.app().disk, "");
        t.click("disks-first");
        t.act(|_, ev| ev.focus("disks"));
        t.press(Key::Down);
        assert_eq!(t.app().disk, "last");
        t.press(Key::Up);
        assert_eq!(t.app().disk, "first");
    }

    #[test]
    fn a_drop_down_picks() {
        let mut t = pick();
        t.click("size-trigger");
        t.press(Key::Down);
        t.press(Key::Enter);
        assert_eq!(t.app().size, "l");
        assert!(t.reads("Large") && !t.reads("Small"));
    }
}
