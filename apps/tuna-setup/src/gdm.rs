//! Logs the new account in, through GDM's private channel to its greeters, as GNOME Initial
//! Setup's last page does.

use std::sync::Arc;
use std::time::Duration;

use gio::glib::{self, Variant, prelude::*};

use crate::account::Created;
use crate::dbus::{self, Call, Side};

const SERVICE: &str = "gdm-password";
const PATH: &str = "/org/gnome/DisplayManager/Session";
const VERIFIER: &str = "org.gnome.DisplayManager.UserVerifier";
const GREETER: &str = "org.gnome.DisplayManager.Greeter";
/// How long GDM has to open the session before setup gives up and lets it show its login screen.
const PATIENCE: Duration = Duration::from_secs(30);

pub trait Backend: Send + Sync {
    /// Returns once GDM has been told to start the account's session.
    fn log_in(&self, account: &Created) -> Result<(), String>;
}

struct System;

pub fn system() -> Arc<dyn Backend> {
    Arc::new(System)
}

/// What a signal from GDM asks setup to do next.
#[derive(Debug, PartialEq)]
enum Next {
    Answer(String),
    Start(String),
    Fail(String),
    Wait,
}

/// The password is given once: a second question is one setup can't answer.
fn next(member: &str, params: &Variant, password: &mut Option<String>) -> Next {
    let text = |i: usize| {
        (params.n_children() > i)
            .then(|| params.child_value(i))
            .and_then(|v| v.str().map(str::to_owned))
            .unwrap_or_default()
    };
    match member {
        "SecretInfoQuery" if text(0) == SERVICE => match password.take() {
            Some(password) => Next::Answer(password),
            None => Next::Fail(format!("GDM asked again: {}", text(1))),
        },
        "InfoQuery" => Next::Fail(format!("GDM asked a question: {}", text(1))),
        "Problem" => Next::Fail(text(1)),
        "VerificationFailed" => Next::Fail("GDM couldn’t verify the password".into()),
        "SessionOpened" => Next::Start(text(0)),
        _ => Next::Wait,
    }
}

fn converse(account: &Created) -> Result<(), String> {
    let error = |e: glib::Error| e.message().to_owned();
    let open = Call {
        side: Side::System,
        name: "org.gnome.DisplayManager",
        path: "/org/gnome/DisplayManager/Manager",
        interface: "org.gnome.DisplayManager.Manager",
        method: "OpenSession",
    };
    let address = dbus::call(&open, None)?
        .get::<(String,)>()
        .ok_or("GDM gave no address")?
        .0;
    let channel = gio::DBusConnection::for_address_sync(
        &address,
        gio::DBusConnectionFlags::AUTHENTICATION_CLIENT,
        None,
        gio::Cancellable::NONE,
    )
    .map_err(error)?;
    let (tx, rx) = std::sync::mpsc::channel();
    // Signals arrive on this thread's own main context.
    let context = glib::MainContext::new();
    context
        .with_thread_default(|| {
            #[allow(deprecated)]
            let watching = channel.signal_subscribe(
                None,
                None,
                None,
                Some(PATH),
                None,
                gio::DBusSignalFlags::NONE,
                move |_, _, _, _, member, params| {
                    let _ = tx.send((member.to_owned(), params.clone()));
                },
            );
            let call = |interface: &str, method: &str, args: Variant| {
                channel
                    .call_sync(
                        None,
                        PATH,
                        interface,
                        method,
                        Some(&args),
                        None,
                        gio::DBusCallFlags::NONE,
                        -1,
                        gio::Cancellable::NONE,
                    )
                    .map(|_| ())
                    .map_err(error)
            };
            let begin = (SERVICE, account.username.as_str()).to_variant();
            call(VERIFIER, "BeginVerificationForUser", begin)?;
            let mut password = Some(account.password.clone());
            let start = std::time::Instant::now();
            let result = 'talk: loop {
                if start.elapsed() > PATIENCE {
                    break Err("GDM didn’t open a session".to_owned());
                }
                if !context.iteration(false) {
                    std::thread::sleep(Duration::from_millis(20));
                }
                while let Ok((member, params)) = rx.try_recv() {
                    match next(&member, &params, &mut password) {
                        Next::Answer(answer) => {
                            call(VERIFIER, "AnswerQuery", (SERVICE, answer).to_variant())?;
                        }
                        Next::Start(service) => {
                            let args = (service, true).to_variant();
                            break 'talk call(GREETER, "StartSessionWhenReady", args);
                        }
                        Next::Fail(why) => break 'talk Err(why),
                        Next::Wait => {}
                    }
                }
            };
            #[allow(deprecated)]
            channel.signal_unsubscribe(watching);
            result
        })
        .map_err(|e| e.to_string())?
}

impl Backend for System {
    fn log_in(&self, account: &Created) -> Result<(), String> {
        // GNOME Initial Setup leaves the new account's number here, for image tools that ask.
        if let Some(home) = std::env::var_os("HOME") {
            let file = std::path::PathBuf::from(home).join("gnome-initial-setup-uid");
            if let Err(e) = std::fs::write(&file, account.uid.to_string()) {
                eprintln!("Unable to create {}: {e}", file.display());
            }
        }
        converse(account)
    }
}

#[cfg(test)]
pub struct Fake;

#[cfg(test)]
impl Backend for Fake {
    fn log_in(&self, _: &Created) -> Result<(), String> {
        Ok(())
    }
}

#[cfg(test)]
pub fn fake() -> Arc<dyn Backend> {
    Arc::new(Fake)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn query(service: &str) -> Variant {
        (service, "Password:").to_variant()
    }

    #[test]
    fn the_password_answers_the_first_question_only() {
        let mut password = Some("hunter2".to_owned());
        assert_eq!(
            next("SecretInfoQuery", &query(SERVICE), &mut password),
            Next::Answer("hunter2".into())
        );
        assert!(matches!(
            next("SecretInfoQuery", &query(SERVICE), &mut password),
            Next::Fail(_)
        ));
    }

    #[test]
    fn an_opened_session_is_started() {
        let opened = ("gdm-password", "c2").to_variant();
        assert_eq!(
            next("SessionOpened", &opened, &mut None),
            Next::Start("gdm-password".into())
        );
        assert_eq!(next("Info", &query(SERVICE), &mut None), Next::Wait);
    }
}
