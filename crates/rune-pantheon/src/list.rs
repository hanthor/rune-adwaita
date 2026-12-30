use std::rc::Rc;

use rune::{Color, El, GrowthSpec, Key, KeyEvent, ScrollSpec, Tx, col, row, text};
use rune_headless::{Placement, Select, SelectOption};

use crate::icon::symbolic;
use crate::style::{CONTROL_RADIUS, Style};
use crate::{App, Build, Callback, Event, Shell};

/// A list to pick one row of (`GtkListBox`). Only the rows on screen are built.
pub struct ListBox<A> {
    key: String,
    label: String,
    rows: Rc<[String]>,
    selected: Option<usize>,
    on_select: Callback<A, usize>,
}

fn row_key(list: &str, index: usize) -> String {
    format!("{list}-{index}")
}

impl<A: App> ListBox<A> {
    /// A list of `rows`. `key` must be unique in the window; `label` is its accessible name.
    pub fn new(
        key: impl Into<String>,
        label: impl Into<String>,
        rows: impl Into<Rc<[String]>>,
    ) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            rows: rows.into(),
            selected: None,
            on_select: Rc::new(|_, _, _| {}),
        }
    }

    /// The picked row.
    pub fn selected(mut self, index: Option<usize>) -> Self {
        self.selected = index;
        self
    }

    /// Runs `f` with the row that was picked.
    pub fn on_select(mut self, f: impl Fn(&mut A, usize, &mut Event<'_>) + 'static) -> Self {
        self.on_select = Rc::new(f);
        self
    }

    /// Scrolls the list with this key to a row.
    pub fn reveal(ev: &mut Event<'_>, key: &str, index: usize) {
        ev.tx.scroll_into_view(row_key(key, index));
    }

    /// The element. It takes the size it is given, and scrolls.
    pub fn build(self, b: &Build<'_, A>) -> El {
        let s = Style::new(b.look);
        let (key, count, selected) = (self.key.clone(), self.rows.len(), self.selected);
        let height = s.body().line_height + 12.0;
        let (list, rows, on_select) = (key.clone(), self.rows, self.on_select.clone());
        let build = move |_: &Shell<A>, i: usize| {
            let on = selected == Some(i);
            let e = row()
                .w_full()
                .h(height)
                .items_center()
                .px(6.0)
                .fill(if on { s.tint(0.15) } else { Color::TRANSPARENT })
                .role("option")
                .label(rows[i].clone())
                .checked(on)
                .position_in_set(i + 1, count);
            let words = text(rows[i].clone()).font(s.body()).color(s.fg);
            let on_select = on_select.clone();
            e.on_press(move |shell: &mut Shell<A>, tx: &mut Tx| {
                shell.act(tx, |app, ev| on_select(app, i, ev));
            })
            .child(words.truncate().a11y_hidden())
        };
        let content = col().w_full().growth(GrowthSpec::default()).virtual_rows(
            count,
            height,
            move |_: &Shell<A>, i| row_key(&list, i).into(),
            build,
        );
        let page = (b.height / height / 2.0).max(1.0) as usize;
        let (own, on_select) = (key.clone(), self.on_select);
        let keys = move |shell: &mut Shell<A>, key: &KeyEvent, tx: &mut Tx| {
            let Some(to) = moved(&key.key, selected, count, page) else {
                return false;
            };
            shell.act(tx, |app, ev| {
                on_select(app, to, ev);
                Self::reveal(ev, &own, to);
            });
            true
        };
        let mut e = col()
            .key(key.clone())
            .w_full()
            .min_h(0.0)
            .shrink()
            .grow(1.0)
            .fill(s.view)
            .role("listbox")
            .label(self.label)
            .focusable(true)
            .focus_ring(2.0, -2.0, s.focus())
            .on_key(keys)
            .scroll(ScrollSpec::default())
            .overscroll_behavior(rune::OverscrollBehavior::None);
        if let Some(index) = selected {
            e = e.active_descendant(row_key(&key, index));
        }
        e.child(content)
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
    use crate::{App, Build, DropDown, ListBox, window};

    struct Pick {
        row: Option<usize>,
        size: String,
    }

    impl App for Pick {
        fn view(&self, b: &mut Build<'_, Self>) -> El {
            let rows: Vec<String> = (0..500).map(|i| format!("Row {i}")).collect();
            let list = ListBox::new("rows", "Rows", rows)
                .selected(self.row)
                .on_select(|a: &mut Self, i, _| a.row = Some(i))
                .build(b);
            let sizes = [("s", "Small"), ("l", "Large")].map(|(i, l)| (i.into(), l.into()));
            let size = DropDown::new("size", "Size", sizes)
                .current(self.size.clone())
                .on_select(|a: &mut Self, id, _| a.size = id)
                .build(b);
            let page = col().w_full().h_full().child(size).child(list);
            window(b, "Pick", page)
        }
    }

    fn pick() -> Tester<Pick> {
        let app = Pick {
            row: None,
            size: "s".into(),
        };
        Tester::new(app, (400.0, 300.0))
    }

    #[test]
    fn keys_move_through_a_long_list() {
        let mut t = pick();
        t.click("rows-2");
        assert_eq!(t.app().row, Some(2));
        t.act(|_, ev| ev.focus("rows"));
        for (key, row) in [
            (Key::Down, 3),
            (Key::Up, 2),
            (Key::End, 499),
            (Key::Down, 499),
            (Key::Home, 0),
        ] {
            t.press(key);
            assert_eq!(t.app().row, Some(row));
            assert!(t.has(&format!("rows-{row}")), "row {row} is out of sight");
        }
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
