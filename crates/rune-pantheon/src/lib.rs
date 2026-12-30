//! elementary's look and Granite 7's widgets for [Rune](https://github.com/anomalyco/rune).
//!
//! An app implements [`rune_desktop::App`]. Its `view` returns a [`window`] whose content is laid
//! out with Rune's `row`, `col` and `el`, and holds the widgets of this crate. Each widget is made
//! with its `new`, changed by its methods, and turned into an element by `build`.
//!
//! ```no_run
//! use rune_pantheon::rune::{El, col};
//! use rune_pantheon::{App, Build, Button, HeaderLabel, window};
//!
//! struct Hello(u32);
//!
//! impl App for Hello {
//!     fn view(&self, b: &mut Build<'_, Self>) -> El {
//!         let greet = Button::new("greet", format!("Greeted {} times", self.0));
//!         let page = col().px(12.0).py(12.0).gap(12.0).items_start();
//!         let page = page.child(HeaderLabel::title("Hello").build(b));
//!         let page = page.child(greet.on_press(|app: &mut Self, _| app.0 += 1).build(b));
//!         window(b, "Hello", page)
//!     }
//! }
//!
//! rune_pantheon::application("io.example.Hello", "Hello").run(|_| Hello(0));
//! ```
//!
//! Colours, type and sizes are those of elementary's stylesheet 8.2 and Granite 7.9. The icons
//! are the installed elementary icon theme's.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod button;
mod dialog;
mod entry;
pub mod icon;
mod label;
mod list;
mod scroll;
mod status;
mod style;
mod toggle;
mod window;

pub use button::{Button, ButtonStyle, LinkButton};
pub use dialog::{Dialog, MessageDialog};
pub use entry::Entry;
pub use label::{HeaderLabel, Label};
pub use list::{DropDown, ListBox, ListRow};
pub use rune_desktop;
pub use rune_desktop::{
    Action, App, Application, Build, Callback, Event, Handle, Shell, SystemLook,
};
pub use rune_desktop::{rune, testing};
pub use scroll::scrolled;
pub use status::{Expander, LogView, Placeholder, ProgressBar};
pub use style::{HEADER_HEIGHT, Style};
pub use toggle::{CheckButton, RadioButton};
pub use window::{application, window};
