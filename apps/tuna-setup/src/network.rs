//! The Wi-Fi page, on NetworkManager, and the notice that the computer is offline.
//!
//! GNOME Shell's network agent asks for Wi-Fi passwords in GNOME Initial Setup's session. Tuna's
//! has no such agent, so this page asks for them and hands them over with the connection.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use adw::Event;
use adw::ui::{Signal, Ui};
use gio::glib::variant::ObjectPath;
use gio::glib::{self, Variant, prelude::*};

use crate::dbus::{self, Call, Side};
use crate::i18n::{tr, trc, trf};
use crate::{Setup, Step};

const MANAGER: &str = "org.freedesktop.NetworkManager";
const ROOT: &str = "/org/freedesktop/NetworkManager";
const DEVICE: &str = "org.freedesktop.NetworkManager.Device";
const WIRELESS: &str = "org.freedesktop.NetworkManager.Device.Wireless";
const WIRED: &str = "org.freedesktop.NetworkManager.Device.Wired";
const POINT: &str = "org.freedesktop.NetworkManager.AccessPoint";
const SETTINGS: &str = "org.freedesktop.NetworkManager.Settings";
const SAVED: &str = "org.freedesktop.NetworkManager.Settings.Connection";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";

const REFRESH: Duration = Duration::from_secs(10);
/// The list changes at most this often.
const PAUSE: Duration = Duration::from_secs(1);

const WIFI: u32 = 2;
/// Ethernet, Wi-Fi, Bluetooth, mobile and ADSL: what can lead out of the computer.
const LINKS: [u32; 5] = [1, WIFI, 5, 8, 12];
const UNMANAGED: u32 = 10;
const ACTIVATED: u32 = 100;
const FAILED: u32 = 120;

type Sections = HashMap<String, HashMap<String, Variant>>;
type Objects = HashMap<ObjectPath, Sections>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Security {
    #[default]
    Open,
    /// Encrypted without a password.
    Enhanced,
    Wep,
    Wpa,
    Wpa3,
    Enterprise,
}

/// The kinds a hidden network can have, in the order of the drop-down, as libnma names them.
const KINDS: [(Security, &str); 6] = [
    (Security::Open, "None"),
    (Security::Enhanced, "Enhanced Open"),
    (Security::Wep, "WEP"),
    (Security::Wpa, "WPA & WPA2 Personal"),
    (Security::Wpa3, "WPA3 Personal"),
    (Security::Enterprise, "WPA & WPA2 Enterprise"),
];

impl Security {
    fn of(flags: u32, keys: u32) -> Self {
        match keys {
            k if k & 0x200 != 0 => Self::Enterprise,
            k if k & 0x100 != 0 => Self::Wpa,
            k if k & 0x400 != 0 => Self::Wpa3,
            k if k & 0x1800 != 0 => Self::Enhanced,
            _ if flags & 1 != 0 => Self::Wep,
            _ => Self::Open,
        }
    }

    fn needs_password(self) -> bool {
        !matches!(self, Self::Open | Self::Enhanced)
    }
}

/// An access point.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Point {
    path: String,
    ssid: Vec<u8>,
    strength: u8,
    security: Security,
    locked: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Device {
    path: String,
    state: u32,
    /// The network in use or being joined.
    active: Option<Vec<u8>>,
    points: Vec<Point>,
}

impl Device {
    fn activated(&self) -> bool {
        self.state == ACTIVATED
    }

    fn activating(&self) -> bool {
        (40..ACTIVATED).contains(&self.state)
    }
}

/// What NetworkManager says at one moment.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Look {
    /// The first Wi-Fi device it manages.
    device: Option<Device>,
    enabled: bool,
    /// The switch on the computer itself, which no program can turn.
    hardware_enabled: bool,
    online: bool,
}

#[derive(Debug, PartialEq)]
pub enum Change {
    /// A device gave up connecting, with NetworkManager's reason.
    Failed {
        device: String,
        reason: u32,
    },
    Other,
}

/// A network to join.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Target {
    ssid: Vec<u8>,
    /// None for a hidden network.
    point: Option<String>,
    security: Security,
}

impl Target {
    fn name(&self) -> String {
        String::from_utf8_lossy(&self.ssid).into_owned()
    }
}

/// What was typed. It has no `Debug`, so that it can't end up in a log.
#[derive(Clone, Default, PartialEq)]
pub struct Secrets {
    user: String,
    password: String,
    domain: String,
}

#[derive(Clone)]
pub struct Plan {
    device: String,
    target: Target,
    /// The saved connection to use.
    saved: Option<String>,
    secrets: Option<Secrets>,
}

impl Plan {
    /// The connection to save. NetworkManager fills in the rest from the access point.
    fn sections(&self) -> Sections {
        let text = |s: &str| s.to_variant();
        let own = |list: Vec<(&str, Variant)>| -> HashMap<String, Variant> {
            list.into_iter().map(|(k, v)| (k.into(), v)).collect()
        };
        let mut all = Sections::new();
        if self.target.point.is_none() {
            let wifi = vec![
                ("ssid", self.target.ssid.to_variant()),
                ("hidden", true.to_variant()),
            ];
            let base = vec![
                ("id", text(&self.target.name())),
                ("type", text("802-11-wireless")),
            ];
            all.insert("802-11-wireless".into(), own(wifi));
            all.insert("connection".into(), own(base));
        }
        let typed = self.secrets.clone().unwrap_or_default();
        let password = text(&typed.password);
        let keys = match self.target.security {
            Security::Open => return all,
            Security::Enhanced => vec![("key-mgmt", text("owe"))],
            Security::Wep => vec![("key-mgmt", text("none")), ("wep-key0", password)],
            Security::Wpa => vec![("key-mgmt", text("wpa-psk")), ("psk", password)],
            Security::Wpa3 => vec![("key-mgmt", text("sae")), ("psk", password)],
            Security::Enterprise => {
                let mut keys = vec![
                    ("eap", vec!["peap"].to_variant()),
                    ("phase2-auth", text("mschapv2")),
                    ("identity", text(&typed.user)),
                    ("password", password),
                ];
                if !typed.domain.is_empty() {
                    keys.push(("domain-suffix-match", text(&typed.domain)));
                    keys.push(("system-ca-certs", true.to_variant()));
                }
                all.insert("802-1x".into(), own(keys));
                vec![("key-mgmt", text("wpa-eap"))]
            }
        };
        all.insert("802-11-wireless-security".into(), own(keys));
        all
    }
}

pub trait Backend: Send + Sync {
    /// None without NetworkManager.
    fn look(&self) -> Option<Look>;
    /// Tells of changes from now on, where it can.
    fn watch(&self) -> Option<Receiver<Change>>;
    fn scan(&self, device: &str);
    fn enable(&self, on: bool) -> Result<(), String>;
    /// The saved connection for a network.
    fn saved(&self, ssid: &[u8]) -> Option<String>;
    /// Starts connecting. Returns the connection it saved, when that is a new one.
    fn connect(&self, plan: &Plan) -> Result<Option<String>, String>;
    fn forget(&self, saved: &str) -> Result<(), String>;
}

struct System;

pub fn system() -> Arc<dyn Backend> {
    Arc::new(System)
}

fn object_path(path: &str) -> Result<ObjectPath, String> {
    ObjectPath::try_from(path).map_err(|e| e.to_string())
}

fn ask(
    path: &str,
    interface: &str,
    method: &str,
    args: Option<&Variant>,
) -> Result<Variant, String> {
    let call = Call {
        side: Side::System,
        name: MANAGER,
        path,
        interface,
        method,
    };
    dbus::call(&call, args)
}

fn settings_of(saved: &str) -> Option<Sections> {
    let answer = ask(saved, SAVED, "GetSettings", None).ok()?;
    answer.try_child_value(0)?.get()
}

fn value<T: glib::variant::FromVariant>(
    interfaces: &Sections,
    interface: &str,
    name: &str,
) -> Option<T> {
    interfaces.get(interface)?.get(name)?.get()
}

/// A name without the NUL some access points end it with, or None when it is hidden.
fn clean_ssid(mut ssid: Vec<u8>) -> Option<Vec<u8>> {
    if ssid.last() == Some(&0) {
        ssid.pop();
    }
    ssid.iter().any(|b| *b != 0).then_some(ssid)
}

fn read_point(objects: &Objects, path: &ObjectPath) -> Option<Point> {
    let point = objects.get(path)?;
    let number = |name| value::<u32>(point, POINT, name).unwrap_or(0);
    let (flags, keys) = (number("Flags"), number("WpaFlags") | number("RsnFlags"));
    Some(Point {
        path: path.as_str().to_owned(),
        ssid: clean_ssid(value(point, POINT, "Ssid")?)?,
        strength: value(point, POINT, "Strength").unwrap_or(0),
        security: Security::of(flags, keys),
        locked: flags & 1 != 0 || keys != 0,
    })
}

fn read(objects: &Objects) -> Option<Look> {
    let manager = objects.iter().find(|(path, _)| path.as_str() == ROOT)?.1;
    let flag = |name| value::<bool>(manager, MANAGER, name).unwrap_or(true);
    let devices: Vec<ObjectPath> = value(manager, MANAGER, "Devices").unwrap_or_default();
    let mut look = Look {
        enabled: flag("WirelessEnabled"),
        hardware_enabled: flag("WirelessHardwareEnabled"),
        ..Look::default()
    };
    for path in devices {
        let Some(device) = objects.get(&path) else {
            continue;
        };
        let number = |name| value::<u32>(device, DEVICE, name).unwrap_or(0);
        let (kind, state) = (number("DeviceType"), number("State"));
        if LINKS.contains(&kind) {
            // Something else may have connected a cable that NetworkManager leaves alone.
            let elsewhere = state == UNMANAGED && value(device, WIRED, "Carrier").unwrap_or(false);
            look.online |= state == ACTIVATED || elsewhere;
        }
        let managed = value(device, DEVICE, "Managed").unwrap_or(true);
        if kind != WIFI || !managed || look.device.is_some() {
            continue;
        }
        let points: Vec<ObjectPath> = value(device, WIRELESS, "AccessPoints").unwrap_or_default();
        let active: Option<ObjectPath> = value(device, WIRELESS, "ActiveAccessPoint");
        look.device = Some(Device {
            path: path.as_str().to_owned(),
            state,
            active: active.and_then(|p| read_point(objects, &p)).map(|p| p.ssid),
            points: points
                .iter()
                .filter_map(|p| read_point(objects, p))
                .collect(),
        });
    }
    Some(look)
}

fn read_change(path: &str, interface: &str, signal: &str, args: &Variant) -> Change {
    if (interface, signal) == (DEVICE, "StateChanged")
        && let Some((FAILED, _, reason)) = args.get::<(u32, u32, u32)>()
    {
        return Change::Failed {
            device: path.to_owned(),
            reason,
        };
    }
    Change::Other
}

impl Backend for System {
    fn look(&self) -> Option<Look> {
        // Asking would start it where it is installed but not in use.
        if !dbus::has_owner(Side::System, MANAGER) {
            return None;
        }
        let answer = ask(
            "/org/freedesktop",
            "org.freedesktop.DBus.ObjectManager",
            "GetManagedObjects",
            None,
        )
        .map_err(|e| eprintln!("Couldn’t ask NetworkManager for its devices: {e}"))
        .ok()?;
        read(&answer.try_child_value(0)?.get()?)
    }

    fn watch(&self) -> Option<Receiver<Change>> {
        let (tell, changes) = mpsc::channel();
        std::thread::spawn(move || {
            let context = glib::MainContext::new();
            let followed = context.with_thread_default(|| {
                let bus = gio::bus_get_sync(gio::BusType::System, gio::Cancellable::NONE)?;
                let _signals = bus.subscribe_to_signal(
                    Some(MANAGER),
                    None,
                    None,
                    None,
                    None,
                    gio::DBusSignalFlags::NONE,
                    move |s| {
                        let change = read_change(
                            s.object_path,
                            s.interface_name,
                            s.signal_name,
                            s.parameters,
                        );
                        let _ = tell.send(change);
                    },
                );
                glib::MainLoop::new(Some(&context), false).run();
                Ok::<_, glib::Error>(())
            });
            if let Ok(Err(e)) = followed {
                eprintln!("Couldn’t follow NetworkManager: {}", e.message());
            }
        });
        Some(changes)
    }

    fn scan(&self, device: &str) {
        let options = (HashMap::<String, Variant>::new(),).to_variant();
        // It refuses when it scanned a moment ago, which is just as good.
        let _ = ask(device, WIRELESS, "RequestScan", Some(&options));
    }

    fn enable(&self, on: bool) -> Result<(), String> {
        let args = (MANAGER, "WirelessEnabled", on.to_variant()).to_variant();
        ask(ROOT, PROPERTIES, "Set", Some(&args)).map(|_| ())
    }

    fn saved(&self, ssid: &[u8]) -> Option<String> {
        let all: Vec<ObjectPath> = dbus::property(
            Side::System,
            MANAGER,
            "/org/freedesktop/NetworkManager/Settings",
            SETTINGS,
            "Connections",
        )?;
        let fits = |path: &&ObjectPath| {
            let Some(settings) = settings_of(path.as_str()) else {
                return false;
            };
            let own = value(&settings, "802-11-wireless", "ssid").and_then(clean_ssid);
            let mode: Option<String> = value(&settings, "802-11-wireless", "mode");
            own.as_deref() == Some(ssid) && mode.as_deref() != Some("ap")
        };
        all.iter().find(fits).map(|p| p.as_str().to_owned())
    }

    fn connect(&self, plan: &Plan) -> Result<Option<String>, String> {
        let device = object_path(&plan.device)?;
        let point = object_path(plan.target.point.as_deref().unwrap_or("/"))?;
        let Some(saved) = &plan.saved else {
            let args = (plan.sections(), device, point).to_variant();
            let answer = ask(ROOT, MANAGER, "AddAndActivateConnection", Some(&args))?;
            let (saved, _) = answer
                .get::<(ObjectPath, ObjectPath)>()
                .ok_or("an odd answer")?;
            return Ok(Some(saved.as_str().to_owned()));
        };
        if plan.secrets.is_some() {
            let mut settings = settings_of(saved).ok_or("the connection is gone")?;
            for section in ["802-11-wireless-security", "802-1x"] {
                settings.remove(section);
                if let Some(new) = plan.sections().remove(section) {
                    settings.insert(section.into(), new);
                }
            }
            ask(saved, SAVED, "Update", Some(&(settings,).to_variant()))?;
        }
        let args = (object_path(saved)?, device, point).to_variant();
        ask(ROOT, MANAGER, "ActivateConnection", Some(&args)).map(|_| None)
    }

    fn forget(&self, saved: &str) -> Result<(), String> {
        ask(saved, SAVED, "Delete", None).map(|_| ())
    }
}

/// A connection being made.
struct Attempt {
    device: String,
    target: Target,
    saved: Option<String>,
    /// The connection saved for it.
    created: Option<String>,
    typed: bool,
    /// NetworkManager has answered.
    started: bool,
    /// It failed before the answer got here.
    failed: Option<u32>,
}

/// What the dialog asks about.
struct Join {
    hidden: bool,
    target: Target,
    saved: Option<String>,
}

#[derive(Default)]
pub struct State {
    look: Option<Look>,
    ever_shown: bool,
    /// The networks in the list, in its order.
    listed: Vec<Point>,
    rows: usize,
    join: Option<Join>,
    attempt: Option<Attempt>,
}

impl State {
    fn device(&self) -> Option<&Device> {
        self.look.as_ref()?.device.as_ref()
    }
}

const LIST: &str = "network/network_list";
const LABEL: &str = "network/no_network_label";
const SPINNER: &str = "network/no_network_spinner";
const TURN_ON_LABEL: &str = "network/turn_on_label";
const TURN_ON_SWITCH: &str = "network/turn_on_switch";
const DIALOG: &str = "network_dialog";
const FAILED_DIALOG: &str = "network_failed";
const OFFLINE: &str = "offline_notice";

pub fn wire(ui: &mut Ui) {
    ui.connect(TURN_ON_SWITCH, "notify::active", "network_enable");
}

/// Follows NetworkManager from before the first page on. The page shows only when there is a
/// Wi-Fi device that isn't connected.
pub fn probe(app: &mut Setup, ev: &mut Event<'_>) {
    app.network.ever_shown = std::env::var_os("GIS_ALWAYS_SHOW_NETWORK_PAGE").is_some();
    refresh(app, ev);
    let Some(handle) = app.handle() else {
        return;
    };
    let backend = app.services.network.clone();
    std::thread::spawn(move || {
        let changes = backend.watch();
        let mut before = None;
        loop {
            let mut wait = REFRESH;
            let mut until = Instant::now() + wait;
            loop {
                let change = match &changes {
                    Some(changes) => changes.recv_timeout(wait),
                    None => Err(RecvTimeoutError::Disconnected),
                };
                match change {
                    Ok(Change::Failed { device, reason }) => {
                        handle.update(move |s, ev| {
                            failed(s, &device, reason, ev);
                            s.refresh();
                        });
                    }
                    Ok(Change::Other) => {}
                    Err(RecvTimeoutError::Timeout) => break,
                    Err(RecvTimeoutError::Disconnected) => {
                        std::thread::sleep(wait);
                        break;
                    }
                }
                until = until.min(Instant::now() + PAUSE);
                wait = until.saturating_duration_since(Instant::now());
            }
            let look = backend.look();
            if before.as_ref() == Some(&look) {
                continue;
            }
            before = Some(look.clone());
            handle.update(move |s, _| {
                show(s, look);
                s.refresh();
            });
        }
    });
}

fn refresh(app: &mut Setup, ev: &mut Event<'_>) {
    let backend = app.services.network.clone();
    app.background(ev, move || backend.look(), |s, look, _| show(s, look));
}

pub fn shows(app: &Setup) -> bool {
    app.network.ever_shown || app.network.device().is_some_and(|d| !d.activated())
}

pub fn enter(app: &mut Setup, ev: &mut Event<'_>) {
    app.network.ever_shown = true;
    render(app);
    let backend = app.services.network.clone();
    let device = app.network.device().map(|d| d.path.clone());
    app.background(
        ev,
        move || {
            if let Some(device) = device {
                backend.scan(&device);
            }
        },
        |_, (), _| {},
    );
}

pub fn complete(app: &Setup) -> bool {
    app.network.device().is_some_and(Device::activated)
}

/// Whether NetworkManager runs and has no connection.
pub fn offline(app: &Setup) -> bool {
    app.network.look.as_ref().is_some_and(|l| !l.online)
}

/// Says so on the pages that need the network while there is none.
pub fn show_offline(app: &mut Setup) {
    let text = match app.step() {
        Step::Accounts => "You’re offline. Connect to a network to add accounts.",
        Step::Assistant => "You’re offline. Connect to a network to sign in to an assistant.",
        _ => "",
    };
    let shown = !text.is_empty() && offline(app);
    if shown {
        app.ui.set(OFFLINE, "title", tr(text));
    }
    app.ui.set(OFFLINE, "revealed", shown);
}

/// The strongest access point of each network, strongest first after the one in use.
fn networks(device: &Device) -> Vec<Point> {
    let mut all: Vec<Point> = Vec::new();
    for point in &device.points {
        match all.iter_mut().find(|p| p.ssid == point.ssid) {
            Some(known) if point.strength > known.strength => *known = point.clone(),
            Some(_) => {}
            None => all.push(point.clone()),
        }
    }
    let busy = device.activated() || device.activating();
    let in_use = |p: &Point| busy && device.active.as_ref() == Some(&p.ssid);
    all.sort_by_key(|p| (!in_use(p), u8::MAX - p.strength));
    all
}

fn strength_icon(strength: u8) -> &'static str {
    match strength {
        0..20 => "network-wireless-signal-none-symbolic",
        20..40 => "network-wireless-signal-weak-symbolic",
        40..50 => "network-wireless-signal-ok-symbolic",
        50..80 => "network-wireless-signal-good-symbolic",
        _ => "network-wireless-signal-excellent-symbolic",
    }
}

fn show(app: &mut Setup, look: Option<Look>) {
    app.network.look = look;
    if let (Some(device), Some(attempt)) = (app.network.device(), &app.network.attempt)
        && attempt.started
        && device.activated()
        && device.active.as_ref() == Some(&attempt.target.ssid)
    {
        app.network.attempt = None;
    }
    render(app);
}

fn render(app: &mut Setup) {
    let look = app.network.look.clone().unwrap_or_default();
    let device = look.device.unwrap_or_default();
    let has_device = !device.path.is_empty();
    let listed = networks(&device);
    let empty = listed.is_empty();
    let disabled = has_device && !(look.enabled && look.hardware_enabled);
    let label = match (has_device, disabled) {
        (false, _) => "No wireless available",
        (_, true) => "Wireless networking is disabled",
        _ => "Checking for available wireless networks",
    };
    let can_enable = empty && disabled && look.hardware_enabled;
    let ui = &mut app.ui;
    ui.set(LABEL, "label", tr(label));
    ui.set(LABEL, "visible", empty);
    ui.set(SPINNER, "visible", empty && has_device && !disabled);
    ui.set(TURN_ON_LABEL, "visible", can_enable);
    ui.set(TURN_ON_SWITCH, "visible", can_enable);
    ui.set(TURN_ON_SWITCH, "active", look.enabled);
    ui.set(LIST, "visible", !empty);

    // The last row is for hidden networks.
    let rows = if empty { 0 } else { listed.len() + 1 };
    for index in app.network.rows..rows {
        ui.append(LIST, "NetworkRow", &format!("network_{index}"));
    }
    for index in rows..app.network.rows {
        ui.remove(&format!("network_{index}"));
    }
    app.network.rows = rows;
    for index in 0..rows {
        let row = format!("network_{index}");
        let point = listed.get(index);
        let in_use = point.is_some_and(|p| device.active.as_ref() == Some(&p.ssid));
        let name = match point {
            // The row reads its title as markup.
            Some(p) => glib::markup_escape_text(&String::from_utf8_lossy(&p.ssid)).to_string(),
            None => trc("Wireless access point", "Other…"),
        };
        ui.set(&row, "name", name);
        ui.set(&row, "connected", in_use && device.activated());
        ui.set(&row, "connecting", in_use && device.activating());
        ui.set(&row, "found", point.is_some());
        // An opacity, so that the signal icons line up.
        let locked = point.is_some_and(|p| p.locked);
        ui.set(&row, "locked", if locked { 1.0 } else { 0.0 });
        let icon = point.map_or("", |p| strength_icon(p.strength));
        ui.set(&row, "strength", icon);
    }
    app.network.listed = listed;
}

fn choose(app: &mut Setup, index: usize, ev: &mut Event<'_>) {
    let Some(device) = app.network.device() else {
        return;
    };
    let Some(point) = app.network.listed.get(index) else {
        let target = Target::default();
        return open_dialog(app, true, target, None, None);
    };
    let connected = device.activated() && device.active.as_ref() == Some(&point.ssid);
    if connected || app.network.attempt.as_ref().is_some_and(|a| !a.started) {
        return;
    }
    let target = Target {
        ssid: point.ssid.clone(),
        point: Some(point.path.clone()),
        security: point.security,
    };
    let backend = app.services.network.clone();
    let ssid = target.ssid.clone();
    app.background(
        ev,
        move || backend.saved(&ssid),
        |s, saved, ev| {
            if s.step() != Step::Network || s.network.join.is_some() {
                return;
            }
            if saved.is_none() && target.security.needs_password() {
                open_dialog(s, false, target, None, None);
            } else {
                connect(s, target, saved, None, ev);
            }
        },
    );
}

fn connect(
    app: &mut Setup,
    target: Target,
    saved: Option<String>,
    secrets: Option<Secrets>,
    ev: &mut Event<'_>,
) {
    let Some(device) = app.network.device().map(|d| d.path.clone()) else {
        return;
    };
    app.network.attempt = Some(Attempt {
        device: device.clone(),
        target: target.clone(),
        saved: saved.clone(),
        created: None,
        typed: secrets.is_some(),
        started: false,
        failed: None,
    });
    let plan = Plan {
        device,
        target,
        saved,
        secrets,
    };
    let backend = app.services.network.clone();
    app.background(
        ev,
        move || (backend.connect(&plan), backend.look()),
        |s, (answer, look), ev| {
            let Some(attempt) = &mut s.network.attempt else {
                return;
            };
            attempt.started = true;
            match answer {
                Ok(created) => {
                    attempt.created = created;
                    let failed = attempt.failed;
                    show(s, look);
                    if let Some(reason) = failed {
                        give_up(s, Some(reason), ev);
                    }
                }
                Err(e) => {
                    eprintln!("Failed to activate a connection: {e}");
                    give_up(s, None, ev);
                }
            }
        },
    );
}

fn failed(app: &mut Setup, device: &str, reason: u32, ev: &mut Event<'_>) {
    match &mut app.network.attempt {
        Some(attempt) if attempt.device == device && !attempt.started => {
            attempt.failed = Some(reason);
        }
        Some(attempt) if attempt.device == device => give_up(app, Some(reason), ev),
        _ => {}
    }
}

/// Ends the attempt: asks for the password again when that may be the cause, and otherwise says
/// that it failed.
fn give_up(app: &mut Setup, reason: Option<u32>, ev: &mut Event<'_>) {
    let Some(attempt) = app.network.attempt.take() else {
        return;
    };
    let target = attempt.target;
    // No secrets, and the supplicant's disconnect, configuration, failure and timeout. A wrong
    // password gives any of these, depending on the kind of network.
    let by_password =
        target.security.needs_password() && reason.map_or(attempt.typed, |r| (7..=11).contains(&r));
    if (by_password || target.point.is_none())
        && let Some(created) = attempt.created
    {
        // Kept, it would be tried again with the same password or name.
        let backend = app.services.network.clone();
        app.background(
            ev,
            move || backend.forget(&created),
            |_, forgotten, _| {
                if let Err(e) = forgotten {
                    eprintln!("Couldn’t remove a connection that failed: {e}");
                }
            },
        );
    }
    if app.step() != Step::Network || app.network.join.is_some() {
        return;
    }
    if by_password {
        let problem = match reason {
            _ if !attempt.typed => None,
            Some(7..=9) => Some("The password wasn’t accepted. Check it and try again."),
            _ => Some("Couldn’t connect. Check the password and try again."),
        };
        return open_dialog(app, false, target, attempt.saved, problem);
    }
    let text = trf("Couldn’t connect to “%s”.", &target.name());
    app.ui.set(
        FAILED_DIALOG,
        "body",
        glib::markup_escape_text(&text).to_string(),
    );
    app.ui.present(FAILED_DIALOG);
}

fn open_dialog(
    app: &mut Setup,
    hidden: bool,
    target: Target,
    saved: Option<String>,
    problem: Option<&str>,
) {
    let (title, text) = if hidden {
        (
            tr("Connect to Hidden Network"),
            tr(
                "Enter the name and security details of the hidden Wi-Fi network you wish to connect to.",
            ),
        )
    } else {
        (
            tr("Authentication Required"),
            trf(
                "Passwords or encryption keys are required to access the Wi-Fi network “%s”.",
                &target.name(),
            ),
        )
    };
    let ui = &mut app.ui;
    ui.set(DIALOG, "title", title.clone());
    ui.set("network_dialog_title", "label", title);
    ui.set("network_dialog_text", "label", text);
    clear_typed(ui);
    ui.set_strings("network_security", KINDS.iter().map(|(_, name)| tr(name)));
    ui.set("network_security", "selected", 0.0);
    ui.set(
        "network_problem",
        "label",
        problem.map(tr).unwrap_or_default(),
    );
    ui.set("network_problem", "visible", problem.is_some());
    app.network.join = Some(Join {
        hidden,
        target,
        saved,
    });
    update_dialog(app);
    app.ui.present(DIALOG);
}

fn clear_typed(ui: &mut Ui) {
    for entry in ["name", "user", "password", "domain"] {
        ui.set(&format!("network_{entry}"), "text", "");
    }
    ui.set("network_show_password", "active", false);
    ui.set("network_password", "visibility", false);
}

/// Shows the fields that the kind of network needs.
fn update_dialog(app: &mut Setup) {
    let Some(join) = &app.network.join else {
        return;
    };
    let (hidden, security) = (join.hidden, join.target.security);
    let enterprise = security == Security::Enterprise;
    let ready = ready(app);
    let ui = &mut app.ui;
    ui.set("network_name_box", "visible", hidden);
    ui.set("network_security_box", "visible", hidden);
    ui.set("network_user_box", "visible", enterprise);
    ui.set("network_password_box", "visible", security.needs_password());
    ui.set("network_domain_box", "visible", enterprise);
    ui.set("network_connect_button", "sensitive", ready);
}

fn ready(app: &Setup) -> bool {
    let Some(join) = &app.network.join else {
        return false;
    };
    let typed = |entry: &str| app.ui.string(entry, "text");
    let password = typed("network_password");
    let enough = match join.target.security {
        Security::Open | Security::Enhanced => true,
        Security::Wpa => match password.len() {
            64 => password.bytes().all(|b| b.is_ascii_hexdigit()),
            length => (8..64).contains(&length),
        },
        Security::Enterprise => !typed("network_user").is_empty() && !password.is_empty(),
        Security::Wep | Security::Wpa3 => !password.is_empty(),
    };
    // A network's name has at most 32 bytes.
    enough && (!join.hidden || (1..=32).contains(&typed("network_name").len()))
}

fn close_dialog(app: &mut Setup) {
    app.network.join = None;
    clear_typed(&mut app.ui);
    app.ui.close(DIALOG);
}

fn submit(app: &mut Setup, ev: &mut Event<'_>) {
    if !ready(app) {
        return;
    }
    let Some(join) = app.network.join.take() else {
        return;
    };
    let typed = |entry: &str| app.ui.string(entry, "text");
    let mut target = join.target;
    if join.hidden {
        target.ssid = typed("network_name").into_bytes();
    }
    let secrets = target.security.needs_password().then(|| Secrets {
        user: typed("network_user"),
        password: typed("network_password"),
        domain: typed("network_domain"),
    });
    close_dialog(app);
    // Its other settings, such as a certificate, are not this dialog's to change.
    let reuse = target.security != Security::Enterprise;
    if !join.hidden {
        return connect(app, target, join.saved.filter(|_| reuse), secrets, ev);
    }
    let backend = app.services.network.clone();
    let ssid = target.ssid.clone();
    app.background(
        ev,
        move || backend.saved(&ssid).filter(|_| reuse),
        |s, saved, ev| connect(s, target, saved, secrets, ev),
    );
}

fn enable(app: &mut Setup, ev: &mut Event<'_>) {
    let on = app.ui.bool(TURN_ON_SWITCH, "active");
    let backend = app.services.network.clone();
    app.background(
        ev,
        move || {
            if let Err(e) = backend.enable(on) {
                eprintln!("Couldn’t switch Wi-Fi: {e}");
            }
            backend.look()
        },
        |s, look, _| show(s, look),
    );
}

pub fn signal(app: &mut Setup, signal: &Signal, ev: &mut Event<'_>) -> bool {
    match signal.handler.as_str() {
        "network_chosen" => {
            let index = signal.object.strip_prefix("network_");
            let Some(index) = index.and_then(|i| i.parse().ok()) else {
                return false;
            };
            choose(app, index, ev);
        }
        "network_enable" => enable(app, ev),
        "network_typed" => update_dialog(app),
        "network_security_chosen" => {
            let index = app.ui.number("network_security", "selected") as usize;
            if let (Some(join), Some((security, _))) = (&mut app.network.join, KINDS.get(index)) {
                join.target.security = *security;
            }
            update_dialog(app);
        }
        "network_show_password" => {
            let shown = app.ui.bool("network_show_password", "active");
            app.ui.set("network_password", "visibility", shown);
        }
        "network_connect" => submit(app, ev),
        "network_dialog_closed" => close_dialog(app),
        _ => return false,
    }
    true
}

#[cfg(test)]
#[derive(Default)]
pub struct Fake {
    look: std::sync::Mutex<Option<Look>>,
    saved: Vec<(Vec<u8>, String)>,
    refuses: bool,
    plans: std::sync::Mutex<Vec<Plan>>,
    forgotten: std::sync::Mutex<Vec<String>>,
    enabled: std::sync::Mutex<Vec<bool>>,
}

#[cfg(test)]
impl Backend for Fake {
    fn look(&self) -> Option<Look> {
        self.look.lock().unwrap().clone()
    }

    fn watch(&self) -> Option<Receiver<Change>> {
        None
    }

    fn scan(&self, _: &str) {}

    fn enable(&self, on: bool) -> Result<(), String> {
        self.enabled.lock().unwrap().push(on);
        if let Some(look) = &mut *self.look.lock().unwrap() {
            look.enabled = on;
        }
        Ok(())
    }

    fn saved(&self, ssid: &[u8]) -> Option<String> {
        let found = self.saved.iter().find(|(own, _)| own == ssid)?;
        Some(found.1.clone())
    }

    fn connect(&self, plan: &Plan) -> Result<Option<String>, String> {
        self.plans.lock().unwrap().push(plan.clone());
        if self.refuses {
            return Err("refused".into());
        }
        Ok(plan.saved.is_none().then(|| "/new".to_owned()))
    }

    fn forget(&self, saved: &str) -> Result<(), String> {
        self.forgotten.lock().unwrap().push(saved.into());
        Ok(())
    }
}

/// A computer without NetworkManager.
#[cfg(test)]
pub fn fake() -> Arc<dyn Backend> {
    Arc::new(Fake::default())
}

#[cfg(test)]
mod tests {
    use adw::testing::Tester;

    use super::*;
    use crate::Mode;
    use crate::tests::{start, start_in};

    fn point(ssid: &str, strength: u8, security: Security) -> Point {
        Point {
            path: format!("/ap/{ssid}/{strength}"),
            ssid: ssid.into(),
            strength,
            security,
            locked: security != Security::Open,
        }
    }

    fn look(state: u32, active: Option<&str>, points: Vec<Point>) -> Look {
        Look {
            device: Some(Device {
                path: "/d/1".into(),
                state,
                active: active.map(Into::into),
                points,
            }),
            enabled: true,
            hardware_enabled: true,
            online: state == ACTIVATED,
        }
    }

    fn some_points() -> Vec<Point> {
        vec![
            point("Cafe", 45, Security::Open),
            point("Home", 60, Security::Wpa),
            point("Home", 90, Security::Wpa),
            point("Work", 70, Security::Enterprise),
        ]
    }

    /// The page, with `fake` in place of NetworkManager.
    fn page(fake: Fake) -> (Tester<Setup>, Arc<Fake>) {
        let fake = Arc::new(fake);
        let mut t = start_in(Mode::NewUser, Step::Network);
        install(&mut t, &fake);
        t.act(enter);
        (t, fake)
    }

    fn install(t: &mut Tester<Setup>, fake: &Arc<Fake>) {
        let backend = fake.clone();
        t.act(move |s, ev| {
            s.services.network = backend;
            s.network = State::default();
            probe(s, ev);
            s.refresh();
        });
    }

    fn with(look: Look) -> Fake {
        Fake {
            look: Some(look).into(),
            ..Fake::default()
        }
    }

    fn now(t: &mut Tester<Setup>, fake: &Fake, look: Look) {
        *fake.look.lock().unwrap() = Some(look);
        t.act(|s, ev| {
            refresh(s, ev);
            s.refresh();
        });
    }

    fn fail(t: &mut Tester<Setup>, reason: u32) {
        t.act(move |s, ev| failed(s, "/d/1", reason, ev));
    }

    fn names(t: &Tester<Setup>) -> Vec<String> {
        let s = t.app();
        (0..s.network.rows)
            .map(|i| s.ui.string(&format!("network_{i}"), "name"))
            .collect()
    }

    fn type_password(t: &mut Tester<Setup>, password: &str) {
        t.click("network_password-entry");
        t.type_text(password);
    }

    #[test]
    fn the_page_needs_a_wifi_device_that_is_not_connected() {
        let shown = |look: Option<Look>| {
            let fake = Arc::new(Fake {
                look: look.into(),
                ..Fake::default()
            });
            let mut t = start_in(Mode::NewUser, Step::Keyboard);
            install(&mut t, &fake);
            shows(t.app())
        };
        assert!(!shown(None));
        assert!(!shown(Some(Look::default())));
        assert!(!shown(Some(look(ACTIVATED, Some("Home"), some_points()))));
        assert!(shown(Some(look(30, None, some_points()))));
    }

    #[test]
    fn once_shown_the_page_stays_and_offers_next_when_connected() {
        let (mut t, fake) = page(with(look(30, None, some_points())));
        assert!(t.has("setup_skip"));
        assert!(!t.has("setup_forward"));
        now(&mut t, &fake, look(ACTIVATED, Some("Home"), some_points()));
        assert!(shows(t.app()));
        assert!(t.has("setup_forward"));
        assert!(!t.has("setup_skip"));
    }

    #[test]
    fn enter_goes_on_once_connected() {
        let (mut t, fake) = page(with(look(30, None, some_points())));
        let enter = |s: &mut Setup, ev: &mut Event<'_>| {
            let key = adw::rune::edit::KeyEvent {
                key: adw::rune::edit::Key::Enter,
                mods: Default::default(),
            };
            adw::App::key(s, &key, ev);
        };
        t.act(enter);
        assert_eq!(t.app().step(), Step::Network);
        now(&mut t, &fake, look(ACTIVATED, Some("Home"), some_points()));
        t.act(enter);
        assert_ne!(t.app().step(), Step::Network);
    }

    #[test]
    fn each_network_is_listed_once_by_strength_with_other_last() {
        let (t, _) = page(with(look(30, None, some_points())));
        assert_eq!(names(&t), ["Home", "Work", "Cafe", "Other…"]);
        assert_eq!(
            t.app().ui.string("network_0", "strength"),
            "network-wireless-signal-excellent-symbolic"
        );
        assert_eq!(t.app().ui.number("network_0", "locked"), 1.0);
        assert_eq!(t.app().ui.get("network_2", "locked"), Some(0.0.into()));
        assert!(!t.app().ui.bool("network_3", "found"));
    }

    #[test]
    fn the_network_in_use_comes_first() {
        let (mut t, fake) = page(with(look(50, Some("Cafe"), some_points())));
        assert_eq!(names(&t), ["Cafe", "Home", "Work", "Other…"]);
        assert!(t.app().ui.bool("network_0", "connecting"));
        now(&mut t, &fake, look(ACTIVATED, Some("Cafe"), some_points()));
        assert!(t.app().ui.bool("network_0", "connected"));
        assert!(!t.app().ui.bool("network_0", "connecting"));
        now(&mut t, &fake, look(30, None, vec![]));
        assert!(names(&t).is_empty());
    }

    #[test]
    fn signal_icons_change_where_gnome_initial_setups_do() {
        let icons = [0, 19, 20, 39, 40, 49, 50, 79, 80, 100].map(|s| {
            strength_icon(s)
                .trim_start_matches("network-wireless-signal-")
                .trim_end_matches("-symbolic")
        });
        let steps = ["none", "weak", "ok", "good", "excellent"];
        assert_eq!(icons.to_vec(), steps.map(|s| [s, s]).concat());
    }

    #[test]
    fn names_with_markup_are_shown_as_they_are() {
        let points = vec![point("<b>A & B_c</b>", 50, Security::Open)];
        let (mut t, _) = page(with(look(30, None, points)));
        assert!(t.reads("<b>A & B_c</b>"));
    }

    #[test]
    fn without_networks_it_is_looking_or_can_be_turned_on() {
        let (mut t, fake) = page(with(look(30, None, vec![])));
        assert_eq!(
            t.app().ui.string(LABEL, "label"),
            "Checking for available wireless networks"
        );
        assert!(t.app().ui.bool(SPINNER, "visible"));
        assert!(!t.app().ui.bool(TURN_ON_SWITCH, "visible"));
        let mut off = look(20, None, vec![]);
        off.enabled = false;
        now(&mut t, &fake, off.clone());
        assert_eq!(
            t.app().ui.string(LABEL, "label"),
            "Wireless networking is disabled"
        );
        assert!(!t.app().ui.bool(SPINNER, "visible"));
        t.click("turn_on_switch");
        assert_eq!(*fake.enabled.lock().unwrap(), [true]);
        assert!(!t.app().ui.bool(TURN_ON_SWITCH, "visible"));
        off.hardware_enabled = false;
        now(&mut t, &fake, off);
        assert!(!t.app().ui.bool(TURN_ON_SWITCH, "visible"));
    }

    #[test]
    fn an_open_network_connects_at_once() {
        let (mut t, fake) = page(with(look(30, None, some_points())));
        t.click("network_2");
        let plans = fake.plans.lock().unwrap();
        assert_eq!(plans.len(), 1);
        assert_eq!(plans[0].target.point.as_deref(), Some("/ap/Cafe/45"));
        assert!(plans[0].sections().is_empty());
    }

    #[test]
    fn a_saved_network_connects_without_asking() {
        let (mut t, fake) = page(Fake {
            saved: vec![("Home".into(), "/s/1".into())],
            ..with(look(30, None, some_points()))
        });
        t.click("network_0");
        assert!(!t.has("network_password-entry"));
        let plans = fake.plans.lock().unwrap();
        assert_eq!(plans[0].saved.as_deref(), Some("/s/1"));
        assert!(plans[0].secrets.is_none());
    }

    #[test]
    fn a_password_is_asked_for_and_asked_again_when_wrong() {
        let (mut t, fake) = page(with(look(30, None, some_points())));
        t.click("network_0");
        type_password(&mut t, "short");
        t.click("network_connect_button");
        assert!(fake.plans.lock().unwrap().is_empty());
        type_password(&mut t, "er password");
        t.click("network_connect_button");
        assert!(!t.has("network_password-entry"));
        assert_eq!(t.app().ui.string("network_password", "text"), "");
        {
            let plans = fake.plans.lock().unwrap();
            let sections = plans[0].sections();
            let read =
                |key: &str| value::<String>(&sections, "802-11-wireless-security", key).unwrap();
            assert_eq!(read("key-mgmt"), "wpa-psk");
            assert_eq!(read("psk"), "shorter password");
        }
        fail(&mut t, 7);
        assert_eq!(*fake.forgotten.lock().unwrap(), ["/new"]);
        assert!(t.reads("The password wasn’t accepted. Check it and try again."));
        type_password(&mut t, "another password");
        t.press(adw::rune::edit::Key::Enter);
        assert_eq!(fake.plans.lock().unwrap().len(), 2);
        now(&mut t, &fake, look(ACTIVATED, Some("Home"), some_points()));
        assert!(t.app().network.attempt.is_none());
        assert!(t.has("setup_forward"));
    }

    #[test]
    fn a_saved_connection_gets_the_new_password() {
        let (mut t, fake) = page(Fake {
            saved: vec![("Home".into(), "/s/1".into())],
            ..with(look(30, None, some_points()))
        });
        t.click("network_0");
        fail(&mut t, 7);
        type_password(&mut t, "new password");
        t.click("network_connect_button");
        let plans = fake.plans.lock().unwrap();
        assert_eq!(plans[1].saved.as_deref(), Some("/s/1"));
        assert!(plans[1].secrets.is_some());
        assert!(fake.forgotten.lock().unwrap().is_empty());
    }

    #[test]
    fn a_failure_that_is_not_about_the_password_is_told() {
        let (mut t, fake) = page(with(look(30, None, some_points())));
        t.click("network_2");
        fail(&mut t, 5);
        assert!(t.reads("Couldn’t connect to “Cafe”."));
        assert!(fake.forgotten.lock().unwrap().is_empty());
    }

    #[test]
    fn a_refused_connection_is_told() {
        let (mut t, _) = page(Fake {
            refuses: true,
            ..with(look(30, None, some_points()))
        });
        t.click("network_2");
        assert!(t.reads("Couldn’t connect to “Cafe”."));
    }

    #[test]
    fn a_failure_before_the_answer_waits_for_it() {
        let (mut t, _) = page(with(look(30, None, some_points())));
        t.click("network_2");
        t.act(|s, ev| {
            s.network.attempt.as_mut().unwrap().started = false;
            failed(s, "/d/1", 5, ev);
        });
        let attempt = t.app().network.attempt.as_ref().unwrap();
        assert_eq!(attempt.failed, Some(5));
    }

    #[test]
    fn a_hidden_network_is_joined_by_name() {
        let (mut t, fake) = page(with(look(30, None, some_points())));
        t.click("network_3");
        assert!(!t.has("network_password-entry"));
        t.click("network_name-entry");
        t.type_text("Attic");
        t.act(|s, ev| {
            s.ui.set("network_security", "selected", 4.0);
            let chosen = Signal {
                handler: "network_security_chosen".into(),
                object: "network_security".into(),
                name: "notify::selected".into(),
                detail: None,
            };
            signal(s, &chosen, ev);
        });
        type_password(&mut t, "secret");
        t.click("network_connect_button");
        let plans = fake.plans.lock().unwrap();
        let sections = plans[0].sections();
        let ssid: Vec<u8> = value(&sections, "802-11-wireless", "ssid").unwrap();
        assert_eq!(ssid, b"Attic");
        assert_eq!(value(&sections, "802-11-wireless", "hidden"), Some(true));
        let keys: Option<String> = value(&sections, "802-11-wireless-security", "key-mgmt");
        assert_eq!(keys.as_deref(), Some("sae"));
    }

    #[test]
    fn an_enterprise_network_asks_for_a_user_too() {
        let (mut t, fake) = page(with(look(30, None, some_points())));
        t.click("network_1");
        type_password(&mut t, "secret");
        t.click("network_connect_button");
        assert!(fake.plans.lock().unwrap().is_empty());
        t.click("network_user-entry");
        t.type_text("me");
        t.click("network_connect_button");
        let sections = fake.plans.lock().unwrap()[0].sections();
        let user: Option<String> = value(&sections, "802-1x", "identity");
        assert_eq!(user.as_deref(), Some("me"));
    }

    #[test]
    fn cancelling_forgets_what_was_typed() {
        let (mut t, fake) = page(with(look(30, None, some_points())));
        t.click("network_0");
        type_password(&mut t, "a password");
        t.click("network_cancel_button");
        assert!(!t.has("network_password-entry"));
        assert_eq!(t.app().ui.string("network_password", "text"), "");
        assert!(fake.plans.lock().unwrap().is_empty());
    }

    #[test]
    fn the_offline_notice_shows_where_the_network_is_needed() {
        for step in [Step::Accounts, Step::Assistant, Step::Privacy] {
            let mut t = start(step);
            assert!(!t.app().ui.bool(OFFLINE, "revealed"));
            let fake = Arc::new(with(look(30, None, vec![])));
            install(&mut t, &fake);
            assert!(offline(t.app()));
            assert_eq!(
                t.app().ui.bool(OFFLINE, "revealed"),
                step != Step::Privacy,
                "{}",
                step.id()
            );
            if step == Step::Accounts {
                assert!(t.reads("You’re offline. Connect to a network to add accounts."));
            }
            now(&mut t, &fake, look(ACTIVATED, Some("Home"), vec![]));
            assert!(!t.app().ui.bool(OFFLINE, "revealed"));
        }
    }

    fn objects(text: &str) -> Objects {
        let kind = glib::VariantTy::new("a{oa{sa{sv}}}").unwrap();
        Variant::parse(Some(kind), text).unwrap().get().unwrap()
    }

    #[test]
    fn networkmanagers_objects_are_read() {
        let look = read(&objects(
            "{'/org/freedesktop/NetworkManager': {'org.freedesktop.NetworkManager': {\
                'Devices': <[objectpath '/d/0', '/d/1', '/d/2']>, 'WirelessEnabled': <true>,\
                'WirelessHardwareEnabled': <false>}},\
              '/d/0': {'org.freedesktop.NetworkManager.Device': {\
                'DeviceType': <uint32 32>, 'State': <uint32 100>}},\
              '/d/1': {'org.freedesktop.NetworkManager.Device': {\
                'DeviceType': <uint32 2>, 'State': <uint32 10>, 'Managed': <false>}},\
              '/d/2': {'org.freedesktop.NetworkManager.Device': {\
                'DeviceType': <uint32 2>, 'State': <uint32 30>, 'Managed': <true>},\
                'org.freedesktop.NetworkManager.Device.Wireless': {\
                'AccessPoints': <[objectpath '/ap/1', '/ap/2']>, 'ActiveAccessPoint': <objectpath '/'>}},\
              '/ap/1': {'org.freedesktop.NetworkManager.AccessPoint': {\
                'Ssid': <[byte 0x41, 0x00]>, 'Strength': <byte 0x32>, 'RsnFlags': <uint32 1024>}},\
              '/ap/2': {'org.freedesktop.NetworkManager.AccessPoint': {\
                'Ssid': <[byte 0x00, 0x00]>, 'Strength': <byte 0x32>}}}",
        ))
        .unwrap();
        let device = look.device.unwrap();
        assert_eq!(device.path, "/d/2");
        assert_eq!(device.active, None);
        assert_eq!(device.points.len(), 1);
        assert_eq!(device.points[0].ssid, b"A");
        assert_eq!(device.points[0].security, Security::Wpa3);
        assert!(device.points[0].locked);
        assert!(!look.hardware_enabled);
        // The loopback device is no connection.
        assert!(!look.online);
    }

    #[test]
    fn a_cable_someone_else_connected_counts_as_online() {
        let look = read(&objects(
            "{'/org/freedesktop/NetworkManager': {'org.freedesktop.NetworkManager': {\
                'Devices': <[objectpath '/d/1']>}},\
              '/d/1': {'org.freedesktop.NetworkManager.Device': {\
                'DeviceType': <uint32 1>, 'State': <uint32 10>},\
                'org.freedesktop.NetworkManager.Device.Wired': {'Carrier': <true>}}}",
        ));
        assert!(look.unwrap().online);
    }

    #[test]
    fn only_a_failed_device_is_a_failure() {
        let heard = |new: u32| {
            let args = (new, 60u32, 7u32).to_variant();
            read_change("/d/1", DEVICE, "StateChanged", &args)
        };
        assert_eq!(heard(30), Change::Other);
        let failed = Change::Failed {
            device: "/d/1".into(),
            reason: 7,
        };
        assert_eq!(heard(FAILED), failed);
    }
}
