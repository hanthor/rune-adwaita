use std::sync::Arc;

use adw::prelude::*;

use crate::Setup;

pub trait Backend: Send + Sync {}

struct System;

impl Backend for System {}

pub fn system() -> Arc<dyn Backend> {
    Arc::new(System)
}

#[cfg(test)]
pub fn fake() -> Arc<dyn Backend> {
    Arc::new(System)
}

#[derive(Default)]
pub struct State;

pub fn enter(_: &mut Setup, _: &mut adw::Event<'_>) {}

pub fn apply(_: &mut Setup) {}

pub fn can_continue(_: &Setup) -> bool {
    true
}

pub fn view(_: &Setup) -> Container<Setup> {
    vbox::<Setup>(0.0).child(Label::new("Online Accounts"))
}
