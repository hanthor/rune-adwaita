use std::rc::Rc;

use rune::{CaretStyle, El, row};

use crate::icon::icon;
use crate::style::{Style, units};
use crate::{Action, App, Build, Button, Callback, Event};

/// A field for one line of text.
pub struct TextField<A> {
    key: String,
    label: String,
    value: String,
    placeholder: String,
    icon: Option<&'static str>,
    secret: Option<(bool, String, Action<A>)>,
    problem: bool,
    on_change: Callback<A, String>,
    on_submit: Option<Action<A>>,
}

impl<A: App> TextField<A> {
    /// A field called `label` that shows `value`. `key` must be unique in the window.
    pub fn new(key: impl Into<String>, label: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            value: value.into(),
            placeholder: String::new(),
            icon: None,
            secret: None,
            problem: false,
            on_change: Rc::new(|_, _, _| {}),
            on_submit: None,
        }
    }

    /// Shows this while the field is empty.
    pub fn placeholder(mut self, text: impl Into<String>) -> Self {
        self.placeholder = text.into();
        self
    }

    /// Shows an icon at the start.
    pub fn icon(mut self, name: &'static str) -> Self {
        self.icon = Some(name);
        self
    }

    /// Shows dots instead of the text, unless `shown`. The button called `label` that shows
    /// or hides the text runs `toggle`.
    pub fn secret(
        mut self,
        shown: bool,
        label: impl Into<String>,
        toggle: impl Fn(&mut A, &mut Event<'_>) + 'static,
    ) -> Self {
        self.secret = Some((shown, label.into(), Rc::new(toggle)));
        self
    }

    /// Marks the field when something is wrong with the text.
    pub fn problem(mut self, problem: bool) -> Self {
        self.problem = problem;
        self
    }

    /// Runs `f` with the text at every change.
    pub fn on_change(mut self, f: impl Fn(&mut A, String, &mut Event<'_>) + 'static) -> Self {
        self.on_change = Rc::new(f);
        self
    }

    /// Runs `f` on Enter.
    pub fn on_submit(mut self, f: impl Fn(&mut A, &mut Event<'_>) + 'static) -> Self {
        self.on_submit = Some(Rc::new(f));
        self
    }

    /// Draws the field.
    pub fn build(self, b: &Build<'_, A>) -> El {
        let s = Style::of(&b.look);
        let on_change = self.on_change;
        let typed = move |app: &mut A, text: String, ev: &mut Event<'_>| on_change(app, text, ev);
        let input = b
            .field(&self.key, &self.value, s.body(), typed)
            .label(self.label)
            .color(s.text)
            .placeholder(self.placeholder, s.disabled_text)
            .caret(s.text, s.highlight.alpha(0.4))
            .caret_style(CaretStyle {
                width: 1.0,
                ..Default::default()
            })
            .grow(1.0)
            .min_w(0.0);
        let input = match &self.secret {
            Some((shown, ..)) => input.secure().revealed(*shown),
            None => input,
        };
        let input = match self.on_submit {
            Some(f) => input.on_submit(b.press(move |app, ev| f(app, ev))),
            None => input,
        };
        let border = match self.problem {
            true => s.negative,
            false => s.control_border(),
        };
        let e = row()
            .w_full()
            .h(30.0)
            .items_center()
            .gap(units::MEDIUM_SPACING)
            .pl(if self.icon.is_some() { 9.0 } else { 6.0 })
            .pr(6.0)
            .radius(2.5)
            .fill(s.view)
            .border(1.0, border)
            .focus_within_ring(1.0, -1.0, s.focus_border());
        let e = match self.icon {
            Some(name) => e.child(icon(name, units::ICON_SMALL, s.disabled_text)),
            None => e,
        };
        let e = e.child(input);
        match self.secret {
            Some((shown, label, toggle)) => {
                let name = if shown {
                    "password-show-off"
                } else {
                    "password-show-on"
                };
                let button = Button::new(format!("{}-reveal", self.key), label)
                    .icon(name)
                    .only_icon()
                    .flat()
                    .on_press(move |app, ev| toggle(app, ev));
                e.pr(1.0).child(button.build(b))
            }
            None => e,
        }
    }
}

/// `Kirigami.SearchField`: a field with a magnifying glass.
pub fn search_field<A: App>(
    key: impl Into<String>,
    label: impl Into<String>,
    value: impl Into<String>,
) -> TextField<A> {
    let label = label.into();
    TextField::new(key, label.clone(), value)
        .placeholder(label)
        .icon("search")
}
