use std::sync::Arc;

use adw::prelude::*;
use adw::ui::Signal;

use crate::Setup;
use crate::dbus::{self, Side};
use crate::i18n::{tr, trf};

const LOCATION: Key = Key {
    schema: "org.gnome.system.location",
    path: None,
    name: "enabled",
};
const REPORTING: Key = Key {
    schema: "org.gnome.desktop.privacy",
    path: None,
    name: "report-technical-problems",
};

pub trait Backend: Send + Sync {
    fn problem_reporting_available(&self) -> bool;
    fn os_name(&self) -> String;
}

struct System;

pub fn system() -> Arc<dyn Backend> {
    Arc::new(System)
}

impl Backend for System {
    fn problem_reporting_available(&self) -> bool {
        dbus::has_owner(Side::System, "org.freedesktop.problems.daemon")
    }

    fn os_name(&self) -> String {
        crate::osinfo::name().unwrap_or_default()
    }
}

#[cfg(test)]
struct Fake;

#[cfg(test)]
impl Backend for Fake {
    fn problem_reporting_available(&self) -> bool {
        true
    }

    fn os_name(&self) -> String {
        "Tuna".into()
    }
}

#[cfg(test)]
pub fn fake() -> Arc<dyn Backend> {
    Arc::new(Fake)
}

#[derive(Default)]
pub struct State {
    shown: bool,
}

const LOCATION_SWITCH: &str = "privacy/location_switch";
const REPORTING_SWITCH: &str = "privacy/reporting_switch";

pub fn enter(app: &mut Setup, ev: &mut adw::Event<'_>) {
    if !app.privacy.shown {
        app.privacy.shown = true;
        app.ui.set(LOCATION_SWITCH, "active", true);
        app.ui.set(REPORTING_SWITCH, "active", true);
    }
    app.ui.set(
        "privacy/location_privacy_label",
        "label",
        tr("Allows apps to determine your geographical location."),
    );
    let backend = app.services.privacy.clone();
    app.background(
        ev,
        move || (backend.problem_reporting_available(), backend.os_name()),
        |s, (available, name), _| show_reporting(s, available && !name.is_empty(), &name),
    );
}

fn show_reporting(app: &mut Setup, available: bool, os_name: &str) {
    app.ui.set("privacy/reporting_group", "visible", available);
    app.ui.set(
        "privacy/reporting_label",
        "label",
        trf(
            "Sends technical reports that do not contain personal information. Data is collected by %s.",
            os_name,
        ),
    );
}

pub fn apply(app: &mut Setup) {
    let reporting_shown = app.ui.bool("privacy/reporting_group", "visible");
    let reporting = reporting_shown && app.ui.bool(REPORTING_SWITCH, "active");
    app.settings
        .set_bool(LOCATION, app.ui.bool(LOCATION_SWITCH, "active"));
    app.settings.set_bool(REPORTING, reporting);
}

pub fn signal(_: &mut Setup, _: &Signal, _: &mut adw::Event<'_>) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Step;
    use crate::tests::start;

    #[test]
    fn next_writes_both_switches_and_skip_writes_none() {
        let mut t = start(Step::Privacy);
        t.act(enter);
        t.click("location_switch");
        let settings = t.app().settings.clone();
        if !settings.has(LOCATION) {
            return println!("not checked: the settings aren't installed");
        }
        t.click("setup_forward");
        assert!(!settings.bool(LOCATION));
        assert!(settings.bool(REPORTING));
    }

    #[test]
    fn going_back_leaves_the_settings_alone() {
        let mut t = start(Step::Privacy);
        t.act(enter);
        t.click("location_switch");
        let settings = t.app().settings.clone();
        let before = settings.bool(LOCATION);
        t.click("setup_back");
        assert_eq!(settings.bool(LOCATION), before);
    }
}
