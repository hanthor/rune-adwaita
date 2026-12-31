//! Xfce for [Rune](https://github.com/anomalyco/rune): widgets as GTK 3 draws them with its
//! default theme, which is what an Xfce app gets unless a distribution brings its own.
//!
//! An app implements [`App`] and wraps its view in [`window`]. A widget is made with its `new`,
//! changed with its methods and turned into a Rune element with `build`. Between widgets go
//! Rune's own `row()` and `col()`. Sizes, colours and states are the ones of the stylesheet of
//! GTK 3.24 (Adwaita, light and dark).
//!
//! ```
//! use rune_xfce::{App, Build, Button, El, label, window};
//!
//! struct Hello(u32);
//!
//! impl App for Hello {
//!     fn view(&self, b: &mut Build<'_, Self>) -> El {
//!         let count = label(b, format!("Pressed {} times", self.0));
//!         let button = Button::new("more", "More").on_press(|app: &mut Hello, _| app.0 += 1);
//!         let page = rune::col().px(18.0).py(18.0).gap(12.0).child(count).child(button.build(b));
//!         window(b, page)
//!     }
//! }
//!
//! let mut hello = rune_xfce::testing::Tester::new(Hello(0), (400.0, 300.0));
//! hello.click("more");
//! assert!(hello.reads("Pressed 1 times"));
//! ```

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod button;
mod dialog;
mod entry;
mod list;
mod menu;
mod scroll;
mod style;
mod text;
mod toggle;

pub use button::{Button, LinkButton};
pub use dialog::{Dialog, actions};
pub use entry::Entry;
pub use list::{ListBox, ListRow};
pub use menu::ComboBox;
pub use rune::{self, El};
pub use rune_desktop::{
    self, Action, App, Application, Build, Callback, Event, Handle, Scene, Shell, SystemLook, icon,
    testing,
};
pub use scroll::scrolled;
pub use style::{Style, window};
pub use text::{
    LogView, ProgressBar, bold, dim, error, frame, grid, label, mono, small, title, warning,
};
pub use toggle::{CheckButton, Expander, Radio, RadioGroup};

/// `text` without the underscore that marks the letter to press with Alt in GTK.
pub fn unmarked(text: &str) -> String {
    text.replacen('_', "", 1)
}
