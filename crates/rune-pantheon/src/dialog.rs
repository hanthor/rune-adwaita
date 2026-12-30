use std::rc::Rc;

use rune::{Color, El, col, el, row, text};

use crate::style::Style;
use crate::{Action, App, Build, Button, Event, icon};

/// A question or a notice over the window (`GraniteMessageDialog`).
pub struct MessageDialog<A> {
    key: String,
    primary: String,
    secondary: String,
    icon: String,
    content: Option<El>,
    buttons: Vec<Button<A>>,
    on_close: Action<A>,
}

impl<A: App> MessageDialog<A> {
    /// A dialog with an icon such as `dialog-warning`. `key` must be unique in the window.
    pub fn new(
        key: impl Into<String>,
        icon: impl Into<String>,
        primary: impl Into<String>,
        secondary: impl Into<String>,
    ) -> Self {
        Self {
            key: key.into(),
            primary: primary.into(),
            secondary: secondary.into(),
            icon: icon.into(),
            content: None,
            buttons: Vec::new(),
            on_close: Rc::new(|_, _| {}),
        }
    }

    /// Shows something under the text.
    pub fn content(mut self, content: El) -> Self {
        self.content = Some(content);
        self
    }

    /// Adds a button. The one that changes nothing goes first.
    pub fn button(mut self, button: Button<A>) -> Self {
        self.buttons.push(button);
        self
    }

    /// Runs `f` when Escape closes it. The app must then stop showing it.
    pub fn on_close(mut self, f: impl Fn(&mut A, &mut Event<'_>) + 'static) -> Self {
        self.on_close = Rc::new(f);
        self
    }

    /// Puts it over the window.
    pub fn show(self, b: &mut Build<'_, A>) {
        let s = Style::new(b.look);
        let primary = text(self.primary.clone()).font(s.primary()).color(s.fg);
        let secondary = text(self.secondary.clone()).font(s.body()).color(s.fg);
        let mut words = col().grow(1.0).shrink().gap(6.0);
        words = words.child(primary.wrap()).child(secondary.wrap());
        if let Some(content) = self.content {
            words = words.child(content);
        }
        let message = row()
            .w_full()
            .gap(12.0)
            .child(icon::colorful(&self.icon, 48.0, &s))
            .child(words);
        let close = self.on_close;
        Dialog {
            role: "alertdialog",
            description: Some(self.secondary),
            buttons: self.buttons,
            on_close: close,
            ..Dialog::new(self.key, self.primary, message)
        }
        .show(b);
    }
}

/// A panel over the window with content and buttons under it (`GraniteDialog`).
pub struct Dialog<A> {
    key: String,
    title: String,
    width: f32,
    content: El,
    role: &'static str,
    description: Option<String>,
    buttons: Vec<Button<A>>,
    on_close: Action<A>,
}

impl<A: App> Dialog<A> {
    /// A dialog showing `content`. `key` must be unique in the window; `title` is its accessible
    /// name.
    pub fn new(key: impl Into<String>, title: impl Into<String>, content: El) -> Self {
        Self {
            key: key.into(),
            title: title.into(),
            width: 440.0,
            content,
            role: "dialog",
            description: None,
            buttons: Vec::new(),
            on_close: Rc::new(|_, _| {}),
        }
    }

    /// The width, when the window has room for it.
    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    /// Adds a button. The one that changes nothing goes first.
    pub fn button(mut self, button: Button<A>) -> Self {
        self.buttons.push(button);
        self
    }

    /// Runs `f` when Escape closes it. The app must then stop showing it.
    pub fn on_close(mut self, f: impl Fn(&mut A, &mut Event<'_>) + 'static) -> Self {
        self.on_close = Rc::new(f);
        self
    }

    /// Puts it over the window.
    pub fn show(self, b: &mut Build<'_, A>) {
        let s = Style::new(b.look);
        let mut actions = row().w_full().justify_end().flex_wrap().gap(6.0);
        for button in self.buttons {
            actions = actions.child(button.min_width(60.0).build(b));
        }
        let content = col().w_full().shrink().min_h(0.0).pt(6.0);
        let panel = col()
            .w(self.width.min(b.width - 24.0))
            .max_h(b.height - 24.0)
            .px(12.0)
            .py(12.0)
            .gap(28.0)
            .child(content.child(self.content))
            .child(actions);
        let mut dialog = rune_headless::Dialog::alert(self.key)
            .role(self.role)
            .open(true)
            .label(self.title)
            .scrim(el().fill(Color::BLACK.alpha(0.2)))
            .content(s.dialog(panel));
        if let Some(description) = self.description {
            dialog = dialog.description(description);
        }
        let close = self.on_close;
        let close = b.press(move |app, ev| close(app, ev));
        let mut own = Vec::new();
        dialog.on_close_tx(close).build(&mut own);
        // Popups of what is in it go above it.
        own.append(&mut b.overlays);
        b.overlays = own;
    }
}

#[cfg(test)]
mod tests {
    use crate::rune::{El, Key, col};
    use crate::testing::Tester;
    use crate::{App, Build, Button, MessageDialog, window};

    #[derive(Default)]
    struct Ask {
        asking: bool,
        gone: bool,
    }

    impl App for Ask {
        fn view(&self, b: &mut Build<'_, Self>) -> El {
            if self.asking {
                let stay = Button::new("stay", "Stay").first();
                let leave = Button::new("leave", "Leave");
                MessageDialog::new("ask", "dialog-warning", "Leave?", "Nothing is saved.")
                    .button(stay.on_press(|a: &mut Self, _| a.asking = false))
                    .button(leave.on_press(|a: &mut Self, _| a.gone = true))
                    .on_close(|a: &mut Self, _| a.asking = false)
                    .show(b);
            }
            let quit = Button::new("quit", "Quit").on_press(|a: &mut Self, _| a.asking = true);
            window(b, "Ask", col().child(quit.build(b)))
        }
    }

    #[test]
    fn a_dialog_starts_on_the_safe_answer() {
        let mut t = Tester::new(Ask::default(), (500.0, 400.0));
        t.click("quit");
        assert!(t.reads("Leave?") && t.reads("Nothing is saved."));
        t.press(Key::Enter);
        assert!(!t.app().asking && !t.app().gone);
        t.click("quit");
        t.press(Key::Escape);
        assert!(!t.app().asking);
        t.click("quit");
        t.click("leave");
        assert!(t.app().gone);
    }
}
