//! KDE Plasma's look on [Rune](https://github.com/anomalyco/rune): Breeze colours and icons,
//! Kirigami's pages, messages and dialogs, and the form cards of Kirigami Addons.
//!
//! An app implements [`App`] and returns an element from these widgets. Each takes the
//! [`Build`] that `view` gets; [`Style::of`] has the colours and fonts for anything else.
//!
//! ```no_run
//! use rune_plasma::{App, Application, Build, Button, rune::El, window};
//!
//! struct Hello(u32);
//!
//! impl App for Hello {
//!     fn view(&self, b: &mut Build<'_, Self>) -> El {
//!         let button = Button::new("more", format!("&Pressed {} times", self.0))
//!             .on_press(|app: &mut Self, _| app.0 += 1)
//!             .build(b);
//!         window(b).center().child(button)
//!     }
//! }
//!
//! Application::new("org.example.Hello", "Hello").run(|_| Hello(0));
//! ```

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod button;
mod controls;
mod dialog;
mod field;
mod form;
pub mod icon;
mod list;
mod message;
mod page;
mod scroll;
mod style;

pub use button::{Button, mnemonic};
pub use controls::{
    ComboBox, busy_indicator, check_box, check_button, progress_bar, radio_button, switch,
};
pub use dialog::Dialog;
pub use field::{TextField, search_field};
pub use form::{
    FormCard, RadioRow, button_row, check_row, combo_row, expander_row, radio_group, switch_row,
    text_row, value_row, wide_row,
};
pub use list::{PickerList, center_row};
pub use message::{InlineMessage, MessageKind, placeholder};
pub use page::{centered_page, heading, label, page_header, separator, window};
pub use rune_desktop::{
    Action, App, Application, Build, Callback, Event, Handle, Scene, Shell, SystemLook, rune,
    testing,
};
pub use scroll::{growing_view, scroll_view};
pub use style::{Style, units};

/// Plasma's fonts, for text and for code, as [`Application::families`] takes them.
pub const FONTS: (&str, &str) = ("Noto Sans", "Hack, DejaVu Sans Mono");
