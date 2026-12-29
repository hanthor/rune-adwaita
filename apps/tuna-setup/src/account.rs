//! The About You page: a local account, or an enterprise login.

use std::sync::Arc;

use adw::ui::{Signal, Ui};

use crate::Setup;

/// The account setup made, which the last page logs in.
#[derive(Clone, Debug)]
pub struct Created {
    pub username: String,
    pub uid: u32,
    pub password: String,
}

/// What makes the account and sets its password, run off the UI thread by the last page.
pub type SaveJob = Box<dyn FnOnce() -> Result<Created, String> + Send>;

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

pub fn enter(_: &mut Setup, _: &mut adw::Event<'_>) {}

pub fn complete(_: &Setup) -> bool {
    false
}

/// False when it goes on later, by `Setup::apply_done`.
pub fn apply(_: &mut Setup, _: &mut adw::Event<'_>) -> bool {
    true
}

pub fn cancel(_: &mut Setup) {}

pub fn signal(_: &mut Setup, _: &Signal, _: &mut adw::Event<'_>) -> bool {
    false
}

pub fn enterprise(_: &Setup) -> bool {
    false
}

pub fn parental(_: &Setup) -> bool {
    false
}

pub fn save_job(_: &mut Setup) -> Option<SaveJob> {
    None
}
