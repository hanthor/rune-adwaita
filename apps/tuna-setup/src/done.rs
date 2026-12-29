use adw::ui::Signal;

use crate::Setup;

fn os_name() -> String {
    crate::osinfo::name().unwrap_or_else(|| "Tuna".into())
}

pub fn enter(app: &mut Setup, _: &mut adw::Event<'_>) {
    let name = os_name();
    app.ui.set(
        "done/status_page",
        "description",
        format!("{name} is ready to be used."),
    );
    app.ui
        .set("done/start_button", "label", format!("_Start Using {name}"));
    app.ui.set("done/start_button", "sensitive", true);
}

pub fn wire(ui: &mut adw::ui::Ui) {
    ui.connect("done/start_button", "clicked", "start_using");
}

pub fn signal(app: &mut Setup, signal: &Signal, ev: &mut adw::Event<'_>) -> bool {
    if signal.handler != "start_using" {
        return false;
    }
    app.finish(ev);
    true
}

#[cfg(test)]
mod tests {
    use crate::Step;
    use crate::tests::start;

    #[test]
    fn starting_to_use_the_desktop_ends_setup() {
        let mut t = start(Step::Done);
        t.click("start_button");
        assert!(t.app().finished());
    }
}
