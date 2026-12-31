//! Signing this computer in to Tailscale, with a code to scan from a phone.
//!
//! The same two steps as Ohio's Tailscale Setup window: an administrator lets the person
//! control Tailscale (`dakota-tailscale-authorize` through pkexec), then `tailscale up` as that
//! person, which prints the sign-in link. Nothing here turns on the Tailscale extension: that
//! stays with the image and the Extensions window, which asks first.

use std::io::{BufReader, Read};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

use adw::ui::Signal;
use serde_json::Value;

use crate::Setup;
use crate::network;

const TAILSCALE: &str = "/usr/bin/tailscale";
const AUTHORIZE: &str = "/usr/libexec/dakota-tailscale-authorize";

/// What `tailscale up` tells.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// Where to sign in.
    Link(String),
    /// Signed in, and a tailnet administrator has to approve this computer.
    NeedsApproval,
    /// `up` ended.
    Done(Result<(), String>),
}

pub type Events = Box<dyn FnMut(Event) + Send>;

/// A running `tailscale up`, ended when dropped.
pub trait Session: Send {}

pub trait Backend: Send + Sync {
    /// Whether this computer has Tailscale and the helper that grants control of it.
    fn available(&self) -> bool;
    /// Whether Tailscale is already connected.
    fn connected(&self) -> bool;
    /// Asks an administrator to let this person control Tailscale.
    fn authorize(&self) -> Result<(), String>;
    fn sign_in(&self, events: Events) -> Result<Box<dyn Session>, String>;
    fn has_browser(&self) -> bool;
    fn open_uri(&self, uri: &str);
}

struct System;

pub fn system() -> Arc<dyn Backend> {
    Arc::new(System)
}

struct Up(Arc<Mutex<Child>>);

impl Session for Up {}

impl Drop for Up {
    fn drop(&mut self) {
        // Ending `up` neither logs out nor takes back what the administrator approved.
        if let Ok(mut child) = self.0.lock() {
            let _ = child.kill();
        }
    }
}

/// The last line of what a program said went wrong.
fn complaint(stderr: &[u8], otherwise: &str) -> String {
    let text = String::from_utf8_lossy(stderr);
    let last = text.lines().map(str::trim).rfind(|l| !l.is_empty());
    last.unwrap_or(otherwise).to_owned()
}

fn backend_state(status: &[u8]) -> Option<String> {
    let status: Value = serde_json::from_slice(status).ok()?;
    Some(status.get("BackendState")?.as_str()?.to_owned())
}

/// Reads the JSON objects of `tailscale up --json`, and returns the failure one of them named.
fn read_up(output: impl Read, events: &mut Events) -> Option<String> {
    let mut failure = None;
    let objects =
        serde_json::Deserializer::from_reader(BufReader::new(output)).into_iter::<Value>();
    for object in objects.map_while(Result::ok) {
        if let Some(url) = object.get("AuthURL").and_then(Value::as_str)
            && url.starts_with("https://")
        {
            events(Event::Link(url.to_owned()));
        }
        if object.get("BackendState").and_then(Value::as_str) == Some("NeedsMachineAuth") {
            events(Event::NeedsApproval);
        }
        if let Some(error) = object.get("Error").and_then(Value::as_str)
            && !error.is_empty()
        {
            failure = Some(error.to_owned());
        }
    }
    failure
}

impl Backend for System {
    fn available(&self) -> bool {
        Path::new(TAILSCALE).exists() && Path::new(AUTHORIZE).exists()
    }

    fn connected(&self) -> bool {
        Command::new(TAILSCALE)
            .args(["status", "--json"])
            .output()
            .is_ok_and(|o| backend_state(&o.stdout).as_deref() == Some("Running"))
    }

    fn authorize(&self) -> Result<(), String> {
        let output = Command::new("/usr/bin/pkexec")
            .args(["--disable-internal-agent", AUTHORIZE])
            .output()
            .map_err(|e| e.to_string())?;
        if output.status.success() {
            return Ok(());
        }
        Err(complaint(
            &output.stderr,
            "Administrator approval was cancelled.",
        ))
    }

    fn sign_in(&self, mut events: Events) -> Result<Box<dyn Session>, String> {
        let mut child = Command::new(TAILSCALE)
            .args(["up", "--json", "--timeout=10m"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| e.to_string())?;
        let stdout = child.stdout.take().ok_or("no stdout")?;
        let mut stderr = child.stderr.take().ok_or("no stderr")?;
        let child = Arc::new(Mutex::new(child));
        let running = child.clone();
        std::thread::spawn(move || {
            let errors = std::thread::spawn(move || {
                let mut said = Vec::new();
                let _ = stderr.read_to_end(&mut said);
                said
            });
            let failure = read_up(stdout, &mut events);
            let ok = loop {
                match running.lock().unwrap().try_wait() {
                    Ok(Some(status)) => break status.success(),
                    Ok(None) => {}
                    Err(_) => break false,
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            };
            let said = errors.join().unwrap_or_default();
            events(Event::Done(if ok {
                Ok(())
            } else {
                Err(failure
                    .unwrap_or_else(|| complaint(&said, "Tailscale did not connect. Try again.")))
            }));
        });
        Ok(Box::new(Up(child)))
    }

    fn has_browser(&self) -> bool {
        gio::AppInfo::default_for_uri_scheme("https").is_some()
    }

    fn open_uri(&self, uri: &str) {
        let uri = uri.to_owned();
        std::thread::spawn(move || {
            if let Err(e) = gio::AppInfo::launch_default_for_uri(&uri, gio::AppLaunchContext::NONE)
            {
                eprintln!("Couldn’t open {uri}: {}", e.message());
            }
        });
    }
}

#[derive(Clone, Default, PartialEq)]
enum Stage {
    #[default]
    Ready,
    /// Waiting for an administrator, then for the sign-in link.
    Asking,
    Link(String),
    NeedsApproval,
    Connected,
    Failed(String),
}

#[derive(Default)]
pub struct State {
    stage: Stage,
    /// Tells an abandoned attempt from the one that counts.
    attempt: u64,
    session: Option<Box<dyn Session>>,
}

const SIGN_IN_GROUP: &str = "tailscale/ts_sign_in_group";
const SIGN_IN_ROW: &str = "tailscale/ts_sign_in_row";
const STATUS: &str = "tailscale/ts_status";
const SPINNER: &str = "tailscale/ts_spinner";
const LINK_GROUP: &str = "tailscale/ts_link_group";
const CODE: &str = "tailscale/ts_code";
const LINK: &str = "tailscale/ts_link";
const BROWSER_ROW: &str = "tailscale/ts_browser_row";

pub const OFFLINE: &str = "Connect to a network to sign in. You can also do this later from \
                           Quick Settings.";

pub fn shows(app: &Setup) -> bool {
    app.services.tailscale.available()
}

pub fn complete(app: &Setup) -> bool {
    app.tailscale.stage == Stage::Connected
}

pub fn enter(app: &mut Setup, ev: &mut adw::Event<'_>) {
    sync(app);
    let backend = app.services.tailscale.clone();
    app.background(
        ev,
        move || backend.connected(),
        |s, connected, _| {
            if connected {
                s.tailscale.stage = Stage::Connected;
                sync(s);
            }
        },
    );
}

/// Gives up on a sign-in that is under way, as the page is left.
pub fn stop(app: &mut Setup) {
    app.tailscale.attempt += 1;
    app.tailscale.session = None;
    if app.tailscale.stage != Stage::Connected {
        app.tailscale.stage = Stage::Ready;
    }
    sync(app);
}

pub fn sync(app: &mut Setup) {
    let stage = app.tailscale.stage.clone();
    let offline = network::offline(app);
    let link = match &stage {
        Stage::Link(url) => Some(url.clone()),
        _ => None,
    };
    let status = match &stage {
        Stage::Ready if offline => OFFLINE.to_owned(),
        Stage::Ready => String::new(),
        Stage::Asking => "Waiting for administrator approval and a sign-in link…".to_owned(),
        Stage::Link(_) => "Waiting for you to sign in…".to_owned(),
        Stage::NeedsApproval => {
            "Signed in. A tailnet administrator has to approve this computer.".to_owned()
        }
        Stage::Connected => "This computer is connected to your tailnet.".to_owned(),
        Stage::Failed(why) => why.clone(),
    };
    let busy = matches!(stage, Stage::Asking | Stage::Link(_));
    let can_start = matches!(stage, Stage::Ready | Stage::Failed(_));
    app.ui.set(SIGN_IN_GROUP, "visible", can_start);
    app.ui.set(SIGN_IN_ROW, "sensitive", !offline);
    let title = if matches!(stage, Stage::Failed(_)) {
        "_Try Again"
    } else {
        "_Sign In to Tailscale"
    };
    app.ui.set(SIGN_IN_ROW, "title", title);
    app.ui.set(STATUS, "visible", !status.is_empty());
    app.ui.set(STATUS, "label", status);
    app.ui.set(SPINNER, "visible", busy);
    app.ui.set(LINK_GROUP, "visible", link.is_some());
    let browser = link.is_some() && app.services.tailscale.has_browser();
    app.ui.set(BROWSER_ROW, "visible", browser);
    let link = link.unwrap_or_default();
    app.ui.set(CODE, "data", link.clone());
    app.ui.set(LINK, "label", link);
}

fn start(app: &mut Setup, ev: &mut adw::Event<'_>) {
    app.tailscale.attempt += 1;
    let attempt = app.tailscale.attempt;
    app.tailscale.session = None;
    app.tailscale.stage = Stage::Asking;
    sync(app);
    let backend = app.services.tailscale.clone();
    app.background(
        ev,
        move || backend.authorize(),
        move |s, allowed, _| {
            if s.tailscale.attempt != attempt {
                return;
            }
            match allowed.and_then(|()| up(s, attempt)) {
                Ok(session) => s.tailscale.session = Some(session),
                Err(why) => s.tailscale.stage = Stage::Failed(why),
            }
            sync(s);
        },
    );
}

fn up(app: &mut Setup, attempt: u64) -> Result<Box<dyn Session>, String> {
    let handle = app.handle();
    let events: Events = Box::new(move |event| {
        if let Some(handle) = &handle {
            handle.update(move |s, _| {
                received(s, attempt, event);
                s.refresh();
            });
        }
    });
    app.services.tailscale.sign_in(events)
}

pub fn received(app: &mut Setup, attempt: u64, event: Event) {
    if app.tailscale.attempt != attempt {
        return;
    }
    app.tailscale.stage = match event {
        Event::Link(url) => Stage::Link(url),
        Event::NeedsApproval => Stage::NeedsApproval,
        Event::Done(Ok(())) => Stage::Connected,
        Event::Done(Err(why)) => Stage::Failed(why),
    };
    sync(app);
}

pub fn signal(app: &mut Setup, signal: &Signal, ev: &mut adw::Event<'_>) -> bool {
    match signal.handler.as_str() {
        "tailscale_sign_in" => start(app, ev),
        "tailscale_browser" => {
            if let Stage::Link(url) = &app.tailscale.stage {
                app.services.tailscale.open_uri(url);
            }
        }
        _ => return false,
    }
    true
}

#[cfg(test)]
pub use tests::fake;

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};

    use adw::testing::Tester;

    use super::*;
    use crate::{Mode, Services, Settings, Step};

    #[derive(Default)]
    pub struct Fake {
        pub missing: bool,
        pub connected: bool,
        pub refused: Option<&'static str>,
        authorized: AtomicU32,
        started: AtomicU32,
        stopped: Arc<AtomicU32>,
        opened: Mutex<Vec<String>>,
    }

    struct FakeSession(Arc<AtomicU32>);

    impl Session for FakeSession {}

    impl Drop for FakeSession {
        fn drop(&mut self) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }

    impl Backend for Fake {
        fn available(&self) -> bool {
            !self.missing
        }

        fn connected(&self) -> bool {
            self.connected
        }

        fn authorize(&self) -> Result<(), String> {
            self.authorized.fetch_add(1, Ordering::SeqCst);
            self.refused.map_or(Ok(()), |why| Err(why.into()))
        }

        fn sign_in(&self, _: Events) -> Result<Box<dyn Session>, String> {
            self.started.fetch_add(1, Ordering::SeqCst);
            Ok(Box::new(FakeSession(self.stopped.clone())))
        }

        fn has_browser(&self) -> bool {
            true
        }

        fn open_uri(&self, uri: &str) {
            self.opened.lock().unwrap().push(uri.to_owned());
        }
    }

    pub fn fake() -> Arc<dyn Backend> {
        Arc::new(Fake::default())
    }

    fn page(fake: Fake) -> (Tester<Setup>, Arc<Fake>) {
        let fake = Arc::new(fake);
        let mode = Mode::ExistingUser;
        let pages = crate::steps::plan(mode, &Default::default(), false);
        let mut services = Services::fake();
        services.tailscale = fake.clone();
        let mut setup = Setup::new(mode, pages, Settings::memory(), services, None);
        setup.open(Step::Tailscale);
        let mut t = Tester::new(setup, (1024.0, 900.0));
        t.act(Setup::start);
        (t, fake)
    }

    fn status(t: &Tester<Setup>) -> String {
        t.app().ui.string("tailscale/ts_status", "label")
    }

    fn event(t: &mut Tester<Setup>, event: Event) {
        let attempt = t.app().tailscale.attempt;
        t.act(|s, _| {
            received(s, attempt, event);
            s.refresh();
        });
    }

    #[test]
    fn nothing_is_asked_until_the_person_asks_and_the_page_can_be_skipped() {
        let (mut t, fake) = page(Fake::default());
        assert!(t.has("setup_skip"));
        t.click("setup_skip");
        assert_eq!(fake.authorized.load(Ordering::SeqCst), 0);
        assert_eq!(t.app().step(), Step::Phone);
    }

    #[test]
    fn signing_in_shows_a_code_then_offers_next() {
        let (mut t, fake) = page(Fake::default());
        t.click("ts_sign_in_row");
        assert_eq!(fake.authorized.load(Ordering::SeqCst), 1);
        assert_eq!(fake.started.load(Ordering::SeqCst), 1);
        event(&mut t, Event::Link("https://login.example/a/1".into()));
        assert_eq!(
            t.app().ui.string("tailscale/ts_code", "data"),
            "https://login.example/a/1"
        );
        t.click("ts_browser_row");
        assert_eq!(*fake.opened.lock().unwrap(), ["https://login.example/a/1"]);
        event(&mut t, Event::Done(Ok(())));
        assert!(t.has("setup_forward"));
        assert!(!t.app().ui.bool("tailscale/ts_link_group", "visible"));
    }

    #[test]
    fn a_refusal_says_why_and_starts_nothing() {
        let (mut t, fake) = page(Fake {
            refused: Some("Another user already controls Tailscale."),
            ..Default::default()
        });
        t.click("ts_sign_in_row");
        assert_eq!(status(&t), "Another user already controls Tailscale.");
        assert_eq!(fake.started.load(Ordering::SeqCst), 0);
        assert!(t.has("setup_skip"));
    }

    #[test]
    fn leaving_the_page_ends_the_sign_in() {
        let (mut t, fake) = page(Fake::default());
        t.click("ts_sign_in_row");
        let stale = t.app().tailscale.attempt;
        t.click("setup_skip");
        assert_eq!(fake.stopped.load(Ordering::SeqCst), 1);
        t.act(|s, _| received(s, stale, Event::Done(Ok(()))));
        assert!(!complete(t.app()));
    }

    #[test]
    fn a_connected_computer_needs_nothing() {
        let (t, _) = page(Fake {
            connected: true,
            ..Default::default()
        });
        assert!(t.has("setup_forward"));
        assert!(!t.app().ui.bool("tailscale/ts_sign_in_group", "visible"));
    }

    #[test]
    fn a_computer_without_tailscale_has_no_page() {
        let (mut t, _) = page(Fake {
            missing: true,
            ..Default::default()
        });
        assert!(!t.app().shows(Step::Tailscale));
        t.act(|s, _| s.open(Step::Accounts));
        t.click("setup_skip");
        assert_eq!(t.app().step(), Step::Phone);
    }

    #[test]
    fn up_reports_the_link_approval_and_failure() {
        let output = r#"{
  "AuthURL": "https://login.example/a/1",
  "BackendState": "NeedsLogin"
}
{"BackendState": "NeedsMachineAuth"}
{"Error": "timeout waiting"}
"#;
        let seen = Arc::new(Mutex::new(Vec::new()));
        let into = seen.clone();
        let mut events: Events = Box::new(move |e| into.lock().unwrap().push(e));
        assert_eq!(
            read_up(output.as_bytes(), &mut events).as_deref(),
            Some("timeout waiting")
        );
        assert_eq!(
            *seen.lock().unwrap(),
            [
                Event::Link("https://login.example/a/1".into()),
                Event::NeedsApproval
            ]
        );
    }
}
