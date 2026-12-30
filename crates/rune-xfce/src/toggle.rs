//! Check boxes, radio buttons and what folds away.

use std::rc::Rc;

use rune::edit::Key;
use rune::{Color, El, Shape, canvas, col, el, row, text};
use rune_desktop::{App, Build, Callback, Event, Shell, icon};

use crate::style::{Style, drop, shaded};

/// The box or the ring in front of the words.
fn mark(s: &Style, on: bool, round: bool, enabled: bool) -> El {
    let c = |light, dark| Color::srgb(if s.look.dark { dark } else { light });
    let e = el()
        .key("mark")
        .size(16.0, 16.0)
        .mx(4.0)
        .mb(1.0)
        .radius(if round { 8.0 } else { 3.0 })
        .a11y_hidden();
    if !enabled {
        let e = e.fill(s.insensitive_bg).border(1.0, s.borders);
        return if on {
            e.child(sign(round, s.insensitive_fg))
        } else {
            e
        };
    }
    if on {
        let top = s.selected.mix(Color::WHITE, 0.08);
        let border = c(0x3584e4, 0x1b6acb);
        let border = if s.look.accent.is_some() {
            s.selected
        } else {
            border
        };
        shaded(e, [(0.2, top), (0.9, s.selected)])
            .border(1.0, border)
            .box_shadow(drop(0.0, Color::BLACK.alpha(0.05), false))
            .child(sign(round, Color::WHITE))
    } else {
        shaded(
            e,
            [(0.2, c(0xffffff, 0x424242)), (0.9, c(0xffffff, 0x353535))],
        )
        .border(1.0, s.alt_borders)
        .box_shadow(drop(0.0, Color::BLACK.alpha(0.05), false))
    }
}

/// The dot or the check in a mark that is on.
fn sign(round: bool, color: Color) -> El {
    let shape = if round {
        Shape::new().rounded_rect([4.0, 4.0, 8.0, 8.0], 4.0, color)
    } else {
        let cap = rune::LineCap::Round;
        Shape::new()
            .line([4.5, 8.0], [7.0, 10.5], 2.0, cap, color)
            .line([7.0, 10.5], [11.5, 5.0], 2.0, cap, color)
    };
    canvas(shape)
        .pin(Some(0.0), Some(0.0), None, None)
        .size(16.0, 16.0)
}

/// The mark and the words beside it.
fn marked(s: &Style, words: &str, on: bool, round: bool, enabled: bool) -> El {
    row()
        .w_full()
        .items_center()
        .py(2.0)
        .child(mark(s, on, round, enabled))
        .child(
            text(words.to_owned())
                .font(s.body())
                .color(s.ink(enabled))
                .wrap()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .a11y_hidden(),
        )
}

/// A box to tick (`GtkCheckButton`).
pub struct CheckButton<A> {
    key: String,
    label: String,
    on: bool,
    enabled: bool,
    on_toggle: Callback<A, bool>,
}

impl<A: App> CheckButton<A> {
    /// A box that is ticked when `on`. `key` must be unique in the window.
    pub fn new(key: impl Into<String>, label: impl Into<String>, on: bool) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            on,
            enabled: true,
            on_toggle: Rc::new(|_, _, _| {}),
        }
    }

    /// Whether it can be changed.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Runs `f` with what it should become.
    pub fn on_toggle(mut self, f: impl Fn(&mut A, bool, &mut Event<'_>) + 'static) -> Self {
        self.on_toggle = Rc::new(f);
        self
    }

    /// Draws the box.
    pub fn build(self, b: &Build<'_, A>) -> El {
        let s = Style::of(b);
        let enabled = self.enabled && b.enabled;
        let on = self.on;
        let e = marked(&s, &self.label, on, false, enabled)
            .key(self.key)
            .role("checkbox")
            .label(self.label)
            .checked(on);
        if !enabled {
            return e.disabled(true);
        }
        e.focusable(true)
            .on_press(b.press(move |app, ev| (self.on_toggle)(app, !on, ev)))
    }
}

/// One choice of a [`RadioGroup`].
pub struct Radio {
    id: String,
    label: String,
    below: Option<El>,
}

impl Radio {
    /// A choice. Handlers get its `id`.
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            below: None,
        }
    }

    /// Says more under the words.
    pub fn below(mut self, more: El) -> Self {
        self.below = Some(more);
        self
    }
}

/// Choices of which one is on (`GtkRadioButton`). The arrow keys go to the next and turn it on.
pub struct RadioGroup<A> {
    key: String,
    label: String,
    choices: Vec<Radio>,
    current: Option<String>,
    gap: f32,
    gap_below: f32,
    on_select: Callback<A, String>,
}

impl<A: App> RadioGroup<A> {
    /// A group without a choice made. `label` is read, not shown. `key` must be unique in the
    /// window; a choice has the key `KEY-ID`.
    pub fn new(
        key: impl Into<String>,
        label: impl Into<String>,
        choices: impl IntoIterator<Item = Radio>,
    ) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            choices: choices.into_iter().collect(),
            current: None,
            gap: 12.0,
            gap_below: 12.0,
            on_select: Rc::new(|_, _, _| {}),
        }
    }

    /// The id of the choice made.
    pub fn current(mut self, id: Option<impl Into<String>>) -> Self {
        self.current = id.map(Into::into);
        self
    }

    /// The room between choices, and between a choice and what is below it.
    pub fn gaps(mut self, between: f32, below: f32) -> Self {
        (self.gap, self.gap_below) = (between, below);
        self
    }

    /// Runs `f` with the id of the choice made.
    pub fn on_select(mut self, f: impl Fn(&mut A, String, &mut Event<'_>) + 'static) -> Self {
        self.on_select = Rc::new(f);
        self
    }

    /// Draws the group.
    pub fn build(self, b: &Build<'_, A>) -> El {
        let s = Style::of(b);
        let ids: Rc<Vec<String>> = Rc::new(self.choices.iter().map(|c| c.id.clone()).collect());
        let at = ids
            .iter()
            .position(|id| Some(id.as_str()) == self.current.as_deref());
        let mut group = col()
            .key(self.key.clone())
            .role("radiogroup")
            .label(self.label)
            .w_full()
            .gap(self.gap);
        for (index, choice) in self.choices.into_iter().enumerate() {
            let on = at == Some(index);
            let select = self.on_select.clone();
            let id = choice.id.clone();
            let radio = marked(&s, &choice.label, on, true, b.enabled)
                .key(format!("{}-{}", self.key, choice.id))
                .role("radio")
                .label(choice.label)
                .checked(on);
            let radio = if b.enabled {
                radio
                    .focusable(true)
                    // Tab stops once in a group.
                    .tab_index(if on || (at.is_none() && index == 0) {
                        0
                    } else {
                        -1
                    })
                    .on_press(b.press(move |app, ev| select(app, id.clone(), ev)))
            } else {
                radio.disabled(true)
            };
            let one = col().w_full().gap(self.gap_below).child(radio);
            group = group.child(match choice.below {
                Some(more) => one.child(more),
                None => one,
            });
        }
        if !b.enabled || ids.is_empty() {
            return group;
        }
        let (key, select, count) = (self.key, self.on_select, ids.len());
        group.on_key(move |shell: &mut Shell<A>, k, tx| {
            let next = match (&k.key, at) {
                (Key::Down | Key::Right, None) => 0,
                (Key::Up | Key::Left, None) => count - 1,
                (Key::Down | Key::Right, Some(at)) => (at + 1) % count,
                (Key::Up | Key::Left, Some(at)) => (at + count - 1) % count,
                _ => return false,
            };
            let id = ids[next].clone();
            let key = format!("{key}-{id}");
            shell.act(tx, |app, ev| {
                select(app, id, ev);
                ev.focus(&key);
                ev.tx.scroll_into_view(key);
            });
            true
        })
    }
}

/// Words with an arrow that show or hide what is below them (`GtkExpander`).
pub struct Expander {
    key: String,
    label: String,
}

impl Expander {
    /// An expander. `key` must be unique in the window; [`Event::set_expanded`] opens it.
    pub fn new(key: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
        }
    }

    /// Draws it, with `content` when it is open.
    pub fn build<A: App>(
        self,
        b: &mut Build<'_, A>,
        content: impl FnOnce(&mut Build<'_, A>) -> El,
    ) -> El {
        let s = Style::of(b);
        let open = b.is_expanded(&self.key);
        let arrow = if open {
            "pan-down-symbolic"
        } else {
            "pan-end-symbolic"
        };
        let key = self.key.clone();
        let head = row()
            .key(self.key)
            .role("button")
            .label(self.label.clone())
            .expanded(open)
            .focusable(true)
            .items_center()
            .child(icon::symbolic(arrow, 16.0, s.fg))
            .child(text(self.label).font(s.body()).color(s.fg).a11y_hidden())
            .on_press(b.press(move |_, ev| ev.set_expanded(&key, !open)));
        let e = col().w_full().items_start().child(head);
        if open { e.child(content(b)) } else { e }
    }
}
