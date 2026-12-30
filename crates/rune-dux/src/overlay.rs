use std::rc::Rc;

use rune::{El, col, el};
use rune_desktop::{Action, App, Build, Event};
use rune_headless::Dialog;

use crate::layout::card;
use crate::theme::*;

/// A card over the window, which can't be used until it is gone. Put `autofocus` on its safest
/// button.
pub struct Overlay<A> {
    key: String,
    title: String,
    width: f32,
    scrim: f32,
    role: &'static str,
    on_close: Option<Action<A>>,
}

impl<A: App> Overlay<A> {
    /// A card called `title`. It stays until the app stops drawing it.
    pub fn new(key: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            title: title.into(),
            width: 520.0,
            scrim: 0.75,
            role: "dialog",
            on_close: None,
        }
    }

    /// How wide it is where there is room.
    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    /// How much of the window it hides, up to 1.
    pub fn scrim(mut self, scrim: f32) -> Self {
        self.scrim = scrim;
        self
    }

    /// It asks something that can't wait.
    pub fn alert(mut self) -> Self {
        self.role = "alertdialog";
        self
    }

    /// Lets Escape and a press outside the card close it, by running `f`.
    pub fn on_close(mut self, f: impl Fn(&mut A, &mut Event<'_>) + 'static) -> Self {
        self.on_close = Some(Rc::new(f));
        self
    }

    /// Draws it over what is there, with `content` under the title.
    pub fn build(self, b: &mut Build<'_, A>, content: impl IntoIterator<Item = El>) {
        let t = Theme::new(b.look);
        let panel = card(b, &self.title, content)
            .w(self.width.min(b.width - 2.0 * SPACE_XL))
            .max_h(b.height);
        let mut dialog = Dialog::new(self.key)
            .open(true)
            .role(self.role)
            .label(self.title)
            .scrim(el().fill(t.surface.alpha(self.scrim)))
            .layer_box(col().center().pb(1.0))
            .content(panel);
        dialog = match self.on_close {
            Some(close) => dialog.on_close_tx(b.press(move |app, ev| close(app, ev))),
            None => dialog.close_disabled(true),
        };
        dialog.build(&mut b.overlays);
    }
}
