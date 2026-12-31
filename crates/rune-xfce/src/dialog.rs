//! Questions over the window.

use std::rc::Rc;

use rune::{Color, El, col, el, row, text};
use rune_desktop::{Action, App, Build, Event, Shell};

use crate::style::{Style, drop};

/// A window over the window (`GtkDialog`). Rune has no windows of a parent, so it is drawn in it:
/// a title bar as Xfce's window manager draws it, and what the app puts under it.
pub struct Dialog<A> {
    title: String,
    width: f32,
    urgent: bool,
    on_close: Action<A>,
}

impl<A: App> Dialog<A> {
    /// A dialog this wide.
    pub fn new(title: impl Into<String>, width: f32) -> Self {
        Self {
            title: title.into(),
            width,
            urgent: false,
            on_close: Rc::new(|_, _| {}),
        }
    }

    /// Asks something that has to be answered, which screen readers read out.
    pub fn urgent(mut self) -> Self {
        self.urgent = true;
        self
    }

    /// Runs `f` when Escape is pressed. The app must then stop drawing the dialog.
    pub fn on_close(mut self, f: impl Fn(&mut A, &mut Event<'_>) + 'static) -> Self {
        self.on_close = Rc::new(f);
        self
    }

    /// Draws the dialog over what else there is, with `content` in it.
    pub fn build(self, b: &mut Build<'_, A>, content: El) {
        let s = Style::of(b);
        let bar = row()
            .w_full()
            .h(28.0)
            .center()
            .fill(s.bg.mix(Color::BLACK, 0.06))
            .border_sides([0.0, 0.0, 1.0, 0.0], s.borders)
            .child(text(self.title.clone()).font(s.bold()).color(s.fg))
            .a11y_hidden();
        let panel = col()
            .w(self.width.min(b.width - 24.0))
            .max_h(b.height - 24.0)
            .radius(3.0)
            .fill(s.bg)
            .border(1.0, s.alt_borders)
            .box_shadow(drop(16.0, Color::BLACK.alpha(0.35), false))
            .child(bar)
            .child(
                col()
                    .w_full()
                    .min_h(0.0)
                    .shrink()
                    .px(12.0)
                    .py(12.0)
                    .gap(8.0)
                    .child(content),
            );
        let close = self.on_close;
        let dialog = if self.urgent {
            rune_headless::Dialog::alert("dialog")
        } else {
            rune_headless::Dialog::new("dialog").click_outside(false)
        };
        dialog
            .open(true)
            .label(self.title)
            .scrim(el().fill(Color::BLACK.alpha(0.2)))
            .content(panel)
            .on_close_tx(move |shell: &mut Shell<A>, tx| {
                shell.act(tx, |app, ev| close(app, ev));
            })
            .build(&mut b.overlays);
    }
}

/// Buttons in a row at the right (`GtkBox` with `halign: end`).
pub fn actions(buttons: impl IntoIterator<Item = El>) -> El {
    buttons
        .into_iter()
        .fold(row().w_full().justify_end().gap(8.0), El::child)
}
