//! The parental controls page.

use adw::ui::{Signal, Ui};

use crate::Setup;

#[derive(Default)]
pub struct State {}

pub fn wire(_: &mut Ui) {}

pub fn enter(_: &mut Setup, _: &mut adw::Event<'_>) {}

pub fn signal(_: &mut Setup, _: &Signal, _: &mut adw::Event<'_>) -> bool {
    false
}
