//! The controls rows are made of.

use std::rc::Rc;

use rune::{Align, Color, El, GridTrack, col, el, row, text};
use rune_headless::{Placement, Segmented, SegmentedItem, Select, SelectOption, Slider};

use crate::app::{App, Build, Callback, Event, Shell};
use crate::icon::symbolic;
use crate::style::{BUTTON_RADIUS, MENU_RADIUS, Style, shadow};

/// One option of a [`crate::ComboRow`] or [`ToggleGroup`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    /// What handlers get.
    pub id: String,
    /// What people read.
    pub label: String,
    /// A symbolic icon to show instead of the label, in a [`ToggleGroup`].
    pub icon: Option<String>,
}

impl Choice {
    /// An option with an id and a label.
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: None,
        }
    }

    /// Shows a symbolic icon instead of the label, which becomes its tooltip.
    pub fn icon(mut self, icon: impl Into<String>) -> Self {
        self.icon = Some(icon.into());
        self
    }
}

impl From<(&str, &str)> for Choice {
    fn from((id, label): (&str, &str)) -> Self {
        Self::new(id, label)
    }
}

/// The look of a switch. The row around it handles the pressing.
pub(crate) fn switch(on: bool, s: &Style) -> El {
    let track = if on { s.accent_bg } else { s.trough() };
    let knob = el()
        .key("knob")
        .size(20.0, 20.0)
        .radius(10.0)
        .fill(if on {
            Color::WHITE
        } else {
            s.view_bg().mix(Color::WHITE, 0.8)
        })
        .box_shadow(shadow(2.0, 4.0, 0.0, Color::BLACK.alpha(0.2)));
    let e = row()
        .key("switch")
        .size(46.0, 26.0)
        .px(3.0)
        .py(3.0)
        .radius(13.0)
        .fill(track)
        .a11y_hidden();
    let e = if s.prefs.high_contrast {
        e.border(1.0, s.border())
    } else {
        e
    };
    if on {
        e.justify_end().child(knob)
    } else {
        e.child(knob)
    }
}

/// The look of a radio button.
pub(crate) fn radio(on: bool, s: &Style) -> El {
    let e = row()
        .key("radio")
        .size(20.0, 20.0)
        .radius(10.0)
        .center()
        .a11y_hidden();
    if on {
        e.fill(s.accent_bg)
            .child(el().size(8.0, 8.0).radius(4.0).fill(s.accent_fg))
    } else {
        e.border(2.0, s.trough())
    }
}

pub(crate) struct Scale<A> {
    pub key: String,
    pub label: String,
    pub value: f64,
    pub range: (f64, f64),
    pub step: f64,
    pub enabled: bool,
    pub on_change: Callback<A, f64>,
}

impl<A: App> Scale<A> {
    pub fn build(self, s: &Style) -> El {
        const HEIGHT: f32 = 30.0;
        const KNOB: (f32, f32) = (24.0, 18.0);
        const BAR: f32 = 6.0;
        let on_change = self.on_change;
        let mut slider = Slider::new(self.key, self.value as f32)
            .range(self.range.0 as f32..=self.range.1 as f32)
            .step(self.step as f32)
            .label(self.label)
            .knob_size(KNOB.0)
            .disabled(!self.enabled)
            .on_change_tx(move |shell: &mut Shell<A>, v, _done, tx| {
                shell.event(tx, |app, ev| on_change(app, v as f64, ev));
            });
        let at = ((self.value - self.range.0) / (self.range.1 - self.range.0)).clamp(0.0, 1.0);
        let at = if at.is_finite() { at as f32 } else { 0.0 };
        let bar = |key| {
            let e = el()
                .key(key)
                .h(BAR)
                .mt((HEIGHT - BAR) / 2.0)
                .radius(BAR / 2.0);
            e.a11y_hidden()
        };
        let visual = el()
            .w_full()
            .h(HEIGHT)
            .grid_columns(&[
                GridTrack::new(0.0, at * 2.0),
                GridTrack::fixed(KNOB.0),
                GridTrack::new(0.0, (1.0 - at) * 2.0),
            ])
            .child(bar("trough").grid_place(0, 3, 0, 1).fill(s.trough()))
            .child(
                bar("fill")
                    .grid_place(0, 2, 0, 1)
                    .mr(KNOB.0 / 2.0)
                    .fill(s.accent_bg),
            )
            .child(
                el().key("knob")
                    .grid_place(1, 1, 0, 1)
                    .size(KNOB.0, KNOB.1)
                    .mt((HEIGHT - KNOB.1) / 2.0)
                    .radius(KNOB.1 / 2.0)
                    .fill(Color::WHITE)
                    .border(1.0, Color::BLACK.alpha(0.1))
                    .box_shadow(shadow(2.0, 4.0, 0.0, Color::BLACK.alpha(0.2)))
                    .a11y_hidden(),
            );
        slider = slider.content(visual);
        slider.build()
    }
}

/// A drop-down: `trigger` opens a popover listing `choices`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn popup<A: App>(
    b: &mut Build<'_, A>,
    key: &str,
    label: &str,
    choices: Vec<Choice>,
    current: Option<&str>,
    enabled: bool,
    trigger: El,
    on_select: Callback<A, String>,
) -> El {
    let s = b.style;
    let toggle = key.to_owned();
    let select = Select::new(key)
        .label(label)
        .options(
            choices
                .into_iter()
                .map(|c| SelectOption::new(c.id, c.label)),
        )
        .current(current)
        .open(b.ui.popup.as_deref() == Some(key))
        .disabled(!enabled)
        .popup_autofocus(true)
        .trigger(trigger)
        .placement(Placement::BottomEnd)
        .gap(2.0)
        .surface(s.popover(col().min_w(140.0).max_h(400.0)))
        .rows_container(col().px(6.0).py(6.0).gap(0.0))
        .render_option(move |o| {
            let check = if o.selected { s.fg } else { Color::TRANSPARENT };
            row()
                .items_center()
                .gap(12.0)
                .min_h(32.0)
                .px(12.0)
                .radius(MENU_RADIUS)
                .fill(if o.highlighted {
                    s.tint(0.07)
                } else {
                    Color::TRANSPARENT
                })
                .hover(s.tint(0.07))
                .press(s.tint(0.16))
                .child(
                    text(o.label.to_owned())
                        .font(s.body())
                        .color(s.fg)
                        .grow(1.0)
                        .a11y_hidden(),
                )
                .child(symbolic("object-select-symbolic", 16.0, check))
        })
        .on_toggle_tx(move |shell: &mut Shell<A>, _| {
            let ui = &mut shell.ui;
            ui.popup = (ui.popup.as_deref() != Some(&toggle)).then(|| toggle.clone());
        })
        .on_close_tx(|shell: &mut Shell<A>, _| shell.ui.popup = None)
        .on_choose(move |shell: &mut Shell<A>, id: &str, tx| {
            shell.ui.popup = None;
            let id = id.to_owned();
            shell.event(tx, |app, ev| on_select(app, id, ev));
        });
    select.build_with(&mut b.overlays, |rows| {
        col()
            .min_h(0.0)
            .shrink()
            .scroll(rune::ScrollSpec::default())
            .child(rows)
    })
}

/// A few exclusive options side by side (`AdwToggleGroup`).
pub struct ToggleGroup<A> {
    pub(crate) key: String,
    pub(crate) label: String,
    choices: Vec<Choice>,
    active: Option<String>,
    pub(crate) enabled: bool,
    on_select: Callback<A, String>,
    flat: bool,
    round: bool,
    even: bool,
}

impl<A: App> ToggleGroup<A> {
    /// A group with an accessible `label`. `key` must be unique in the window.
    pub fn new<C: Into<Choice>>(
        key: impl Into<String>,
        label: impl Into<String>,
        choices: impl IntoIterator<Item = C>,
    ) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            choices: choices.into_iter().map(Into::into).collect(),
            active: None,
            enabled: true,
            on_select: Rc::new(|_, _, _| {}),
            flat: false,
            round: false,
            even: false,
        }
    }

    /// Draws no background behind the group (`.flat`).
    pub fn flat(mut self) -> Self {
        self.flat = true;
        self
    }

    /// Makes the options equally wide, sharing the room there is.
    pub fn homogeneous(mut self) -> Self {
        self.even = true;
        self
    }

    /// Rounds the ends (`.round`).
    pub fn round(mut self) -> Self {
        self.round = true;
        self
    }

    /// The id of the active option.
    pub fn active(mut self, id: impl Into<String>) -> Self {
        self.active = Some(id.into());
        self
    }

    /// Whether it can be changed.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Runs `f` with the id of the option picked.
    pub fn on_select(mut self, f: impl Fn(&mut A, String, &mut Event<'_>) + 'static) -> Self {
        self.on_select = Rc::new(f);
        self
    }

    pub(crate) fn build(self, b: &Build<'_, A>) -> El {
        let s = b.style;
        let on_select = self.on_select;
        let selected = self.active.as_deref();
        let selected = self
            .choices
            .iter()
            .position(|c| Some(c.id.as_str()) == selected);
        let icons: Vec<_> = self.choices.iter().map(|c| c.icon.clone()).collect();
        let (flat, inset) = (self.flat, if self.flat { 0.0 } else { 3.0 });
        let radius = if self.round { 17.0 } else { BUTTON_RADIUS };
        let even = self.even;
        let side = if self.round { 15.0 } else { 11.0 };
        // Separators are a pixel wide with one on each side.
        let track = row().px(inset).py(inset).gap(3.0).radius(radius);
        let track = track.fill(s.tint(if flat { 0.0 } else { 0.1 }));
        let track = if s.prefs.high_contrast {
            track.border(1.0, s.border())
        } else {
            track
        };
        Segmented::new(self.key)
            .label(self.label)
            .selected_opt(selected)
            .disabled(!self.enabled)
            .container(track)
            .items(
                self.choices
                    .into_iter()
                    .map(|c| SegmentedItem::new(c.id, c.label)),
            )
            .render_item(move |o| {
                let e = row()
                    .center()
                    .min_h(34.0 - inset * 2.0)
                    .radius(radius - inset);
                let e = if even { e.w(0.0).grow(1.0) } else { e };
                let icon = icons.get(o.index).cloned().flatten();
                let e = if icon.is_some() {
                    e.min_w(34.0)
                } else {
                    e.px(side - inset)
                };
                let e = if o.selected && flat {
                    e.fill(s.tint(0.1)).hover(s.tint(0.13))
                } else if o.selected {
                    e.fill(s.active_toggle_bg).box_shadow(shadow(
                        1.0,
                        3.0,
                        1.0,
                        Color::BLACK.alpha(0.1),
                    ))
                } else {
                    e.hover(s.tint(0.07)).press(s.tint(0.16))
                };
                let beside = selected.is_some_and(|i| o.index == i || o.index == i + 1);
                let e = if o.index > 0 && !beside && !flat {
                    let end = if side > 11.0 { 6.0 } else { 3.0 };
                    let line = el().absolute(-2.0, end).size(1.0, 28.0 - end * 2.0);
                    e.child(line.fill(s.border()))
                } else {
                    e
                };
                if let Some(icon) = icon {
                    let e = e.child(symbolic(&icon, 16.0, s.fg));
                    return e.help(o.label.to_owned());
                }
                let label = text(o.label.to_owned()).font(s.heading()).color(s.fg);
                e.child(label.align(Align::Center).a11y_hidden())
            })
            .on_select_tx(move |shell: &mut Shell<A>, _, id: &str, tx| {
                let id = id.to_owned();
                shell.event(tx, |app, ev| on_select(app, id, ev));
            })
            .build()
    }
}
