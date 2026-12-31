use std::rc::Rc;

use rune::{Color, El, row, text};
use rune_desktop::{Action, App, Build, Event, icon};

use crate::theme::*;

/// How much a button stands out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonKind {
    /// The way on.
    #[default]
    Filled,
    /// Everything else.
    Tonal,
    /// An action that destroys something.
    Destructive,
}

/// A button with a label (`DankButton`).
pub struct Button<A> {
    key: String,
    label: String,
    icon: Option<String>,
    expanded: Option<bool>,
    kind: ButtonKind,
    tall: bool,
    enabled: bool,
    pressed: Option<bool>,
    on_press: Action<A>,
}

impl<A: App> Button<A> {
    /// A filled button reading `label`. `key` must be unique in the window.
    pub fn new(key: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            icon: None,
            expanded: None,
            kind: ButtonKind::Filled,
            tall: false,
            enabled: true,
            pressed: None,
            on_press: Rc::new(|_, _| {}),
        }
    }

    /// Sets how much it stands out.
    pub fn kind(mut self, kind: ButtonKind) -> Self {
        self.kind = kind;
        self
    }

    /// [`ButtonKind::Tonal`].
    pub fn tonal(self) -> Self {
        self.kind(ButtonKind::Tonal)
    }

    /// Puts the symbolic icon `name` before the words.
    pub fn icon(mut self, name: impl Into<String>) -> Self {
        self.icon = Some(name.into());
        self
    }

    /// Says that it shows and hides more below it, and whether that is `open`.
    pub fn expands(mut self, open: bool) -> Self {
        self.expanded = Some(open);
        let arrow = if open {
            "pan-down-symbolic"
        } else {
            "pan-end-symbolic"
        };
        self.icon(arrow)
    }

    /// Large, for the one action of a page.
    pub fn tall(mut self) -> Self {
        self.tall = true;
        self
    }

    /// Whether it can be pressed.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Makes it a button that stays down. It is filled and has a check mark while `on`.
    pub fn toggle(mut self, on: bool) -> Self {
        self.pressed = Some(on);
        self
    }

    /// Runs `f` when pressed.
    pub fn on_press(mut self, f: impl Fn(&mut A, &mut Event<'_>) + 'static) -> Self {
        self.on_press = Rc::new(f);
        self
    }

    /// Draws it.
    pub fn build(self, b: &Build<'_, A>) -> El {
        let t = Theme::new(b.look);
        let enabled = self.enabled && b.enabled;
        let kind = match self.pressed {
            Some(true) => ButtonKind::Filled,
            Some(false) => ButtonKind::Tonal,
            None => self.kind,
        };
        let (fill, content) = match kind {
            _ if !enabled => (t.disabled_fill(), t.disabled_text()),
            ButtonKind::Filled => (t.primary, t.on_primary),
            ButtonKind::Tonal => (t.secondary_container, t.on_secondary_container),
            ButtonKind::Destructive => (t.error, t.on_error),
        };
        let height = if self.tall { BUTTON_M } else { BUTTON_S };
        let shown = match self.pressed {
            Some(true) => format!("\u{2713}  {}", self.label),
            _ => self.label.clone(),
        };
        let mut e = row()
            .key(self.key)
            .center()
            .h(height)
            // Half a point is rounded up, not down, without it.
            .pb(1.0)
            .min_w(58.0)
            .px(ROUNDED + if self.tall { SPACE_XL } else { SPACE_L })
            .radius(height / 2.0)
            .fill(fill)
            .role("button")
            .label(self.label)
            .gap(SPACE_S);
        if let Some(name) = self.icon {
            e = e.child(icon::symbolic(&name, t.sp(16.0), content));
        }
        e = e.child(
            text(shown)
                .font(t.label())
                .color(content)
                .nowrap()
                .truncate()
                .a11y_hidden(),
        );
        if let Some(open) = self.expanded {
            e = e.expanded(open);
        }
        if let Some(on) = self.pressed {
            e = e.role("checkbox").checked(on);
        }
        if !enabled {
            return e.disabled(true);
        }
        let (hover, press) = t.states(fill, content);
        let on_press = self.on_press;
        focus_ring(
            e.hover(hover).press(press).press_scale(0.98),
            t.primary,
            3.0,
        )
        .on_press(b.press(move |app, ev| on_press(app, ev)))
    }
}

/// The ring around what has the keyboard's focus, `offset` away from it.
pub(crate) fn focus_ring(e: El, color: Color, offset: f32) -> El {
    e.focusable(true)
        .press_on_return()
        .focus_ring(1.5, offset, color)
}
