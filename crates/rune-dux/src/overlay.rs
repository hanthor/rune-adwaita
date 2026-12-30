use std::rc::Rc;

use rune::{Align, El, col, el, text};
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
    picture: Option<El>,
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
            picture: None,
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

    /// Puts `picture` over the title, both in the middle, as Material's dialogs with an icon
    /// have it.
    pub fn picture(mut self, picture: El) -> Self {
        self.picture = Some(picture);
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
        let panel = match self.picture {
            None => card(b, &self.title, content),
            Some(picture) => {
                let title = text(self.title.clone()).font(t.title()).color(t.text);
                let title = title.wrap().w_full().align(Align::Center).role("heading");
                let head = col().w_full().items_center().gap(SPACE_L).child(picture);
                card(b, "", [head.child(title)])
                    .gap(SPACE_L)
                    .padding(SPACE_XL)
                    .radius(RADIUS_XL)
                    // Its tonal buttons have the colour of a card.
                    .fill(t.surface_low)
                    .border(1.0, t.outline_variant)
                    .children(content)
            }
        };
        let panel = panel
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
