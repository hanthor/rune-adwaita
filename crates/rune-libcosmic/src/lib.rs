//! COSMIC for Rune: apps that look like libcosmic draws them.
//!
//! An app implements [`App`]. Its view is made of plain elements and the widgets here, which are
//! functions and small builders over [`Build`]:
//!
//! ```
//! use rune_libcosmic::prelude::*;
//!
//! struct Hello { times: u32 }
//!
//! impl App for Hello {
//!     fn view(&self, b: &mut Build<'_, Self>) -> El {
//!         let header = header_bar(b, vec![], vec![]);
//!         let press = Button::suggested("hello", "Hello")
//!             .on_press(|app: &mut Self, _| app.times += 1)
//!             .build(b);
//!         window(b, header, col().padding(24.0).child(press))
//!     }
//! }
//! ```
//!
//! Call [`init`] before the app runs: Open Sans and Noto Sans Mono, COSMIC's fonts, are in the
//! crate as they are in libcosmic. The colours and sizes are those of `cosmic-theme`'s
//! defaults, in [`Style`].

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod button;
mod controls;
mod dialog;
mod field;
mod list;
mod scroll;
mod style;
#[cfg(test)]
mod tests;
mod window;

pub use button::{Button, ButtonKind};
pub use controls::{card, checkbox, divider, icon, progress, radio, toggler};
pub use dialog::Dialog;
pub use field::TextField;
pub use list::{PickRow, described_row, list_column, pick_list, row_item, section, settings_item};
pub use rune;
pub use rune_desktop;
pub use scroll::scrollable;
pub use style::{FAMILIES, RADIUS, Style, has_icon, init, space};
pub use window::{HEADER_HEIGHT, header_bar, question, window};

/// What a view needs.
pub mod prelude {
    pub use crate::*;
    pub use rune::{El, col, el, row, text};
    pub use rune_desktop::{App, Build, Event, SystemLook};
}
