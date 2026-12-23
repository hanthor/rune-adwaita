//! Adwaita for Rune: GNOME-looking apps on the [Rune](https://github.com/anomalyco/rune) UI
//! framework, without GTK.
//!
//! An app is a type that implements [`App`]: its `view` returns a [`Window`] made of Adwaita
//! widgets, and its handlers mutate the app. The library keeps the state a widget needs only
//! while it is being used (which popover is open, text being edited, toasts, whether a narrow
//! window shows the sidebar or the content), so none of it leaks into app code.
//!
//! ```no_run
//! use adw::prelude::*;
//!
//! #[derive(Default)]
//! struct Hello { on: bool }
//!
//! impl App for Hello {
//!     fn view(&self, _: &ViewCx) -> Window<Self> {
//!         Window::new(Page::new("Hello").group(
//!             PreferencesGroup::new().title("General").row(
//!                 SwitchRow::new("lights", "Lights")
//!                     .active(self.on)
//!                     .on_toggle(|app: &mut Hello, on, _| app.on = on),
//!             ),
//!         ))
//!     }
//! }
//!
//! fn main() {
//!     Application::new("org.example.Hello", "Hello").run(|_| Hello::default());
//! }
//! ```
//!
//! Metrics and colours follow libadwaita 1.10's stylesheet. Interaction (keyboard, focus,
//! screen readers) comes from `rune-headless`.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod app;
mod button;
mod controls;
mod dialog;
#[cfg(feature = "gsettings")]
pub mod gsettings;
pub mod icon;
mod page;
mod rows;
mod status;
pub mod style;
mod window;

pub use app::{App, Application, Build, Event, Handle, Shell, ViewCx};
pub use button::{Button, ButtonStyle};
pub use controls::{Choice, ToggleGroup};
pub use dialog::{AlertDialog, ResponseStyle};
pub use page::{Page, PreferencesGroup};
pub use rows::{
    ActionRow, ButtonRow, ComboRow, EntryRow, ExpanderRow, NavigationRow, RadioRow, Row, RowInfo,
    SliderRow, SpinRow, SwitchRow,
};
pub use rune;
pub use status::StatusPage;
pub use style::{Accent, ButtonLayout, Preferences, Style};
pub use window::{Sidebar, SidebarItem, Window};

/// Everything an app usually needs.
pub mod prelude {
    #[cfg(feature = "gsettings")]
    pub use crate::gsettings::{Key, Settings};
    pub use crate::{
        ActionRow, AlertDialog, App, Application, Button, ButtonRow, ButtonStyle, Choice, ComboRow,
        EntryRow, Event, ExpanderRow, Handle, NavigationRow, Page, PreferencesGroup, RadioRow,
        ResponseStyle, Row, Sidebar, SidebarItem, SliderRow, SpinRow, StatusPage, SwitchRow,
        ToggleGroup, ViewCx, Window,
    };
}
