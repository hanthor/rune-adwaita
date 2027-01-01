//! Hears when the screen locks, through the desktop portal.

use gio::glib::{self, Variant, VariantDict, variant::ToVariant};

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const INHIBIT: &str = "org.freedesktop.portal.Inhibit";

/// Runs `f` whenever the screen locks or blanks. On a desktop that doesn't say so, never.
pub fn on_lock(f: impl Fn() + 'static + Send) {
    std::thread::spawn(move || {
        let context = glib::MainContext::new();
        let _ = context.with_thread_default(|| {
            if let Err(e) = watch(f) {
                eprintln!("tuna-passwords: not locking with the screen: {e}");
                return;
            }
            glib::MainLoop::new(Some(&context), false).run();
        });
    });
}

fn watch(f: impl Fn() + 'static) -> Result<(), glib::Error> {
    let bus = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE)?;
    let heard = bus.subscribe_to_signal(
        Some(PORTAL),
        Some(INHIBIT),
        Some("StateChanged"),
        Some(PATH),
        None,
        gio::DBusSignalFlags::NONE,
        move |signal| {
            if locked(signal.parameters) {
                f();
            }
        },
    );
    // For as long as the app runs.
    std::mem::forget(heard);
    let options = VariantDict::new(None);
    let token = format!("tuna_passwords_{}", std::process::id());
    options.insert("handle_token", &token);
    options.insert("session_handle_token", &token);
    bus.call_sync(
        Some(PORTAL),
        PATH,
        INHIBIT,
        "CreateMonitor",
        Some(&Variant::tuple_from_iter(["".to_variant(), options.end()])),
        None,
        gio::DBusCallFlags::NONE,
        5_000,
        gio::Cancellable::NONE,
    )?;
    Ok(())
}

/// Whether `(o, a{sv})` says that the screen saver is on.
fn locked(parameters: &Variant) -> bool {
    let state = VariantDict::new(parameters.try_child_value(1).as_ref());
    state.lookup("screensaver-active").ok().flatten() == Some(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_screen_saver_that_is_on_locks() {
        let said = |on: bool| {
            let state = VariantDict::new(None);
            state.insert("screensaver-active", on);
            state.insert("session-state", 1u32);
            Variant::tuple_from_iter(["/a".to_variant(), state.end()])
        };
        assert!(locked(&said(true)));
        assert!(!locked(&said(false)));
        assert!(!locked(&("/a",).to_variant()));
    }
}
