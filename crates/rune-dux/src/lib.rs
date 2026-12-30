//! Dank Material Shell for Rune: apps that look like the shell of the Niri desktop draws them.
//!
//! The look is that of DMS's stock theme: Material 3 colour roles, pill buttons, grouped lists
//! whose ends are rounder than their middles, filled text fields. [`Theme`] has the tokens and
//! the text styles, and the widgets are built with the [`Build`](rune_desktop::Build) of
//! `rune-desktop`:
//!
//! ```
//! use rune_dux::rune::El;
//! use rune_dux::rune_desktop::{App, Build};
//! use rune_dux::{Button, page};
//!
//! struct Lamp { on: bool }
//!
//! impl App for Lamp {
//!     fn view(&self, b: &mut Build<'_, Self>) -> El {
//!         let label = if self.on { "Turn off" } else { "Turn on" };
//!         let button = Button::new("lamp", label).on_press(|s: &mut Lamp, _| s.on = !s.on);
//!         let button = button.build(b);
//!         page(b).child(button)
//!     }
//! }
//! ```

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod button;
mod combo;
mod field;
mod layout;
mod list;
mod overlay;
mod progress;
mod qr;
mod theme;

pub use button::{Button, ButtonKind};
pub use combo::ComboBox;
pub use field::TextField;
pub use layout::{card, icon_circle, notice, page, scroll, scroll_end, tile};
pub use list::{ListItem, Place, RadioList, group};
pub use overlay::Overlay;
pub use progress::{key_hint, progress_bar, step_dots};
pub use qr::qr_code;
pub use rune_desktop;
pub use rune_desktop::rune;
pub use theme::*;
