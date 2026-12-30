use std::rc::Rc;

use rune::{Color, El, col, row, text};

use crate::icon::symbolic;
use crate::style::{CONTROL_RADIUS, Style};
use crate::{Action, App, Build, Callback, Event};

/// The box or circle itself.
fn mark(s: &Style, on: bool, enabled: bool, radius: f32) -> El {
    let e = row().size(15.0, 15.0).center().radius(radius);
    let e = match (on, enabled) {
        (_, false) => e.fill(Color::BLACK.alpha(0.03)),
        (true, true) => s.raised(s.lit(e.fill(s.accent))),
        (false, true) => s.raised(s.lit(e.fill(s.control))),
    };
    let e = s.lifted_little(e.border(1.0, s.border)).a11y_hidden();
    match on {
        true => {
            let color = if enabled {
                Color::WHITE
            } else {
                s.insensitive()
            };
            e.child(symbolic("check-active-symbolic", 12.0, color))
        }
        false => e,
    }
}

/// The mark with its label beside it.
fn labelled(s: &Style, mark: El, label: String, enabled: bool) -> El {
    let color = if enabled { s.fg } else { s.insensitive() };
    let words = text(label.clone())
        .font(s.body())
        .color(color)
        .wrap()
        .shrink()
        .a11y_hidden();
    row()
        .items_center()
        .w_full()
        .gap(6.0)
        .radius(CONTROL_RADIUS)
        .label(label)
        .disabled(!enabled)
        .child(mark)
        .child(words)
}

/// A box to tick, with a label (`GtkCheckButton`).
pub struct CheckButton<A> {
    key: String,
    label: String,
    on: bool,
    enabled: bool,
    on_toggle: Callback<A, bool>,
}

impl<A: App> CheckButton<A> {
    /// A box reading `label`. `key` must be unique in the window.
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

    /// Runs `f` with the new state.
    pub fn on_toggle(mut self, f: impl Fn(&mut A, bool, &mut Event<'_>) + 'static) -> Self {
        self.on_toggle = Rc::new(f);
        self
    }

    /// The element.
    pub fn build(self, b: &Build<'_, A>) -> El {
        let s = Style::new(b.look);
        let mark = mark(&s, self.on, self.enabled, CONTROL_RADIUS);
        let e = labelled(&s, mark, self.label, self.enabled)
            .key(self.key)
            .role("checkbox")
            .checked(self.on);
        if !self.enabled {
            return e;
        }
        let (f, on) = (self.on_toggle, !self.on);
        e.focusable(true)
            .on_press(b.press(move |app, ev| f(app, on, ev)))
    }
}

/// One of a few choices that exclude each other. Put them in a [`RadioButton::group`].
pub struct RadioButton<A> {
    key: String,
    label: String,
    on: bool,
    enabled: bool,
    on_select: Action<A>,
}

impl<A: App> RadioButton<A> {
    /// A choice reading `label`. `key` must be unique in the window.
    pub fn new(key: impl Into<String>, label: impl Into<String>, on: bool) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            on,
            enabled: true,
            on_select: Rc::new(|_, _| {}),
        }
    }

    /// Whether it can be chosen.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Runs `f` when it is chosen.
    pub fn on_select(mut self, f: impl Fn(&mut A, &mut Event<'_>) + 'static) -> Self {
        self.on_select = Rc::new(f);
        self
    }

    /// The element.
    pub fn build(self, b: &Build<'_, A>) -> El {
        let s = Style::new(b.look);
        let mark = mark(&s, self.on, self.enabled, 7.5);
        let e = labelled(&s, mark, self.label, self.enabled)
            .key(self.key)
            .role("radio")
            .checked(self.on);
        if !self.enabled {
            return e;
        }
        let f = self.on_select;
        e.focusable(true)
            .on_press(b.press(move |app, ev| f(app, ev)))
    }

    /// What holds the choices: the arrow keys move between them, and Tab goes past them.
    /// `label` is its accessible name.
    pub fn group(key: impl Into<String>, label: impl Into<String>) -> El {
        col()
            .key(key.into())
            .w_full()
            .role("radiogroup")
            .label(label.into())
            .focus_group()
            .focus_follows()
    }
}

#[cfg(test)]
mod tests {
    use crate::rune::{El, Key, col};
    use crate::testing::Tester;
    use crate::{App, Build, CheckButton, RadioButton, window};

    #[derive(Default)]
    struct Choices {
        size: usize,
        sure: bool,
    }

    impl App for Choices {
        fn view(&self, b: &mut Build<'_, Self>) -> El {
            let sizes = ["Small", "Medium", "Large"].into_iter().enumerate();
            let sizes = sizes.map(|(i, name)| {
                RadioButton::new(format!("size-{i}"), name, self.size == i)
                    .on_select(move |a: &mut Self, _| a.size = i)
                    .build(b)
            });
            let group = RadioButton::<Self>::group("size", "Size").children(sizes);
            let sure = CheckButton::new("sure", "I am sure", self.sure)
                .on_toggle(|a: &mut Self, on, _| a.sure = on);
            let page = col().child(group).child(sure.build(b));
            window(b, "Choices", page)
        }
    }

    #[test]
    fn arrows_move_the_choice() {
        let mut t = Tester::new(Choices::default(), (300.0, 200.0));
        t.click("size-1");
        assert_eq!(t.app().size, 1);
        t.press(Key::Down);
        assert_eq!(t.app().size, 2);
        t.press(Key::Up);
        assert_eq!(t.app().size, 1);
    }

    #[test]
    fn space_ticks_a_box() {
        let mut t = Tester::new(Choices::default(), (300.0, 200.0));
        t.act(|_, ev| ev.focus("sure"));
        t.press(Key::Text(" ".into()));
        assert!(t.app().sure);
        t.click("sure");
        assert!(!t.app().sure);
    }
}
