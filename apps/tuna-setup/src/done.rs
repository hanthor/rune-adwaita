use adw::prelude::*;

use crate::Setup;

pub fn enter(_: &mut Setup, _: &mut adw::Event<'_>) {}

fn os_name() -> String {
    crate::osinfo::name().unwrap_or_else(|| "Tuna".into())
}

pub fn view(_: &Setup) -> Container<Setup> {
    let name = os_name();
    let status = StatusPage::new("ready-to-go", "All done!")
        .description(format!("{name} is ready to be used."))
        .button(
            Button::new("start", format!("Start Using {name}"))
                .style(ButtonStyle::Suggested)
                .pill()
                .on_press(|s: &mut Setup, ev| s.finish(ev)),
        );
    vbox::<Setup>(0.0).child(status)
}

#[cfg(test)]
mod tests {
    use crate::Step;
    use crate::tests::start;

    #[test]
    fn starting_to_use_the_desktop_ends_setup() {
        let mut t = start(Step::Done);
        t.click("start");
        assert!(t.app().finished());
    }
}
