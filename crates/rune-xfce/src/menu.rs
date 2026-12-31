//! A choice from a menu.

use std::rc::Rc;

use rune::{Color, El, OverscrollBehavior, ScrollSpec, col, row, text};
use rune_desktop::{App, Build, Callback, Event, Shell, icon};
use rune_headless::{Placement, Select, SelectOption};

use crate::style::{Style, drop, shaded};

/// A button that shows what is chosen and opens a menu of the choices (`GtkComboBoxText`).
pub struct ComboBox<A> {
    key: String,
    label: String,
    choices: Vec<(String, String)>,
    current: Option<String>,
    on_select: Callback<A, String>,
}

impl<A: App> ComboBox<A> {
    /// A choice of `choices`, each an id for handlers and the words it shows. `label` is read,
    /// not shown. `key` must be unique in the window; the
    /// button has the key `KEY-trigger`.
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
            on_select: Rc::new(|_, _, _| {}),
        }
    }

    /// The id of what is chosen.
    pub fn current(mut self, id: impl Into<String>) -> Self {
        self.current = Some(id.into());
        self
    }

    /// Runs `f` with the id of what was picked.
    pub fn on_select(mut self, f: impl Fn(&mut A, String, &mut Event<'_>) + 'static) -> Self {
        self.on_select = Rc::new(f);
        self
    }

    /// Draws the button, and the menu over the window while it is open.
    pub fn build(self, b: &mut Build<'_, A>) -> El {
        let s = Style::of(b);
        let c = |light, dark| Color::srgb(if s.look.dark { dark } else { light });
        let shown = self
            .choices
            .iter()
            .find(|(id, _)| Some(id) == self.current.as_ref())
            .map(|(_, words)| words.clone())
            .unwrap_or_default();
        // Every choice is laid out and only the chosen one is seen, so that the button is as
        // wide as the widest.
        let widths = self.choices.iter().map(|(_, words)| {
            text(words.clone())
                .font(s.body())
                .h(0.0)
                .opacity(0.0)
                .a11y_hidden()
        });
        let words = col()
            .child(text(shown).font(s.body()).color(s.fg).a11y_hidden())
            .children(widths);
        let trigger = row()
            .h(s.sp(34.0))
            .items_center()
            .px(9.0)
            .gap(8.0)
            .radius(5.0);
        let trigger = shaded(
            trigger,
            [(0.0, c(0xf6f5f4, 0x353535)), (0.95, c(0xedebe9, 0x323232))],
        )
        .border_gradient(1.0, s.borders, s.alt_borders)
        .box_shadow(drop(2.0, Color::BLACK.alpha(0.07), false))
        .hover(Color::WHITE.alpha(if s.look.dark { 0.03 } else { 0.25 }))
        .child(words)
        .child(icon::symbolic("pan-down-symbolic", 16.0, s.fg));
        let surface = col()
            .min_w(80.0)
            .max_h(400.0)
            .fill(c(0xffffff, 0x2f2f2f))
            .border(1.0, s.borders)
            .box_shadow(drop(6.0, Color::BLACK.alpha(0.2), false));
        let (key, on_select) = (self.key.clone(), self.on_select);
        let open = b.is_popup(&key);
        Select::new(self.key.clone())
            .label(self.label)
            .options(
                self.choices
                    .into_iter()
                    .map(|(id, words)| SelectOption::new(id, words)),
            )
            .current(self.current.as_deref())
            .open(open)
            .disabled(!b.enabled)
            .popup_autofocus(true)
            .trigger(trigger)
            .placement(Placement::BottomStart)
            .surface(surface)
            .rows_container(col().py(4.0))
            .render_option(move |o| {
                let on = o.highlighted;
                row()
                    .items_center()
                    .min_h(25.0)
                    .px(6.0)
                    .fill(if on { s.selected } else { Color::TRANSPARENT })
                    .hover_fill(s.selected)
                    .child(
                        text(o.label.to_owned())
                            .font(s.body())
                            .color(if on { Color::WHITE } else { s.fg })
                            .group_color(Color::WHITE)
                            .a11y_hidden(),
                    )
            })
            .on_toggle_tx(move |shell: &mut Shell<A>, tx| {
                shell.act(tx, |_, ev| ev.set_popup((!open).then_some(key.as_str())));
            })
            .on_close_tx(|shell: &mut Shell<A>, tx| shell.act(tx, |_, ev| ev.set_popup(None)))
            .on_choose(move |shell: &mut Shell<A>, id: &str, tx| {
                let id = id.to_owned();
                shell.act(tx, |app, ev| {
                    ev.set_popup(None);
                    on_select(app, id, ev);
                });
            })
            .build_with(&mut b.overlays, |rows| {
                col()
                    .min_h(0.0)
                    .shrink()
                    .scroll(ScrollSpec::default())
                    .overscroll_behavior(OverscrollBehavior::None)
                    .child(rows)
            })
    }
}
