use std::rc::Rc;

use rune::{Color, El, OverscrollBehavior, ScrollSpec, Shape, col, el, row, text};
use rune_desktop::{App, Build, Callback, Event, Shell};
use rune_headless::{Placement, Select, SelectOption};

use crate::theme::*;

/// A text field with a list of what can be typed. The list has what matches the text, or
/// everything when the text is one of the options. `key` is the key of the input.
pub struct ComboBox<A> {
    key: String,
    label: String,
    text: String,
    options: Rc<[String]>,
    width: f32,
    on_change: Callback<A, String>,
}

impl<A: App> ComboBox<A> {
    /// A field with `text` in it. `label` is its accessible name.
    pub fn new(
        key: impl Into<String>,
        label: impl Into<String>,
        text: impl Into<String>,
        options: Rc<[String]>,
    ) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            text: text.into(),
            options,
            width: 300.0,
            on_change: Rc::new(|_, _, _| {}),
        }
    }

    /// How wide it is.
    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    /// Runs `f` with the text typed or the option picked.
    pub fn on_change(mut self, f: impl Fn(&mut A, String, &mut Event<'_>) + 'static) -> Self {
        self.on_change = Rc::new(f);
        self
    }

    /// Draws it.
    pub fn build(self, b: &mut Build<'_, A>) -> El {
        let t = Theme::new(b.look);
        let height = 25.0_f32.max(t.sp(17.0) + 8.0);
        let popup = format!("{}-list", self.key);
        let known = self.options.contains(&self.text);
        let typed = self.on_change.clone();
        let input = b
            .field(&self.key, &self.text, t.body(), move |app, text, ev| {
                typed(app, text, ev)
            })
            .w_full()
            .color(t.text)
            .caret(t.primary, t.primary.alpha(0.4))
            .label(self.label.clone())
            .no_focus_ring();
        let arrow = row()
            .w(18.0)
            .h_full()
            .center()
            .fill(blend(t.surface_high, t.text, 0.08))
            .hover(blend(t.surface_high, t.text, 0.16))
            .focus_ring(1.5, -1.5, t.primary)
            .child(chevron(t.text_variant));
        let edge = blend(t.surface, Color::BLACK, 0.3);

        let toggle = popup.clone();
        let picked = self.on_change;
        let open = b.is_popup(&popup) && b.enabled;
        let needle = if known {
            String::new()
        } else {
            self.text.trim().to_lowercase()
        };
        let shown = self
            .options
            .iter()
            .filter(|o| open && o.to_lowercase().contains(&needle))
            .map(|o| SelectOption::new(o.clone(), o.clone()));
        let select = Select::new(popup)
            .label(self.label)
            .options(shown)
            .current(known.then_some(self.text.as_str()))
            .open(open)
            .disabled(!b.enabled)
            .popup_autofocus(true)
            .trigger(arrow)
            .placement(Placement::BottomEnd)
            .gap(2.0)
            .surface(
                col()
                    .w(self.width)
                    .max_h(280.0)
                    .radius(RADIUS_XS)
                    .fill(t.surface_container)
                    .border(1.0, t.outline_variant)
                    .shadow(4.0, 12.0, Color::BLACK.alpha(0.4)),
            )
            .rows_container(col().padding(SPACE_XS))
            .render_option(move |o| {
                let fill = match (o.selected, o.highlighted) {
                    (true, _) => t.primary_container,
                    (_, true) => t.surface_highest,
                    _ => Color::TRANSPARENT,
                };
                row()
                    .w_full()
                    .items_center()
                    .min_h(28.0)
                    .px(SPACE_S)
                    .radius(RADIUS_XS)
                    .fill(fill)
                    .hover(t.surface_highest)
                    .child(
                        text(o.label.to_owned())
                            .font(t.body())
                            .color(if o.selected {
                                t.on_primary_container
                            } else {
                                t.text
                            })
                            .a11y_hidden(),
                    )
            })
            .on_toggle_tx(b.press(move |_, ev| ev.set_popup((!open).then_some(&toggle))))
            .on_close_tx(b.press(|_, ev| ev.set_popup(None)))
            .on_choose(move |shell: &mut Shell<A>, id: &str, tx| {
                shell.act(tx, |app, ev| {
                    ev.set_popup(None);
                    picked(app, id.to_owned(), ev);
                });
            });
        let button = select.build_with(&mut b.overlays, |rows| {
            col()
                .min_h(0.0)
                .shrink()
                .scroll(ScrollSpec::default())
                .overscroll_behavior(OverscrollBehavior::None)
                .child(rows)
        });
        row()
            .w(self.width)
            .h(height)
            .items_center()
            .padding(1.0)
            .pl(SPACE_XS)
            .radius(2.0)
            .fill(t.surface_low)
            .border(1.0, edge)
            .focus_ring_for(self.key, 1.5, -1.5, t.primary)
            .focus_ring_always()
            .child(input)
            .child(el().w(1.0).h_full().fill(edge))
            .child(button)
    }
}

/// An arrow pointing down.
fn chevron(color: Color) -> El {
    let arrow = Shape::new().fill([[0.0, 0.0], [8.0, 0.0], [4.0, 5.0]], color);
    el().size(8.0, 5.0).shape(arrow).a11y_hidden()
}
