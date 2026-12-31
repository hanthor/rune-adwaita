//! Has an app come back as it was after a logout or a crash.
//!
//! The app registers with the desktop, through `org.freedesktop.portal.SaveRestore` or else
//! gnome-session's `RegisterRestore`. The desktop says why the app runs and which of its instances
//! it is, and starts it again at the next login. What the app wants back is text, kept in
//! `$XDG_STATE_HOME/<app>@<instance>.state`. Where its window was is kept by the compositor, which
//! only gets asked with the `window-session` feature.
//!
//! A desktop that restores nothing is no error: [`Keeper::start`] gives `None`, and nothing is
//! kept.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use rune_dbus::{
    Connection, DecodeBody, EncodeBody, MatchRule, ObjectPath, PollSource, SubscriptionId, TryRecv,
    Value, VarDict, WakeReceiver, WakeSender, poll_until, wake_channel,
};

/// The most text an app can have kept, in bytes.
pub const MAX_STATE: usize = 1024 * 1024;

/// How long a change waits for others before it is written.
const DELAY: Duration = Duration::from_secs(1);
/// How long the desktop has to answer. The app has no window until it does.
const PATIENCE: Duration = Duration::from_secs(2);

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const SAVE_RESTORE: &str = "org.freedesktop.portal.SaveRestore";
const MANAGER: &str = "org.gnome.SessionManager";
const MANAGER_PATH: &str = "/org/gnome/SessionManager";

/// Why an app gets its state back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Restored {
    /// Someone started it, after it was closed as usual. Most apps come back fresh then.
    Launched,
    /// It crashed, or the whole desktop did. What it was doing may be why.
    Crashed,
    /// It was open when the user logged out.
    LoggedIn,
}

impl Restored {
    /// Whether the app was still open when it, or the session, ended.
    pub fn was_open(self) -> bool {
        self != Self::Launched
    }

    /// The desktop's number for it. 0 is an app that has to start with nothing.
    fn from_code(code: u32) -> Option<Option<Self>> {
        Some(match code {
            0 => None,
            1 => Some(Self::Launched),
            2 => Some(Self::Crashed),
            3 => Some(Self::LoggedIn),
            _ => return None,
        })
    }
}

/// Keeps the state of a running app: see the [module](self).
pub struct Keeper {
    to_writer: WakeSender<News>,
    writer: Option<JoinHandle<()>>,
    before: Option<(String, Restored)>,
    /// What the app gave last.
    text: Option<String>,
}

/// What the writer hears.
enum News {
    Text(String),
    /// The id the compositor has for where the window is.
    #[cfg_attr(not(feature = "window-session"), allow(dead_code))]
    Window(String),
    End,
}

impl Keeper {
    /// Registers `app`, the id its desktop file is named by. `None` where the desktop restores
    /// nothing. Call it before the window opens. `quit` runs on another thread when the desktop
    /// wants the app closed.
    pub fn start(app: &str, quit: impl Fn() + Send + 'static) -> Option<Self> {
        Self::on(
            Connection::session_timeout(PATIENCE).ok()?,
            app,
            &home()?,
            quit,
        )
    }

    fn on(
        bus: Connection,
        app: &str,
        home: &Path,
        quit: impl Fn() + Send + 'static,
    ) -> Option<Self> {
        let given = register(&bus, app)?;
        let file = |instance: &str| home.join(format!("{app}@{instance}.state"));
        let mut gone = given.discard;
        gone.retain(|id| {
            is_id(id)
                && match std::fs::remove_file(file(id)) {
                    Ok(()) => true,
                    Err(error) => error.kind() == std::io::ErrorKind::NotFound,
                }
        });
        given.desk.discarded(&bus, app, &gone);

        let path = file(&given.instance);
        let mut kept = match given.why {
            Some(_) => Kept::read(&path),
            None => Kept::default(),
        };
        let text = std::mem::take(&mut kept.text);
        let before = given
            .why
            .filter(|_| !text.is_empty())
            .map(|why| (text, why));
        // If this state is what crashes the app, it isn't tried a second time.
        if given.why == Some(Restored::Crashed) && before.is_some() {
            let _ = kept.write(&path);
        }

        let (to_writer, news) = wake_channel().ok()?;
        #[cfg(feature = "window-session")]
        {
            let to_writer = to_writer.clone();
            let why = match given.why {
                Some(Restored::Crashed) => rune::WindowSessionReason::Recover,
                Some(Restored::LoggedIn) => rune::WindowSessionReason::Restore,
                Some(Restored::Launched) | None => rune::WindowSessionReason::Launch,
            };
            let named = move |id: &str| drop(to_writer.send(News::Window(id.to_owned())));
            rune::set_window_session(rune::WindowSession::new(why, kept.window.clone(), named));
        }
        let writer = Writer {
            bus: Some(bus),
            app: app.to_owned(),
            instance: given.instance,
            desk: given.desk,
            path,
            kept,
            due: None,
            ended: false,
            quit: Box::new(quit),
        };
        let writer = std::thread::Builder::new()
            .name("app state".into())
            .spawn(move || writer.run(&news))
            .ok()?;
        Some(Self {
            to_writer,
            writer: Some(writer),
            before,
            text: None,
        })
    }

    /// What was kept when the app last ran, once.
    pub fn restored(&mut self) -> Option<(String, Restored)> {
        self.before.take()
    }

    /// Keeps `text` instead of what was kept before. Cheap when it is the same. Text over
    /// [`MAX_STATE`] isn't kept.
    pub fn keep(&mut self, text: String) {
        if self.text.as_ref() == Some(&text) {
            return;
        }
        if text.len() > MAX_STATE {
            eprintln!(
                "The state of this app is too big to keep: {} bytes",
                text.len()
            );
        } else {
            drop(self.to_writer.send(News::Text(text.clone())));
        }
        self.text = Some(text);
    }

    /// Writes what there is and tells the desktop that the app closes as usual.
    pub fn end(&mut self) {
        if let Some(writer) = self.writer.take() {
            drop(self.to_writer.send(News::End));
            let _ = writer.join();
        }
    }
}

/// Where apps keep their state.
fn home() -> Option<PathBuf> {
    let set = |name| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    set("XDG_STATE_HOME").or_else(|| Some(set("HOME")?.join(".local/state")))
}

/// Whether an instance can be a part of a file's name.
fn is_id(id: &str) -> bool {
    let plain = |c: char| c.is_ascii_alphanumeric() || "-_.".contains(c);
    !id.is_empty() && id.len() <= 128 && id.chars().all(plain)
}

/// What the desktop answered.
struct Registration {
    desk: Desk,
    instance: String,
    /// `None` for an app that has to start with nothing.
    why: Option<Restored>,
    /// Instances whose state isn't needed any more.
    discard: Vec<String>,
}

/// Who the app registered with.
enum Desk {
    Portal {
        session: ObjectPath,
        signals: SubscriptionId,
    },
    Manager,
}

fn register(bus: &Connection, app: &str) -> Option<Registration> {
    // Tuna Desktop and GNOME say outright that they restore nothing, which saves starting the
    // portal to hear the same. In a sandbox, or on another desktop, nobody answers.
    let supported =
        bus.get_property::<bool>(MANAGER, MANAGER_PATH, MANAGER, "RestoreSupported", PATIENCE);
    if let Ok(false) = supported {
        return None;
    }
    let given = with_portal(bus, app).or_else(|| with_manager(bus, app))?;
    is_id(&given.instance).then_some(given)
}

fn with_portal(bus: &Connection, app: &str) -> Option<Registration> {
    // Outside a sandbox the portal has to be told who calls. One that knows already refuses.
    let none = HashMap::<&str, Value>::new();
    let registry = Some("org.freedesktop.host.portal.Registry");
    let _ = bus.call::<_, ()>(
        Some(PORTAL),
        PORTAL_PATH,
        registry,
        "Register",
        &(app, none),
        PATIENCE,
    );
    let rule = MatchRule::signal()
        .sender(PORTAL)
        .path(PORTAL_PATH)
        .interface(SAVE_RESTORE);
    let signals = bus.subscribe(rule, PATIENCE).ok()?;
    let token = Value::from(format!("rune_{}", std::process::id()));
    let options = HashMap::from([("session_handle_token", token)]);
    let answer = bus.call::<_, (ObjectPath, VarDict)>(
        Some(PORTAL),
        PORTAL_PATH,
        Some(SAVE_RESTORE),
        "Register",
        &(options,),
        PATIENCE,
    );
    let Ok((session, answer)) = answer else {
        bus.unsubscribe(signals);
        return None;
    };
    let value = |name: &str| answer.get(name).map(Value::unwrap_variants);
    let instance = value("instance-id").and_then(Value::as_str);
    let why = value("restore-reason").and_then(Value::as_u32);
    let discard = value("discard-instance-ids").and_then(Value::as_array);
    let discard = discard.map_or(&[][..], |(_, ids)| ids).iter();
    let desk = Desk::Portal { session, signals };
    match (instance, why.and_then(Restored::from_code)) {
        (Some(instance), Some(why)) => Some(Registration {
            desk,
            instance: instance.to_owned(),
            why,
            discard: discard
                .filter_map(|id| Some(id.as_str()?.to_owned()))
                .collect(),
        }),
        _ => {
            desk.leave(bus, app, "");
            None
        }
    }
}

fn with_manager(bus: &Connection, app: &str) -> Option<Registration> {
    // The empty name stands for this connection, which is watched for a crash.
    let answer = ask_manager::<_, (u32, String, Vec<String>)>(bus, "RegisterRestore", &(app, ""));
    let (why, instance, discard) = answer?;
    Some(Registration {
        desk: Desk::Manager,
        instance,
        why: Restored::from_code(why)?,
        discard,
    })
}

fn ask_manager<A: EncodeBody, R: DecodeBody>(
    bus: &Connection,
    method: &str,
    args: &A,
) -> Option<R> {
    let to = Some(MANAGER);
    bus.call(to, MANAGER_PATH, to, method, args, PATIENCE).ok()
}

impl Desk {
    /// Says that the state of these instances is gone.
    fn discarded(&self, bus: &Connection, app: &str, ids: &[String]) {
        if ids.is_empty() {
            return;
        }
        match self {
            Self::Portal { session, .. } => {
                tell_portal(bus, "DiscardedInstanceIds", &(session, ids));
            }
            Self::Manager => drop(ask_manager::<_, ()>(bus, "DeletedInstanceIds", &(app, ids))),
        }
    }

    /// Says that the app closes as usual, and didn't crash.
    fn leave(&self, bus: &Connection, app: &str, instance: &str) {
        match self {
            Self::Portal { session, .. } => {
                let interface = Some("org.freedesktop.portal.Session");
                let _ = bus.call::<_, ()>(
                    Some(PORTAL),
                    session.as_str(),
                    interface,
                    "Close",
                    &(),
                    PATIENCE,
                );
            }
            Self::Manager => {
                let _: Option<()> = ask_manager(bus, "UnregisterRestore", &(app, instance));
            }
        }
    }
}

fn tell_portal<A: EncodeBody>(bus: &Connection, method: &str, args: &A) {
    let interface = Some(SAVE_RESTORE);
    let _ = bus.call::<_, ()>(Some(PORTAL), PORTAL_PATH, interface, method, args, PATIENCE);
}

/// What is in a state file: `rune-state 1`, the compositor's id for the window if there is one,
/// an empty line, and the app's text.
#[derive(Clone, Debug, Default, PartialEq)]
struct Kept {
    window: Option<String>,
    text: String,
}

const FIRST_LINE: &str = "rune-state 1\n";

impl Kept {
    /// A file that isn't there, or isn't one of these, is as none.
    fn read(path: &Path) -> Self {
        let read = || {
            let mut text = String::new();
            let room = (MAX_STATE + 4096) as u64;
            let mut file = std::fs::File::open(path).ok()?.take(room + 1);
            file.read_to_string(&mut text).ok()?;
            (text.len() as u64 <= room).then_some(text)
        };
        read()
            .and_then(|text| Self::parse(&text))
            .unwrap_or_default()
    }

    fn parse(file: &str) -> Option<Self> {
        let rest = file.strip_prefix(FIRST_LINE)?;
        let (window, rest) = match rest.strip_prefix("window ") {
            Some(rest) => rest
                .split_once('\n')
                .map(|(id, rest)| (Some(id.to_owned()), rest))?,
            None => (None, rest),
        };
        Some(Self {
            window,
            text: rest.strip_prefix('\n')?.to_owned(),
        })
    }

    fn print(&self) -> String {
        let window = self.window.as_deref().filter(|id| !id.contains('\n'));
        let window = window.map_or(String::new(), |id| format!("window {id}\n"));
        format!("{FIRST_LINE}{window}\n{}", self.text)
    }

    /// Either all of it or, when something goes wrong, what was there before.
    fn write(&self, path: &Path) -> std::io::Result<()> {
        if let Some(home) = path.parent() {
            std::fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(home)?;
        }
        let mut part = path.as_os_str().to_owned();
        part.push(".new");
        let part = PathBuf::from(part);
        // Not one that was left behind, whose permissions could be others.
        let _ = std::fs::remove_file(&part);
        let written = (|| {
            let mut options = std::fs::OpenOptions::new();
            let mut file = options
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&part)?;
            file.write_all(self.print().as_bytes())?;
            file.sync_all()?;
            std::fs::rename(&part, path)
        })();
        if written.is_err() {
            let _ = std::fs::remove_file(&part);
        }
        written
    }
}

/// Writes the state and listens to the desktop, on its own thread, so that the app never waits
/// for a disk. It sleeps while nothing changes.
struct Writer {
    /// `None` once the desktop has hung up.
    bus: Option<Connection>,
    app: String,
    instance: String,
    desk: Desk,
    path: PathBuf,
    kept: Kept,
    /// When a change has to be written.
    due: Option<Instant>,
    /// The app closes, and won't send anything more.
    ended: bool,
    quit: Box<dyn Fn() + Send>,
}

impl Writer {
    fn run(mut self, news: &WakeReceiver<News>) {
        // What came while the app registered.
        self.listen(news);
        while !self.ended {
            let bus = self.bus.as_ref().map(Connection::as_fd);
            let mut sources = [
                PollSource::read(news.as_fd()),
                PollSource::optional_read(bus),
            ];
            if poll_until(&mut sources, self.due).is_err() {
                break;
            }
            let heard = sources[1].is_readable();
            self.take(news);
            if heard {
                self.listen(news);
            }
            if self.due.is_some_and(|due| Instant::now() >= due) {
                self.write();
            }
        }
        self.write();
        if let Some(bus) = self.bus.as_ref().filter(|_| self.ended) {
            self.desk.leave(bus, &self.app, &self.instance);
        }
    }

    /// Takes in what the app sent.
    fn take(&mut self, news: &WakeReceiver<News>) {
        news.clear_wakeup();
        loop {
            match news.try_recv() {
                TryRecv::Item(News::Text(text)) => self.kept.text = text,
                TryRecv::Item(News::Window(id)) => self.kept.window = Some(id),
                TryRecv::Item(News::End) | TryRecv::Closed => {
                    self.ended = true;
                    return;
                }
                TryRecv::Empty => return,
            }
            self.due.get_or_insert_with(|| Instant::now() + DELAY);
        }
    }

    fn write(&mut self) {
        if self.due.take().is_some()
            && let Err(error) = self.kept.write(&self.path)
        {
            eprintln!(
                "Couldn’t keep the state in {}: {error}",
                self.path.display()
            );
        }
    }

    /// Hears what the desktop wants.
    fn listen(&mut self, news: &WakeReceiver<News>) {
        let Some(bus) = self.bus.clone() else { return };
        if bus.pump_incoming().is_err() || bus.is_closed() {
            self.bus = None;
            return;
        }
        let Desk::Portal { session, signals } = &self.desk else {
            return;
        };
        let (session, signals) = (session.clone(), *signals);
        while let Some(signal) = bus.try_next_signal(signals) {
            let about = signal.decode_body::<(ObjectPath,)>();
            if !about.is_ok_and(|(path,)| path == session) {
                continue;
            }
            match signal.header.member.as_deref() {
                Some("SaveHint") => {
                    self.take(news);
                    self.write();
                    tell_portal(&bus, "SaveHintResponse", &(&session,));
                }
                Some("Quit") => (self.quit)(),
                _ => {}
            }
        }
    }
}

#[cfg(test)]
#[path = "restore_tests.rs"]
mod tests;
