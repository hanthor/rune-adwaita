//! D-Bus services as plain data.
//!
//! A thread keeps a copy of each [`Service`]'s objects and sends every change to the app, so that a
//! panel reads properties without waiting, and is drawn again whenever one changes. Calls go the
//! other way and answer later. In tests [`Bus::fake`] holds objects made by hand and writes down the
//! calls instead of making them.

#[cfg(test)]
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};

use adw::Event;
use adw::prelude::Handle;
use gio::glib::{self, Variant, prelude::*};

use crate::Tuna;

type Props = HashMap<String, Variant>;
type Interfaces = HashMap<String, Props>;

const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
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
}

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
const SERVICES: [Service; 3] = [NETWORK, BLUEZ, RFKILL];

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
    },
    #[cfg(test)]
    Fake(RefCell<Vec<Call>>),
}

/// The services' objects, as last heard, and the way to call them.
pub struct Bus {
    services: HashMap<&'static str, BTreeMap<String, Interfaces>>,
    link: Link,
}

/// Something a service said.
enum Change {
    /// All its objects; none when it stopped.
    All(BTreeMap<String, Interfaces>),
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
    /// Follows the services.
    pub fn system(handle: Handle<Tuna>) -> Self {
        let context = glib::MainContext::new();
        let (to, on) = (handle.clone(), context.clone());
        // Without the thread, every service looks stopped.
        let _ = std::thread::Builder::new()
            .name("bus".into())
            .spawn(move || {
                let _ = on.with_thread_default(|| {
                    let watched = SERVICES.map(|s| {
                        let bus = connection(s.side)?;
                        if s == BLUEZ
                            && let Err(e) = crate::agent::serve(&bus, &to)
                        {
                            eprintln!("tuna-settings: can't answer Bluetooth: {e}");
                        }
                        Some(follow(&bus, s, &to))
                    });
                    glib::MainLoop::new(Some(&on), false).run();
                    drop(watched);
                });
            });
        Self {
            services: HashMap::new(),
            link: Link::Live { handle, context },
        }
    }

    /// No services, for tests.
    #[cfg(test)]
    pub fn fake() -> Self {
        Self {
            services: HashMap::new(),
            link: Link::Fake(RefCell::default()),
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
            Link::Fake(calls) => calls.take(),
            Link::Live { .. } => Vec::new(),
        }
    }

    fn apply(&mut self, service: Service, change: Change) {
        let objects = self.services.entry(service.name).or_default();
        match change {
            Change::All(all) => *objects = all,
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
    #[cfg(test)]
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
            #[cfg(test)]
            Link::Fake(calls) => calls.borrow_mut().push(call),
            Link::Live { handle, context } => {
                let (handle, then) = (handle.clone(), Box::new(then) as Then);
                context.invoke(move || send(call, handle, then));
            }
        }
    }

    /// Answers what the Bluetooth agent was asked; none refuses.
    pub fn answer(&self, answer: Option<Option<Variant>>) {
        #[cfg_attr(not(test), expect(irrefutable_let_patterns))]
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
        TIMEOUT,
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
    let subscribe = |interface: &str, signal: &str| {
        let tell = tell.clone();
        bus.subscribe_to_signal(
            Some(service.name),
            Some(interface),
            Some(signal),
            None,
            None,
            gio::DBusSignalFlags::NONE,
            move |s| {
                if let Some(change) = read(s.object_path, s.signal_name, s.parameters) {
                    tell(change);
                }
            },
        )
    };
    let signals = [
        subscribe(MANAGER, "InterfacesAdded"),
        subscribe(MANAGER, "InterfacesRemoved"),
        subscribe(PROPERTIES, "PropertiesChanged"),
        subscribe(CONNECTION, "Updated"),
    ];
    let gone = tell.clone();
    let name = gio::bus_watch_name_on_connection(
        bus,
        service.name,
        gio::BusNameWatcherFlags::NONE,
        move |bus, _, _| {
            let tell = tell.clone();
            match service.objects {
                Objects::Managed(root) => {
                    ask(
                        &bus,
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
                Objects::One(path, interface) => {
                    let args = (interface,).to_variant();
                    ask(
                        &bus,
                        service,
                        path,
                        PROPERTIES,
                        "GetAll",
                        Some(&args),
                        move |props| {
                            if let Some((props,)) = props.get::<(Props,)>() {
                                let object = [(interface.to_owned(), props)].into();
                                tell(Change::All([(path.to_owned(), object)].into()));
                            }
                        },
                    );
                }
            }
        },
        move |_, _| gone(Change::All(BTreeMap::new())),
    );
    (signals, name)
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
