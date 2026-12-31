//! What the desktop toolkits on [Rune](https://github.com/anomalyco/rune) share. It draws nothing:
//! a toolkit such as `rune-plasma` brings the look, and an app uses that.
//!
//! An app implements [`App`]: its `view` returns an element made with the widgets of its toolkit,
//! and its handlers change the app. [`Build`] is what widgets are built with. It has the text
//! being edited and which popup is open, so that neither is in the app, and it turns handlers of
//! the app into ones that Rune takes.
//!
//! [`icon`] finds icons in the installed themes, [`restore`] has an app come back after a logout as
//! it was, and [`testing`] drives an app without a window.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod app;
pub mod icon;
pub mod restore;
pub mod testing;

pub use app::{Action, App, Application, Build, Callback, Event, Handle, Scene, Shell, SystemLook};
pub use restore::Restored;
pub use rune;
