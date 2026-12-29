//! GNOME Initial Setup's welcome page, shown only where `vendor.conf` skips the language page.

use adw::rune::Color;
use adw::ui::{Signal, Ui};

use crate::{Setup, i18n, osinfo};

pub fn wire(ui: &mut Ui) {
    // The library draws a picture by its icon.
    ui.set("intro/header", "icon-name", "initial-setup-welcome");
    ui.set("intro/header", "pixel-size", 312.0);
    ui.set("intro/header", "vexpand", false);
    let name = osinfo::pretty_name().unwrap_or_else(|| "GNOME".to_owned());
    // The msgid has a hair space before the mark.
    let title = i18n::tr("Welcome to %s\u{200a}!").replace("%s", &name);
    ui.set("intro/status_page", "title", title);
}

/// gis-welcome-page.css: room around the picture and the text, and a banner that is as light in
/// the dark style.
pub fn style(ui: Ui) -> Ui {
    ui.css_class("welcome-header-box", |_, e| {
        let (top, bottom) = (Color::srgb(0xe3ecf8), Color::srgb(0xc4cdd8));
        e.px(30.0).py(30.0).gradient(top, bottom)
    })
    .css_class("welcome-status-page", |_, e| e.px(30.0).py(30.0))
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
