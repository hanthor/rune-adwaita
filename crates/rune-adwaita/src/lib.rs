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
mod list;
mod page;
mod rows;
pub mod shell;
mod status;
pub mod style;
pub mod testing;
#[cfg(feature = "blueprint")]
pub mod ui;
mod widgets;
mod window;

pub use app::{App, Application, Build, Event, FONTS, Handle, Shell, ViewCx, font_families};
pub use button::{Button, ButtonStyle};
pub use controls::{Choice, ToggleGroup};
pub use dialog::{AboutDialog, AlertDialog, Dialog, ResponseStyle, ShortcutsDialog};
pub use list::{ListHeader, ListRow, ListView};
pub use page::{Page, PreferencesGroup};
pub use rows::{
    ActionRow, ButtonRow, ComboRow, EntryRow, ExpanderRow, NavigationRow, RadioRow, Row, RowInfo,
    SliderRow, SpinRow, SwitchRow,
};
pub use rune;
pub use rune_desktop::{Restored, icon};
pub use status::StatusPage;
pub use style::{Accent, ButtonLayout, Preferences, Style};
pub use widgets::{
    Avatar, Carousel, CheckButton, Clamp, Container, Entry, Image, Label, LabelStyle, Menu,
    MenuButton, Paragraph, ProgressBar, Raw, Separator, ShortcutLabel, Slider, SpinButton, Spinner,
    SplitButton, Switch, TabBar, View, ViewSwitcher, Widget, hbox, vbox, wrap_box,
};
pub use window::{HeaderBar, Sidebar, SidebarItem, Window};

/// Everything an app usually needs.
pub mod prelude {
    #[cfg(feature = "gsettings")]
    pub use crate::gsettings::{Key, Settings};
    pub use crate::{
        AboutDialog, ActionRow, AlertDialog, App, Application, Avatar, Button, ButtonRow,
        ButtonStyle, Carousel, CheckButton, Choice, Clamp, ComboRow, Container, Dialog, Entry,
        EntryRow, Event, ExpanderRow, Handle, HeaderBar, Image, Label, LabelStyle, ListHeader,
        ListRow, ListView, Menu, MenuButton, NavigationRow, Page, Paragraph, PreferencesGroup,
        ProgressBar, RadioRow, ResponseStyle, Restored, Row, Separator, ShortcutLabel,
        ShortcutsDialog, Sidebar, SidebarItem, Slider, SliderRow, SpinButton, SpinRow, Spinner,
        SplitButton, StatusPage, Switch, SwitchRow, TabBar, ToggleGroup, View, ViewCx,
        ViewSwitcher, Widget, Window, hbox, vbox, wrap_box,
    };
}
