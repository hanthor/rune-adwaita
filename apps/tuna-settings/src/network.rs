//! The Wi-Fi and Network panels: NetworkManager's devices, access points and saved connections.

use std::collections::HashMap;

use adw::prelude::*;
use gio::glib::{Variant, prelude::*};

use crate::Tuna;
use crate::bus::{Answer, Bus, Call, NETWORK, Object, PROFILE, RFKILL, path};

pub const MANAGER: &str = "org.freedesktop.NetworkManager";
pub const ROOT: &str = "/org/freedesktop/NetworkManager";
const DEVICE: &str = "org.freedesktop.NetworkManager.Device";
const WIRELESS: &str = "org.freedesktop.NetworkManager.Device.Wireless";
const WIRED: &str = "org.freedesktop.NetworkManager.Device.Wired";
const POINT: &str = "org.freedesktop.NetworkManager.AccessPoint";
const ACTIVE: &str = "org.freedesktop.NetworkManager.Connection.Active";
const SAVED: &str = "org.freedesktop.NetworkManager.Settings.Connection";
const IP4: &str = "org.freedesktop.NetworkManager.IP4Config";
const IP6: &str = "org.freedesktop.NetworkManager.IP6Config";
const AIRPLANE: &str = "org.gnome.SettingsDaemon.Rfkill";

// Device types and states.
const ETHERNET: u32 = 1;
const WIFI: u32 = 2;
const UNAVAILABLE: u32 = 20;
const ACTIVATED: u32 = 100;

pub type Sections = HashMap<String, HashMap<String, Variant>>;

/// What the panels remember between frames.
#[derive(Default)]
pub struct State {
    /// The network being joined.
    join: Option<Join>,
    /// The hotspot being set up.
    hotspot: Option<Hotspot>,
    /// The saved connection whose details are open.
    open: Option<Editor>,
    /// The network whose code is shown, for another device to join with.
    share: Option<Share>,
    question: Option<Question>,
}

impl State {
    /// Types a fixed address in the open details.
    #[cfg(test)]
    pub fn manual(&mut self, address: &str) {
        let ip4 = &mut self.open.as_mut().expect("open details").ip4;
        ip4.method = "manual".into();
        ip4.address = address.into();
    }
}

/// What another device has to know to join.
struct Share {
    name: String,
    /// What is in the code.
    code: String,
    password: String,
}

enum Question {
    Forget(String),
    StopHotspot(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Security {
    Open,
    /// Encrypted without a password.
    Enhanced,
    Wep,
    Wpa,
    Wpa3,
    Enterprise,
}

impl Security {
    fn of(point: &Object<'_>) -> Self {
        let keys = point.uint("WpaFlags") | point.uint("RsnFlags");
        match keys {
            k if k & 0x200 != 0 => Self::Enterprise,
            k if k & 0x100 != 0 => Self::Wpa,
            k if k & 0x400 != 0 => Self::Wpa3,
            k if k & 0x1800 != 0 => Self::Enhanced,
            _ if point.uint("Flags") & 1 != 0 => Self::Wep,
            _ => Self::Open,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Open => "None",
            Self::Enhanced => "Enhanced Open",
            Self::Wep => "WEP",
            Self::Wpa => "WPA/WPA2",
            Self::Wpa3 => "WPA3",
            Self::Enterprise => "Enterprise",
        }
    }

    fn needs_password(self) -> bool {
        !matches!(self, Self::Open | Self::Enhanced)
    }
}

/// A network to join, and what has been typed for it.
#[derive(Clone)]
struct Join {
    device: String,
    /// None for a hidden network.
    point: Option<String>,
    name: String,
    security: Security,
    user: String,
    password: String,
    domain: String,
}

impl Join {
    fn ready(&self) -> bool {
        let password = match self.security {
            Security::Open | Security::Enhanced => true,
            Security::Wpa => (8..=64).contains(&self.password.len()),
            Security::Enterprise => !self.user.is_empty() && !self.password.is_empty(),
            Security::Wep | Security::Wpa3 => !self.password.is_empty(),
        };
        password && !self.name.is_empty()
    }

    /// The connection to save. NetworkManager fills in the rest from the access point.
    fn sections(&self) -> Sections {
        let mut all = Sections::new();
        let text = |s: &str| s.to_variant();
        if self.point.is_none() {
            let ssid = self.name.as_bytes().to_vec().to_variant();
            let wifi = [("ssid".into(), ssid), ("hidden".into(), true.to_variant())];
            all.insert("802-11-wireless".into(), wifi.into());
            let base = [("id", self.name.as_str()), ("type", "802-11-wireless")];
            let base = base.map(|(k, v)| (k.to_owned(), text(v)));
            all.insert("connection".into(), base.into());
        }
        let keys: Vec<(&str, Variant)> = match self.security {
            Security::Open => return all,
            Security::Enhanced => vec![("key-mgmt", text("owe"))],
            Security::Wep => vec![
                ("key-mgmt", text("none")),
                ("wep-key0", text(&self.password)),
            ],
            Security::Wpa => vec![("key-mgmt", text("wpa-psk")), ("psk", text(&self.password))],
            Security::Wpa3 => vec![("key-mgmt", text("sae")), ("psk", text(&self.password))],
            Security::Enterprise => vec![("key-mgmt", text("wpa-eap"))],
        };
        let own =
            |list: Vec<(&str, Variant)>| list.into_iter().map(|(k, v)| (k.into(), v)).collect();
        all.insert("802-11-wireless-security".into(), own(keys));
        if self.security == Security::Enterprise {
            let mut keys = vec![
                ("eap", vec!["peap"].to_variant()),
                ("phase2-auth", text("mschapv2")),
                ("identity", text(&self.user)),
                ("password", text(&self.password)),
            ];
            if !self.domain.is_empty() {
                keys.push(("domain-suffix-match", text(&self.domain)));
                keys.push(("system-ca-certs", true.to_variant()));
            }
            all.insert("802-1x".into(), own(keys));
        }
        all
    }
}

#[derive(Clone)]
struct Hotspot {
    device: String,
    name: String,
    password: String,
}

/// A network as the list shows it: the strongest of the access points that share a name.
struct Network<'a> {
    name: String,
    ssid: Vec<u8>,
    best: Object<'a>,
    active: bool,
    saved: Option<Object<'a>>,
}

pub fn manager(bus: &Bus) -> Option<Object<'_>> {
    bus.object(NETWORK, ROOT, MANAGER)
}

pub fn devices(bus: &Bus, kind: u32) -> impl Iterator<Item = Object<'_>> {
    bus.objects(NETWORK, DEVICE)
        .filter(move |d| d.uint("DeviceType") == kind)
}

pub fn saved(bus: &Bus) -> impl Iterator<Item = Object<'_>> {
    bus.objects(NETWORK, PROFILE)
}

/// The active connection made from a saved one.
/// Whether airplane mode is on.
pub fn grounded(bus: &Bus) -> bool {
    let airplane = bus.objects(RFKILL, AIRPLANE).next();
    airplane.is_some_and(|r| r.bool("AirplaneMode") || r.bool("HardwareAirplaneMode"))
}

/// The button of pages that can't do anything in airplane mode.
pub fn airplane_off(key: &str) -> Button<Tuna> {
    Button::new(key, "Turn Off Airplane Mode")
        .pill()
        .style(ButtonStyle::Suggested)
        .on_press(|t: &mut Tuna, _| {
            let Some(at) = t.bus.objects(RFKILL, AIRPLANE).next() else {
                return;
            };
            let call = Call::set(RFKILL, at.path, AIRPLANE, "AirplaneMode", false);
            t.bus.tell(call, "Couldn’t switch airplane mode");
        })
}

/// Whether a saved connection is in use.
pub fn is_active(bus: &Bus, saved: &str) -> bool {
    active(bus, saved).is_some()
}

fn active<'a>(bus: &'a Bus, saved: &str) -> Option<Object<'a>> {
    bus.objects(NETWORK, ACTIVE)
        .find(|a| a.link("Connection").as_deref() == Some(saved))
}

fn networks<'a>(bus: &'a Bus, device: &Object<'_>) -> Vec<Network<'a>> {
    let mut all: Vec<Network<'a>> = Vec::new();
    let Some(radio) = bus
        .object(NETWORK, device.path, WIRELESS)
        .map(|w| (w.links("AccessPoints"), w.link("ActiveAccessPoint")))
    else {
        return all;
    };
    let (points, current) = radio;
    for point in bus
        .objects(NETWORK, POINT)
        .filter(|p| points.iter().any(|l| l == p.path))
    {
        let ssid: Vec<u8> = point.get("Ssid").unwrap_or_default();
        // A hidden network's name is empty or all zeroes.
        if ssid.iter().all(|b| *b == 0) {
            continue;
        }
        let active = current.as_deref() == Some(point.path);
        let strength = |p: &Object<'_>| p.get::<u8>("Strength").unwrap_or(0);
        if let Some(known) = all
            .iter_mut()
            .find(|n| n.ssid == ssid && Security::of(&n.best) == Security::of(&point))
        {
            if active || (!known.active && strength(&point) > strength(&known.best)) {
                known.best = point;
            }
            known.active |= active;
            continue;
        }
        let saved = saved(bus).find(|c| {
            c.get::<Vec<u8>>("802-11-wireless.ssid").as_ref() == Some(&ssid)
                && c.string("802-11-wireless.mode") != "ap"
        });
        let name = String::from_utf8_lossy(&ssid).into_owned();
        all.push(Network {
            name,
            ssid,
            best: point,
            active,
            saved,
        });
    }
    all.sort_by_key(|n| {
        let strength = n.best.get::<u8>("Strength").unwrap_or(0);
        // In steps, so that rows don't swap places whenever a signal wavers.
        (
            !n.active,
            n.saved.is_none(),
            4 - strength.min(99) / 20,
            n.name.to_lowercase(),
        )
    });
    all
}

fn signal(strength: u8) -> &'static str {
    match strength {
        0..20 => "network-wireless-signal-none-symbolic",
        20..40 => "network-wireless-signal-weak-symbolic",
        40..50 => "network-wireless-signal-ok-symbolic",
        50..80 => "network-wireless-signal-good-symbolic",
        _ => "network-wireless-signal-excellent-symbolic",
    }
}

/// The saved hotspot running on a device, with its name.
fn running_hotspot<'a>(bus: &'a Bus, device: &Object<'_>) -> Option<(Object<'a>, String)> {
    let link = device.link("ActiveConnection")?;
    let connection = bus.object(NETWORK, &link, ACTIVE)?.link("Connection")?;
    let profile = saved(bus).find(|c| c.path == connection)?;
    let ssid: Vec<u8> = profile.get("802-11-wireless.ssid")?;
    let name = String::from_utf8_lossy(&ssid).into_owned();
    (profile.string("802-11-wireless.mode") == "ap").then_some((profile, name))
}

/// Looks for networks while the Wi-Fi panel is open.
pub fn scan(t: &Tuna) {
    for device in devices(&t.bus, WIFI).filter(|d| d.uint("State") > UNAVAILABLE) {
        let options = (HashMap::<String, Variant>::new(),);
        // It refuses when it scanned a moment ago, which is just as good.
        t.bus.call(
            Call::new(NETWORK, device.path, WIRELESS, "RequestScan").args(options),
            |_, _, _| {},
        );
    }
}

fn manage(method: &'static str) -> Call {
    Call::new(NETWORK, ROOT, MANAGER, method)
}

pub fn activate(bus: &Bus, connection: &str, device: &str) {
    let args = (path(connection), path(device), path("/"));
    bus.tell(manage("ActivateConnection").args(args), "Couldn’t connect");
}

pub fn deactivate(bus: &Bus, connection: &str) {
    if let Some(active) = active(bus, connection) {
        let call = manage("DeactivateConnection").args((path(active.path),));
        bus.tell(call, "Couldn’t disconnect");
    }
}

pub fn add(
    bus: &Bus,
    sections: Sections,
    device: &str,
    point: Option<&str>,
    problem: &'static str,
) {
    let args = (sections, path(device), path(point.unwrap_or("/")));
    bus.tell(manage("AddAndActivateConnection").args(args), problem);
}

/// Whether the computer can use Wi-Fi.
pub fn has_wifi(t: &Tuna) -> bool {
    devices(&t.bus, WIFI).next().is_some()
}

pub fn wifi(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let status = |icon: &str, title: &str, about: &str| {
        Page::status("Wi-Fi", StatusPage::new(icon, title).description(about))
    };
    let Some(manager) = manager(&t.bus) else {
        return status(
            "network-wireless-disabled-symbolic",
            "Wi-Fi Unavailable",
            "An error has occurred and Wi-Fi cannot be used.\n\
             Error details: NetworkManager not running.",
        );
    };
    let Some(device) = devices(&t.bus, WIFI).next() else {
        return status(
            "network-wireless-no-route-symbolic",
            "No Wi-Fi Adapter Found",
            "Make sure you have a Wi-Fi adapter plugged and turned on",
        );
    };
    let airplane = t.bus.objects(RFKILL, AIRPLANE).next();
    let grounded = airplane.is_some_and(|r| r.bool("AirplaneMode"));
    let locked = !manager
        .get::<bool>("WirelessHardwareEnabled")
        .unwrap_or(true);
    let on = manager.bool("WirelessEnabled") && !locked;
    let state = device.uint("State");
    let page = page.subtitle(match state {
        _ if !on => "",
        10 => "Unmanaged",
        20 => "Unavailable",
        40 | 50 | 70..=90 => "Connecting",
        60 => "Authentication required",
        ACTIVATED => "Connected",
        110 => "Disconnecting",
        120 => "Connection failed",
        _ => "",
    });
    let (hidden, shared) = (device.path.to_owned(), device.path.to_owned());
    // Whether the adapter can be an access point.
    let radio = t.bus.object(NETWORK, device.path, WIRELESS);
    let shares = radio.is_some_and(|w| w.uint("WirelessCapabilities") & 0x40 != 0);
    let hotspot = on.then(|| running_hotspot(&t.bus, &device)).flatten();
    let main = PreferencesGroup::new()
        .row(
            SwitchRow::new("wifi-on", "Wi-Fi")
                .subtitle(if locked {
                    "Turned off by a switch or key on this computer"
                } else {
                    ""
                })
                .active(on)
                .enabled(!locked && !grounded)
                .on_toggle(|t: &mut Tuna, on, _| {
                    let call = Call::set(NETWORK, ROOT, MANAGER, "WirelessEnabled", on);
                    t.bus.tell(call, "Couldn’t switch Wi-Fi");
                }),
        )
        .row(
            NavigationRow::new("open-wifi-saved", "Saved Networks")
                .on_activated(|t: &mut Tuna, ev| t.open("wifi-saved", ev)),
        )
        .row(
            NavigationRow::new("wifi-hidden", "Connect to Hidden Network…")
                .visible(on)
                .on_activated(move |t: &mut Tuna, _| {
                    t.network.join = Some(Join {
                        device: hidden.clone(),
                        point: None,
                        name: String::new(),
                        security: Security::Wpa,
                        user: String::new(),
                        password: String::new(),
                        domain: String::new(),
                    });
                }),
        )
        .row(
            NavigationRow::new("wifi-hotspot", "Turn On Wi-Fi Hotspot…")
                .visible(on && shares && hotspot.is_none())
                .on_activated(move |t: &mut Tuna, _| {
                    t.network.hotspot = Some(Hotspot {
                        device: shared.clone(),
                        name: gio::glib::host_name().to_string(),
                        password: random_password(),
                    });
                }),
        );
    let page = page.group(main);
    let page = match airplane {
        Some(airplane) if grounded => {
            let at = airplane.path.to_owned();
            page.group(
                PreferencesGroup::new().row(
                    SwitchRow::new("airplane", "Airplane Mode")
                        .subtitle("Disables Wi-Fi, Bluetooth and mobile broadband")
                        .active(true)
                        .enabled(!airplane.bool("HardwareAirplaneMode"))
                        .on_toggle(move |t: &mut Tuna, on, _| {
                            let call = Call::set(RFKILL, at.as_str(), AIRPLANE, "AirplaneMode", on);
                            t.bus.tell(call, "Couldn’t switch airplane mode");
                        }),
                ),
            )
        }
        _ => page,
    };
    let in_place = |icon: &str, title: &str, about: &str| {
        PreferencesGroup::new().widget(StatusPage::new(icon, title).description(about))
    };
    if grounded {
        return page.group(in_place(
            "airplane-mode-symbolic",
            "Airplane Mode On",
            "Turn off to use Wi-Fi",
        ));
    }
    if !on {
        return page.group(in_place(
            "network-wireless-disabled-symbolic",
            "Wi-Fi Off",
            "Turn on to use Wi-Fi",
        ));
    }
    if let Some((profile, name)) = hotspot {
        let (of, code) = (profile.path.to_owned(), profile.path.to_owned());
        return page.group(
            PreferencesGroup::new()
                .title("Wi-Fi Hotspot Active")
                .description("Turn off the hotspot to use Wi-Fi with this device.")
                .row(ActionRow::new("hotspot-name", "Network Name").value(name))
                .row(
                    NavigationRow::new("hotspot-share", "Show QR Code")
                        .on_activated(move |t: &mut Tuna, _| share(t, &code)),
                )
                .row(
                    ButtonRow::new("hotspot-off", "Turn Off Hotspot…")
                        .destructive()
                        .on_activated(move |t: &mut Tuna, _| {
                            t.network.question = Some(Question::StopHotspot(of.clone()));
                        }),
                ),
        );
    }
    let networks = networks(&t.bus, &device);
    page.group(
        PreferencesGroup::new()
            .title("Visible Networks")
            .title_suffix(Spinner::new(16.0))
            .rows(networks.iter().map(|n| network_row(&device, n))),
    )
}

/// How strong a network is, and whether it needs a password.
struct Strength {
    icon: &'static str,
    locked: bool,
}

impl Widget<Tuna> for Strength {
    fn build(self: Box<Self>, b: &mut adw::Build<'_, Tuna>) -> rune::El {
        let s = b.style;
        let icon = |name: &str, size: f32| adw::icon::symbolic(name, size, s.fg);
        let e = rune::row().items_end().w(24.0).h(16.0);
        let e = e.child(icon(self.icon, 16.0));
        if self.locked {
            e.child(icon("lock-small-symbolic", 8.0))
        } else {
            e
        }
    }
}

/// The words phones look for in a network's code.
fn code(name: &str, security: Security, password: &str, hidden: bool) -> String {
    let safe = |s: &str| -> String {
        let mut to = String::new();
        for c in s.chars() {
            if matches!(c, '\\' | ';' | ',' | ':' | '"') {
                to.push('\\');
            }
            to.push(c);
        }
        to
    };
    let kind = match security {
        Security::Open | Security::Enhanced => "nopass",
        Security::Wep => "WEP",
        Security::Wpa3 => "SAE",
        Security::Wpa | Security::Enterprise => "WPA",
    };
    let mut code = format!("WIFI:S:{};T:{kind};", safe(name));
    if !password.is_empty() {
        code += &format!("P:{};", safe(password));
    }
    if hidden {
        code += "H:true;";
    }
    code + ";"
}

/// Shows the code of a saved network, whose password has to be asked for.
fn share(t: &mut Tuna, of: &str) {
    let Some(c) = t.bus.object(NETWORK, of, PROFILE) else {
        return;
    };
    let ssid: Vec<u8> = c.get("802-11-wireless.ssid").unwrap_or_default();
    let name = String::from_utf8_lossy(&ssid).into_owned();
    let hidden = c.bool("802-11-wireless.hidden");
    let security = match c.string("802-11-wireless-security.key-mgmt").as_str() {
        "" => Security::Open,
        "none" => Security::Wep,
        "owe" => Security::Enhanced,
        "sae" => Security::Wpa3,
        _ => Security::Wpa,
    };
    let show = move |t: &mut Tuna, password: String| {
        t.network.share = Some(Share {
            code: code(&name, security, &password, hidden),
            name: name.clone(),
            password,
        });
    };
    if !security.needs_password() {
        return show(t, String::new());
    }
    let ask = Call::new(NETWORK, of, SAVED, "GetSecrets").args(("802-11-wireless-security",));
    t.bus.call(ask, move |t, answer, ev| {
        let all = answer.ok().and_then(|a| a.child_value(0).get::<Sections>());
        let keys = all.and_then(|mut a| a.remove("802-11-wireless-security"));
        let password = keys.and_then(|k| {
            let key = ["psk", "wep-key0"].iter().find_map(|n| k.get(*n))?;
            key.str().map(str::to_owned)
        });
        match password {
            Some(password) => show(t, password),
            None => ev.toast("Couldn’t read the password"),
        }
    });
}

fn share_dialog(share: &Share) -> Dialog<Tuna> {
    let facts = PreferencesGroup::new()
        .row(
            ActionRow::new("share-name", "Network Name")
                .subtitle(share.name.clone())
                .property(),
        )
        .row(
            ActionRow::new("share-password", "Password")
                .subtitle(share.password.clone())
                .property()
                .visible(!share.password.is_empty()),
        );
    let picture = PreferencesGroup::new().widget(Code(share.code.clone()));
    Dialog::preferences("Share Network", [picture, facts])
        .size(350.0, 0.0)
        .on_close(|t: &mut Tuna, _| t.network.share = None)
}

/// A QR code with an invitation to scan it.
struct Code(String);

impl Widget<Tuna> for Code {
    fn build(self: Box<Self>, b: &mut adw::Build<'_, Tuna>) -> rune::El {
        const SIZE: f32 = 190.0;
        let s = b.style;
        let title = rune::text("Scan to Connect").font(s.title_1()).wrap();
        let e = rune::col().w_full().items_center().gap(24.0);
        let Ok(code) = qrcode::QrCode::new(self.0.as_bytes()) else {
            return e;
        };
        // Whole pixels for each square, at twice the size for sharp screens.
        let (across, dots) = (code.width(), code.to_colors());
        let each = (SIZE as usize * 2).div_ceil(across).max(1);
        let side = across * each;
        let mut rgba = Vec::with_capacity(side * side * 4);
        for y in 0..side {
            for x in 0..side {
                let dark = dots[y / each * across + x / each] == qrcode::Color::Dark;
                let c = if dark { 0 } else { 255 };
                rgba.extend([c, c, c, 255]);
            }
        }
        let pixels = rune::Pixels::from_rgba(side as u32, side as u32, rgba);
        let picture = rune::el()
            .size(SIZE, SIZE)
            .pixels_fit(&pixels, rune::SurfaceFit::Fit);
        let card = rune::el().px(12.0).py(12.0).child(picture);
        let card = s.card(card).fill(rune::Color::WHITE);
        e.child(card.role("image").label("QR Code")).child(title)
    }
}

fn network_row(device: &Object<'_>, n: &Network<'_>) -> ActionRow<Tuna> {
    let security = Security::of(&n.best);
    let connecting = n.active && device.uint("State") < ACTIVATED;
    let strength = n.best.get("Strength").unwrap_or(0);
    let mut row = ActionRow::new(format!("ap-{}-{}", n.name, security.name()), n.name.clone())
        .prefix(Strength {
            icon: signal(strength),
            locked: security.needs_password(),
        });
    if n.active && !connecting {
        row = row.subtitle("Connected");
    }
    if connecting {
        row = row.suffix(Spinner::new(16.0));
    }
    if let Some(saved) = n.saved.as_ref().filter(|_| n.active) {
        let (of, code) = (saved.path.to_owned(), saved.path.to_owned());
        if security != Security::Enterprise {
            let id = format!("share-{}", n.name);
            let button = Button::icon(id, "qr-code-symbolic", "Share Network");
            row = row.suffix(button.on_press(move |t: &mut Tuna, _| share(t, &code)));
        }
        let id = format!("options-{}", n.name);
        let button = Button::icon(id, "cog-wheel-symbolic", "Network Options");
        row = row.suffix(button.on_press(move |t: &mut Tuna, _| edit(t, &of)));
    }
    let (at, point, name) = (
        device.path.to_owned(),
        n.best.path.to_owned(),
        n.name.clone(),
    );
    let saved = n.saved.as_ref().map(|c| c.path.to_owned());
    let on = n.active;
    row.on_activated(move |t: &mut Tuna, _| match &saved {
        Some(saved) if on => edit(t, saved),
        Some(saved) => activate(&t.bus, saved, &at),
        None => {
            let join = Join {
                device: at.clone(),
                point: Some(point.clone()),
                name: name.clone(),
                security,
                user: String::new(),
                password: String::new(),
                domain: String::new(),
            };
            if security.needs_password() {
                t.network.join = Some(join);
            } else {
                finish_join(t, &join);
            }
        }
    })
}

fn finish_join(t: &mut Tuna, join: &Join) {
    add(
        &t.bus,
        join.sections(),
        &join.device,
        join.point.as_deref(),
        "Couldn’t connect to this network",
    );
}

fn is_wifi(c: &Object<'_>) -> bool {
    c.string("connection.type") == "802-11-wireless" && c.string("802-11-wireless.mode") != "ap"
}

pub fn wifi_saved(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let mut all: Vec<_> = saved(&t.bus).filter(is_wifi).collect();
    all.sort_by_key(|c| std::cmp::Reverse(c.get::<u64>("connection.timestamp").unwrap_or(0)));
    if all.is_empty() {
        return Page::status(
            "Saved Networks",
            StatusPage::new("network-wireless-symbolic", "No Saved Networks")
                .description("Saved Wi-Fi networks will appear here"),
        );
    }
    page.group(PreferencesGroup::new().rows(all.iter().map(|c| {
        let of = c.path.to_owned();
        NavigationRow::new(format!("saved-{}", c.path), c.string("connection.id"))
            .value(if active(&t.bus, c.path).is_some() {
                "Connected"
            } else {
                ""
            })
            .on_activated(move |t: &mut Tuna, _| edit(t, &of))
    })))
}

pub fn network(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let proxy = PreferencesGroup::new().title("Proxy").row(
        NavigationRow::new("open-proxy", "Proxy")
            .icon("org.gnome.Settings-network-proxy-symbolic")
            .value(crate::proxy::state(t))
            .on_activated(|t: &mut Tuna, ev| t.open("proxy", ev)),
    );
    if manager(&t.bus).is_none() {
        let status = StatusPage::new("network-error-symbolic", "Network Unavailable");
        return Page::status(
            "Network",
            status.description(
                "An error has occurred and network cannot be used.\n\
                 Error details: NetworkManager not running.",
            ),
        );
    }
    let cards: Vec<_> = devices(&t.bus, ETHERNET)
        .filter(|d| d.bool("Managed"))
        .collect();
    let several = cards.len() > 1;
    let page = cards.iter().fold(page, |page, card| {
        let title = if several {
            format!("Wired ({})", card.string("Interface"))
        } else {
            "Wired".into()
        };
        page.group(
            PreferencesGroup::new()
                .title(title)
                .suffix(add_profile(card))
                .placeholder("Not set up")
                .rows(wired_rows(t, card)),
        )
    });
    let mut vpns: Vec<_> = saved(&t.bus)
        .filter(|c| matches!(c.string("connection.type").as_str(), "vpn" | "wireguard"))
        .collect();
    vpns.sort_by_key(|c| c.string("connection.id").to_lowercase());
    let import =
        Button::icon("vpn-import", "list-add-symbolic", "Add VPN").on_press(|_: &mut Tuna, ev| {
            let kinds: &[(&str, &[&str])] = &[("VPN Configurations", &["conf", "ovpn", "pcf"])];
            ev.open_file("Import VPN", kinds, |t: &mut Tuna, file, _| {
                t.bus.background(
                    move || import_vpn(&file),
                    |_, done, ev| match done {
                        Ok(()) => ev.toast("VPN added"),
                        Err(why) => ev.toast(why),
                    },
                );
            });
        });
    page.group(
        PreferencesGroup::new()
            .title("VPN")
            .suffix(import)
            .placeholder("Not set up")
            .rows(vpns.iter().map(|c| connection_row(t, c, "/", None))),
    )
    .group(proxy)
}

/// Which of NetworkManager's plugins a VPN's file is for.
fn vpn_kind(extension: &str, text: &str) -> Option<&'static str> {
    let line = |start: &str| text.lines().any(|l| l.trim_start().starts_with(start));
    match extension.to_lowercase().as_str() {
        "pcf" => Some("vpnc"),
        "ovpn" => Some("openvpn"),
        _ if line("[Interface]") => Some("wireguard"),
        _ if line("remote ") => Some("openvpn"),
        _ => None,
    }
}

/// Has NetworkManager's own tool read a VPN's file, as its plugins know the formats.
fn import_vpn(file: &std::path::Path) -> Result<(), String> {
    let text = std::fs::read(file).map_err(|_| "Couldn’t read the file")?;
    let extension = file.extension().unwrap_or_default().to_string_lossy();
    let kind = vpn_kind(&extension, &String::from_utf8_lossy(&text));
    let kind = kind.ok_or("This isn’t a VPN configuration Settings knows")?;
    let done = std::process::Command::new("nmcli")
        .args(["connection", "import", "type", kind, "file"])
        .arg(file)
        .output()
        .map_err(|_| "Importing needs nmcli, which isn’t installed")?;
    if done.status.success() {
        return Ok(());
    }
    let why = String::from_utf8_lossy(&done.stderr);
    let why = why.trim().trim_start_matches("Error: ");
    Err(format!("Couldn’t add the VPN: {why}"))
}

/// A saved connection with its switch and options.
/// A row to switch a saved connection and open its options, called `title` or as it is.
pub fn connection_row(
    t: &Tuna,
    c: &Object<'_>,
    device: &str,
    title: Option<&str>,
) -> ActionRow<Tuna> {
    let name = c.string("connection.id");
    let live = active(&t.bus, c.path);
    let (of, on, options) = (c.path.to_owned(), device.to_owned(), c.path.to_owned());
    let title = title.map_or_else(|| name.clone(), str::to_owned);
    ActionRow::new(format!("connection-{}", c.path), title)
        .subtitle(match live.map(|a| a.uint("State")) {
            Some(1) => "Connecting…",
            _ => "",
        })
        .suffix(
            Switch::new(format!("switch-{}", c.path), name.clone(), live.is_some()).on_toggle(
                move |t: &mut Tuna, up, _| {
                    if up {
                        activate(&t.bus, &of, &on);
                    } else {
                        deactivate(&t.bus, &of);
                    }
                },
            ),
        )
        .suffix(
            Button::icon(
                format!("options-{}", c.path),
                "cog-wheel-symbolic",
                format!("Options for {name}"),
            )
            .on_press(move |t: &mut Tuna, _| edit(t, &options)),
        )
}

/// Adds another profile for a network card, to be filled in.
fn add_profile(card: &Object<'_>) -> Button<Tuna> {
    let device = card.string("Interface");
    let id = format!("wired-add-{}", card.path);
    Button::icon(id, "list-add-symbolic", "Add Ethernet Connection").on_press(
        move |t: &mut Tuna, _| {
            let mut names = saved(&t.bus).map(|c| c.string("connection.id"));
            let name = (1..)
                .map(|n| format!("Profile {n}"))
                .find(|n| !names.any(|has| has == *n));
            let entry = |k: &str, v: Variant| (k.to_owned(), v);
            let sections: Sections = [
                (
                    "connection".to_owned(),
                    HashMap::from([
                        entry("id", name.unwrap_or_default().to_variant()),
                        entry("type", "802-3-ethernet".to_variant()),
                        entry("interface-name", device.to_variant()),
                        entry(
                            "uuid",
                            gio::glib::uuid_string_random().as_str().to_variant(),
                        ),
                    ]),
                ),
                ("802-3-ethernet".to_owned(), HashMap::new()),
            ]
            .into();
            let settings = "/org/freedesktop/NetworkManager/Settings";
            let interface = "org.freedesktop.NetworkManager.Settings";
            let call = Call::new(NETWORK, settings, interface, "AddConnection").args((sections,));
            t.bus.call(call, |t, answer, ev| match answer {
                Ok(made) => {
                    if let Some(path) = made.child_value(0).str() {
                        edit(t, path);
                    }
                }
                Err(_) => ev.toast("Couldn’t add a connection"),
            });
        },
    )
}

/// 1234567 as "1,234,567".
fn thousands(n: u32) -> String {
    let digits = n.to_string();
    let mut to = String::new();
    for (i, d) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            to.push(',');
        }
        to.push(d);
    }
    to
}

fn wired_rows(t: &Tuna, card: &Object<'_>) -> Vec<ActionRow<Tuna>> {
    let speed = t
        .bus
        .object(NETWORK, card.path, WIRED)
        .map_or(0, |w| w.uint("Speed"));
    let state = match card.uint("State") {
        0..=UNAVAILABLE => "Cable unplugged".to_owned(),
        ACTIVATED if speed > 0 => format!("Connected - {} Mb/s", thousands(speed)),
        ACTIVATED => "Connected".to_owned(),
        _ => String::new(),
    };
    let links = card.links("AvailableConnections");
    let own: Vec<_> = saved(&t.bus)
        .filter(|c| links.iter().any(|l| l == c.path))
        .collect();
    // One is just the card; several have to be told apart.
    let title = (own.len() == 1 && !state.is_empty()).then_some(state.as_str());
    let rows: Vec<_> = own
        .iter()
        .map(|c| connection_row(t, c, card.path, title))
        .collect();
    if rows.is_empty() && !state.is_empty() {
        return vec![ActionRow::new(format!("wired-{}", card.path), state)];
    }
    rows
}

/// A connection's addresses for one version of the Internet Protocol, as they are edited.
#[derive(Clone, Default, PartialEq)]
struct Addresses {
    method: String,
    address: String,
    gateway: String,
    /// Separated by commas.
    dns: String,
}

/// The details of a saved connection, and what has been changed in them.
struct Editor {
    of: String,
    ip4: Addresses,
    ip6: Addresses,
}

/// Opens the details of a saved connection.
fn edit(t: &mut Tuna, of: &str) {
    let Some(c) = t.bus.object(NETWORK, of, PROFILE) else {
        return;
    };
    let read = |ip: &str| {
        let data: Vec<HashMap<String, Variant>> =
            c.get(&format!("{ip}.address-data")).unwrap_or_default();
        let one = |d: &HashMap<String, Variant>| {
            Some(format!(
                "{}/{}",
                d.get("address")?.str()?,
                d.get("prefix")?.get::<u32>()?
            ))
        };
        Addresses {
            method: c.string(&format!("{ip}.method")),
            address: data.iter().filter_map(one).collect::<Vec<_>>().join(", "),
            gateway: c.string(&format!("{ip}.gateway")),
            dns: servers(&c, ip).join(", "),
        }
    };
    t.network.open = Some(Editor {
        of: of.into(),
        ip4: read("ipv4"),
        ip6: read("ipv6"),
    });
}

/// The name servers in a profile. Older versions only have them as numbers.
fn servers(c: &Object<'_>, ip: &str) -> Vec<String> {
    if let Some(names) = c.get::<Vec<String>>(&format!("{ip}.dns-data")) {
        return names;
    }
    if ip == "ipv4" {
        let all: Vec<u32> = c.get("ipv4.dns").unwrap_or_default();
        // The number holds the bytes in network order.
        let name = |n: u32| std::net::Ipv4Addr::from(n.to_ne_bytes()).to_string();
        return all.into_iter().map(name).collect();
    }
    let all: Vec<Vec<u8>> = c.get("ipv6.dns").unwrap_or_default();
    all.into_iter()
        .filter_map(|b| <[u8; 16]>::try_from(b).ok())
        .map(|b| std::net::Ipv6Addr::from(b).to_string())
        .collect()
}

fn list(text: &str) -> impl Iterator<Item = &str> {
    text.split([',', ' ']).filter(|s| !s.is_empty())
}

impl Addresses {
    /// The keys to save, or none if something isn't an address.
    fn keys(&self, six: bool) -> Option<Vec<(&'static str, Variant)>> {
        let ip = |s: &str| {
            s.parse::<std::net::IpAddr>()
                .ok()
                .filter(|a| a.is_ipv6() == six)
        };
        let mut keys = vec![("method", self.method.to_variant())];
        if self.method == "manual" {
            let mut data = Vec::new();
            for one in list(&self.address) {
                let (address, prefix) = one.split_once('/')?;
                let prefix: u32 = prefix.parse().ok()?;
                (prefix <= if six { 128 } else { 32 }).then_some(())?;
                let address = ip(address)?.to_string().to_variant();
                let one = [("address", address), ("prefix", prefix.to_variant())];
                data.push(HashMap::from(one));
            }
            (!data.is_empty()).then_some(())?;
            keys.push(("address-data", data.to_variant()));
            if !self.gateway.is_empty() {
                keys.push(("gateway", ip(&self.gateway)?.to_string().to_variant()));
            }
        }
        let servers: Option<Vec<_>> = list(&self.dns).map(ip).collect();
        let servers = servers?;
        if servers.is_empty()
            || matches!(self.method.as_str(), "disabled" | "ignore" | "link-local")
        {
            return Some(keys);
        }
        // The old form, which every version reads.
        keys.push(if six {
            let bytes = |a: &std::net::IpAddr| match a {
                std::net::IpAddr::V6(a) => a.octets().to_vec(),
                std::net::IpAddr::V4(_) => Vec::new(),
            };
            (
                "dns",
                servers.iter().map(bytes).collect::<Vec<_>>().to_variant(),
            )
        } else {
            let number = |a: &std::net::IpAddr| match a {
                std::net::IpAddr::V4(a) => u32::from_ne_bytes(a.octets()),
                std::net::IpAddr::V6(_) => 0,
            };
            (
                "dns",
                servers.iter().map(number).collect::<Vec<_>>().to_variant(),
            )
        });
        Some(keys)
    }
}

/// Saves a changed copy of a connection. Passwords aren't in it; NetworkManager keeps them.
pub fn update(t: &mut Tuna, of: &str, change: impl FnOnce(&mut Sections)) {
    let Some(mut sections) = t.bus.object(NETWORK, of, PROFILE).map(|c| c.sections()) else {
        return;
    };
    change(&mut sections);
    let call = Call::new(NETWORK, of, SAVED, "Update").args((sections,));
    t.bus.tell(call, "Couldn’t save this connection");
}

pub fn set(sections: &mut Sections, section: &str, key: &str, value: impl ToVariant) {
    sections
        .entry(section.into())
        .or_default()
        .insert(key.into(), value.to_variant());
}

/// The dialog of whatever is open.
pub fn dialog(t: &Tuna) -> Option<Dialog<Tuna>> {
    let n = &t.network;
    if let Some(join) = &n.join {
        return Some(join_dialog(join));
    }
    if let Some(hotspot) = &n.hotspot {
        return Some(hotspot_dialog(hotspot));
    }
    if let Some(share) = &n.share {
        return Some(share_dialog(share));
    }
    details(t, n.open.as_ref()?)
}

fn join_dialog(join: &Join) -> Dialog<Tuna> {
    fn typed(row: EntryRow<Tuna>, text: &str, put: fn(&mut Join, String)) -> EntryRow<Tuna> {
        row.text(text).on_change(move |t: &mut Tuna, text, _| {
            if let Some(join) = &mut t.network.join {
                put(join, text);
            }
        })
    }
    let hidden = join.point.is_none();
    let enterprise = join.security == Security::Enterprise;
    let mut fields = PreferencesGroup::new();
    if hidden {
        let kinds = [
            ("open", "None"),
            ("wpa", "WPA/WPA2"),
            ("wpa3", "WPA3"),
            ("enterprise", "Enterprise"),
        ];
        let now = match join.security {
            Security::Open | Security::Enhanced => "open",
            Security::Wpa3 => "wpa3",
            Security::Enterprise => "enterprise",
            Security::Wpa | Security::Wep => "wpa",
        };
        fields = fields
            .row(typed(
                EntryRow::new("join-name", "Network Name"),
                &join.name,
                |j, s| j.name = s,
            ))
            .row(
                ComboRow::new("join-security", "Security", kinds)
                    .selected(now)
                    .on_select(|t: &mut Tuna, id, _| {
                        if let Some(join) = &mut t.network.join {
                            join.security = match id.as_str() {
                                "open" => Security::Open,
                                "wpa3" => Security::Wpa3,
                                "enterprise" => Security::Enterprise,
                                _ => Security::Wpa,
                            };
                        }
                    }),
            );
    } else {
        fields = fields.description(format!("“{}” needs a password.", join.name));
    }
    if enterprise {
        fields = fields.row(typed(
            EntryRow::new("join-user", "Username"),
            &join.user,
            |j, s| j.user = s,
        ));
    }
    if join.security.needs_password() {
        let row = EntryRow::new("join-password", "Password").secret();
        fields = fields.row(typed(row, &join.password, |j, s| j.password = s));
    }
    let mut groups = vec![fields];
    if enterprise {
        groups.push(
            PreferencesGroup::new()
                .description(
                    "Enter the server’s domain to make sure you are talking to the real network. \
                     Without it, a fake one could collect your password.",
                )
                .row(typed(
                    EntryRow::new("join-domain", "Domain"),
                    &join.domain,
                    |j, s| j.domain = s,
                )),
        );
    }
    groups.push(
        PreferencesGroup::new().row(
            ButtonRow::new("join-connect", "Connect")
                .enabled(join.ready())
                .on_activated(|t: &mut Tuna, _| {
                    if let Some(join) = t.network.join.take_if(|j| j.ready()) {
                        finish_join(t, &join);
                    }
                }),
        ),
    );
    let title = if hidden {
        "Connect to Hidden Network"
    } else {
        "Connect to Network"
    };
    Dialog::preferences(title, groups)
        .size(420.0, 0.0)
        .on_close(|t: &mut Tuna, _| t.network.join = None)
}

/// Twelve letters and digits without look-alikes.
pub fn random_password() -> String {
    const LETTERS: &[u8] = b"abcdefghjkmnpqrstuvwxyz23456789";
    let random = gio::glib::uuid_string_random().replace('-', "");
    // Two hex digits give 256 values: near enough to even over 31 letters for a password this long.
    (0..12)
        .filter_map(|i| u8::from_str_radix(random.get(i * 2..i * 2 + 2)?, 16).ok())
        .map(|b| char::from(LETTERS[b as usize % LETTERS.len()]))
        .collect()
}

fn hotspot_dialog(hotspot: &Hotspot) -> Dialog<Tuna> {
    let name_fits = (1..=32).contains(&hotspot.name.len());
    let password_fits = (8..=63).contains(&hotspot.password.len());
    let problem = match (name_fits, password_fits) {
        (false, _) => "The name must have 1 to 32 characters.",
        (_, false) => "The password must have 8 to 63 characters.",
        _ => "",
    };
    let details = PreferencesGroup::new()
        .title("Hotspot Details")
        .description(problem)
        .row(
            EntryRow::new("hotspot-ssid", "Network Name")
                .text(hotspot.name.clone())
                .on_change(|t: &mut Tuna, text, _| {
                    if let Some(h) = &mut t.network.hotspot {
                        h.name = text;
                    }
                }),
        )
        .row(
            // Shown, since it has to be told to others.
            EntryRow::new("hotspot-password", "Password")
                .text(hotspot.password.clone())
                .suffix(
                    Button::icon(
                        "hotspot-random",
                        "view-refresh-symbolic",
                        "Generate Random Password",
                    )
                    .style(ButtonStyle::Flat)
                    .on_press(|t: &mut Tuna, _| {
                        if let Some(h) = &mut t.network.hotspot {
                            h.password = random_password();
                        }
                    }),
                )
                .on_change(|t: &mut Tuna, text, _| {
                    if let Some(h) = &mut t.network.hotspot {
                        h.password = text;
                    }
                }),
        );
    let about = PreferencesGroup::new().description(
        "Wi-Fi hotspot allows others to share your internet connection, by creating a Wi-Fi \
         network that they can connect to. To do this, you must have an internet connection \
         through a source other than Wi-Fi.",
    );
    let start = ButtonRow::new("hotspot-on", "Turn On")
        .enabled(name_fits && password_fits)
        .on_activated(|t: &mut Tuna, _| {
            if let Some(h) = t.network.hotspot.take() {
                start_hotspot(t, &h);
            }
        });
    Dialog::preferences(
        "Wi-Fi Hotspot",
        [about, details, PreferencesGroup::new().row(start)],
    )
    .size(460.0, 0.0)
    .on_close(|t: &mut Tuna, _| t.network.hotspot = None)
}

fn start_hotspot(t: &mut Tuna, h: &Hotspot) {
    let mut all = Sections::new();
    set(&mut all, "connection", "id", "Hotspot");
    set(&mut all, "connection", "type", "802-11-wireless");
    set(&mut all, "connection", "autoconnect", false);
    set(
        &mut all,
        "802-11-wireless",
        "ssid",
        h.name.as_bytes().to_vec(),
    );
    set(&mut all, "802-11-wireless", "mode", "ap");
    set(&mut all, "802-11-wireless-security", "key-mgmt", "wpa-psk");
    set(
        &mut all,
        "802-11-wireless-security",
        "psk",
        h.password.as_str(),
    );
    set(&mut all, "ipv4", "method", "shared");
    set(&mut all, "ipv6", "method", "ignore");
    // The last hotspot is replaced, not kept beside the new one.
    let old: Vec<_> = saved(&t.bus)
        .filter(|c| {
            c.string("802-11-wireless.mode") == "ap" && c.string("connection.id") == "Hotspot"
        })
        .map(|c| c.path.to_owned())
        .collect();
    for old in old {
        t.bus.call(
            Call::new(NETWORK, old, SAVED, "Delete"),
            |_, _: Answer, _| {},
        );
    }
    add(&t.bus, all, &h.device, None, "Couldn’t turn on the hotspot");
}

fn details(t: &Tuna, editor: &Editor) -> Option<Dialog<Tuna>> {
    let c = t.bus.object(NETWORK, &editor.of, PROFILE)?;
    let live = active(&t.bus, &editor.of);
    let device = live.and_then(|a| a.links("Devices").into_iter().next());
    let mut facts: Vec<(&str, String)> = Vec::new();
    if let Some(device) = &device {
        if let Some(radio) = t.bus.object(NETWORK, device, WIRELESS) {
            let point = radio.link("ActiveAccessPoint");
            if let Some(point) = point
                .as_deref()
                .and_then(|p| t.bus.object(NETWORK, p, POINT))
            {
                facts.push((
                    "Signal Strength",
                    format!("{}%", point.get::<u8>("Strength").unwrap_or(0)),
                ));
                facts.push((
                    "Frequency",
                    format!("{:.1} GHz", f64::from(point.uint("Frequency")) / 1000.0),
                ));
                facts.push(("Security", Security::of(&point).name().into()));
            }
            if radio.uint("Bitrate") > 0 {
                facts.push((
                    "Link Speed",
                    format!("{} Mb/s", radio.uint("Bitrate") / 1000),
                ));
            }
        }
        if let Some(device) = t.bus.object(NETWORK, device, DEVICE) {
            for (link, interface, address) in [
                ("Ip4Config", IP4, "IPv4 Address"),
                ("Ip6Config", IP6, "IPv6 Address"),
            ] {
                let link = device.link(link);
                let Some(ip) = link
                    .as_deref()
                    .and_then(|l| t.bus.object(NETWORK, l, interface))
                else {
                    continue;
                };
                facts.push((address, field(&ip, "AddressData", "address").join(", ")));
                if interface == IP4 {
                    facts.push(("Default Route", ip.string("Gateway")));
                    facts.push(("DNS", field(&ip, "NameserverData", "address").join(", ")));
                }
            }
            facts.push(("Hardware Address", device.string("HwAddress")));
        }
    }
    let about = PreferencesGroup::new().rows(
        facts
            .into_iter()
            .filter(|(_, value)| !value.is_empty())
            .map(|(title, value)| ActionRow::new(format!("detail-{title}"), title).value(value)),
    );
    let kind = c.string("connection.type");
    let (auto, metered) = (editor.of.clone(), editor.of.clone());
    let options = PreferencesGroup::new()
        .row(
            SwitchRow::new("edit-auto", "Connect Automatically")
                .active(c.get("connection.autoconnect").unwrap_or(true))
                .visible(kind != "vpn")
                .on_toggle(move |t: &mut Tuna, on, _| {
                    update(t, &auto, |s| set(s, "connection", "autoconnect", on));
                }),
        )
        .row(
            SwitchRow::new("edit-metered", "Metered Connection")
                .subtitle("Has data limits or can incur charges: updates and other large downloads won’t start by themselves")
                .active(matches!(c.get::<i32>("connection.metered"), Some(1)))
                .on_toggle(move |t: &mut Tuna, on, _| {
                    // 0 lets NetworkManager guess, e.g. for a phone's hotspot.
                    update(t, &metered, |s| set(s, "connection", "metered", i32::from(on)));
                }),
        );
    let ip4 = [
        ("auto", "Automatic (DHCP)"),
        ("link-local", "Link-Local Only"),
        ("manual", "Manual"),
        ("shared", "Shared to Other Computers"),
        ("disabled", "Off"),
    ];
    let ip6 = [
        ("auto", "Automatic"),
        ("dhcp", "Automatic, DHCP Only"),
        ("link-local", "Link-Local Only"),
        ("manual", "Manual"),
        ("shared", "Shared to Other Computers"),
        ("ignore", "Not Managed"),
        ("disabled", "Off"),
    ];
    let valid = editor.ip4.keys(false).is_some() && editor.ip6.keys(true).is_some();
    let save = PreferencesGroup::new()
        .description(if valid {
            ""
        } else {
            "One of the addresses isn’t complete."
        })
        .row(
            ButtonRow::new("edit-save", "Save Addresses")
                .enabled(valid)
                .on_activated(save_addresses),
        );
    let forget = editor.of.clone();
    let remove = PreferencesGroup::new().row(
        ButtonRow::new(
            "edit-forget",
            if kind == "802-11-wireless" {
                "Forget Network…"
            } else {
                "Remove Connection…"
            },
        )
        .destructive()
        .on_activated(move |t: &mut Tuna, _| {
            t.network.question = Some(Question::Forget(forget.clone()));
        }),
    );
    let groups = [
        about,
        options,
        addresses("ip4", "IPv4", &editor.ip4, &ip4, |e| &mut e.ip4),
        addresses("ip6", "IPv6", &editor.ip6, &ip6, |e| &mut e.ip6),
        save,
        remove,
    ];
    Some(
        Dialog::preferences(c.string("connection.id"), groups)
            .size(520.0, 480.0)
            .on_close(|t: &mut Tuna, _| t.network.open = None),
    )
}

/// One field of each entry in a list of dictionaries.
fn field(object: &Object<'_>, property: &str, key: &str) -> Vec<String> {
    let all: Vec<HashMap<String, Variant>> = object.get(property).unwrap_or_default();
    all.iter()
        .filter_map(|d| Some(d.get(key)?.str()?.to_owned()))
        .collect()
}

fn addresses(
    key: &'static str,
    title: &str,
    now: &Addresses,
    methods: &[(&str, &str)],
    part: fn(&mut Editor) -> &mut Addresses,
) -> PreferencesGroup<Tuna> {
    let entry = |name: &str, title: &str, text: &str, put: fn(&mut Addresses, String)| {
        EntryRow::new(format!("{key}-{name}"), title)
            .text(text)
            .on_change(move |t: &mut Tuna, text, _| {
                if let Some(editor) = &mut t.network.open {
                    put(part(editor), text);
                }
            })
    };
    let manual = now.method == "manual";
    let sample = if key == "ip4" {
        "Address (such as 192.168.1.5/24)"
    } else {
        "Address (such as 2001:db8::5/64)"
    };
    PreferencesGroup::new()
        .title(title)
        .row(
            ComboRow::new(format!("{key}-method"), "Method", methods.iter().copied())
                .selected(now.method.clone())
                .on_select(move |t: &mut Tuna, id, _| {
                    if let Some(editor) = &mut t.network.open {
                        part(editor).method = id;
                    }
                }),
        )
        .row(entry("address", sample, &now.address, |a, s| a.address = s).visible(manual))
        .row(entry("gateway", "Gateway", &now.gateway, |a, s| a.gateway = s).visible(manual))
        .row(
            entry(
                "dns",
                if manual { "DNS" } else { "Additional DNS" },
                &now.dns,
                |a, s| a.dns = s,
            )
            .visible(matches!(now.method.as_str(), "auto" | "dhcp" | "manual")),
        )
}

fn save_addresses(t: &mut Tuna, ev: &mut Event<'_>) {
    let Some(editor) = &t.network.open else {
        return;
    };
    let (Some(ip4), Some(ip6)) = (editor.ip4.keys(false), editor.ip6.keys(true)) else {
        return;
    };
    let of = editor.of.clone();
    let live = active(&t.bus, &of).is_some();
    update(t, &of, |sections| {
        for (section, keys) in [("ipv4", ip4), ("ipv6", ip6)] {
            let old = sections.entry(section.into()).or_default();
            for gone in ["addresses", "address-data", "gateway", "dns", "dns-data"] {
                old.remove(gone);
            }
            old.extend(keys.into_iter().map(|(k, v)| (k.to_owned(), v)));
        }
    });
    t.network.open = None;
    if live {
        ev.toast("Saved. Reconnect to use the new addresses.");
    }
}

/// The question being asked.
pub fn question(t: &Tuna) -> Option<AlertDialog<Tuna>> {
    let (heading, body, label, of, stop) = match t.network.question.as_ref()? {
        Question::Forget(of) => {
            let name = t.bus.object(NETWORK, of, PROFILE)?.string("connection.id");
            let body = "Its password and any options you have set will be lost.";
            (
                format!("Forget “{name}”?"),
                body,
                "Forget",
                of.clone(),
                false,
            )
        }
        Question::StopHotspot(of) => {
            let body = "Turning off will disconnect any devices that are using the hotspot.";
            (
                "Turn Off Hotspot?".into(),
                body,
                "Turn Off",
                of.clone(),
                true,
            )
        }
    };
    Some(
        AlertDialog::new(heading, body)
            .response("cancel", "Cancel", ResponseStyle::Default)
            .response("yes", label, ResponseStyle::Destructive)
            .on_response(move |t: &mut Tuna, answer, _| {
                t.network.question = None;
                if answer != "yes" {
                    return;
                }
                if stop {
                    return deactivate(&t.bus, &of);
                }
                t.network.open = None;
                let call = Call::new(NETWORK, of.as_str(), SAVED, "Delete");
                t.bus.tell(call, "Couldn’t forget this network");
            }),
    )
}

/// One Wi-Fi and one wired adapter, three networks and three saved connections.
#[cfg(test)]
pub fn sample(bus: &mut Bus) {
    let text = |s: &str| s.to_variant();
    let yes = true.to_variant();
    let paths = |all: &[&str]| all.iter().map(|p| path(p)).collect::<Vec<_>>().to_variant();
    bus.put(
        NETWORK,
        ROOT,
        MANAGER,
        [
            ("WirelessEnabled", yes.clone()),
            ("WwanEnabled", yes.clone()),
        ],
    );
    let device = [
        ("DeviceType", WIFI.to_variant()),
        ("State", ACTIVATED.to_variant()),
    ];
    bus.put(NETWORK, "/d/1", DEVICE, device);
    let radio = [
        ("AccessPoints", paths(&["/ap/1", "/ap/2", "/ap/3", "/ap/4"])),
        ("ActiveAccessPoint", path("/ap/1").to_variant()),
        ("WirelessCapabilities", 0x40u32.to_variant()),
    ];
    bus.put(NETWORK, "/d/1", WIRELESS, radio);
    for (at, name, strength, keys) in [
        ("/ap/1", "Home", 40u8, 0x100u32),
        ("/ap/2", "Home", 90, 0x100),
        ("/ap/3", "Café", 60, 0),
        ("/ap/4", "Office", 70, 0x100),
    ] {
        let point = [
            ("Ssid", name.as_bytes().to_vec().to_variant()),
            ("Strength", strength.to_variant()),
            ("RsnFlags", keys.to_variant()),
        ];
        bus.put(NETWORK, at, POINT, point);
    }
    let home = [
        ("connection.id", text("Home")),
        ("connection.type", text("802-11-wireless")),
        ("802-11-wireless.ssid", b"Home".to_vec().to_variant()),
        ("ipv4.method", text("auto")),
        ("ipv6.method", text("auto")),
    ];
    bus.put(NETWORK, "/s/1", PROFILE, home);
    let live = [
        ("Connection", path("/s/1").to_variant()),
        ("State", 2u32.to_variant()),
    ];
    bus.put(NETWORK, "/a/1", ACTIVE, live);
    let card = [
        ("DeviceType", ETHERNET.to_variant()),
        ("State", 30u32.to_variant()),
        ("Managed", yes),
        ("AvailableConnections", paths(&["/s/2"])),
    ];
    bus.put(NETWORK, "/d/2", DEVICE, card);
    for (at, name, kind) in [
        ("/s/2", "Wired 1", "802-3-ethernet"),
        ("/s/3", "Work", "vpn"),
    ] {
        let saved = [
            ("connection.id", text(name)),
            ("connection.type", text(kind)),
        ];
        bus.put(NETWORK, at, PROFILE, saved);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vpn_files() {
        assert_eq!(vpn_kind("conf", "# x\n[Interface]\n"), Some("wireguard"));
        assert_eq!(vpn_kind("conf", "client\nremote a 1\n"), Some("openvpn"));
        assert_eq!(vpn_kind("OVPN", ""), Some("openvpn"));
        assert_eq!(vpn_kind("conf", "a = b"), None);
    }

    /// Needs a NetworkManager that may be changed: `VPN_FILE=FILE`.
    #[test]
    fn imports_with_a_real_networkmanager() {
        match std::env::var_os("VPN_FILE") {
            Some(file) => import_vpn(file.as_ref()).expect("imported"),
            None => println!("not checked: VPN_FILE isn't set"),
        }
    }

    #[test]
    fn codes_are_escaped() {
        let code = code("a;b", Security::Wpa, "p:\\q", false);
        assert_eq!(code, "WIFI:S:a\\;b;T:WPA;P:p\\:\\\\q;;");
        assert_eq!(thousands(1_000), "1,000");
        assert_eq!(thousands(100), "100");
    }

    #[test]
    fn same_names_are_one_network() {
        let mut bus = Bus::fake();
        sample(&mut bus);
        let device = devices(&bus, WIFI).next().expect("an adapter");
        let all = networks(&bus, &device);
        let names: Vec<_> = all
            .iter()
            .map(|n| (n.name.as_str(), n.best.path, n.active))
            .collect();
        // The one in use represents its name, though another access point is stronger.
        assert_eq!(
            names,
            [
                ("Home", "/ap/1", true),
                ("Café", "/ap/3", false),
                ("Office", "/ap/4", false)
            ]
        );
    }

    #[test]
    fn addresses_are_checked() {
        let mut a = Addresses {
            method: "auto".into(),
            ..Default::default()
        };
        assert_eq!(a.keys(false).map(|k| k.len()), Some(1));
        a.method = "manual".into();
        assert!(a.keys(false).is_none(), "an address is needed");
        a.address = "10.0.0.2/33".into();
        assert!(a.keys(false).is_none());
        a.address = "10.0.0.2/24, 10.0.0.3/24".into();
        a.dns = "1.1.1.1".into();
        let keys = a.keys(false).expect("valid addresses");
        assert_eq!(
            keys.iter().map(|k| k.0).collect::<Vec<_>>(),
            ["method", "address-data", "dns"]
        );
        assert!(a.keys(true).is_none(), "those aren't IPv6");
        a.gateway = "nowhere".into();
        assert!(a.keys(false).is_none());
    }
}
