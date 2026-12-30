use std::rc::Rc;

use rune::{El, col, el, row, text};
use rune_desktop::{Action, App, Build, Event};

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

/// An item of a [`group`] that can be picked (`DankListItem`): a title, a line under it, and a
/// radio button.
pub struct ListItem<A> {
    key: String,
    title: String,
    detail: String,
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
        let mut dot = row().size(20.0, 20.0).radius(10.0).center().a11y_hidden();
        dot = dot.border(2.0, if self.selected { t.primary } else { second });
        if self.selected {
            dot = dot.child(el().size(10.0, 10.0).radius(5.0).fill(t.primary));
        }
        let mut e = row()
            .key(self.key)
            .w_full()
            .items_center()
            .gap(SPACE_M)
            .min_h(LIST_ITEM)
            .pb(1.0)
            .px(SPACE_L)
            .corners(self.place.corners())
            .fill(fill)
            .role(self.role)
            .label(self.title)
            .child(lines)
            .child(dot);
        if !self.detail.is_empty() {
            e = e.description(self.detail);
        }
        if self.role != "button" {
            e = e.checked(self.selected);
        }
        if !enabled {
            return e.disabled(true);
        }
        let (hover, press) = t.states(fill, content);
        let on_press = self.on_press;
        // Inside, for the list clips it.
        focus_ring(e.hover(hover).press(press), t.primary, -1.5)
            .on_press(b.press(move |app, ev| on_press(app, ev)))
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
