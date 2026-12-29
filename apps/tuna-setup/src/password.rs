//! The password pages: the account's own, and the parent's where parental controls are on.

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

pub fn enter(_: &mut Setup, _: &mut adw::Event<'_>, _parent: bool) {}

pub fn complete(_: &Setup) -> bool {
    false
}

pub fn parent_complete(_: &Setup) -> bool {
    false
}

pub fn signal(_: &mut Setup, _: &Signal, _: &mut adw::Event<'_>) -> bool {
    false
}
