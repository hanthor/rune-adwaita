//! GNOME Initial Setup's welcome page, shown only where `vendor.conf` skips the language page.

use adw::ui::{Signal, Ui};

use crate::Setup;

pub fn wire(ui: &mut Ui) {
    // The library draws a picture by its icon.
    ui.set("intro/header", "icon-name", "initial-setup-welcome");
    ui.set("intro/header", "pixel-size", 192.0);
    ui.set("intro/header", "vexpand", false);
}

pub fn signal(app: &mut Setup, signal: &Signal, ev: &mut adw::Event<'_>) -> bool {
    if signal.handler != "start_setup" {
        return false;
    }
    app.leave_forward(ev);
    true
}

#[cfg(test)]
mod tests {
    use adw::testing::Tester;

    use super::*;
    use crate::{Mode, Services, Step, steps};

    #[test]
    fn start_setup_goes_on_to_the_next_page() {
        let vendor = steps::Vendor::parse("[pages]\nskip=language\n");
        let pages = steps::plan(Mode::NewUser, &vendor, false);
        let setup = Setup::new(
            Mode::NewUser,
            pages,
            adw::prelude::Settings::memory(),
            Services::fake(),
            None,
        );
        let mut t = Tester::new(setup, (1024.0, 900.0));
        assert_eq!(t.app().step(), Step::Intro);
        t.act(|s, ev| {
            let start = Signal {
                handler: "start_setup".into(),
                object: String::new(),
                name: "clicked".into(),
                detail: None,
            };
            signal(s, &start, ev);
        });
        assert_eq!(t.app().step(), Step::Keyboard);
    }
}
