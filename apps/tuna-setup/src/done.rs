//! The last page. In new-account setup it saves what needed an account, then logs it in.

use adw::ui::{Signal, Ui};

use crate::account::Created;
use crate::i18n::{tr, trf};
use crate::{Mode, Setup};

#[derive(Default)]
pub struct State {
    /// The account made, kept to log it in.
    created: Option<Created>,
    saved: bool,
    saving: bool,
}

fn os_name() -> String {
    crate::osinfo::name().unwrap_or_else(|| "Tuna".into())
}

pub fn enter(app: &mut Setup, ev: &mut adw::Event<'_>) {
    let name = os_name();
    app.ui.set(
        "done/status_page",
        "description",
        trf("%s is ready to be used.", &name),
    );
    app.ui
        .set("done/start_button", "label", trf("_Start Using %s", &name));
    save(app, ev);
}

/// Makes the account and sets its password, once. GNOME Initial Setup does this as its last
/// page shows, so that nothing is made while the person can still go back.
fn save(app: &mut Setup, ev: &mut adw::Event<'_>) {
    let needed = app.mode() == Mode::NewUser && !app.mock && !app.done.saved;
    let job = needed.then(|| crate::account::save_job(app)).flatten();
    let Some(job) = job else {
        app.ui.set("done/start_button", "sensitive", true);
        return;
    };
    if std::mem::replace(&mut app.done.saving, true) {
        return;
    }
    app.ui.set("done/start_button", "sensitive", false);
    app.background(ev, job, |s, result, _| {
        s.done.saving = false;
        match result {
            Ok(created) => {
                s.done.saved = true;
                s.done.created = Some(created);
            }
            Err(message) => failed(s, &message),
        }
        s.ui.set("done/start_button", "sensitive", true);
    });
}

fn failed(app: &mut Setup, message: &str) {
    eprintln!("Setup failed: {message}");
    // GDBus puts the name of a service's error before its message.
    let remote = message
        .strip_prefix("GDBus.Error:")
        .and_then(|rest| rest.split_once(": "));
    let (kind, message) = remote.unwrap_or(("local", message));
    let body = tr("Error Type: %s\nMessage: %s")
        .replacen("%s", kind, 1)
        .replacen("%s", message, 1);
    app.ui.set("setup_failed", "heading", tr("Setup Failed"));
    app.ui.set("setup_failed", "body", body);
    app.ui.present("setup_failed");
}

pub fn wire(ui: &mut Ui) {
    ui.connect("done/start_button", "clicked", "start_using");
}

pub fn signal(app: &mut Setup, signal: &Signal, ev: &mut adw::Event<'_>) -> bool {
    match signal.handler.as_str() {
        "start_using" => start_using(app, ev),
        "failed_response" => app.ui.close("setup_failed"),
        _ => return false,
    }
    true
}

fn start_using(app: &mut Setup, ev: &mut adw::Event<'_>) {
    let Some(created) = app.done.created.clone() else {
        return app.finish(ev);
    };
    app.ui.set("done/start_button", "sensitive", false);
    let login = app.services.login.clone();
    // Written first: GDM may end this session as soon as it has the account's.
    app.write_stamps();
    app.background(
        ev,
        move || login.log_in(&created),
        |s, result, ev| match result {
            // Like GNOME Initial Setup, stay until GDM ends this session: a window that
            // closed now would take the session down before the new one starts.
            Ok(()) => s.set_finished(),
            // GDM shows its login screen when the login didn't happen.
            Err(e) => {
                eprintln!("Couldn’t log the new account in: {e}");
                s.finish(ev);
            }
        },
    );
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
