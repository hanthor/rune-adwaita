use std::rc::Rc;

use rune::edit::Key;
use rune::{Color, El, LineCap, Shape, col, el, row, text};
use rune_desktop::{Action, App, Build, Callback, Event, Shell};

use crate::button::focus_ring;
use crate::theme::*;

/// Where an item is in its group, which says which of its corners are round.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    first: bool,
    last: bool,
}

impl Place {
    /// The only item.
    pub const ALONE: Self = Self {
        first: true,
        last: true,
    };

    /// The item at `index` of `count`.
    pub fn of(index: usize, count: usize) -> Self {
        Self {
            first: index == 0,
            last: index + 1 >= count,
        }
    }

    fn corners(self) -> [f32; 4] {
        let end = |is: bool| if is { RADIUS_L } else { RADIUS_XS };
        let (top, bottom) = (end(self.first), end(self.last));
        [top, top, bottom, bottom]
    }
}

/// An item of a [`group`] that can be picked (`DankListItem`): a picture, a title, a line under
/// it, a word at the end, and a radio button.
pub struct ListItem<A> {
    key: String,
    title: String,
    detail: String,
    leading: Option<El>,
    badge: String,
    low: bool,
    mono: bool,
    place: Place,
    selected: bool,
    role: &'static str,
    enabled: bool,
    on_press: Action<A>,
}

impl<A: App> ListItem<A> {
    /// An item reading `title`. `key` must be unique in the window.
    pub fn new(key: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            title: title.into(),
            detail: String::new(),
            leading: None,
            badge: String::new(),
            low: false,
            mono: false,
            place: Place::ALONE,
            selected: false,
            role: "radio",
            enabled: true,
            on_press: Rc::new(|_, _| {}),
        }
    }

    /// The line under the title. An empty one takes no room.
    pub fn detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = detail.into();
        self
    }

    /// Puts something before the words, an icon mostly.
    pub fn leading(mut self, leading: El) -> Self {
        self.leading = Some(leading);
        self
    }

    /// A word at the end. An empty one takes no room.
    pub fn badge(mut self, badge: impl Into<String>) -> Self {
        self.badge = badge.into();
        self
    }

    /// Makes it lower, for a long list of single words.
    pub fn low(mut self) -> Self {
        self.low = true;
        self
    }

    /// Writes the title in the font for code.
    pub fn mono(mut self) -> Self {
        self.mono = true;
        self
    }

    /// Where it is in its group.
    pub fn place(mut self, place: Place) -> Self {
        self.place = place;
        self
    }

    /// Whether it is the one picked.
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// It turns something on or off by itself, rather than being one of many.
    pub fn switch(mut self) -> Self {
        self.role = "switch";
        self
    }

    /// It confirms something by itself, with a box to tick.
    pub fn check(mut self) -> Self {
        self.role = "checkbox";
        self
    }

    /// It does something, rather than being one of many.
    pub fn action(mut self) -> Self {
        self.role = "button";
        self
    }

    /// Whether it can be picked.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Runs `f` when picked.
    pub fn on_press(mut self, f: impl Fn(&mut A, &mut Event<'_>) + 'static) -> Self {
        self.on_press = Rc::new(f);
        self
    }

    /// Draws it.
    pub fn build(self, b: &Build<'_, A>) -> El {
        let on_press = self.on_press.clone();
        let (e, content) = self.draw(b);
        // Inside, for the list clips it.
        let primary = Theme::new(b.look).primary;
        match content {
            Some(_) => {
                focus_ring(e, primary, -1.5).on_press(b.press(move |app, ev| on_press(app, ev)))
            }
            None => e,
        }
    }

    /// The item without what it does, and the colour of its words when it can be used.
    fn draw(self, b: &Build<'_, A>) -> (El, Option<Color>) {
        let t = Theme::new(b.look);
        let enabled = self.enabled && b.enabled;
        let fill = if self.selected {
            t.primary_container
        } else {
            t.surface_low
        };
        let (content, second) = match (enabled, self.selected) {
            (false, _) => (t.disabled_text(), t.disabled_text()),
            (_, true) => (t.on_primary_container, t.on_primary_container),
            _ => (t.text, t.text_variant),
        };
        let font = if self.mono {
            t.mono(t.label())
        } else {
            t.label()
        };
        let mut lines = col().grow(1.0).shrink().min_w(0.0).gap(SPACE_XXS);
        lines = lines.child(line(&self.title).font(font).color(content));
        if !self.detail.is_empty() {
            lines = lines.child(line(&self.detail).font(t.small()).color(second));
        }
        let place = match self.role {
            "switch" | "checkbox" => Place::ALONE,
            _ => self.place,
        };
        let label = match self.badge.is_empty() {
            true => self.title,
            false => format!("{}, {}", self.title, self.badge),
        };
        let mut e = row()
            .key(self.key)
            .w_full()
            .items_center()
            .gap(SPACE_M)
            .min_h(if self.low { FIELD } else { LIST_ITEM })
            .py(SPACE_S)
            .px(SPACE_L)
            .corners(place.corners())
            .fill(fill)
            .role(self.role)
            .label(label);
        if let Some(leading) = self.leading {
            let leading = leading.a11y_hidden();
            e = e.child(if enabled {
                leading
            } else {
                leading.opacity(0.5)
            });
        }
        e = e.child(lines);
        if !self.badge.is_empty() {
            let badge = text(self.badge).font(t.small()).color(second).nowrap();
            let place = row().px(SPACE_S).py(SPACE_XXS).radius(RADIUS_S);
            e = e.child(place.fill(second.alpha(0.12)).child(badge).a11y_hidden());
        }
        e = e.child(mark(&t, self.role, self.selected, second));
        if !self.detail.is_empty() {
            e = e.description(self.detail);
        }
        if self.role != "button" {
            e = e.checked(self.selected);
        }
        if !enabled {
            return (e.disabled(true), None);
        }
        let (hover, press) = t.states(fill, content);
        (e.hover(hover).press(press), Some(content))
    }
}

/// What says at the end of an item whether it is on. `quiet` is the colour of what is off.
fn mark(t: &Theme, role: &str, on: bool, quiet: Color) -> El {
    let e = row().center().a11y_hidden();
    match role {
        "switch" => {
            let (fill, edge, knob) = match on {
                true => (t.primary, t.primary, t.on_primary),
                false => (t.surface_highest, quiet, quiet),
            };
            let size = if on { 20.0 } else { 14.0 };
            let left = if on { 24.0 } else { 7.0 };
            let knob = el().size(size, size).radius(size / 2.0).fill(knob);
            e.size(48.0, 28.0)
                .radius(14.0)
                .fill(fill)
                .border(2.0, edge)
                .child(knob.pin(Some(left), Some((28.0 - size) / 2.0), None, None))
        }
        "checkbox" => {
            let e = e.size(20.0, 20.0).radius(RADIUS_XS);
            if !on {
                return e.border(2.0, quiet);
            }
            let tick = Shape::new()
                .line([5.0, 10.0], [8.5, 13.5], 2.0, LineCap::Round, t.on_primary)
                .line([8.5, 13.5], [15.0, 6.5], 2.0, LineCap::Round, t.on_primary);
            e.fill(t.primary).child(el().size(20.0, 20.0).shape(tick))
        }
        _ => {
            let e = e.size(20.0, 20.0).radius(10.0);
            match on {
                true => e
                    .border(2.0, t.primary)
                    .child(el().size(10.0, 10.0).radius(5.0).fill(t.primary)),
                false => e.border(2.0, quiet),
            }
        }
    }
}

fn line(content: &str) -> El {
    text(content.to_owned()).wrap().w_full().a11y_hidden()
}

/// Items that belong together, one of which can be picked. The arrow keys move between them.
pub fn group(label: impl Into<String>, items: impl IntoIterator<Item = El>) -> El {
    col()
        .w_full()
        .gap(LIST_GAP)
        .role("radiogroup")
        .label(label)
        .children(items)
}

/// Items of which one is picked, as one stop of the Tab key. The arrow keys, Home and End pick
/// another; Enter is left to the app.
pub struct RadioList<A> {
    key: String,
    label: String,
    items: Vec<(String, ListItem<A>)>,
    current: Option<String>,
    on_select: Callback<A, String>,
}

impl<A: App> RadioList<A> {
    /// A list without anything in it. `label` is read, not shown. `key` must be unique in the
    /// window.
    pub fn new(key: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            items: Vec::new(),
            current: None,
            on_select: Rc::new(|_, _, _| {}),
        }
    }

    /// Adds an item. Handlers get its key; in the window that is `KEY-ITEM`.
    pub fn item(mut self, mut item: ListItem<A>) -> Self {
        let id = std::mem::take(&mut item.key);
        item.key = format!("{}-{id}", self.key);
        self.items.push((id, item));
        self
    }

    /// The key of the item that is picked.
    pub fn current(mut self, id: Option<impl Into<String>>) -> Self {
        self.current = id.map(Into::into);
        self
    }

    /// Runs `f` with the key of the item that was picked.
    pub fn on_select(mut self, f: impl Fn(&mut A, String, &mut Event<'_>) + 'static) -> Self {
        self.on_select = Rc::new(f);
        self
    }

    /// Draws the items at their full height.
    pub fn build(self, b: &Build<'_, A>) -> El {
        let t = Theme::new(b.look);
        let count = self.items.len();
        let is_current = |id: &String| Some(id) == self.current.as_ref();
        let at = self.items.iter().position(|(id, _)| is_current(id));
        let free = self.items.iter().enumerate();
        let free: Vec<_> = free
            .filter(|(_, (_, item))| item.enabled)
            .map(|(at, _)| at)
            .collect();
        let names = self.items.iter();
        let names: Rc<Vec<_>> = Rc::new(names.map(|(id, i)| (id.clone(), i.key.clone())).collect());
        let mut list = group(self.label, []).key(self.key.clone()).role("listbox");
        for (index, (id, mut item)) in self.items.into_iter().enumerate() {
            let on = at == Some(index);
            item.role = "option";
            let (mut e, content) = item.place(Place::of(index, count)).selected(on).draw(b);
            if content.is_some() {
                let select = self.on_select.clone();
                e = e.on_press(b.press(move |app, ev| select(app, id.clone(), ev)));
            }
            if on {
                e = e.focus_ring_for(self.key.clone(), 1.5, -1.5, t.primary);
            }
            list = list.child(e);
        }
        if !b.enabled {
            return list;
        }
        let select = self.on_select;
        list.focusable(true)
            .no_focus_ring()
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
                let (id, key) = names[*next].clone();
                shell.act(tx, |app, ev| select(app, id, ev));
                tx.scroll_into_view(key);
                true
            })
    }
}
