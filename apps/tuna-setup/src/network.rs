//! The Wi-Fi page, on NetworkManager.

use std::sync::Arc;

use adw::ui::{Signal, Ui};

use crate::Setup;

pub trait Backend: Send + Sync {}

struct System;

pub fn system() -> Arc<dyn Backend> {
    Arc::new(System)
}

impl Backend for System {}

#[cfg(test)]
pub fn fake() -> Arc<dyn Backend> {
    Arc::new(System)
}

#[derive(Default)]
pub struct State {}

pub fn wire(_: &mut Ui) {}

/// Looks for a Wi-Fi device before the first page shows: without one, or when already
/// connected, the page is left out.
pub fn probe(_: &mut Setup, _: &mut adw::Event<'_>) {}

pub fn shows(_: &Setup) -> bool {
    false
}

pub fn enter(_: &mut Setup, _: &mut adw::Event<'_>) {}

pub fn complete(_: &Setup) -> bool {
    false
}

pub fn signal(_: &mut Setup, _: &Signal, _: &mut adw::Event<'_>) -> bool {
    false
}
