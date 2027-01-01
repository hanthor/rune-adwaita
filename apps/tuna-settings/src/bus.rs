//! D-Bus services as plain data.
//!
//! A thread keeps a copy of each [`Service`]'s objects and sends every change to the app, so that a
//! panel reads properties without waiting, and is drawn again whenever one changes. Calls go the
//! other way and answer later. In tests [`Bus::fake`] holds objects made by hand and writes down the
//! calls instead of making them.

#[cfg(test)]
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::sync::mpsc;

use crate::Tuna;
use adw::Event;
use adw::prelude::Handle;
use gio::glib::{self, Variant, prelude::*};

type Props = HashMap<String, Variant>;
type Interfaces = HashMap<String, Props>;

pub const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
const MANAGER: &str = "org.freedesktop.DBus.ObjectManager";
const TIMEOUT: i32 = 60_000;

/// A service whose objects are kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Service {
    pub name: &'static str,
    side: Side,
    objects: Objects,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    System,
    Session,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Objects {
    /// Listed by the `ObjectManager` at this path.
    Managed(&'static str),
    /// One object, with one interface.
    One(&'static str, &'static str),
    /// The same, of a service that stops while nobody needs it. What it said stays true.
    Idle(&'static str, &'static str),
    /// An object whose methods list others, each with the interface those have. Any signal of the
    /// service's own means that they may have changed.
    Listed(
        &'static str,
        &'static str,
        &'static [(&'static str, &'static str)],
    ),
    /// An object whose state is what this method answers, until any signal of its own. The answer
    /// is kept as the property [`ANSWER`].
    Asked(&'static str, &'static str, &'static str),
}

/// The property a method's answer is kept in.
pub const ANSWER: &str = "tuna.Answer";

pub const NETWORK: Service = Service {
    name: "org.freedesktop.NetworkManager",
    side: Side::System,
    objects: Objects::Managed("/org/freedesktop"),
};
pub const BLUEZ: Service = Service {
    name: "org.bluez",
    side: Side::System,
    objects: Objects::Managed("/"),
};
/// Airplane mode, from gnome-settings-daemon.
pub const RFKILL: Service = Service {
    name: "org.gnome.SettingsDaemon.Rfkill",
    side: Side::Session,
    objects: Objects::One(
        "/org/gnome/SettingsDaemon/Rfkill",
        "org.gnome.SettingsDaemon.Rfkill",
    ),
};
/// Screens, from the compositor.
pub const DISPLAYS: Service = Service {
    name: "org.gnome.Mutter.DisplayConfig",
    side: Side::Session,
    objects: Objects::Asked(
        "/org/gnome/Mutter/DisplayConfig",
        "org.gnome.Mutter.DisplayConfig",
        "GetCurrentState",
    ),
};
/// Night Light, from the compositor or gnome-settings-daemon.
pub const NIGHT_LIGHT: Service = Service {
    name: "org.gnome.SettingsDaemon.Color",
    side: Side::Session,
    objects: Objects::One(
        "/org/gnome/SettingsDaemon/Color",
        "org.gnome.SettingsDaemon.Color",
    ),
};
pub const UPOWER: Service = Service {
    name: "org.freedesktop.UPower",
    side: Side::System,
    objects: Objects::Listed(
        "/org/freedesktop/UPower",
        "org.freedesktop.UPower",
        &[("EnumerateDevices", "org.freedesktop.UPower.Device")],
    ),
};
pub const PROFILES: Service = Service {
    name: "org.freedesktop.UPower.PowerProfiles",
    side: Side::System,
    objects: Objects::One(
        "/org/freedesktop/UPower/PowerProfiles",
        "org.freedesktop.UPower.PowerProfiles",
    ),
};
pub const HOSTNAME: Service = Service {
    name: "org.freedesktop.hostname1",
    side: Side::System,
    objects: Objects::Idle("/org/freedesktop/hostname1", "org.freedesktop.hostname1"),
};
/// The shell.
pub const SHELL: Service = Service {
    name: "org.gnome.Shell",
    side: Side::Session,
    objects: Objects::Idle("/org/gnome/Shell", "org.gnome.Shell"),
};
pub const LOCALE: Service = Service {
    name: "org.freedesktop.locale1",
    side: Side::System,
    objects: Objects::Idle("/org/freedesktop/locale1", "org.freedesktop.locale1"),
};
pub const TIMEDATE: Service = Service {
    name: "org.freedesktop.timedate1",
    side: Side::System,
    objects: Objects::Idle("/org/freedesktop/timedate1", "org.freedesktop.timedate1"),
};
/// Whether this computer can sleep and turn off.
pub const LOGIN: Service = Service {
    name: "org.freedesktop.login1",
    side: Side::System,
    objects: Objects::One("/org/freedesktop/login1", "org.freedesktop.login1.Manager"),
};
/// Whether a screen can be dimmed.
pub const BRIGHTNESS: Service = Service {
    name: "org.gnome.Shell.Brightness",
    side: Side::Session,
    objects: Objects::One("/org/gnome/Shell/Brightness", "org.gnome.Shell.Brightness"),
};
/// The light sensor.
pub const SENSORS: Service = Service {
    name: "net.hadess.SensorProxy",
    side: Side::System,
    objects: Objects::One("/net/hadess/SensorProxy", "net.hadess.SensorProxy"),
};
pub const HOUSEKEEPING: Service = Service {
    name: "org.gnome.SettingsDaemon.Housekeeping",
    side: Side::Session,
    objects: Objects::One(
        "/org/gnome/SettingsDaemon/Housekeeping",
        "org.gnome.SettingsDaemon.Housekeeping",
    ),
};
pub const USB_PROTECTION: Service = Service {
    name: "org.gnome.SettingsDaemon.UsbProtection",
    side: Side::Session,
    objects: Objects::One(
        "/org/gnome/SettingsDaemon/UsbProtection",
        "org.gnome.SettingsDaemon.UsbProtection",
    ),
};
/// Collects reports of crashes.
pub const PROBLEMS: Service = Service {
    name: "org.freedesktop.problems.daemon",
    side: Side::System,
    objects: Objects::One("/org/freedesktop/problems", "org.freedesktop.problems"),
};
/// The screen reader.
pub const ORCA: Service = Service {
    name: "org.gnome.Orca1.Service",
    side: Side::Session,
    objects: Objects::One("/org/gnome/Orca1/Service", "org.gnome.Orca1.Service"),
};
/// What sandboxed apps may do.
pub const PERMISSIONS: Service = Service {
    name: "org.freedesktop.impl.portal.PermissionStore",
    side: Side::Session,
    objects: Objects::One(
        "/org/freedesktop/impl/portal/PermissionStore",
        "org.freedesktop.impl.portal.PermissionStore",
    ),
};
pub const ACCOUNTS: Service = Service {
    name: "org.freedesktop.Accounts",
    side: Side::System,
    objects: Objects::Listed(
        "/org/freedesktop/Accounts",
        "org.freedesktop.Accounts",
        &[("ListCachedUsers", "org.freedesktop.Accounts.User")],
    ),
};

/// Devices and profiles, from colord.
pub const COLORD: Service = Service {
    name: "org.freedesktop.ColorManager",
    side: Side::System,
    objects: Objects::Listed(
        "/org/freedesktop/ColorManager",
        "org.freedesktop.ColorManager",
        &[
            ("GetDevices", "org.freedesktop.ColorManager.Device"),
            ("GetProfiles", "org.freedesktop.ColorManager.Profile"),
        ],
    ),
};
pub const GOA: Service = Service {
    name: "org.gnome.OnlineAccounts",
    side: Side::Session,
    objects: Objects::Managed("/org/gnome/OnlineAccounts"),
};
/// Which services are shared on which networks, from gnome-settings-daemon.
pub const SHARING: Service = Service {
    name: "org.gnome.SettingsDaemon.Sharing",
    side: Side::Session,
    objects: Objects::One(
        "/org/gnome/SettingsDaemon/Sharing",
        "org.gnome.SettingsDaemon.Sharing",
    ),
};
/// Changes CUPS's printers, with the user's permission. It is only called.
pub const CUPS: Service = Service {
    name: "org.opensuse.CupsPkHelper.Mechanism",
    side: Side::System,
    objects: Objects::Idle("/", "org.opensuse.CupsPkHelper.Mechanism"),
};

pub const MODEMS: Service = Service {
    name: "org.freedesktop.ModemManager1",
    side: Side::System,
    objects: Objects::Managed("/org/freedesktop/ModemManager1"),
};
/// Thunderbolt.
pub const BOLT: Service = Service {
    name: "org.freedesktop.bolt",
    side: Side::System,
    objects: Objects::Listed(
        crate::hardware::BOLT_ROOT,
        crate::hardware::BOLT_MANAGER,
        &[("ListDevices", crate::hardware::BOLT_DEVICE)],
    ),
};
pub const FWUPD: Service = Service {
    name: "org.freedesktop.fwupd",
    side: Side::System,
    objects: Objects::Idle("/", crate::hardware::FIRMWARE),
};

const CONNECTION: &str = "org.freedesktop.NetworkManager.Settings.Connection";
/// Not a real interface: NetworkManager only tells what is in a saved connection when asked, so
/// the answer is kept here, as `section.key`.
pub const PROFILE: &str = "tuna.Profile";

/// A call to a service.
#[derive(Clone, Debug, PartialEq)]
pub struct Call {
    pub service: Service,
    pub path: String,
    pub interface: &'static str,
    pub method: &'static str,
    pub args: Option<Variant>,
}

impl Call {
    pub fn new(
        service: Service,
        path: impl Into<String>,
        interface: &'static str,
        method: &'static str,
    ) -> Self {
        Self {
            service,
            path: path.into(),
            interface,
            method,
            args: None,
        }
    }

    /// The arguments, as a tuple.
    pub fn args(mut self, args: impl ToVariant) -> Self {
        self.args = Some(args.to_variant());
        self
    }

    /// Sets a property.
    pub fn set(
        service: Service,
        path: impl Into<String>,
        interface: &str,
        property: &str,
        value: impl ToVariant,
    ) -> Self {
        Self::new(service, path, PROPERTIES, "Set").args((interface, property, value.to_variant()))
    }
}

/// What became of a call.
pub type Answer = Result<Variant, String>;
type Then = Box<dyn FnOnce(&mut Tuna, Answer, &mut Event<'_>) + Send>;

enum Link {
    Live {
        handle: Handle<Tuna>,
        context: glib::MainContext,
        commands: mpsc::Sender<Vec<String>>,
    },
    /// No services at all, for a program that only prints.
    Quiet,
    #[cfg(test)]
    Fake(RefCell<Vec<Call>>, RefCell<Vec<Vec<String>>>),
}

/// Runs commands one after another. Of those that wait and only differ in their last word, such
/// as a slider's values, the newest is enough.
fn run_all(commands: mpsc::Receiver<Vec<String>>) {
    while let Ok(first) = commands.recv() {
        let mut waiting = vec![first];
        for new in commands.try_iter() {
            let words = new.len().saturating_sub(1);
            let same = |old: &Vec<String>| old.len() == new.len() && old[..words] == new[..words];
            match waiting.last_mut() {
                Some(old) if new.len() > 3 && same(old) => *old = new,
                _ => waiting.push(new),
            }
        }
        for command in waiting {
            let run = std::process::Command::new(&command[0])
                .args(&command[1..])
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .status();
            match run {
                Ok(status) if status.success() => {}
                Ok(status) => eprintln!("tuna-settings: {command:?}: {status}"),
                Err(e) => eprintln!("tuna-settings: {command:?}: {e}"),
            }
        }
    }
}

/// The services' objects, as last heard, and the way to call them.
pub struct Bus {
    services: HashMap<&'static str, BTreeMap<String, Interfaces>>,
    /// The services being followed.
    followed: Vec<&'static str>,
    link: Link,
}

/// Something a service said.
enum Change {
    /// All its objects; none when it stopped.
    All(BTreeMap<String, Interfaces>),
    /// Which objects there still are.
    Only(Vec<String>),
    Added(String, Interfaces),
    Removed(String, Vec<String>),
    Properties(String, String, Props, Vec<String>),
    /// What is in a saved connection changed.
    Profile(String),
}

impl Change {
    /// The saved connections whose contents are now unknown.
    fn profiles(&self) -> Vec<&str> {
        let saved = |o: &Interfaces| o.contains_key(CONNECTION);
        match self {
            Self::All(all) => all
                .iter()
                .filter(|(_, o)| saved(o))
                .map(|(p, _)| p.as_str())
                .collect(),
            Self::Added(path, object) if saved(object) => vec![path],
            Self::Profile(path) => vec![path],
            _ => Vec::new(),
        }
    }
}

impl Bus {
    /// The system's services. None is followed yet.
    pub fn system(handle: Handle<Tuna>) -> Self {
        let context = glib::MainContext::new();
        let on = context.clone();
        // Without the thread, every service looks stopped.
        let _ = std::thread::Builder::new()
            .name("bus".into())
            .spawn(move || {
                let _ = on.with_thread_default(|| glib::MainLoop::new(Some(&on), false).run());
            });
        let (commands, waiting) = mpsc::channel();
        std::thread::spawn(move || run_all(waiting));
        Self {
            services: HashMap::new(),
            followed: Vec::new(),
            link: Link::Live {
                handle,
                context,
                commands,
            },
        }
    }

    /// Hears and does nothing.
    pub fn quiet() -> Self {
        Self {
            services: HashMap::new(),
            followed: Vec::new(),
            link: Link::Quiet,
        }
    }

    /// Keeps what these services say from now on.
    pub fn follow(&mut self, services: &[Service]) {
        for &service in services {
            if self.followed.contains(&service.name) {
                continue;
            }
            self.followed.push(service.name);
            if let Link::Live {
                handle, context, ..
            } = &self.link
            {
                let (handle, on) = (handle.clone(), context.clone());
                context.invoke(move || {
                    let _ = on.with_thread_default(|| {
                        let Some(bus) = connection(service.side) else {
                            return;
                        };
                        if service == BLUEZ
                            && let Err(e) = crate::agent::serve(&bus, &handle)
                        {
                            eprintln!("tuna-settings: can't answer Bluetooth: {e}");
                        }
                        // For as long as the app runs.
                        std::mem::forget(follow(&bus, service, &handle));
                    });
                });
            }
        }
    }

    /// No services, for tests.
    #[cfg(test)]
    pub fn fake() -> Self {
        Self {
            services: HashMap::new(),
            followed: Vec::new(),
            link: Link::Fake(RefCell::default(), RefCell::default()),
        }
    }

    /// Adds or replaces an interface of an object made by hand.
    #[cfg(test)]
    pub fn put<const N: usize>(
        &mut self,
        service: Service,
        path: &str,
        interface: &str,
        props: [(&str, Variant); N],
    ) {
        let props = props.map(|(k, v)| (k.to_owned(), v)).into();
        let one = [(interface.to_owned(), props)].into();
        self.apply(service, Change::Added(path.into(), one));
    }

    /// The calls made since the last time this was asked.
    #[cfg(test)]
    pub fn calls(&self) -> Vec<Call> {
        match &self.link {
            Link::Fake(calls, _) => calls.take(),
            _ => Vec::new(),
        }
    }

    fn apply(&mut self, service: Service, change: Change) {
        let objects = self.services.entry(service.name).or_default();
        match change {
            Change::All(all) => *objects = all,
            Change::Only(paths) => objects.retain(|path, _| paths.contains(path)),
            Change::Added(path, interfaces) => {
                objects.entry(path).or_default().extend(interfaces);
            }
            Change::Removed(path, interfaces) => {
                if let Some(object) = objects.get_mut(&path) {
                    object.retain(|name, _| !interfaces.contains(name));
                    if !object.contains_key(CONNECTION) {
                        object.remove(PROFILE);
                    }
                    if object.is_empty() {
                        objects.remove(&path);
                    }
                }
            }
            Change::Properties(path, interface, changed, dropped) => {
                // An object not announced yet arrives whole with `InterfacesAdded`.
                let Some(props) = objects.get_mut(&path).and_then(|o| o.get_mut(&interface)) else {
                    return;
                };
                props.retain(|name, _| !dropped.contains(name));
                props.extend(changed);
            }
            // The new contents are on their way.
            Change::Profile(_) => {}
        }
    }

    /// Whether the service runs.
    pub fn runs(&self, service: Service) -> bool {
        self.services
            .get(service.name)
            .is_some_and(|o| !o.is_empty())
    }

    /// The object at `path`, seen through one interface.
    pub fn object<'a>(
        &'a self,
        service: Service,
        path: &'a str,
        interface: &'static str,
    ) -> Option<Object<'a>> {
        let props = self.services.get(service.name)?.get(path)?.get(interface)?;
        Some(Object { path, props })
    }

    /// Every object that has `interface`, by path.
    pub fn objects(
        &self,
        service: Service,
        interface: &'static str,
    ) -> impl Iterator<Item = Object<'_>> {
        let all = self.services.get(service.name).into_iter().flatten();
        all.filter_map(move |(path, object)| {
            let props = object.get(interface)?;
            Some(Object { path, props })
        })
    }

    /// Makes a call and passes the answer to `then`.
    pub fn call(
        &self,
        call: Call,
        then: impl FnOnce(&mut Tuna, Answer, &mut Event<'_>) + Send + 'static,
    ) {
        match &self.link {
            Link::Quiet => {}
            #[cfg(test)]
            Link::Fake(calls, _) => calls.borrow_mut().push(call),
            Link::Live {
                handle, context, ..
            } => {
                let (handle, then) = (handle.clone(), Box::new(then) as Then);
                context.invoke(move || send(call, handle, then));
            }
        }
    }

    /// Reaches the app from other threads; none in tests.
    pub fn handle(&self) -> Option<Handle<Tuna>> {
        match &self.link {
            Link::Live { handle, .. } => Some(handle.clone()),
            Link::Quiet => None,
            #[cfg(test)]
            Link::Fake(..) => None,
        }
    }

    /// Runs a program, after those before it.
    pub fn run(&self, command: Vec<String>) {
        match &self.link {
            Link::Live { commands, .. } => {
                let _ = commands.send(command);
            }
            Link::Quiet => {}
            #[cfg(test)]
            Link::Fake(_, ran) => ran.borrow_mut().push(command),
        }
    }

    /// The programs run since the last time this was asked.
    #[cfg(test)]
    pub fn ran(&self) -> Vec<Vec<String>> {
        match &self.link {
            Link::Fake(_, ran) => ran.take(),
            _ => Vec::new(),
        }
    }

    /// Runs `job` on a thread of its own and passes its result to `then`. Tests skip it.
    pub fn background<T: Send + 'static>(
        &self,
        job: impl FnOnce() -> T + Send + 'static,
        then: impl FnOnce(&mut Tuna, T, &mut Event<'_>) + Send + 'static,
    ) {
        if let Link::Live { handle, .. } = &self.link {
            let handle = handle.clone();
            std::thread::spawn(move || {
                let done = job();
                handle.update(move |tuna, ev| then(tuna, done, ev));
            });
        }
    }

    /// Answers what the Bluetooth agent was asked; none refuses.
    pub fn answer(&self, answer: Option<Option<Variant>>) {
        if let Link::Live { context, .. } = &self.link {
            context.invoke(move || crate::agent::reply(answer));
        }
    }

    /// Makes a call and says `problem` if it fails.
    pub fn tell(&self, call: Call, problem: &'static str) {
        self.call(call, move |_, answer, ev| {
            if let Err(why) = answer {
                eprintln!("tuna-settings: {problem}: {why}");
                ev.toast(problem);
            }
        });
    }
}

/// An object, seen through one interface.
#[derive(Clone, Copy)]
pub struct Object<'a> {
    pub path: &'a str,
    props: &'a Props,
}

impl Object<'_> {
    /// A profile's settings, as NetworkManager wants them back.
    pub fn sections(&self) -> HashMap<String, HashMap<String, Variant>> {
        let mut all = Interfaces::new();
        for (name, value) in self.props {
            if let Some((section, key)) = name.split_once('.') {
                let section = all.entry(section.into()).or_default();
                section.insert(key.into(), value.clone());
            }
        }
        all
    }

    /// A property as it is.
    pub fn raw(&self, property: &str) -> Option<&Variant> {
        self.props.get(property)
    }

    /// A property, if it is there and of this type.
    pub fn get<T: glib::variant::FromVariant>(&self, property: &str) -> Option<T> {
        self.props.get(property)?.get()
    }

    pub fn bool(&self, property: &str) -> bool {
        self.get(property).unwrap_or(false)
    }

    pub fn uint(&self, property: &str) -> u32 {
        self.get(property).unwrap_or(0)
    }

    pub fn string(&self, property: &str) -> String {
        self.get(property).unwrap_or_default()
    }

    /// An object path; none for `/`, which services use for "nothing".
    pub fn link(&self, property: &str) -> Option<String> {
        let path: glib::variant::ObjectPath = self.get(property)?;
        (path.as_str() != "/").then(|| path.as_str().to_owned())
    }

    /// A list of object paths.
    pub fn links(&self, property: &str) -> Vec<String> {
        let paths: Vec<glib::variant::ObjectPath> = self.get(property).unwrap_or_default();
        paths.into_iter().map(|p| p.as_str().to_owned()).collect()
    }
}

/// An object path as an argument.
pub fn path(path: &str) -> glib::variant::ObjectPath {
    // The paths come from the services themselves; "/" stands for "nothing" in theirs, too.
    path.to_owned()
        .try_into()
        .unwrap_or_else(|_| String::from("/").try_into().expect("the root path"))
}

fn connection(side: Side) -> Option<gio::DBusConnection> {
    let (kind, name) = match side {
        Side::System => (gio::BusType::System, "system"),
        Side::Session => (gio::BusType::Session, "session"),
    };
    gio::bus_get_sync(kind, gio::Cancellable::NONE)
        .inspect_err(|e| eprintln!("tuna-settings: no {name} bus: {e}"))
        .ok()
}

fn send(call: Call, handle: Handle<Tuna>, then: Then) {
    let answer = move |answer: Answer| handle.update(move |tuna, ev| then(tuna, answer, ev));
    let Some(bus) = connection(call.service.side) else {
        return answer(Err("no message bus".into()));
    };
    bus.call(
        Some(call.service.name),
        &call.path,
        call.interface,
        call.method,
        call.args.as_ref(),
        None,
        gio::DBusCallFlags::ALLOW_INTERACTIVE_AUTHORIZATION,
        // A modem looks for networks for minutes.
        if call.method == "Scan" {
            5 * TIMEOUT
        } else {
            TIMEOUT
        },
        gio::Cancellable::NONE,
        move |result| answer(result.map_err(|e| e.message().to_owned())),
    );
}

/// Asks a service something on the bus thread.
fn ask(
    bus: &gio::DBusConnection,
    service: Service,
    path: &str,
    interface: &str,
    method: &str,
    args: Option<&Variant>,
    then: impl FnOnce(Variant) + 'static,
) {
    let what = format!("{path} {method}");
    bus.call(
        Some(service.name),
        path,
        interface,
        method,
        args,
        None,
        gio::DBusCallFlags::NONE,
        TIMEOUT,
        gio::Cancellable::NONE,
        move |result| match result {
            Ok(answer) => then(answer),
            Err(e) => eprintln!("tuna-settings: {what}: {e}"),
        },
    );
}

/// Keeps the app's copy of `service` up to date for as long as the result lives.
fn follow(
    bus: &gio::DBusConnection,
    service: Service,
    handle: &Handle<Tuna>,
) -> impl Sized + use<> {
    let handle = handle.clone();
    let connection = bus.clone();
    let tell = move |change: Change| {
        for path in change.profiles() {
            read_profile(&connection, service, path, &handle);
        }
        handle.update(move |tuna, _| {
            let started = matches!(change, Change::All(_));
            tuna.bus.apply(service, change);
            if started {
                tuna.enter();
            }
        });
    };
    let fetch = {
        let tell = tell.clone();
        move |bus: &gio::DBusConnection| fetch(bus, service, &tell)
    };
    let subscribe = |interface: Option<&str>, signal: Option<&str>, f: Box<Heard>| {
        let flags = gio::DBusSignalFlags::NONE;
        bus.subscribe_to_signal(
            Some(service.name),
            interface,
            signal,
            None,
            None,
            flags,
            move |s| {
                f(s.object_path, s.interface_name, s.signal_name, s.parameters);
            },
        )
    };
    let known = |interface, signal| {
        let tell = tell.clone();
        let heard = move |path: &str, _: &str, signal: &str, args: &Variant| {
            if let Some(change) = read(path, signal, args) {
                tell(change);
            }
        };
        subscribe(Some(interface), Some(signal), Box::new(heard))
    };
    let mut signals = vec![known(PROPERTIES, "PropertiesChanged")];
    match service.objects {
        Objects::Managed(_) => signals.extend([
            known(MANAGER, "InterfacesAdded"),
            known(MANAGER, "InterfacesRemoved"),
            known(CONNECTION, "Updated"),
        ]),
        Objects::Listed(..) | Objects::Asked(..) => {
            let (bus, fetch) = (bus.clone(), fetch.clone());
            let heard = move |_: &str, interface: &str, _: &str, _: &Variant| {
                if interface != PROPERTIES {
                    fetch(&bus);
                }
            };
            signals.push(subscribe(None, None, Box::new(heard)));
        }
        Objects::One(..) | Objects::Idle(..) => {}
    }
    let idles = matches!(service.objects, Objects::Idle(..));
    let name = gio::bus_watch_name_on_connection(
        bus,
        service.name,
        gio::BusNameWatcherFlags::AUTO_START,
        move |bus, _, _| fetch(&bus),
        move |_, _| {
            if !idles {
                tell(Change::All(BTreeMap::new()));
            }
        },
    );
    (signals, name)
}

type Heard = dyn Fn(&str, &str, &str, &Variant);

/// Asks for all of a service's objects.
fn fetch(bus: &gio::DBusConnection, service: Service, tell: &(impl Fn(Change) + Clone + 'static)) {
    let tell = tell.clone();
    let one = |path: &str, interface: &'static str, then: Box<dyn FnOnce(Props)>| {
        let args = (interface,).to_variant();
        ask(
            bus,
            service,
            path,
            PROPERTIES,
            "GetAll",
            Some(&args),
            move |props| {
                if let Some((props,)) = props.get::<(Props,)>() {
                    then(props);
                }
            },
        );
    };
    match service.objects {
        Objects::Managed(root) => {
            ask(
                bus,
                service,
                root,
                MANAGER,
                "GetManagedObjects",
                None,
                move |all| {
                    if let Some(all) = all.try_child_value(0) {
                        tell(Change::All(objects(&all)));
                    }
                },
            );
        }
        Objects::One(path, interface) | Objects::Idle(path, interface) => {
            let then = move |props| {
                let object = [(interface.to_owned(), props)].into();
                tell(Change::All([(path.to_owned(), object)].into()));
            };
            one(path, interface, Box::new(then));
        }
        Objects::Asked(path, interface, method) => {
            ask(bus, service, path, interface, method, None, move |answer| {
                let props = [(ANSWER.to_owned(), answer)].into();
                let object = [(interface.to_owned(), props)].into();
                tell(Change::All([(path.to_owned(), object)].into()));
            });
        }
        Objects::Listed(root, interface, lists) => {
            let add = |path: String, interface: &'static str| {
                let tell = tell.clone();
                Box::new(move |props| {
                    tell(Change::Added(path, [(interface.to_owned(), props)].into()));
                })
            };
            one(root, interface, add(root.into(), interface));
            let all = std::rc::Rc::new(std::cell::RefCell::new((
                lists.len(),
                vec![root.to_owned()],
            )));
            for &(method, item) in lists {
                let (on, tell, all) = (bus.clone(), tell.clone(), all.clone());
                ask(bus, service, root, interface, method, None, move |answer| {
                    let paths: Option<(Vec<glib::variant::ObjectPath>,)> = answer.get();
                    for path in paths.into_iter().flat_map(|p| p.0) {
                        let (at, tell) = (path.as_str().to_owned(), tell.clone());
                        all.borrow_mut().1.push(at.clone());
                        let args = (item,).to_variant();
                        ask(
                            &on,
                            service,
                            path.as_str(),
                            PROPERTIES,
                            "GetAll",
                            Some(&args),
                            move |props| {
                                if let Some((props,)) = props.get::<(Props,)>() {
                                    tell(Change::Added(at, [(item.to_owned(), props)].into()));
                                }
                            },
                        );
                    }
                    let mut all = all.borrow_mut();
                    all.0 -= 1;
                    if all.0 == 0 {
                        tell(Change::Only(std::mem::take(&mut all.1)));
                    }
                });
            }
        }
    }
}

/// Fetches what is in a saved connection.
fn read_profile(bus: &gio::DBusConnection, service: Service, path: &str, to: &Handle<Tuna>) {
    let (handle, of) = (to.clone(), path.to_owned());
    ask(
        bus,
        service,
        path,
        CONNECTION,
        "GetSettings",
        None,
        move |settings| {
            let Some((sections,)) = settings.get::<(Interfaces,)>() else {
                return;
            };
            let props = flatten(sections);
            let change = Change::Added(of, [(PROFILE.to_owned(), props)].into());
            handle.update(move |tuna, _| tuna.bus.apply(service, change));
        },
    );
}

fn flatten(sections: Interfaces) -> Props {
    sections
        .into_iter()
        .flat_map(|(section, keys)| {
            keys.into_iter()
                .map(move |(key, value)| (format!("{section}.{key}"), value))
        })
        .collect()
}

fn objects(all: &Variant) -> BTreeMap<String, Interfaces> {
    all.iter()
        .filter_map(|entry| {
            let path = entry.child_value(0).str()?.to_owned();
            Some((path, entry.child_value(1).get()?))
        })
        .collect()
}

fn read(path: &str, signal: &str, args: &Variant) -> Option<Change> {
    match signal {
        "InterfacesAdded" => Some(Change::Added(
            args.try_child_value(0)?.str()?.to_owned(),
            args.try_child_value(1)?.get()?,
        )),
        "InterfacesRemoved" => Some(Change::Removed(
            args.try_child_value(0)?.str()?.to_owned(),
            args.try_child_value(1)?.get()?,
        )),
        "PropertiesChanged" => {
            let (interface, changed, dropped) = args.get()?;
            Some(Change::Properties(path.into(), interface, changed, dropped))
        }
        "Updated" => Some(Change::Profile(path.into())),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEVICE: &str = "org.bluez.Device1";

    #[test]
    fn follows_changes() {
        let mut bus = Bus::fake();
        assert!(!bus.runs(BLUEZ));
        bus.put(
            BLUEZ,
            "/a",
            DEVICE,
            [("Alias", "Keys".to_variant()), ("RSSI", 3i16.to_variant())],
        );
        let changed = (
            "org.bluez.Device1",
            HashMap::from([("Alias", "Mouse".to_variant())]),
            vec!["RSSI"],
        );
        let change = read("/a", "PropertiesChanged", &changed.to_variant());
        bus.apply(BLUEZ, change.expect("a valid signal"));
        let device = bus.object(BLUEZ, "/a", DEVICE).expect("the device");
        assert_eq!(device.string("Alias"), "Mouse");
        assert_eq!(device.get::<i16>("RSSI"), None);

        let gone = (path("/a"), vec![DEVICE]).to_variant();
        bus.apply(
            BLUEZ,
            read("/", "InterfacesRemoved", &gone).expect("a valid signal"),
        );
        assert_eq!(bus.objects(BLUEZ, DEVICE).count(), 0);
        assert!(!bus.runs(BLUEZ));
    }

    #[test]
    fn odd_signals_are_ignored() {
        assert!(read("/", "InterfacesAdded", &(1u32,).to_variant()).is_none());
        assert!(read("/", "PropertiesChanged", &("a",).to_variant()).is_none());
        assert_eq!(path("not a path").as_str(), "/");
    }
}
