use std::rc::Rc;

use rune::{Align, Color, El, col, el, row, text};

use crate::app::{App, Build, Callback, Event, Shell};
use crate::button::ButtonStyle;
use crate::style::{ALERT_RADIUS, shadow};

/// How a response button looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResponseStyle {
    /// An ordinary answer.
    Default,
    /// The answer to encourage.
    Suggested,
    /// An answer that destroys something.
    Destructive,
}

/// A question that blocks the window (`AdwAlertDialog`).
pub struct AlertDialog<A> {
    heading: String,
    body: String,
    responses: Vec<(String, String, ResponseStyle)>,
    on_response: Callback<A, String>,
}

impl<A: App> AlertDialog<A> {
    /// A dialog with no responses yet. Escape answers `"close"`.
    pub fn new(heading: impl Into<String>, body: impl Into<String>) -> Self {
        Self {
            heading: heading.into(),
            body: body.into(),
            responses: Vec::new(),
            on_response: Rc::new(|_, _, _| {}),
        }
    }

    /// Adds a button. Put the cancelling one first.
    pub fn response(
        mut self,
        id: impl Into<String>,
        label: impl Into<String>,
        style: ResponseStyle,
    ) -> Self {
        self.responses.push((id.into(), label.into(), style));
        self
    }

    /// Runs `f` with the id of the response. The app must stop showing the dialog.
    pub fn on_response(mut self, f: impl Fn(&mut A, String, &mut Event<'_>) + 'static) -> Self {
        self.on_response = Rc::new(f);
        self
    }

    pub(crate) fn build(self, b: &mut Build<'_, A>) {
        let s = b.style;
        let narrow = b.width < 420.0;
        let mut buttons = if narrow { col() } else { row() }.w_full().gap(12.0);
        for (id, label, style) in self.responses {
            let e = row().key(format!("response-{id}")).center().px(20.0).py(10.0);
            let e = if narrow { e.w_full() } else { e.grow(1.0).shrink() };
            let (e, fg) = match style {
                ResponseStyle::Default => ButtonStyle::Regular,
                ResponseStyle::Suggested => ButtonStyle::Suggested,
                ResponseStyle::Destructive => ButtonStyle::Destructive,
            }
            .paint(e.radius(12.0), &s);
            let on_response = self.on_response.clone();
            buttons = buttons.child(
                e.role("button")
                    .label(label.clone())
                    .focusable(true)
                    .on_press(b.press(move |app, ev| on_response(app, id.clone(), ev)))
                    .child(text(label).font(s.heading()).color(fg).a11y_hidden()),
            );
        }
        let line = |t: String| text(t).wrap().align(Align::Center).w_full();
        let panel: El = col()
            .w((b.width - 60.0).clamp(280.0, 372.0))
            .px(24.0).py(24.0)
            .gap(24.0)
            .radius(ALERT_RADIUS)
            .fill(s.dialog_bg)
            .box_shadow(shadow(0.0, 0.0, 1.0, s.card_shade))
            .box_shadow(shadow(2.0, 24.0, 4.0, Color::BLACK.alpha(0.12)))
            .child(
                col()
                    .w_full()
                    .gap(10.0)
                    .pt(8.0)
                    .child(line(self.heading.clone()).font(s.title_2()))
                    .child(line(self.body.clone()).font(s.body())),
            )
            .child(buttons);
        let on_response = self.on_response;
        rune_headless::AlertDialog::new("alert")
            .open(true)
            .label(self.heading)
            .description(self.body)
            .scrim(el().fill(Color::BLACK.alpha(0.32)))
            .content(panel)
            .on_close_tx(move |shell: &mut Shell<A>, tx| {
                shell.event(tx, |app, ev| on_response(app, "close".into(), ev));
            })
            .build(&mut b.overlays);
    }
}
