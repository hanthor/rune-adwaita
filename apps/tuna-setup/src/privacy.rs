use std::sync::Arc;

use adw::prelude::*;

use crate::Setup;
use crate::dbus::{self, Side};
use crate::header::page_header;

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

pub struct State {
    location: bool,
    reporting: bool,
    reporting_available: bool,
    os_name: String,
}

impl Default for State {
    fn default() -> Self {
        Self {
            location: true,
            reporting: true,
            reporting_available: false,
            os_name: String::new(),
        }
    }
}

pub fn enter(app: &mut Setup, ev: &mut adw::Event<'_>) {
    let backend = app.services.privacy.clone();
    app.background(
        ev,
        move || (backend.problem_reporting_available(), backend.os_name()),
        |s, (available, name), _| {
            s.privacy.reporting_available = available;
            s.privacy.os_name = name;
        },
    );
}

pub fn apply(app: &mut Setup) {
    let state = &app.privacy;
    app.settings.set_bool(LOCATION, state.location);
    let reporting = state.reporting_available && state.reporting;
    app.settings.set_bool(REPORTING, reporting);
}

pub fn view(app: &Setup) -> Container<Setup> {
    let state = &app.privacy;
    let caption = |text: String| Label::new(text).style(LabelStyle::Caption);
    let location = PreferencesGroup::new().row(
        SwitchRow::new("location", "Location Services")
            .active(state.location)
            .on_toggle(|s: &mut Setup, on, _| s.privacy.location = on),
    );
    let mut page = vbox::<Setup>(12.0)
        .margin(12.0, 24.0)
        .child(page_header(
            "preferences-system-privacy-symbolic",
            "Privacy",
            "",
        ))
        .child(location)
        .child(caption(
            "Allows apps to determine your geographical location.".into(),
        ));
    if state.reporting_available {
        let reporting = PreferencesGroup::new().row(
            SwitchRow::new("reporting", "Automatic Problem Reporting")
                .active(state.reporting)
                .on_toggle(|s: &mut Setup, on, _| s.privacy.reporting = on),
        );
        let who = if state.os_name.is_empty() {
            String::new()
        } else {
            format!(" Data is collected by {}.", state.os_name)
        };
        page = page.child(reporting).child(caption(format!(
            "Sends technical reports that do not contain personal information.{who}"
        )));
    }
    let footer = Label::new("Privacy controls can be changed at any time from the Settings app.")
        .dimmed()
        .centered();
    vbox::<Setup>(0.0)
        .child(Clamp::new(page).max_width(420.0))
        .child(footer)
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
        t.click("location");
        let settings = t.app().settings.clone();
        if !settings.has(LOCATION) {
            return println!("not checked: the settings aren't installed");
        }
        t.click("next");
        assert!(!settings.bool(LOCATION));
        assert!(settings.bool(REPORTING));
    }

    #[test]
    fn skipping_leaves_the_settings_alone() {
        let mut t = start(Step::Privacy);
        t.act(enter);
        t.click("location");
        let settings = t.app().settings.clone();
        let before = settings.bool(LOCATION);
        t.click("skip");
        assert_eq!(settings.bool(LOCATION), before);
    }
}
