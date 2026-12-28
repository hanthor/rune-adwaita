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
        .mx(3.0)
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
    /// Ticks under the bar, with words or not.
    pub marks: Vec<(f64, Option<String>)>,
    /// Colors along the bar in place of how full it is.
    pub gradient: Option<(Color, Color)>,
    /// Whether the bar is filled up to the value.
    pub filled: bool,
    pub enabled: bool,
    pub on_change: Callback<A, f64>,
}

impl<A: App> Scale<A> {
    pub fn new(key: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            value: 0.0,
            range: (0.0, 1.0),
            step: 0.0,
            marks: Vec::new(),
            gradient: None,
            filled: true,
            enabled: true,
            on_change: Rc::new(|_, _, _| {}),
        }
    }

    pub fn build(self, s: &Style) -> El {
        const PAD: f32 = 12.0;
        const KNOB: f32 = 20.0;
        const BAR: f32 = 4.0;
        // The middle of the knob stays this far inside the bar's ends.
        const INSET: f32 = 2.0;
        let marked = !self.marks.is_empty();
        // One with colors has to show them.
        let thick = if self.gradient.is_some() { 2.0 } else { 0.0 };
        let line = s.sp(17.0);
        let words = self.marks.iter().any(|(_, word)| word.is_some());
        let height = 2.0 * thick
            + match (marked, words) {
                (false, _) => PAD + BAR + PAD,
                (true, false) => PAD + BAR + 12.0,
                (true, true) => PAD + BAR + 12.0 + line,
            };
        let on_change = self.on_change;
        let slider = Slider::new(self.key, self.value as f32)
            .range(self.range.0 as f32..=self.range.1 as f32)
            .step(self.step as f32)
            .label(self.label)
            .knob_size(BAR)
            .disabled(!self.enabled)
            .on_change_tx(move |shell: &mut Shell<A>, v, _done, tx| {
                shell.event(tx, |app, ev| on_change(app, v as f64, ev));
            });
        let range = self.range;
        let share = |value: f64| {
            let at = ((value - range.0) / (range.1 - range.0)).clamp(0.0, 1.0);
            if at.is_finite() { at as f32 } else { 0.0 }
        };
        // Something with its middle at `at` of the way along the bar.
        let place = |at: f32, thing: El| {
            row()
                .absolute(PAD + INSET, 0.0)
                .pin(Some(PAD + INSET), Some(0.0), Some(PAD + INSET), Some(0.0))
                .grid_columns(&[
                    GridTrack::new(0.0, at),
                    GridTrack::fixed(0.0),
                    GridTrack::new(0.0, 1.0 - at),
                ])
                .child(el().grid_place(1, 1, 0, 1).w(0.0).h_full().child(thing))
                .a11y_hidden()
        };
        let at = share(self.value);
        let trough = |e: El| {
            e.pin(Some(PAD), Some(PAD), Some(PAD), None)
                .h(BAR + 2.0 * thick)
                .radius(BAR / 2.0 + thick)
                .a11y_hidden()
        };
        let mut visual = el().w_full().h(height);
        visual = match self.gradient {
            Some((from, to)) => visual.child(
                trough(el()).linear_gradient(std::f32::consts::FRAC_PI_2, [(0.0, from), (1.0, to)]),
            ),
            None if !self.filled => visual.child(trough(el()).fill(s.trough())),
            None => {
                let fill = row()
                    .pin(Some(PAD), Some(PAD), Some(PAD), None)
                    .h(BAR)
                    .grid_columns(&[GridTrack::new(0.0, at), GridTrack::new(0.0, 1.0 - at)])
                    .child(
                        el().grid_place(0, 1, 0, 1)
                            .h(BAR)
                            .radius(BAR / 2.0)
                            .fill(s.accent_bg),
                    );
                visual
                    .child(trough(el()).fill(s.trough()))
                    .child(fill.a11y_hidden())
            }
        };
        for (value, word) in self.marks {
            let at = share(value);
            let tick = el()
                .absolute(-0.5, PAD + BAR + 6.0)
                .size(1.0, 6.0)
                .fill(s.dimmed());
            visual = visual.child(place(at, tick));
            if let Some(word) = word {
                // Under its mark, but no further out than the ends of the row. How wide it is
                // isn't known yet, so this goes by its letters.
                let wide = s.sp(7.2) * word.chars().count() as f32;
                let over = (wide / 2.0 - 14.0).max(0.0);
                let shift = match at {
                    a if a <= 0.0 => over,
                    a if a >= 1.0 => -over,
                    _ => 0.0,
                };
                let word = text(word).font(s.body()).color(s.dimmed());
                let word = row()
                    .absolute(shift - 60.0, PAD + BAR + 12.0)
                    .size(120.0, line)
                    .center()
                    .child(word);
                visual = visual.child(place(at, word));
            }
        }
        let (half, middle) = (KNOB / 2.0, PAD + BAR / 2.0);
        let mut knob = el()
            .key("knob")
            .absolute(-half, middle - half)
            .size(KNOB, KNOB)
            .fill(Color::WHITE);
        knob = knob.box_shadow(shadow(0.0, 0.0, 1.0, Color::BLACK.alpha(0.1)));
        // Points at the marks.
        knob = if marked {
            let mut below = shadow(1.0, 4.0, 0.0, Color::BLACK.alpha(0.2));
            below.x = 1.0;
            knob.corners([half, half, 0.0, half])
                .box_shadow(below)
                .rotate(std::f32::consts::FRAC_PI_4)
        } else {
            knob.radius(half)
                .box_shadow(shadow(2.0, 4.0, 0.0, Color::BLACK.alpha(0.2)))
        };
        slider.content(visual.child(place(at, knob))).build()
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
    // The scrolling list doesn't widen its popover, so the longest choice has to: about 9
    // points a letter, with room for the padding and the check mark.
    let longest = choices.iter().map(|c| c.label.chars().count()).max();
    let widest = (longest.unwrap_or(0) as f32 * 9.0 + 72.0).clamp(140.0, 360.0);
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
        .surface(s.popover(col().min_w(widest).max_h(400.0)))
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
            .overscroll_behavior(rune::OverscrollBehavior::None)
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
        // Every option is as wide as the widest, by holding the labels of all of them.
        let labels: Vec<_> = if even {
            self.choices.iter().map(|c| c.label.clone()).collect()
        } else {
            Vec::new()
        };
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
                let e = if even { e.grow(1.0) } else { e };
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
                let label = label.align(Align::Center).a11y_hidden();
                if !even {
                    return e.child(label);
                }
                let room = labels
                    .iter()
                    .map(|l| text(l.clone()).font(s.heading()).h(0.0).opacity(0.0))
                    .map(El::a11y_hidden);
                e.child(col().items_center().child(label).children(room))
            })
            .on_select_tx(move |shell: &mut Shell<A>, _, id: &str, tx| {
                let id = id.to_owned();
                shell.event(tx, |app, ev| on_select(app, id, ev));
            })
            .build()
    }
}
