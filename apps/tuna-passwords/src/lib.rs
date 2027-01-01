//! Passwords: opens and edits the databases of KeePassXC, made with rune-adwaita.

pub mod app;
pub mod file;
pub mod generator;
mod pages;
pub mod scenes;
mod session;
pub mod store;
mod ticker;
pub mod vault;

#[cfg(test)]
mod tests;
