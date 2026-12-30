//! Third-party repositories, which only Fedora-based systems with `fedora-third-party` offer.

use std::path::PathBuf;
use std::sync::Arc;

use adw::ui::Signal;

use crate::Setup;
use crate::i18n::tr;

const BUTTON: &str = "software/enable_disable_button";

pub trait Backend: Send + Sync {
    fn available(&self) -> bool;
    fn enable(&self) -> Result<(), String>;
}

struct System;

pub fn system() -> Arc<dyn Backend> {
    Arc::new(System)
}

fn program() -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|dir| dir.join("fedora-third-party"))
        .find(|p| p.is_file())
}

impl Backend for System {
    fn available(&self) -> bool {
        program().is_some()
    }

    fn enable(&self) -> Result<(), String> {
        let program = program().ok_or("fedora-third-party isn’t installed")?;
        // pkexec won't run the program when $SHELL isn't in /etc/shells.
        let status = std::process::Command::new("pkexec")
            .env_remove("SHELL")
            .arg(program)
            .args(["enable", "root"])
            .status()
            .map_err(|e| e.to_string())?;
        status.success().then_some(()).ok_or(status.to_string())
    }
}

#[cfg(test)]
#[derive(Default)]
pub struct Fake {
    pub available: bool,
    pub enabled: std::sync::atomic::AtomicBool,
}

#[cfg(test)]
impl Backend for Fake {
    fn available(&self) -> bool {
        self.available
    }

    fn enable(&self) -> Result<(), String> {
        self.enabled
            .store(true, std::sync::atomic::Ordering::SeqCst);
        Ok(())
    }
}

#[cfg(test)]
pub fn fake() -> Arc<dyn Backend> {
    Arc::new(Fake::default())
}

#[derive(Default)]
pub struct State {
    available: bool,
    enabled: bool,
}

pub fn probe(app: &mut Setup) {
    app.software.available = app.services.software.available();
}

pub fn shows(app: &Setup) -> bool {
    app.software.available
}

fn show(app: &mut Setup) {
    app.ui.set(
        "software/header/subtitle",
        "label",
        tr("Third-party repositories provide access to additional software from selected external sources, including popular apps and drivers that are important for some devices. Some proprietary software is included."),
    );
    app.ui.set("software/header/subtitle", "visible", true);
    let label = if app.software.enabled {
        "_Disable Third-Party Repositories"
    } else {
        "_Enable Third-Party Repositories"
    };
    app.ui.set(BUTTON, "label", tr(label));
}

pub fn enter(app: &mut Setup, _: &mut adw::Event<'_>) {
    show(app);
}

/// Enabling is done on Next. Left disabled, the choice stays open, so that GNOME Software asks
/// again when it first runs.
pub fn apply(app: &mut Setup) {
    if !app.software.enabled || app.mock {
        return;
    }
    let system = app.services.software.clone();
    let enable = move || {
        if let Err(e) = system.enable() {
            eprintln!("Couldn’t enable third-party repositories: {e}");
        }
    };
    if app.handle().is_some() {
        std::thread::spawn(enable);
    } else {
        enable();
    }
}

pub fn signal(app: &mut Setup, signal: &Signal, _: &mut adw::Event<'_>) -> bool {
    if signal.handler != "enable_disable_button_clicked_cb" {
        return false;
    }
    app.software.enabled = !app.software.enabled;
    show(app);
    true
}

#[cfg(test)]
mod tests {
    use crate::tests::start_in;
    use crate::{Mode, Step};

    #[test]
    fn the_button_turns_the_repositories_on_and_off() {
        let mut t = start_in(Mode::NewUser, Step::Software);
        t.click("enable_disable_button");
        assert!(t.app().software.enabled);
        t.click("enable_disable_button");
        assert!(!t.app().software.enabled);
    }
}
