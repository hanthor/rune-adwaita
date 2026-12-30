use std::rc::Rc;

use rune::{Color, El, LoopSpec, col, el, row, text};
use rune_headless::{Placement, Select, SelectOption};

use crate::button::frame;
use crate::icon::{arrow, icon};
use crate::style::{Style, blend, units};
use crate::{App, Build, Callback, Event, Shell};

/// The look of a radio button. What it stands for is on the element around it.
pub fn radio_button<A: App>(b: &Build<'_, A>, on: bool) -> El {
    let s = Style::of(&b.look);
    let e = row().size(14.0, 14.0).radius(7.0).center().a11y_hidden();
    let e = marked(e, &s, on);
    match on {
        true => e.child(el().size(7.0, 7.0).radius(3.5).fill(s.text)),
        false => e,
    }
}

/// The look of a check box.
pub fn check_box<A: App>(b: &Build<'_, A>, on: bool) -> El {
    let s = Style::of(&b.look);
    let e = row().size(14.0, 14.0).center().a11y_hidden();
    let e = marked(e.radius(2.5), &s, on);
    match on {
        true => e.child(icon("checkmark", 12.0, s.text)),
        false => e,
    }
}

/// A check box with its label beside it, outside of a card.
pub fn check_button<A: App>(
    b: &Build<'_, A>,
    key: &str,
    label: &str,
    on: bool,
    f: impl Fn(&mut A, bool, &mut Event<'_>) + 'static,
) -> El {
    let s = Style::of(&b.look);
    let f = Rc::new(f);
    let again = f.clone();
    let press = b.press(move |app, ev| f(app, !on, ev));
    let again = b.press(move |app, ev| again(app, !on, ev));
    let words = text(label.to_owned()).font(s.body()).color(s.text).wrap();
    let words = el()
        .key(key.to_owned())
        .shrink()
        .min_w(0.0)
        .px(2.0)
        .py(1.0)
        .radius(1.0)
        .role("checkbox")
        .checked(on)
        .label(label.to_owned())
        .focusable(b.enabled)
        .disabled(!b.enabled)
        .focus_fill(s.highlight.alpha(0.05))
        .focus_ring(1.0, 0.0, s.highlight.alpha(0.3))
        .on_press(press)
        .child(words.a11y_hidden());
    row()
        .items_center()
        .gap(units::SMALL_SPACING)
        .child(check_box(b, on).on_press(again).focusable(false))
        .child(words)
}

/// A box that is on has the colour of selected things, as Breeze has it.
fn marked(e: El, s: &Style, on: bool) -> El {
    match on {
        true => e
            .fill(blend(s.button, s.highlight, 0.33))
            .border(1.0, s.highlight),
        false => e.fill(s.button).border(1.0, s.control_border()),
    }
}

fn dot(s: &Style) -> Color {
    blend(s.view, s.text, 0.75)
}

/// The look of a switch.
pub fn switch<A: App>(b: &Build<'_, A>, on: bool) -> El {
    let s = Style::of(&b.look);
    let (fill, border) = match on {
        true => (blend(s.view, s.highlight, 0.5), s.highlight),
        false => (s.button, s.control_border()),
    };
    let knob = el().size(18.0, 18.0).radius(9.0).fill(s.button);
    let knob = knob.border(1.0, border);
    let e = row().size(36.0, 18.0).radius(9.0).fill(fill);
    let e = e.border(1.0, border).items_center().a11y_hidden();
    let e = if on { e.justify_end() } else { e };
    e.child(knob)
}

/// How far along something is, from 0 to 1.
pub fn progress_bar<A: App>(b: &Build<'_, A>, label: &str, part: f32) -> El {
    let s = Style::of(&b.look);
    let part = part.clamp(0.0, 1.0);
    let groove = el().w_full().h(6.0).radius(3.0);
    let groove = groove.fill(blend(s.window, s.text, 0.06)).a11y_hidden();
    let fill = el().h(6.0).w_frac(part).radius(3.0).fill(s.highlight);
    let e = row().key("progress").w_full().h(22.0).items_center();
    let e = e.role("progressbar").label(label);
    e.a11y_value(format!("{:.0}%", part * 100.0))
        .child(groove.child(fill))
}

/// Something is going on, for as long as it is shown.
pub fn busy_indicator<A: App>(b: &Build<'_, A>, label: &str, size: f32) -> El {
    let s = Style::of(&b.look);
    let picture = icon("process-working-symbolic", size, s.text);
    let picture = match b.look.reduced_motion {
        true => picture,
        false => picture.looping(LoopSpec::rotation(1.5)),
    };
    let e = el().size(size, size).role("progressbar").label(label);
    e.child(picture.key("busy"))
}

/// A button that opens a list of choices.
pub struct ComboBox<A> {
    key: String,
    label: String,
    choices: Vec<(String, String)>,
    current: String,
    on_choose: Callback<A, String>,
}

impl<A: App> ComboBox<A> {
    /// A combo box called `label` with `choices`, each an id and what people read.
    pub fn new(
        key: impl Into<String>,
        label: impl Into<String>,
        choices: impl IntoIterator<Item = (String, String)>,
        current: impl Into<String>,
    ) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            choices: choices.into_iter().collect(),
            current: current.into(),
            on_choose: Rc::new(|_, _, _| {}),
        }
    }

    /// Runs `f` with the id of the choice that was made.
    pub fn on_choose(mut self, f: impl Fn(&mut A, String, &mut Event<'_>) + 'static) -> Self {
        self.on_choose = Rc::new(f);
        self
    }

    /// Draws it, `width` points wide.
    pub fn build(self, b: &mut Build<'_, A>, width: f32) -> El {
        let s = Style::of(&b.look);
        let shown = self.choices.iter().find(|(id, _)| *id == self.current);
        let shown = shown.map(|(_, label)| label.clone()).unwrap_or_default();
        let shown = text(shown).font(s.body()).color(s.text).truncate();
        let trigger = row().w_full().h(26.0).px(5.0).items_center();
        let trigger = frame(trigger, &s, b.enabled, false)
            .child(shown.grow(1.0).shrink().min_w(0.0).a11y_hidden())
            .child(el().pr(1.0).child(arrow(false, dot(&s))));
        let list = col().w(width).max_h(300.0).fill(s.view).radius(2.5);
        let list = list.border(1.0, s.popup_border());
        let list = list.box_shadow(crate::dialog::shadow(4.0, 12.0));
        let (key, own) = (self.key.clone(), self.key.clone());
        let open = b.is_popup(&key);
        let on_choose = self.on_choose;
        let option = move |o: rune_headless::SelectOptionState<'_>| {
            let on = o.highlighted;
            let fg = if on { s.highlighted_text } else { s.text };
            let fill = if on { s.highlight } else { Color::TRANSPARENT };
            row()
                .w_full()
                .h(28.0)
                .px(units::LARGE_SPACING)
                .items_center()
                .fill(fill)
                .child(
                    text(o.label.to_owned())
                        .font(s.body())
                        .color(fg)
                        .a11y_hidden(),
                )
        };
        Select::new(self.key.clone())
            .label(self.label)
            .options(
                self.choices
                    .into_iter()
                    .map(|(id, l)| SelectOption::new(id, l)),
            )
            .current(Some(self.current.as_str()))
            .open(open)
            .disabled(!b.enabled)
            .popup_autofocus(true)
            .trigger(trigger)
            .placement(Placement::BottomStart)
            .gap(1.0)
            .surface(list)
            .rows_container(col().w_full().py(1.0))
            .render_option(option)
            .on_toggle_tx(b.press(move |_, ev| {
                ev.set_popup((!open).then_some(&key));
            }))
            .on_close_tx(b.press(|_, ev| ev.set_popup(None)))
            .on_choose(move |shell: &mut Shell<A>, id: &str, tx| {
                shell.act(tx, |app, ev| {
                    ev.set_popup(None);
                    on_choose(app, id.to_owned(), ev);
                    ev.focus(&format!("{own}-trigger"));
                });
            })
            .build(&mut b.overlays)
    }
}
