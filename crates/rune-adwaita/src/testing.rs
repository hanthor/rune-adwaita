//! Drives an app without a window, for tests.
//!
//! ```
//! use adw::prelude::*;
//! use adw::testing::Tester;
//!
//! struct Lamp { on: bool }
//!
//! impl App for Lamp {
//!     fn view(&self, _: &ViewCx) -> Window<Self> {
//!         Window::new(Page::new("Lamp").group(PreferencesGroup::new().row(
//!             SwitchRow::new("on", "Light").active(self.on).on_toggle(|s: &mut Lamp, on, _| s.on = on),
//!         )))
//!     }
//! }
//!
//! let mut lamp = Tester::new(Lamp { on: false }, (400.0, 300.0));
//! lamp.click("on");
//! assert!(lamp.app().on);
//! ```

use rune::edit::{Key, KeyEvent, Mods};
use rune::{Env, Runtime};

use crate::app::{App, Event, Shell};

/// An app running without a window.
pub struct Tester<A: App> {
    runtime: Runtime<Shell<A>>,
}

impl<A: App> Tester<A> {
    /// Starts `app` in a window of `size` points.
    pub fn new(app: A, size: (f32, f32)) -> Self {
        let view = |s: &Shell<A>, cx: &mut rune::Cx<Shell<A>>| s.view(cx);
        let mut tester = Self {
            runtime: Runtime::new(Shell::new(app), view, size, Env::new(false, 1.0)),
        };
        tester.runtime.on_key = Some(|s, key, tx| s.unused_key(key, tx));
        tester.settle();
        tester
    }

    /// Runs frames until nothing moves.
    pub fn settle(&mut self) {
        self.runtime.frame(0.0);
        for _ in 0..120 {
            if !self.runtime.frame(1.0 / 60.0) {
                break;
            }
        }
    }

    /// The app.
    pub fn app(&self) -> &A {
        &self.runtime.state.app
    }

    /// Runs `f` as a handler would.
    pub fn act(&mut self, f: impl FnOnce(&mut A, &mut Event<'_>)) {
        self.runtime.update(|s, tx| s.act(tx, f));
        self.settle();
    }

    /// Whether the widget with this key is on screen or can be scrolled to.
    pub fn has(&self, key: &str) -> bool {
        self.runtime.find(key).is_some()
    }

    /// Clicks the widget with this key. Panics when there is none.
    pub fn click(&mut self, key: &str) {
        assert!(self.has(key), "there is no widget with the key {key:?}");
        self.runtime.click(key);
        self.settle();
    }

    /// Types into the focused widget.
    pub fn type_text(&mut self, text: &str) {
        for c in text.chars() {
            self.press(Key::Text(c.to_string()));
        }
    }

    /// Presses a key.
    pub fn press(&mut self, key: Key) {
        self.press_with(key, Mods::default());
    }

    /// Presses Ctrl and a letter.
    pub fn command(&mut self, letter: char) {
        let mods = Mods {
            cmd: true,
            ctrl: true,
            ..Mods::default()
        };
        self.press_with(Key::Command(letter), mods);
    }

    /// Presses a key while `mods` are held. As in a window, [`App::key`] hears what no widget
    /// used.
    pub fn press_with(&mut self, key: Key, mods: Mods) {
        self.runtime.key(KeyEvent { key, mods });
        self.settle();
    }

    /// Whether assistive technology would read `text` anywhere in the window.
    pub fn reads(&mut self, text: &str) -> bool {
        let quoted = escaped(text);
        self.runtime
            .accessibility_json()
            .to_string()
            .contains(&quoted)
    }

    /// The headless window itself.
    pub fn runtime(&mut self) -> &mut Runtime<Shell<A>> {
        &mut self.runtime
    }
}

/// `text` as it appears inside a JSON string.
fn escaped(text: &str) -> String {
    text.replace('\\', "\\\\").replace('"', "\\\"")
}
