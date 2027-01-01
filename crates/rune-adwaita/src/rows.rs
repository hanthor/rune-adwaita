use std::rc::Rc;

use rune::{Align, El, TextEdit, col, el, row, text, text_input};

use crate::app::{Action, App, Build, Callback, Event, Shell};
use crate::button::Button;
use crate::controls::{Choice, Scale, ToggleGroup, popup, radio, switch};
use crate::icon::symbolic;
use crate::page::list;
use crate::widgets::{ShortcutLabel, Widget};

/// Something that goes in a [`crate::PreferencesGroup`].
pub trait Row<A: App> {
    /// What the row is called, and whether to show it.
    fn info(&self) -> RowInfo;

    /// Whether the row can be used, as far as it knows. One that can't dims itself.
    fn is_enabled(&self) -> bool {
        true
    }

    /// Draws the row.
    fn build(self: Box<Self>, b: &mut Build<'_, A>) -> El;

    /// Rows inside this one.
    fn nested(&self) -> Vec<RowInfo> {
        Vec::new()
    }
}

impl<A: App> Row<A> for Box<dyn Row<A>> {
    fn info(&self) -> RowInfo {
        (**self).info()
    }

    fn is_enabled(&self) -> bool {
        (**self).is_enabled()
    }

    fn build(self: Box<Self>, b: &mut Build<'_, A>) -> El {
        (*self).build(b)
    }

    fn nested(&self) -> Vec<RowInfo> {
        (**self).nested()
    }
}

/// The parts of a row that search and layout need.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowInfo {
    /// Unique in the window; also the key of the element, e.g. to press it in a test.
    pub key: String,
    /// The row's title.
    pub title: String,
    /// The dimmed text under it.
    pub subtitle: Option<String>,
    /// False hides the row.
    pub visible: bool,
}

struct Base {
    info: RowInfo,
    icon: Option<String>,
    enabled: bool,
    property: bool,
}

impl Base {
    fn new(key: impl Into<String>, title: impl Into<String>) -> Self {
        let info = RowInfo {
            key: key.into(),
            title: title.into(),
            subtitle: None,
            visible: true,
        };
        Self {
            info,
            icon: None,
            enabled: true,
            property: false,
        }
    }

    /// Icon, title and subtitle; suffixes go after.
    fn layout<A: App>(&self, b: &Build<'_, A>) -> El {
        let s = &b.style;
        // Read out as the row's name and description, not again as text.
        let (small, big) = ((s.smaller(), s.dimmed()), (s.body(), s.fg));
        let (above, below) = if self.property {
            (small, big)
        } else {
            (big, small)
        };
        let title = text(self.info.title.clone())
            .font(above.0)
            .color(above.1)
            .wrap()
            .a11y_hidden();
        let mut labels = col()
            .grow(1.0)
            .shrink()
            .min_w(0.0)
            .gap(3.0)
            .py(6.0)
            .child(title);
        if let Some(subtitle) = &self.info.subtitle {
            let subtitle = text(subtitle.clone()).font(below.0).color(below.1);
            labels = labels.child(subtitle.wrap().a11y_hidden());
        }
        let mut e = row()
            .w_full()
            .items_center()
            .gap(6.0)
            .min_h(54.0)
            .px(14.0)
            .py(2.0);
        if let Some(icon) = &self.icon {
            e = e.child(symbolic(icon, 16.0, s.fg).mr(6.0));
        }
        if self.enabled {
            e.child(labels)
        } else {
            e.opacity(0.5).child(labels)
        }
    }

    /// Names the whole row and makes it do `f` when pressed.
    fn pressable<A: App>(
        &self,
        e: El,
        role: &'static str,
        b: &Build<'_, A>,
        f: impl Fn(&mut A, &mut Event<'_>) + 'static,
    ) -> El {
        let e = self
            .highlight(self.named(e.role(role)), b)
            .disabled(!self.enabled || !b.enabled);
        if self.enabled && b.enabled {
            e.focusable(true).on_press(b.press(f))
        } else {
            e
        }
    }

    fn named(&self, e: El) -> El {
        let e = e.key(self.info.key.clone()).label(self.info.title.clone());
        match &self.info.subtitle {
            Some(subtitle) => e.description(subtitle.clone()),
            None => e,
        }
    }

    fn highlight<A: App>(&self, e: El, b: &Build<'_, A>) -> El {
        let e = e.corners(b.corners);
        if self.enabled && b.enabled {
            e.hover(b.style.tint(0.03)).press(b.style.tint(0.08))
        } else {
            e
        }
    }
}

/// `prefix` beside a row's icon and title. Suffixes go after.
fn before(prefix: El, title: El) -> El {
    let title = title.px(0.0).w(0.0).grow(1.0).shrink();
    let e = row().w_full().items_center().gap(6.0).px(14.0);
    e.child(prefix.mr(6.0)).child(title)
}

/// Setters every row has.
macro_rules! common {
    ($T:ident) => {
        impl<A: App> $T<A> {
            /// Dimmed text under the title. Empty text takes no room.
            pub fn subtitle(mut self, subtitle: impl Into<String>) -> Self {
                self.base.info.subtitle = Some(subtitle.into()).filter(|s| !s.is_empty());
                self
            }

            /// A symbolic icon before the title.
            pub fn icon(mut self, icon: impl Into<String>) -> Self {
                self.base.icon = Some(icon.into());
                self
            }

            /// Whether it can be changed.
            pub fn enabled(mut self, enabled: bool) -> Self {
                self.base.enabled = self.base.enabled && enabled;
                self
            }

            /// Whether to show it.
            pub fn visible(mut self, visible: bool) -> Self {
                self.base.info.visible = self.base.info.visible && visible;
                self
            }
        }
    };
}

enum Suffix<A> {
    Value(String),
    Button(Button<A>),
    Toggles(ToggleGroup<A>),
    Widget(Box<dyn Widget<A>>),
    Shortcut(String),
}

/// A title with anything after it (`AdwActionRow`).
pub struct ActionRow<A> {
    base: Base,
    prefix: Option<Box<dyn Widget<A>>>,
    suffixes: Vec<Suffix<A>>,
    bold: bool,
    error: bool,
    below: Option<Box<dyn Widget<A>>>,
    on_activated: Option<Action<A>>,
    /// What pressing it sets: the role of that and whether it is on.
    sets: Option<(&'static str, bool)>,
}
common!(ActionRow);

impl<A: App> ActionRow<A> {
    /// A row called `title`. `key` must be unique in the window.
    pub fn new(key: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            base: Base::new(key, title),
            prefix: None,
            suffixes: Vec::new(),
            bold: false,
            error: false,
            below: None,
            on_activated: None,
            sets: None,
        }
    }

    /// Tells a screen reader that the row is a check box, or one of several to pick from,
    /// and whether it is on. The box in the row should then be hidden from it.
    pub(crate) fn sets(mut self, radio: bool, on: bool) -> Self {
        self.sets = Some((if radio { "radio" } else { "checkbox" }, on));
        self
    }

    /// Shows the subtitle as the value of what the title names (`.property`).
    pub fn property(mut self) -> Self {
        self.base.property = true;
        self
    }

    /// Shows that something is wrong, with everything in the row in red (`.error`).
    pub fn error(mut self, error: bool) -> Self {
        self.error = error;
        self
    }

    /// Any widget under the title, over the whole width of the row.
    pub fn below(mut self, widget: impl Widget<A> + 'static) -> Self {
        self.below = Some(Box::new(widget));
        self
    }

    /// Dimmed text at the end.
    pub fn value(mut self, value: impl Into<String>) -> Self {
        self.suffixes.push(Suffix::Value(value.into()));
        self
    }

    /// Shows the value in bold, such as one that was changed.
    pub fn bold_value(mut self, value: impl Into<String>) -> Self {
        self.bold = true;
        self.value(value)
    }

    /// A button at the end.
    pub fn button(mut self, button: Button<A>) -> Self {
        self.suffixes.push(Suffix::Button(button));
        self
    }

    /// Exclusive options at the end.
    pub fn toggle_group(mut self, group: ToggleGroup<A>) -> Self {
        self.suffixes.push(Suffix::Toggles(group));
        self
    }

    /// Any widget at the end.
    pub fn suffix(mut self, widget: impl Widget<A> + 'static) -> Self {
        self.suffixes.push(Suffix::Widget(Box::new(widget)));
        self
    }

    /// Any widget before the title.
    pub fn prefix(mut self, widget: impl Widget<A> + 'static) -> Self {
        self.prefix = Some(Box::new(widget));
        self
    }

    /// Key caps at the end, for a GTK accelerator such as `<Super>Left`.
    pub fn shortcut(mut self, accelerator: impl Into<String>) -> Self {
        self.suffixes.push(Suffix::Shortcut(accelerator.into()));
        self
    }

    /// Makes the whole row a button.
    pub fn on_activated(mut self, f: impl Fn(&mut A, &mut Event<'_>) + 'static) -> Self {
        self.on_activated = Some(Rc::new(f));
        self
    }
}

impl<A: App> Row<A> for ActionRow<A> {
    fn info(&self) -> RowInfo {
        self.base.info.clone()
    }

    fn is_enabled(&self) -> bool {
        self.base.enabled
    }

    fn build(mut self: Box<Self>, b: &mut Build<'_, A>) -> El {
        if std::mem::take(&mut self.error) {
            let outer = b.style.fg;
            b.style.fg = b.style.destructive;
            let row = self.build(b);
            b.style.fg = outer;
            return row;
        }
        let s = b.style;
        let prefix = self.prefix.map(|w| w.build(b));
        let e = self.base.layout(b);
        let mut e = match prefix {
            Some(prefix) => before(prefix, e),
            None => e,
        };
        let mut value_text = None;
        for suffix in self.suffixes {
            e = e.child(match suffix {
                Suffix::Value(value) => {
                    let font = if self.bold { s.heading() } else { s.body() };
                    let t = text(value.clone()).font(font).color(s.dimmed()).wrap();
                    value_text = Some(value);
                    t.align(Align::End)
                        .shrink()
                        .max_w(b.width * 0.5)
                        .a11y_hidden()
                }
                Suffix::Button(button) => {
                    let enabled = self.base.enabled;
                    if enabled {
                        button
                    } else {
                        button.enabled(false)
                    }
                    .build(b)
                }
                Suffix::Toggles(group) => {
                    let enabled = self.base.enabled && group.enabled;
                    group.enabled(enabled).build(b)
                }
                Suffix::Widget(w) => {
                    let outer = b.enabled;
                    b.enabled &= self.base.enabled;
                    let e = w.build(b);
                    b.enabled = outer;
                    e
                }
                Suffix::Shortcut(keys) => {
                    value_text = Some(ShortcutLabel::text(&keys));
                    if keys.is_empty() {
                        text("Disabled")
                            .font(s.body())
                            .color(s.dimmed())
                            .a11y_hidden()
                    } else {
                        ShortcutLabel::new(keys).draw(&s)
                    }
                }
            });
        }
        if let Some(value) = value_text {
            e = e.a11y_value(value);
        }
        if let Some(below) = self.below {
            e = col().w_full().child(e).child(below.build(b));
        }
        let (role, e) = match self.sets {
            Some((role, on)) => (role, e.checked(on)),
            None => ("button", e),
        };
        match self.on_activated {
            Some(f) => self.base.pressable(e, role, b, move |app, ev| f(app, ev)),
            None => self.base.named(e.role("group")),
        }
    }
}

/// A title with a switch (`AdwSwitchRow`).
pub struct SwitchRow<A> {
    base: Base,
    active: bool,
    prefix: Option<Box<dyn Widget<A>>>,
    suffixes: Vec<Box<dyn Widget<A>>>,
    after: Vec<Box<dyn Widget<A>>>,
    below: Option<Box<dyn Widget<A>>>,
    on_toggle: Callback<A, bool>,
}
common!(SwitchRow);

impl<A: App> SwitchRow<A> {
    /// A row called `title`. `key` must be unique in the window.
    pub fn new(key: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            base: Base::new(key, title),
            active: false,
            prefix: None,
            suffixes: Vec::new(),
            after: Vec::new(),
            below: None,
            on_toggle: Rc::new(|_, _, _| {}),
        }
    }

    /// Whether the switch is on.
    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    /// Any widget before the title.
    pub fn prefix(mut self, widget: impl Widget<A> + 'static) -> Self {
        self.prefix = Some(Box::new(widget));
        self
    }

    /// Any widget before the switch, such as a button.
    pub fn suffix(mut self, widget: impl Widget<A> + 'static) -> Self {
        self.suffixes.push(Box::new(widget));
        self
    }

    /// Any widget after the switch, such as a menu.
    pub fn after(mut self, widget: impl Widget<A> + 'static) -> Self {
        self.after.push(Box::new(widget));
        self
    }

    /// Any widget under the title, over the whole width of the row.
    pub fn below(mut self, widget: impl Widget<A> + 'static) -> Self {
        self.below = Some(Box::new(widget));
        self
    }

    /// Runs `f` with the new state.
    pub fn on_toggle(mut self, f: impl Fn(&mut A, bool, &mut Event<'_>) + 'static) -> Self {
        self.on_toggle = Rc::new(f);
        self
    }
}

impl<A: App> Row<A> for SwitchRow<A> {
    fn info(&self) -> RowInfo {
        self.base.info.clone()
    }

    fn is_enabled(&self) -> bool {
        self.base.enabled
    }

    fn build(self: Box<Self>, b: &mut Build<'_, A>) -> El {
        let (active, f) = (self.active, self.on_toggle);
        let mut e = self.base.layout(b);
        if let Some(prefix) = self.prefix {
            e = before(prefix.build(b), e);
        }
        for suffix in self.suffixes {
            e = e.child(suffix.build(b));
        }
        e = e.child(switch(active, &b.style));
        for widget in self.after {
            e = e.child(widget.build(b));
        }
        if let Some(below) = self.below {
            e = col().w_full().child(e).child(below.build(b));
        }
        let e = e.checked(active);
        self.base
            .pressable(e, "switch", b, move |app, ev| f(app, !active, ev))
    }
}

/// A title with one option of many (`AdwComboRow`).
pub struct ComboRow<A> {
    base: Base,
    choices: Vec<Choice>,
    selected: Option<String>,
    on_select: Callback<A, String>,
}
common!(ComboRow);

impl<A: App> ComboRow<A> {
    /// A row called `title`. `key` must be unique in the window.
    pub fn new<C: Into<Choice>>(
        key: impl Into<String>,
        title: impl Into<String>,
        choices: impl IntoIterator<Item = C>,
    ) -> Self {
        Self {
            base: Base::new(key, title),
            choices: choices.into_iter().map(Into::into).collect(),
            selected: None,
            on_select: Rc::new(|_, _, _| {}),
        }
    }

    /// The id of the selected option. An id not among the choices is shown as it is.
    pub fn selected(mut self, id: impl Into<String>) -> Self {
        self.selected = Some(id.into());
        self
    }

    /// Runs `f` with the id of the option picked.
    pub fn on_select(mut self, f: impl Fn(&mut A, String, &mut Event<'_>) + 'static) -> Self {
        self.on_select = Rc::new(f);
        self
    }
}

impl<A: App> Row<A> for ComboRow<A> {
    fn info(&self) -> RowInfo {
        self.base.info.clone()
    }

    fn is_enabled(&self) -> bool {
        self.base.enabled
    }

    fn build(self: Box<Self>, b: &mut Build<'_, A>) -> El {
        let s = b.style;
        let info = &self.base.info;
        let current = self.selected.unwrap_or_default();
        let choice = self.choices.iter().find(|c| c.id == current);
        let label = choice.map_or(&current, |c| &c.label);
        let label = text(label.clone()).font(s.body()).truncate().a11y_hidden();
        let mut e = self.base.layout(b);
        if let Some(icon) = choice.and_then(|c| c.icon.as_ref()) {
            e = e.child(symbolic(icon, 16.0, s.fg));
        }
        e = e.child(label.shrink().max_w(b.width * 0.4));
        // With one choice there is nothing to open.
        if self.choices.len() < 2 {
            return self.base.named(e.role("group"));
        }
        let e = e.child(symbolic("pan-down-symbolic", 16.0, s.fg).ml(3.0));
        let mut e = self.base.highlight(e, b);
        if let Some(subtitle) = &info.subtitle {
            e = e.description(subtitle.clone());
        }
        popup(
            b,
            &info.key,
            &info.title,
            self.choices,
            Some(&current),
            self.base.enabled && b.enabled,
            e,
            self.on_select,
        )
    }
}

/// A title with a number to type or step (`AdwSpinRow`).
pub struct SpinRow<A> {
    base: Base,
    value: f64,
    range: (f64, f64),
    step: f64,
    digits: usize,
    on_change: Callback<A, f64>,
}
common!(SpinRow);

impl<A: App> SpinRow<A> {
    /// A row for a number from `min` to `max`. `key` must be unique in the window.
    pub fn new(key: impl Into<String>, title: impl Into<String>, min: f64, max: f64) -> Self {
        Self {
            base: Base::new(key, title),
            value: min,
            range: (min, max.max(min)),
            step: 1.0,
            digits: 0,
            on_change: Rc::new(|_, _, _| {}),
        }
    }

    /// The current value.
    pub fn value(mut self, value: f64) -> Self {
        self.value = value;
        self
    }

    /// How far a button press moves the value, and the decimals to show.
    pub fn step(mut self, step: f64, digits: usize) -> Self {
        (self.step, self.digits) = (step, digits);
        self
    }

    /// Runs `f` with the new value, always inside the range.
    pub fn on_change(mut self, f: impl Fn(&mut A, f64, &mut Event<'_>) + 'static) -> Self {
        self.on_change = Rc::new(f);
        self
    }
}

/// `value` as typed or stepped, inside `range` and rounded to `digits`.
fn fit(value: f64, range: (f64, f64), digits: usize) -> f64 {
    let scale = 10f64.powi(digits as i32);
    ((value * scale).round() / scale).clamp(range.0, range.1)
}

impl<A: App> Row<A> for SpinRow<A> {
    fn info(&self) -> RowInfo {
        self.base.info.clone()
    }

    fn is_enabled(&self) -> bool {
        self.base.enabled
    }

    fn build(self: Box<Self>, b: &mut Build<'_, A>) -> El {
        let s = b.style;
        let SpinRow {
            base,
            value,
            range,
            step,
            digits,
            on_change,
        } = *self;
        let key = base.info.key.clone();
        let shown = format!("{value:.digits$}");
        let set = {
            let (key, f) = (key.clone(), on_change.clone());
            Rc::new(move |app: &mut A, to: f64, ev: &mut Event<'_>| {
                ev.ui.edits.remove(&key);
                let to = fit(to, range, digits);
                if to != value {
                    f(app, to, ev);
                }
            })
        };
        let round = |icon: &str, what: &str, by: f64, blocked: bool| {
            let label = format!("{what} {}", base.info.title);
            let set = set.clone();
            let e = row()
                .key(format!("{key}-{}", what.to_lowercase()))
                .mx(2.0)
                .size(30.0, 30.0);
            let e = e.center().radius(15.0).role("button").label(label);
            let e = e.child(symbolic(icon, 16.0, s.fg)).fill(s.tint(0.1));
            if blocked || !base.enabled {
                e.opacity(if base.enabled { 0.5 } else { 1.0 })
                    .disabled(true)
            } else {
                e.hover(s.tint(0.15))
                    .press(s.tint(0.3))
                    .focusable(true)
                    .on_press(b.press(move |app, ev| set(app, value + by, ev)))
            }
        };
        let field: El = if base.enabled {
            let (typed_set, step_set) = (set.clone(), set.clone());
            entry(
                b,
                &key,
                &shown,
                None,
                move |app, typed, ev| match typed.trim().replace(',', ".").parse::<f64>() {
                    Ok(to) if to.is_finite() => typed_set(app, to, ev),
                    _ => {}
                },
                None,
                None,
            )
            .label(base.info.title.clone())
            .single_line()
            .on_step(move |shell: &mut Shell<A>, by: i32, tx| {
                shell.event(tx, |app, ev| step_set(app, value + step * by as f64, ev));
            })
        } else {
            text(shown).font(s.numeric())
        };
        let field = field.w(s.sp(10.0 * 6.0)).align(Align::End);
        let e = base.layout(b).child(field.mr(6.0));
        let e = e.child(round(
            "value-decrease-symbolic",
            "Decrease",
            -step,
            value <= range.0,
        ));
        let e = e.child(round(
            "value-increase-symbolic",
            "Increase",
            step,
            value >= range.1,
        ));
        base.named(e.role("group"))
    }
}

/// A one-line text field that commits on Enter or when it loses focus; `activated` runs after
/// Enter only, and `left` whenever the focus leaves.
pub(crate) fn entry<A: App>(
    b: &Build<'_, A>,
    key: &str,
    shown: &str,
    typed: Option<Callback<A, String>>,
    commit: impl Fn(&mut A, String, &mut Event<'_>) + 'static,
    activated: Option<Action<A>>,
    left: Option<Action<A>>,
) -> El {
    let field = format!("{key}-entry");
    let fresh = TextEdit::new(shown);
    let edit = b.ui.edits.get(key).unwrap_or(&fresh);
    let commit = Rc::new({
        let key = key.to_owned();
        move |shell: &mut Shell<A>, tx: &mut rune::Tx| {
            if let Some(edit) = shell.ui.edits.remove(&key) {
                shell.event(tx, |app, ev| commit(app, edit.text.clone(), ev));
            }
        }
    });
    let blur = commit.clone();
    let (key, shown) = (key.to_owned(), shown.to_owned());
    let (changed, own) = (key.clone(), key.clone());
    let input = text_input(edit, b.style.numeric());
    let input = match typed {
        Some(f) => input.on_input_change(move |shell: &mut Shell<A>, tx| {
            if let Some(edit) = shell.ui.edits.get(&changed) {
                let text = edit.text.clone();
                shell.event(tx, |app, ev| f(app, text, ev));
            }
        }),
        None => input,
    };
    input
        .key(field.clone())
        .color(b.style.fg)
        .on_edit(move |shell: &mut Shell<A>| {
            shell
                .ui
                .edits
                .entry(key.clone())
                .or_insert_with(|| TextEdit::new(shown.clone()))
        })
        .on_submit(move |shell: &mut Shell<A>, tx| {
            commit(shell, tx);
            // Rune takes the focus away on Enter; in GTK it stays.
            tx.focus(field.clone(), true);
            if let Some(activated) = &activated {
                shell.event(tx, |app, ev| activated(app, ev));
            }
        })
        .on_focus_change(move |shell: &mut Shell<A>, focused, tx| {
            if focused {
                shell.ui.field = Some(own.clone());
            } else {
                shell.ui.field.take_if(|field| *field == own);
                blur(shell, tx);
                if let Some(left) = &left {
                    shell.event(tx, |app, ev| left(app, ev));
                }
            }
        })
}

/// A title with a slider.
pub struct SliderRow<A> {
    base: Base,
    value: f64,
    range: (f64, f64),
    step: f64,
    marks: Vec<(f64, Option<String>)>,
    width: Option<f32>,
    suffixes: Vec<Box<dyn Widget<A>>>,
    on_change: Callback<A, f64>,
}
common!(SliderRow);

impl<A: App> SliderRow<A> {
    /// A row for a value from `min` to `max`. `key` must be unique in the window.
    pub fn new(key: impl Into<String>, title: impl Into<String>, min: f64, max: f64) -> Self {
        Self {
            base: Base::new(key, title),
            value: min,
            range: (min, max.max(min)),
            step: 0.0,
            marks: Vec::new(),
            width: None,
            suffixes: Vec::new(),
            on_change: Rc::new(|_, _, _| {}),
        }
    }

    /// The current value.
    pub fn value(mut self, value: f64) -> Self {
        self.value = value;
        self
    }

    /// Snaps to multiples of `step`.
    pub fn step(mut self, step: f64) -> Self {
        self.step = step;
        self
    }

    /// Words under the two ends, such as "Slow" and "Fast".
    pub fn ends(mut self, low: impl Into<String>, high: impl Into<String>) -> Self {
        let (first, last) = self.range;
        self.marks.push((first, Some(low.into())));
        self.marks.push((last, Some(high.into())));
        self
    }

    /// A tick under the bar, usually at the default value.
    pub fn mark(mut self, value: f64) -> Self {
        self.marks.push((value, None));
        self
    }

    /// Keeps the slider this wide, so that several line up.
    pub fn slider_width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// Adds a widget after the slider.
    pub fn suffix(mut self, widget: impl Widget<A> + 'static) -> Self {
        self.suffixes.push(Box::new(widget));
        self
    }

    /// Runs `f` with every new value, during a drag too.
    pub fn on_change(mut self, f: impl Fn(&mut A, f64, &mut Event<'_>) + 'static) -> Self {
        self.on_change = Rc::new(f);
        self
    }
}

impl<A: App> Row<A> for SliderRow<A> {
    fn info(&self) -> RowInfo {
        self.base.info.clone()
    }

    fn is_enabled(&self) -> bool {
        self.base.enabled
    }

    fn build(self: Box<Self>, b: &mut Build<'_, A>) -> El {
        let s = b.style;
        let info = &self.base.info;
        let scale = Scale {
            key: format!("{}-slider", info.key),
            label: info.title.clone(),
            value: self.value,
            range: self.range,
            step: self.step,
            marks: self.marks,
            enabled: self.base.enabled && b.enabled,
            on_change: self.on_change,
            ..Scale::new("", "")
        };
        let scale = el().grow(1.0).shrink().min_w(60.0).child(scale.build(&s));
        let mut slider = row().w_full().items_center().gap(6.0).child(scale);
        for suffix in self.suffixes {
            slider = slider.child(suffix.build(b));
        }
        // Beside the title when there is room, under it when not.
        let e = if b.width < 450.0 {
            let title = self.base.layout(b).px(0.0).min_h(0.0);
            col().w_full().px(14.0).py(4.0).child(title).child(slider)
        } else {
            // What the title leaves over is shared.
            let slider = match self.width {
                Some(width) => slider.w(width),
                None => slider.w(115.0).grow(1.0),
            };
            self.base.layout(b).child(slider.ml(6.0))
        };
        self.base.named(e.role("group"))
    }
}

/// A text field with its title inside (`AdwEntryRow`).
pub struct EntryRow<A> {
    base: Base,
    text: String,
    secret: bool,
    lines: bool,
    autofocus: bool,
    error: bool,
    max_length: usize,
    on_change: Option<Callback<A, String>>,
    on_apply: Callback<A, String>,
    on_activate: Option<Action<A>>,
    on_leave: Option<Action<A>>,
    suffixes: Vec<Box<dyn Widget<A>>>,
}
common!(EntryRow);

impl<A: App> EntryRow<A> {
    /// A field called `title`. `key` must be unique in the window.
    pub fn new(key: impl Into<String>, title: impl Into<String>) -> Self {
        let base = Base::new(key, title);
        Self {
            base,
            text: String::new(),
            secret: false,
            lines: false,
            autofocus: false,
            error: false,
            max_length: 0,
            on_change: None,
            suffixes: Vec::new(),
            on_apply: Rc::new(|_, _, _| {}),
            on_activate: None,
            on_leave: None,
        }
    }

    /// Shows that what is typed is wrong (the `error` style class).
    pub fn error(mut self, error: bool) -> Self {
        self.error = error;
        self
    }

    /// How many characters fit; 0 is as many as wanted.
    pub fn max_length(mut self, length: usize) -> Self {
        self.max_length = length;
        self
    }

    /// Adds a widget at the end.
    pub fn suffix(mut self, widget: impl Widget<A> + 'static) -> Self {
        self.suffixes.push(Box::new(widget));
        self
    }

    /// Hides what is typed (`AdwPasswordEntryRow`).
    pub fn secret(mut self) -> Self {
        self.secret = true;
        self
    }

    /// Lets the text have more than one line, with Enter for the next. The row grows with it.
    pub fn multiline(mut self) -> Self {
        self.lines = true;
        self
    }

    /// The text to edit.
    pub fn text(mut self, text: impl Into<String>) -> Self {
        self.text = text.into();
        self
    }

    /// Runs `f` with the text after every change, e.g. to enable a dialog's button.
    pub fn on_change(mut self, f: impl Fn(&mut A, String, &mut Event<'_>) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    /// Takes the keyboard when it appears, for the first thing to fill in.
    pub fn autofocus(mut self) -> Self {
        self.autofocus = true;
        self
    }

    /// Runs `f` with the text on Enter, or when the field loses focus.
    pub fn on_apply(mut self, f: impl Fn(&mut A, String, &mut Event<'_>) + 'static) -> Self {
        self.on_apply = Rc::new(f);
        self
    }

    /// Runs `f` on Enter only, after [`on_apply`](Self::on_apply)
    /// (`AdwEntryRow::entry-activated`).
    pub fn on_activate(mut self, f: impl Fn(&mut A, &mut Event<'_>) + 'static) -> Self {
        self.on_activate = Some(Rc::new(f));
        self
    }

    /// Runs `f` whenever the focus leaves the field.
    pub fn on_leave(mut self, f: impl Fn(&mut A, &mut Event<'_>) + 'static) -> Self {
        self.on_leave = Some(Rc::new(f));
        self
    }
}

/// How far the pencil is from what follows, beside the usual gap.
const PENCIL: f32 = 2.0;

impl<A: App> Row<A> for EntryRow<A> {
    fn info(&self) -> RowInfo {
        self.base.info.clone()
    }

    fn is_enabled(&self) -> bool {
        self.base.enabled
    }

    fn build(self: Box<Self>, b: &mut Build<'_, A>) -> El {
        let s = b.style;
        let on = self.base.enabled && b.enabled;
        let (info, before, f) = (&self.base.info, self.text, self.on_apply);
        let title = text(info.title.clone())
            .font(s.smaller())
            // One that can't be used is dimmed once, not twice.
            .color(match (on, self.error) {
                (true, true) => s.destructive,
                (true, false) => s.dimmed(),
                (false, _) => s.fg,
            })
            .a11y_hidden();
        let before_empty = before.is_empty();
        let field = if self.base.enabled {
            let shown = before.clone();
            let field = entry(
                b,
                &info.key,
                &shown,
                self.on_change,
                move |app, typed, ev| {
                    if typed != before {
                        f(app, typed, ev);
                    }
                },
                self.on_activate,
                self.on_leave,
            )
            .label(info.title.clone());
            let field = if self.lines {
                field
                    .wrap()
                    .return_inserts_newline(true)
                    .indent_with_tab(false)
            } else {
                field.single_line()
            };
            let field = if self.error {
                field.color(s.destructive)
            } else {
                field
            };
            match self.max_length {
                0 => field,
                length => field.max_len(length),
            }
        } else {
            text(before).font(s.body())
        };
        let shown_key = format!("{}-shown", info.key);
        let revealed = b.ui.expanded.contains(&shown_key);
        let field = if self.secret && !revealed {
            field.secure()
        } else {
            field
        };
        let field = if self.autofocus && self.base.enabled {
            field.autofocus()
        } else {
            field
        };
        // An empty field shows its title in the place of the text.
        // Rune starts an edit of every hidden text, so what counts then is the focus.
        let typing = b.ui.edits.contains_key(&info.key)
            && (!self.secret || b.ui.field.as_ref() == Some(&info.key));
        let empty = before_empty && !typing;
        let title = if empty { title.font(s.body()) } else { title };
        let mut labels = col().grow(1.0).shrink().min_w(0.0).child(title);
        if !empty {
            labels = labels.gap(3.0);
        }
        let e = row()
            .w_full()
            .items_center()
            .gap(6.0)
            .min_h(54.0)
            .px(14.0)
            .py(8.0);
        let mut e = e.child(labels.key(format!("{}-text", info.key)).child(if empty {
            field.absolute(0.0, 0.0).w_full().h_full()
        } else {
            field.w_full()
        }));
        if !typing {
            e = e.child(
                row()
                    .key(format!("{}-pencil", info.key))
                    .size(24.0, 24.0)
                    .mr(PENCIL)
                    .center()
                    .child(symbolic("document-edit-symbolic", 16.0, s.fg))
                    .opacity(if on { 1.0 } else { 0.6 }),
            );
        }
        if self.secret {
            let (icon, label) = if revealed {
                ("view-conceal-symbolic", "Hide Text")
            } else {
                ("view-reveal-symbolic", "Show Text")
            };
            let e2 = row()
                .key(shown_key.clone())
                .size(34.0, 34.0)
                .radius(crate::style::BUTTON_RADIUS)
                .center()
                .role("button")
                .label(label)
                .child(symbolic(icon, 16.0, s.fg));
            e = e.child(if self.base.enabled && b.enabled {
                e2.hover(s.tint(0.07))
                    .press(s.tint(0.16))
                    .focusable(true)
                    .on_press(b.press(move |_, ev| {
                        if !ev.ui.expanded.remove(&shown_key) {
                            ev.ui.expanded.insert(shown_key.clone());
                        }
                    }))
            } else {
                e2
            });
        }
        for suffix in self.suffixes {
            e = e.child(suffix.build(b));
        }
        let e = self.base.named(e.role("group")).corners(b.corners);
        let e = s.field_ring(e, &format!("{}-entry", self.base.info.key));
        if self.base.enabled { e } else { e.opacity(0.5) }
    }
}

/// A row that leads to another page.
pub struct NavigationRow<A> {
    base: Base,
    prefix: Option<Box<dyn Widget<A>>>,
    value: Option<String>,
    suffix: Option<Box<dyn Widget<A>>>,
    external: bool,
    on_activated: Action<A>,
}
common!(NavigationRow);

impl<A: App> NavigationRow<A> {
    /// A row called `title`. `key` must be unique in the window.
    pub fn new(key: impl Into<String>, title: impl Into<String>) -> Self {
        let on_activated: Action<A> = Rc::new(|_, _| {});
        Self {
            base: Base::new(key, title),
            prefix: None,
            value: None,
            suffix: None,
            external: false,
            on_activated,
        }
    }

    /// Any widget before the title.
    pub fn prefix(mut self, widget: impl Widget<A> + 'static) -> Self {
        self.prefix = Some(Box::new(widget));
        self
    }

    /// Dimmed text before the arrow.
    pub fn value(mut self, value: impl Into<String>) -> Self {
        self.value = Some(value.into());
        self
    }

    /// Any widget before the arrow.
    pub fn suffix(mut self, widget: impl Widget<A> + 'static) -> Self {
        self.suffix = Some(Box::new(widget));
        self
    }

    /// Shows that this opens another app.
    pub fn external(mut self) -> Self {
        self.external = true;
        self
    }

    /// Runs `f` when pressed.
    pub fn on_activated(mut self, f: impl Fn(&mut A, &mut Event<'_>) + 'static) -> Self {
        self.on_activated = Rc::new(f);
        self
    }
}

impl<A: App> Row<A> for NavigationRow<A> {
    fn info(&self) -> RowInfo {
        self.base.info.clone()
    }

    fn is_enabled(&self) -> bool {
        self.base.enabled
    }

    fn build(self: Box<Self>, b: &mut Build<'_, A>) -> El {
        let s = b.style;
        let prefix = self.prefix.map(|w| w.build(b));
        let e = self.base.layout(b);
        let mut e = match prefix {
            Some(prefix) => before(prefix, e),
            None => e,
        };
        if let Some(value) = self.value {
            e = e.a11y_value(value.clone());
            e = e.child(text(value).font(s.body()).color(s.dimmed()).a11y_hidden());
        }
        if let Some(suffix) = self.suffix {
            e = e.child(suffix.build(b));
        }
        let icon = if self.external {
            "adw-external-link-symbolic"
        } else {
            "go-next-symbolic"
        };
        let e = e.child(symbolic(icon, 16.0, s.fg));
        let f = self.on_activated;
        self.base
            .pressable(e, "button", b, move |app, ev| f(app, ev))
    }
}

/// A row that is one big button (`AdwButtonRow`).
pub struct ButtonRow<A> {
    base: Base,
    end_icon: Option<String>,
    suggested: bool,
    destructive: bool,
    on_activated: Action<A>,
}
common!(ButtonRow);

impl<A: App> ButtonRow<A> {
    /// A button reading `title`. `key` must be unique in the window.
    pub fn new(key: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            base: Base::new(key, title),
            end_icon: None,
            suggested: false,
            destructive: false,
            on_activated: Rc::new(|_, _| {}),
        }
    }

    /// A symbolic icon after the title.
    pub fn end_icon(mut self, icon: impl Into<String>) -> Self {
        self.end_icon = Some(icon.into());
        self
    }

    /// Marks the affirmative action.
    pub fn suggested(mut self) -> Self {
        self.suggested = true;
        self
    }

    /// Marks an action that destroys something.
    pub fn destructive(mut self) -> Self {
        self.destructive = true;
        self
    }

    /// Runs `f` when pressed.
    pub fn on_activated(mut self, f: impl Fn(&mut A, &mut Event<'_>) + 'static) -> Self {
        self.on_activated = Rc::new(f);
        self
    }
}

impl<A: App> Row<A> for ButtonRow<A> {
    fn info(&self) -> RowInfo {
        self.base.info.clone()
    }

    fn is_enabled(&self) -> bool {
        self.base.enabled
    }

    fn build(self: Box<Self>, b: &mut Build<'_, A>) -> El {
        let s = b.style;
        let fg = match (self.destructive, self.suggested) {
            (true, _) => s.destructive,
            (_, true) => s.accent_fg,
            _ => s.fg,
        };
        let mut e = row().w_full().center().gap(6.0).min_h(44.0).px(14.0);
        if let Some(icon) = &self.base.icon {
            e = e.child(symbolic(icon, 16.0, fg));
        }
        e = e.child(
            text(self.base.info.title.clone())
                .font(s.heading())
                .color(fg)
                .a11y_hidden(),
        );
        if let Some(icon) = &self.end_icon {
            e = e.child(symbolic(icon, 16.0, fg));
        }
        if self.suggested {
            e = e.fill(s.accent_bg).corners(b.corners);
        }
        if !self.base.enabled {
            e = e.opacity(0.5);
        }
        let f = self.on_activated;
        self.base
            .pressable(e, "button", b, move |app, ev| f(app, ev))
    }
}

/// One of several exclusive rows, with a radio button.
pub struct RadioRow<A> {
    base: Base,
    active: bool,
    below: Option<Box<dyn Widget<A>>>,
    suffix: Option<Box<dyn Widget<A>>>,
    on_activated: Action<A>,
}
common!(RadioRow);

impl<A: App> RadioRow<A> {
    /// A row called `title`. `key` must be unique in the window.
    pub fn new(key: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            base: Base::new(key, title),
            active: false,
            below: None,
            suffix: None,
            on_activated: Rc::new(|_, _| {}),
        }
    }

    /// Whether this is the chosen one.
    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    /// Any widget under the title, over the whole width of the row.
    pub fn below(mut self, widget: impl Widget<A> + 'static) -> Self {
        self.below = Some(Box::new(widget));
        self
    }

    /// Any widget at the end of the row, usually a button.
    pub fn suffix(mut self, widget: impl Widget<A> + 'static) -> Self {
        self.suffix = Some(Box::new(widget));
        self
    }

    /// Runs `f` when it is chosen.
    pub fn on_activated(mut self, f: impl Fn(&mut A, &mut Event<'_>) + 'static) -> Self {
        self.on_activated = Rc::new(f);
        self
    }
}

impl<A: App> Row<A> for RadioRow<A> {
    fn info(&self) -> RowInfo {
        self.base.info.clone()
    }

    fn is_enabled(&self) -> bool {
        self.base.enabled
    }

    fn build(self: Box<Self>, b: &mut Build<'_, A>) -> El {
        let (active, f) = (self.active, self.on_activated);
        let labels = self.base.layout(b).px(0.0).w(0.0).grow(1.0).shrink();
        let mark = radio(active, &b.style);
        let mark = if self.base.enabled {
            mark
        } else {
            mark.opacity(0.5)
        };
        let mut e = row()
            .w_full()
            .items_center()
            .gap(12.0)
            .px(14.0)
            .child(mark)
            .child(labels);
        if let Some(suffix) = self.suffix {
            e = e.child(suffix.build(b));
        }
        if let Some(below) = self.below {
            e = col().w_full().child(e).child(below.build(b));
        }
        self.base
            .pressable(e.checked(active), "radio", b, move |app, ev| {
                if !active {
                    f(app, ev);
                }
            })
    }
}

/// A row that unfolds to show more rows (`AdwExpanderRow`).
pub struct ExpanderRow<A> {
    base: Base,
    value: Option<String>,
    prefix: Option<Box<dyn Widget<A>>>,
    toggle: Option<(bool, Callback<A, bool>)>,
    rows: Vec<Box<dyn Row<A>>>,
    open: Option<(bool, Callback<A, bool>)>,
}
common!(ExpanderRow);

impl<A: App> ExpanderRow<A> {
    /// A row called `title`. `key` must be unique in the window.
    pub fn new(key: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            base: Base::new(key, title),
            value: None,
            prefix: None,
            toggle: None,
            rows: Vec::new(),
            open: None,
        }
    }

    /// Lets the app say whether the rows inside show, and hear when that should change.
    /// Otherwise the window keeps track of it.
    pub fn open(mut self, open: bool, f: impl Fn(&mut A, bool, &mut Event<'_>) + 'static) -> Self {
        self.open = Some((open, Rc::new(f)));
        self
    }

    /// Any widget before the title.
    pub fn prefix(mut self, widget: impl Widget<A> + 'static) -> Self {
        self.prefix = Some(Box::new(widget));
        self
    }

    /// Text before the arrow.
    pub fn value(mut self, value: impl Into<String>) -> Self {
        self.value = Some(value.into());
        self
    }

    /// Adds a switch for the feature the nested rows configure. They are insensitive while it
    /// is off.
    pub fn enable_switch(
        mut self,
        active: bool,
        f: impl Fn(&mut A, bool, &mut Event<'_>) + 'static,
    ) -> Self {
        self.toggle = Some((active, Rc::new(f)));
        self
    }

    /// Adds a row inside.
    pub fn row(mut self, row: impl Row<A> + 'static) -> Self {
        self.rows.push(Box::new(row));
        self
    }
}

impl<A: App> Row<A> for ExpanderRow<A> {
    fn info(&self) -> RowInfo {
        self.base.info.clone()
    }

    fn is_enabled(&self) -> bool {
        self.base.enabled
    }

    fn nested(&self) -> Vec<RowInfo> {
        self.rows
            .iter()
            .flat_map(|r| std::iter::once(r.info()).chain(r.nested()))
            .collect()
    }

    fn build(self: Box<Self>, b: &mut Build<'_, A>) -> El {
        let s = b.style;
        let key = self.base.info.key.clone();
        // Off, there is nothing to set.
        let off = matches!(self.toggle, Some((false, _)));
        let open = match &self.open {
            Some((open, _)) => *open,
            None => b.ui.expanded.contains(&key),
        } && !off;
        let of = key.clone();
        let told = self.open.map(|(_, f)| f);
        let set_open = Rc::new(
            move |app: &mut A, open: bool, ev: &mut Event<'_>| match &told {
                Some(f) => f(app, open, ev),
                None if open => {
                    ev.ui.expanded.insert(of.clone());
                }
                None => {
                    ev.ui.expanded.remove(&of);
                }
            },
        );
        let outer = b.corners;
        if open {
            b.corners = [outer[0], outer[1], 0.0, 0.0];
        }
        let prefix = self.prefix.map(|w| w.build(b));
        let mut header = self.base.layout(b);
        if let Some(prefix) = prefix {
            header = before(prefix, header);
        }
        if let Some(value) = self.value {
            header = header.child(text(value).font(s.body()).a11y_hidden());
        }
        if let Some((active, f)) = self.toggle {
            let title = self.base.info.title.clone();
            let toggle = switch(active, &s).key(format!("{key}-switch"));
            let toggle = row()
                .child(toggle)
                .role("switch")
                .label(title)
                .checked(active);
            let toggle = toggle.key(format!("{key}-enable")).radius(13.0);
            let set_open = set_open.clone();
            header = header.child(if self.base.enabled && b.enabled {
                toggle.focusable(true).on_press(b.press(move |app, ev| {
                    // Turning it on shows what can be set.
                    set_open(app, !active, ev);
                    f(app, !active, ev);
                }))
            } else {
                toggle
            });
        }
        let arrow = if open { s.accent } else { s.dimmed() };
        let arrow = symbolic("adw-expander-arrow-symbolic", 16.0, arrow).ml(3.0);
        let arrow = if off { arrow.opacity(0.5) } else { arrow };
        header = header.child(if open {
            arrow.icon_rotation(std::f32::consts::PI)
        } else {
            arrow
        });
        let header = self
            .base
            .pressable(header.expanded(open), "button", b, move |app, ev| {
                if !off {
                    set_open(app, !open, ev);
                }
            });
        let mut e = col().w_full().child(header);
        if open {
            b.corners = [0.0, 0.0, outer[2], outer[3]];
            if let Some(rows) = list(self.rows, b) {
                let line = el().w_full().h(1.0).fill(s.separator());
                e = e
                    .child(line)
                    .child(rows.w_full().fill(s.tint(0.02)).corners(b.corners));
            }
        }
        b.corners = outer;
        e
    }
}

#[cfg(test)]
mod tests {
    use super::fit;

    #[test]
    fn numbers_stay_in_range_and_precision() {
        assert_eq!(fit(12.0, (0.0, 10.0), 0), 10.0);
        assert_eq!(fit(-1.0, (0.0, 10.0), 0), 0.0);
        assert_eq!(fit(0.1 + 0.2, (0.0, 1.0), 2), 0.3);
    }
}
