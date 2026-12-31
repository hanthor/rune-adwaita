//! Against a desktop that is only its answers, on a bus of its own.

use std::io::{BufRead, BufReader};
use std::os::unix::fs::PermissionsExt;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

use rune_dbus::{CallContext, DbusDecode, Decoder, EncodedBody, Interface, MethodError, Signature};

use super::*;

const APP: &str = "org.x.App";
const SESSION: &str = "/org/freedesktop/portal/desktop/session/1/rune";
const WAIT: Duration = Duration::from_secs(10);

const CONFIG: &str = r#"<busconfig>
<type>session</type>
<listen>unix:tmpdir=/tmp</listen>
<auth>EXTERNAL</auth>
<policy context="default">
<allow send_destination="*" eavesdrop="true"/>
<allow eavesdrop="true"/>
<allow own="*"/>
</policy>
</busconfig>"#;

/// What the desktop does.
#[derive(Clone, Copy, Default)]
struct Offers {
    /// Says whether it restores apps.
    supported: Option<bool>,
    manager: bool,
    portal: bool,
}

struct Desktop {
    daemon: Child,
    address: String,
    home: PathBuf,
    bus: Connection,
    calls: Receiver<String>,
    why: Arc<AtomicU32>,
    stop: Arc<AtomicBool>,
    server: Option<JoinHandle<()>>,
}

/// One interface, which writes down what it is told.
struct Fake {
    name: &'static str,
    supported: Option<bool>,
    restores: bool,
    why: Arc<AtomicU32>,
    calls: Mutex<Sender<String>>,
}

impl Interface for Fake {
    fn name(&self) -> &'static str {
        self.name
    }

    fn get_property(&self, name: &str) -> Option<Result<Value, MethodError>> {
        (name == "RestoreSupported").then_some(Ok(Value::from(self.supported?)))
    }

    fn call(
        &self,
        _: &CallContext<'_>,
        member: &str,
        args: &mut Decoder<'_>,
    ) -> Result<EncodedBody, MethodError> {
        if !self.restores {
            return Err(MethodError::unknown_method(member));
        }
        let why = self.why.load(Ordering::SeqCst);
        let gone = ["old", "../bad"].map(str::to_owned).to_vec();
        let (said, answer) = match (self.name, member) {
            (MANAGER, "RegisterRestore") => {
                let (app, name) = <(String, String)>::decode(args)?;
                assert_eq!(name, "");
                (app, EncodedBody::encode(&(why, "one", gone))?)
            }
            (MANAGER, "UnregisterRestore") => {
                let (app, instance) = <(String, String)>::decode(args)?;
                (format!("{app} {instance}"), EncodedBody::empty())
            }
            (MANAGER, "DeletedInstanceIds") => {
                let (app, ids) = <(String, Vec<String>)>::decode(args)?;
                (format!("{app} {ids:?}"), EncodedBody::empty())
            }
            (SAVE_RESTORE, "Register") => {
                let options = VarDict::decode(args)?;
                assert!(options.contains_key("session_handle_token"));
                let ids = gone.into_iter().map(Value::from).collect();
                let answer = HashMap::from([
                    ("instance-id", Value::from("one".to_owned())),
                    ("restore-reason", Value::from(why)),
                    (
                        "discard-instance-ids",
                        Value::Array(Signature::from_static("s"), ids),
                    ),
                ]);
                let session = ObjectPath::from_static(SESSION);
                (String::new(), EncodedBody::encode(&(session, answer))?)
            }
            (SAVE_RESTORE, "DiscardedInstanceIds") => {
                let (session, ids) = <(ObjectPath, Vec<String>)>::decode(args)?;
                assert_eq!(session.as_str(), SESSION);
                (format!("{ids:?}"), EncodedBody::empty())
            }
            (SAVE_RESTORE, "SaveHintResponse") => {
                let session = ObjectPath::decode(args)?;
                (session.as_str().to_owned(), EncodedBody::empty())
            }
            (_, "Register") => {
                let (app, _) = <(String, VarDict)>::decode(args)?;
                (app, EncodedBody::empty())
            }
            (_, "Close") => (String::new(), EncodedBody::empty()),
            _ => return Err(MethodError::unknown_method(member)),
        };
        let said = format!("{member} {said}").trim_end().to_owned();
        let _ = self.calls.lock().expect("a sender").send(said);
        Ok(answer)
    }
}

impl Desktop {
    fn new(offers: Offers) -> Self {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let count = COUNT.fetch_add(1, Ordering::SeqCst);
        let home = std::env::temp_dir().join(format!("rune-state-{}-{count}", std::process::id()));
        // Not the installed one's configuration, with which it would start the real portal.
        let config = home.with_extension("conf");
        std::fs::write(&config, CONFIG).expect("a file");
        let mut daemon = Command::new("dbus-daemon")
            .args(["--nofork", "--print-address", "--config-file"])
            .arg(&config)
            .stdout(Stdio::piped())
            .spawn()
            .expect("dbus-daemon has to be installed");
        let mut address = String::new();
        BufReader::new(daemon.stdout.take().expect("its output"))
            .read_line(&mut address)
            .expect("an address");
        let _ = std::fs::remove_file(&config);
        let address = address.trim().to_owned();

        let bus = Connection::connect_address(&address, WAIT).expect("a connection");
        let why = Arc::new(AtomicU32::new(0));
        let (to, calls) = channel();
        let serve = |path: &str, name, restores| {
            let fake = Fake {
                name,
                supported: offers.supported,
                restores,
                why: Arc::clone(&why),
                calls: Mutex::new(to.clone()),
            };
            bus.serve_at(path, fake);
        };
        serve(MANAGER_PATH, MANAGER, offers.manager);
        serve(PORTAL_PATH, SAVE_RESTORE, offers.portal);
        serve(
            PORTAL_PATH,
            "org.freedesktop.host.portal.Registry",
            offers.portal,
        );
        serve(SESSION, "org.freedesktop.portal.Session", offers.portal);
        for (name, there) in [
            (MANAGER, offers.manager || offers.supported.is_some()),
            (PORTAL, offers.portal),
        ] {
            if there {
                bus.request_name(name, 0, WAIT).expect("the name");
            }
        }
        let stop = Arc::new(AtomicBool::new(false));
        let server = {
            let (bus, stop) = (bus.clone(), Arc::clone(&stop));
            std::thread::spawn(move || {
                while !stop.load(Ordering::SeqCst) {
                    let soon = Instant::now() + Duration::from_millis(50);
                    let _ = poll_until(&mut [PollSource::read(bus.as_fd())], Some(soon));
                    if bus.pump_incoming().is_err() {
                        break;
                    }
                }
            })
        };
        Self {
            daemon,
            address,
            home,
            bus,
            calls,
            why,
            stop,
            server: Some(server),
        }
    }

    fn gnome() -> Self {
        Self::new(Offers {
            supported: Some(true),
            manager: true,
            portal: false,
        })
    }

    fn portal() -> Self {
        // Without the manager's way, which would hide that the portal's doesn't work.
        Self::new(Offers {
            supported: Some(true),
            manager: false,
            portal: true,
        })
    }

    /// Starts the app, for the reason the desktop has the number `why` for.
    fn start(&self, why: u32) -> Option<Keeper> {
        self.start_with(why, || {})
    }

    fn start_with(&self, why: u32, quit: impl Fn() + Send + 'static) -> Option<Keeper> {
        self.why.store(why, Ordering::SeqCst);
        let bus = Connection::connect_address(&self.address, WAIT).expect("a connection");
        Keeper::on(bus, APP, &self.home, quit)
    }

    fn file(&self) -> PathBuf {
        self.home.join(format!("{APP}@one.state"))
    }

    /// Puts `bytes` where the app looks for its state.
    fn put(&self, bytes: &[u8]) {
        std::fs::create_dir_all(&self.home).expect("a folder");
        std::fs::write(self.file(), bytes).expect("a file");
    }

    /// Waits until the app has made this call.
    fn hears(&self, call: &str) {
        let mut others = Vec::new();
        while let Ok(said) = self.calls.recv_timeout(WAIT) {
            if said == call {
                return;
            }
            others.push(said);
        }
        panic!("no {call}, only {others:?}");
    }

    fn signal(&self, name: &str, session: &'static str) {
        let session = ObjectPath::from_static(session);
        self.bus
            .emit_signal(None, PORTAL_PATH, SAVE_RESTORE, name, &(session,))
            .expect("a signal");
    }
}

impl Drop for Desktop {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(server) = self.server.take() {
            let _ = server.join();
        }
        let _ = self.daemon.kill();
        let _ = self.daemon.wait();
        let _ = std::fs::remove_dir_all(&self.home);
    }
}

#[test]
fn every_reason_gives_the_state_or_nothing() {
    for desktop in [Desktop::gnome(), Desktop::portal()] {
        let mut app = desktop.start(1).expect("restoring");
        assert_eq!(app.restored(), None);
        app.keep("sound".into());
        app.end();
        for (why, given) in [
            (1, Some(Restored::Launched)),
            (2, Some(Restored::Crashed)),
            (3, Some(Restored::LoggedIn)),
            // One that has to start with nothing.
            (0, None),
        ] {
            let mut app = desktop.start(why).expect("restoring");
            assert_eq!(app.restored(), given.map(|why| ("sound".to_owned(), why)));
            assert_eq!(app.restored(), None, "only once");
            app.keep("sound".into());
            app.end();
        }
        assert!(desktop.start(4).is_none(), "a reason nobody knows");
    }
}

#[test]
fn a_desktop_without_it_is_left_alone() {
    let offers = [
        Offers::default(),
        Offers {
            supported: Some(false),
            manager: true,
            portal: true,
        },
        // An older GNOME, which has the service without the method.
        Offers {
            supported: Some(true),
            ..Offers::default()
        },
    ];
    for offers in offers {
        let desktop = Desktop::new(offers);
        assert!(desktop.start(3).is_none());
        assert!(desktop.calls.try_recv().is_err());
        assert!(!desktop.home.exists());
    }
}

#[test]
fn a_damaged_file_is_as_none() {
    let desktop = Desktop::gnome();
    let huge = format!("{FIRST_LINE}\n{}", "x".repeat(MAX_STATE + 8192));
    let damaged: [&[u8]; 8] = [
        b"",
        b"\0\0\0\0",
        b"rune-state 1",
        b"rune-state 1\nsound",
        b"rune-state 1\nwindow 12",
        b"rune-state 2\n\nsound",
        b"rune-state 1\n\n\xff\xfe",
        huge.as_bytes(),
    ];
    for bytes in damaged {
        desktop.put(bytes);
        let mut app = desktop.start(3).expect("restoring");
        assert_eq!(app.restored(), None);
        app.keep("power".into());
        app.end();
        let mut app = desktop.start(3).expect("restoring");
        assert_eq!(app.restored(), Some(("power".into(), Restored::LoggedIn)));
    }
}

#[test]
fn a_state_that_crashes_the_app_is_tried_once() {
    let desktop = Desktop::gnome();
    desktop.put(b"rune-state 1\nwindow 12\n\nsound");
    let mut app = desktop.start(2).expect("restoring");
    assert_eq!(app.restored(), Some(("sound".into(), Restored::Crashed)));
    // It crashes here, before it said anything.
    let mut again = desktop.start(2).expect("restoring");
    assert_eq!(again.restored(), None);
    let left = std::fs::read_to_string(desktop.file()).expect("the file");
    assert_eq!(left, "rune-state 1\nwindow 12\n\n", "the window stays");
}

#[test]
fn a_change_is_written_while_the_app_runs() {
    let desktop = Desktop::gnome();
    let mut app = desktop.start(1).expect("restoring");
    app.keep("sound\nwith two lines".into());
    let end = Instant::now() + WAIT;
    while !desktop.file().exists() {
        assert!(Instant::now() < end, "nothing was written");
        std::thread::sleep(Duration::from_millis(20));
    }
    let left = std::fs::read_to_string(desktop.file()).expect("the file");
    assert_eq!(left, "rune-state 1\n\nsound\nwith two lines");
    let mode = std::fs::metadata(desktop.file())
        .expect("the file")
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
    // Too much isn't kept, and what there was stays.
    app.keep("x".repeat(MAX_STATE + 1));
    app.end();
    let files: Vec<_> = std::fs::read_dir(&desktop.home).expect("files").collect();
    assert_eq!(files.len(), 1);
    assert_eq!(
        std::fs::read_to_string(desktop.file()).expect("the file"),
        left
    );
}

#[test]
fn gnome_session_hears_of_the_end_and_of_what_was_deleted() {
    let desktop = Desktop::gnome();
    std::fs::create_dir_all(&desktop.home).expect("a folder");
    let old = desktop.home.join(format!("{APP}@old.state"));
    std::fs::write(&old, "").expect("a file");
    let mut app = desktop.start(1).expect("restoring");
    desktop.hears("RegisterRestore org.x.App");
    // An id that is no name for a file is left alone.
    desktop.hears(r#"DeletedInstanceIds org.x.App ["old"]"#);
    assert!(!old.exists());
    app.end();
    desktop.hears("UnregisterRestore org.x.App one");
}

#[test]
fn the_portal_has_it_save_and_quit() {
    let desktop = Desktop::portal();
    let (to, quits) = channel();
    let mut app = desktop
        .start_with(1, move || {
            let _ = to.send(());
        })
        .expect("restoring");
    desktop.hears("Register org.x.App");
    desktop.hears(r#"DiscardedInstanceIds ["old"]"#);
    app.keep("sound".into());
    // Not for this app.
    desktop.signal("Quit", "/org/freedesktop/portal/desktop/session/1/other");
    desktop.signal("SaveHint", SESSION);
    desktop.hears(&format!("SaveHintResponse {SESSION}"));
    let left = std::fs::read_to_string(desktop.file()).expect("written before the answer");
    assert_eq!(left, "rune-state 1\n\nsound");
    assert!(quits.try_recv().is_err());
    desktop.signal("Quit", SESSION);
    quits.recv_timeout(WAIT).expect("asked to quit");
    app.end();
    desktop.hears("Close");
}

/// The desktop goes away first, as when it crashes. What changes after that is still written.
#[test]
fn it_goes_on_without_the_desktop() {
    let mut desktop = Desktop::gnome();
    let mut app = desktop.start(1).expect("restoring");
    let _ = desktop.daemon.kill();
    let _ = desktop.daemon.wait();
    app.keep("sound".into());
    app.end();
    let left = std::fs::read_to_string(desktop.file()).expect("the file");
    assert_eq!(left, "rune-state 1\n\nsound");
}
