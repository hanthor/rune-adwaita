use std::rc::Rc;

use rune::{Color, El, Shadow, col, el, row, text};

use crate::scroll::scroll_view;
use crate::style::{Style, units};
use crate::{Action, App, Build, Button, Event};

pub(crate) fn shadow(y: f32, blur: f32) -> Shadow {
    Shadow {
        x: 0.0,
        y,
        blur,
        spread: 0.0,
        color: Color::BLACK.alpha(0.2),
        inset: false,
    }
}

/// `Kirigami.Dialog` over the window. Escape and a click beside it close it.
pub struct Dialog<A> {
    key: String,
    title: String,
    body: Option<String>,
    picture: Option<El>,
    content: Option<El>,
    buttons: Vec<Button<A>>,
    close: Option<String>,
    on_close: Action<A>,
}

impl<A: App> Dialog<A> {
    /// A dialog called `title`. The app shows it by building it, and must stop when it closes.
    pub fn new(key: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            title: title.into(),
            body: None,
            picture: None,
            content: None,
            buttons: Vec::new(),
            close: None,
            on_close: Rc::new(|_, _| {}),
        }
    }

    /// `Kirigami.PromptDialog`: a question in words.
    pub fn text(mut self, body: impl Into<String>) -> Self {
        self.body = Some(body.into());
        self
    }

    /// Shows a picture before the words, as `KMessageBox` does.
    pub fn picture(mut self, picture: El) -> Self {
        self.picture = Some(picture);
        self
    }

    /// Shows an element.
    pub fn content(mut self, content: El) -> Self {
        self.content = Some(content);
        self
    }

    /// Adds a button at the bottom. The last one of a question has the keyboard at first, so
    /// it must be the one that changes nothing.
    pub fn button(mut self, button: Button<A>) -> Self {
        self.buttons.push(button);
        self
    }

    /// Adds the button that closes it to the header, called `label`.
    pub fn close_button(mut self, label: impl Into<String>) -> Self {
        self.close = Some(label.into());
        self
    }

    /// Runs `f` when it should close.
    pub fn on_close(mut self, f: impl Fn(&mut A, &mut Event<'_>) + 'static) -> Self {
        self.on_close = Rc::new(f);
        self
    }

    /// Puts the dialog over the window.
    pub fn build(self, b: &mut Build<'_, A>) {
        let s = Style::of(&b.look);
        let prompt = self.body.is_some();
        let on_close = self.on_close;
        let title = text(self.title.clone()).font(s.heading(1)).color(s.text);
        let title = title.wrap().role("heading");
        let head = row().w_full().items_center().justify_between();
        let mut head = head.gap(units::LARGE_SPACING);
        head = head.child(title);
        if let Some(label) = self.close {
            let f = on_close.clone();
            let button = Button::new(format!("{}-close", self.key), label)
                .icon("window-close-symbolic")
                .only_icon()
                .flat()
                .on_press(move |app, ev| f(app, ev));
            head = head.child(button.build(b));
        }
        let most = (b.width - 4.0 * units::GRID_UNIT).max(0.0);
        let mut panel = col()
            .max_w(most)
            .max_h(b.height - 2.0 * units::GRID_UNIT)
            .padding(1.0)
            .radius(units::CORNER_RADIUS)
            .fill(s.view)
            .border(1.0, s.popup_border())
            .box_shadow(shadow(4.0, 16.0))
            .child(head.px(units::LARGE_SPACING).pt(units::LARGE_SPACING));
        if let Some(body) = &self.body {
            let words = text(body.clone()).font(s.body()).color(s.text).wrap();
            let words = words.max_w(most - 2.0 * units::LARGE_SPACING - 2.0);
            let line = row().px(units::LARGE_SPACING);
            panel = panel.child(match self.picture {
                Some(picture) => line
                    .w(400.0_f32.min(most))
                    .items_center()
                    .gap(units::GRID_UNIT)
                    .py(units::LARGE_SPACING)
                    .child(picture)
                    .child(words.grow(1.0).shrink().min_w(0.0)),
                None => line.child(words),
            });
        }
        if let Some(content) = self.content {
            let content = el().pt(13.0).pb(7.0).child(content);
            // Only a dialog taller than the window needs to scroll.
            panel = match b.height < 26.0 * units::GRID_UNIT {
                true => panel.child(scroll_view(b, &format!("{}-view", self.key), content)),
                false => panel.child(content),
            };
        }
        if !self.buttons.is_empty() {
            let line = row().w_full().justify_end().gap(units::MEDIUM_SPACING);
            let line = line.px(units::LARGE_SPACING);
            let line = line.pt(if prompt { units::LARGE_SPACING } else { 0.0 });
            let last = self.buttons.len() - 1;
            let buttons = self.buttons.into_iter().enumerate().map(|(i, a)| {
                let button = a.build(b);
                // The safe answer of a question is the last one.
                match prompt && i == last {
                    true => button.autofocus(),
                    false => button,
                }
            });
            panel = panel.child(line.pb(7.0).children(buttons));
        }
        let close = b.press(move |app: &mut A, ev: &mut Event<'_>| on_close(app, ev));
        let role = if prompt { "alertdialog" } else { "dialog" };
        let dialog = rune_headless::Dialog::new(self.key)
            .role(role)
            .open(true)
            .label(self.title)
            .scrim(el().fill(Color::BLACK.alpha(0.3)))
            .layer_box(col().center())
            .content(panel)
            .on_close_tx(close);
        let dialog = match self.body {
            Some(body) => dialog.description(body),
            None => dialog,
        };
        dialog.build(&mut b.overlays);
    }
}
