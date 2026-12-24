//! The Bluetooth panel: BlueZ's adapter and devices, and the agent that answers it while pairing.

use adw::prelude::*;
#[cfg(test)]
use gio::glib::prelude::*;

use crate::Tuna;
use crate::agent::{self, Ask};
use crate::bus::{BLUEZ, Bus, Call, Object, RFKILL, path};

const ADAPTER: &str = "org.bluez.Adapter1";
const DEVICE: &str = "org.bluez.Device1";
const BATTERY: &str = "org.bluez.Battery1";
const SWITCH: &str = "org.gnome.SettingsDaemon.Rfkill";

/// What the panel remembers between frames.
#[derive(Default)]
pub struct State {
    /// The device whose dialog is open.
    open: Option<String>,
    /// Devices a call is under way for.
    busy: Vec<String>,
    /// The device being asked about removing.
    forgetting: Option<String>,
    /// What the device being paired wants to know.
    pub ask: Option<Ask>,
    /// The device being paired.
    pairing: Option<String>,
}

fn adapter(bus: &Bus) -> Option<Object<'_>> {
    // BlueZ lists `hci0` before `hci1`; the last one is what was plugged in last.
    bus.objects(BLUEZ, ADAPTER).last()
}

fn airplane(bus: &Bus) -> Option<Object<'_>> {
    bus.objects(RFKILL, SWITCH).next()
}

/// The devices worth showing: those with a name, set-up ones first.
fn devices(bus: &Bus) -> Vec<Object<'_>> {
    let mut all: Vec<_> = bus
        .objects(BLUEZ, DEVICE)
        .filter(|d| known(d) || (d.get::<String>("Name").is_some() && !d.bool("Blocked")))
        .collect();
    let name = |d: &Object<'_>| d.string("Alias").to_lowercase();
    all.sort_by_key(|d| (!d.bool("Connected"), !known(d), name(d)));
    all
}

fn known(device: &Object<'_>) -> bool {
    device.bool("Paired") || device.bool("Trusted")
}

/// What kind of device it is, for people.
fn kind(device: &Object<'_>) -> &'static str {
    match device.string("Icon").as_str() {
        "phone" => "Phone",
        "modem" => "Modem",
        "computer" => "Computer",
        "network-wireless" => "Network",
        "audio-headset" => "Headset",
        "audio-headphones" => "Headphones",
        "audio-card" => "Audio device",
        "input-keyboard" => "Keyboard",
        "input-mouse" => "Mouse",
        "input-gaming" => "Joypad",
        "input-tablet" => "Tablet",
        "camera-photo" | "camera-video" => "Camera",
        "printer" => "Printer",
        "multimedia-player" => "Media player",
        "scanner" => "Scanner",
        "video-display" => "Display",
        _ => "Unknown",
    }
}

fn turn(t: &mut Tuna, on: bool) {
    if let Some(rfkill) = airplane(&t.bus) {
        let off = Call::set(RFKILL, rfkill.path, SWITCH, "BluetoothAirplaneMode", !on);
        t.bus.tell(off, "Couldn’t switch Bluetooth");
        // Airplane mode can be on with Bluetooth's own switch off; BlueZ follows either way.
    }
    if let Some(adapter) = adapter(&t.bus).filter(|_| on || airplane(&t.bus).is_none()) {
        let power = Call::set(BLUEZ, adapter.path, ADAPTER, "Powered", on);
        t.bus.call(power, |t, _, _| t.enter());
    }
}

/// Looks for devices, and lets them find this computer, while the panel is open.
pub fn scan(t: &Tuna, on: bool) {
    let Some(adapter) = adapter(&t.bus).filter(|a| a.bool("Powered")) else {
        return;
    };
    if adapter.bool("Discovering") != on {
        let method = if on {
            "StartDiscovery"
        } else {
            "StopDiscovery"
        };
        // Another program may be scanning too, or this one never was: neither is a problem.
        t.bus.call(
            Call::new(BLUEZ, adapter.path, ADAPTER, method),
            |_, _, _| {},
        );
    }
    if adapter.bool("Discoverable") != on {
        let visible = Call::set(BLUEZ, adapter.path, ADAPTER, "Discoverable", on);
        t.bus.call(visible, |_, _, _| {});
    }
}

/// Calls a device, and shows a spinner on it until it answers.
fn call(t: &mut Tuna, device: &str, method: &'static str, problem: &'static str) {
    if t.bluetooth.busy.iter().any(|d| d == device) {
        return;
    }
    t.bluetooth.busy.push(device.into());
    let of = device.to_owned();
    t.bus.call(
        Call::new(BLUEZ, device, DEVICE, method),
        move |t, answer, ev| {
            t.bluetooth.busy.retain(|d| *d != of);
            if answer.is_err() {
                ev.toast(problem);
            }
        },
    );
}

/// Pairs with a device, then trusts and connects it.
fn set_up(t: &mut Tuna, device: &str) {
    if t.bluetooth.pairing.is_some() || t.bluetooth.busy.iter().any(|d| d == device) {
        return;
    }
    agent::register(&t.bus);
    t.bluetooth.busy.push(device.into());
    t.bluetooth.pairing = Some(device.into());
    let of = device.to_owned();
    t.bus.call(
        Call::new(BLUEZ, device, DEVICE, "Pair"),
        move |t, answer, ev| {
            t.bluetooth.busy.retain(|d| *d != of);
            t.bluetooth.pairing = None;
            t.bluetooth.ask = None;
            if answer.is_err() {
                return ev.toast("Couldn’t pair with this device");
            }
            let trust = Call::set(BLUEZ, of.as_str(), DEVICE, "Trusted", true);
            t.bus.call(trust, |_, _, _| {});
            call(t, &of, "Connect", "Paired, but couldn’t connect");
        },
    );
}

pub fn panel(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let rfkill = airplane(&t.bus);
    let status = |icon: &str, title: &str, about: &str| {
        Page::status("Bluetooth", StatusPage::new(icon, title).description(about))
    };
    let hardware = rfkill.is_some_and(|r| r.bool("BluetoothHardwareAirplaneMode"));
    if !hardware && crate::network::grounded(&t.bus) {
        let status = StatusPage::new("airplane-mode-symbolic", "Airplane Mode is On")
            .description("Bluetooth is disabled when airplane mode is on")
            .button(crate::network::airplane_off("bluetooth-airplane"));
        return Page::status("Bluetooth", status).header_end(power(false).enabled(false));
    }
    let Some(adapter) = adapter(&t.bus) else {
        // Some computers unplug the adapter while it is switched off.
        if rfkill
            .is_some_and(|r| r.bool("BluetoothAirplaneMode") && r.bool("BluetoothHasAirplaneMode"))
        {
            return off();
        }
        return status(
            "bluetooth-hardware-disabled-symbolic",
            "No Bluetooth Found",
            "Plug in a dongle to use Bluetooth",
        );
    };
    if hardware {
        return status(
            "airplane-mode-symbolic",
            "Hardware Airplane Mode is On",
            "Turn off the Airplane mode switch to enable Bluetooth",
        );
    }
    if !adapter.bool("Powered") {
        return off();
    }
    let row = |device: &Object<'_>| {
        let (path, set) = (device.path.to_owned(), known(device));
        let state = match (device.bool("Connected"), set) {
            (true, _) => "Connected",
            (false, true) => "Disconnected",
            (false, false) => "Not Set Up",
        };
        let row = ActionRow::new(path.clone(), device.string("Alias"));
        let row = if t.bluetooth.busy.iter().any(|d| d == device.path) {
            row.suffix(Spinner::new(16.0))
        } else {
            row.value(state)
        };
        row.on_activated(move |t: &mut Tuna, _| {
            if set {
                t.bluetooth.open = Some(path.clone());
            } else {
                set_up(t, &path);
            }
        })
    };
    let devices = devices(&t.bus);
    let list = PreferencesGroup::new()
        .title("Devices")
        .rows(devices.iter().map(row));
    let list = if adapter.bool("Discovering") {
        list.suffix(Spinner::new(16.0))
    } else {
        list
    };
    let list = if devices.is_empty() {
        list.placeholder("Searching for devices…")
    } else {
        list
    };
    let name = adapter.string("Alias");
    page.header_end(power(true))
        .description(format!(
            "Visible as “{name}” and available for Bluetooth file transfers. Transferred files \
             are placed in the Downloads folder."
        ))
        .description_link("Downloads", |t: &mut Tuna, _| {
            let folder = gio::glib::user_special_dir(gio::glib::UserDirectory::Downloads);
            if let Some(folder) = folder {
                let folder = folder.to_string_lossy().into_owned();
                t.bus.run(vec!["gio".into(), "open".into(), folder]);
            }
        })
        .group(list)
}

/// The switch in the header bar.
fn power(on: bool) -> Switch<Tuna> {
    Switch::new("bluetooth-on", "Bluetooth", on).on_toggle(|t: &mut Tuna, on, _| turn(t, on))
}

fn off() -> Page<Tuna> {
    let status = StatusPage::new("bluetooth-active-symbolic", "Bluetooth Turned Off");
    let about = "Turn on to connect devices and receive file transfers";
    Page::status("Bluetooth", status.description(about)).header_end(power(false))
}

/// The open device's dialog.
pub fn dialog(t: &Tuna) -> Option<Dialog<Tuna>> {
    if let Some(ask) = &t.bluetooth.ask {
        let device = t.bluetooth.pairing.as_deref();
        let device = device.and_then(|d| t.bus.object(BLUEZ, d, DEVICE));
        let name = device.map_or_else(|| "A device".into(), |d| d.string("Alias"));
        return Some(agent::dialog(ask, &name));
    }
    let path = t.bluetooth.open.as_deref()?;
    let device = t.bus.object(BLUEZ, path, DEVICE)?;
    let busy = t.bluetooth.busy.iter().any(|d| d == path);
    let (of, connected) = (path.to_owned(), device.bool("Connected"));
    let connection = SwitchRow::new("device-connection", "Connection")
        .active(connected != busy)
        .enabled(!busy)
        .on_toggle(move |t: &mut Tuna, on, _| {
            let (method, problem) = if on {
                ("Connect", "Couldn’t connect")
            } else {
                ("Disconnect", "Couldn’t disconnect")
            };
            call(t, &of, method, problem);
        });
    let fact = |key: &str, title: &str, value: String| {
        ActionRow::new(format!("device-{key}"), title)
            .visible(!value.is_empty())
            .value(value)
    };
    let battery = t.bus.object(BLUEZ, path, BATTERY);
    let battery = battery.and_then(|b| b.get::<u8>("Percentage"));
    let more = match device.string("Icon").as_str() {
        "input-mouse" => Some(("mouse", "Mouse & Touchpad Settings")),
        "input-keyboard" => Some(("keyboard", "Keyboard Settings")),
        icon if icon.starts_with("audio") => Some(("sound", "Sound Settings")),
        _ => None,
    };
    let more = more.map(|(id, title)| {
        NavigationRow::new("device-settings", title).on_activated(move |t: &mut Tuna, ev| {
            t.bluetooth.open = None;
            t.open(id, ev);
        })
    });
    let forget = path.to_owned();
    let groups = [
        PreferencesGroup::new().row(connection),
        PreferencesGroup::new()
            .row(fact(
                "battery",
                "Battery",
                battery.map_or_else(String::new, |b| format!("{b}%")),
            ))
            .row(fact(
                "paired",
                "Paired",
                if device.bool("Paired") { "Yes" } else { "No" }.into(),
            ))
            .row(fact("type", "Type", kind(&device).into()))
            .row(fact("address", "Address", device.string("Address"))),
        PreferencesGroup::new().rows(more),
        PreferencesGroup::new().row(
            ButtonRow::new("device-forget", "Forget Device…")
                .destructive()
                .on_activated(move |t: &mut Tuna, _| t.bluetooth.forgetting = Some(forget.clone())),
        ),
    ];
    let dialog = Dialog::preferences(device.string("Alias"), groups).size(420.0, 0.0);
    Some(dialog.on_close(|t: &mut Tuna, _| t.bluetooth.open = None))
}

/// The question before a device is forgotten.
pub fn question(t: &Tuna) -> Option<AlertDialog<Tuna>> {
    let of = t.bluetooth.forgetting.as_deref()?;
    let device = t.bus.object(BLUEZ, of, DEVICE)?;
    let body = "The device will have to be set up again before the next use.";
    let of = of.to_owned();
    Some(
        AlertDialog::new(format!("Forget “{}”?", device.string("Alias")), body)
            .response("cancel", "Cancel", ResponseStyle::Default)
            .response("forget", "Forget", ResponseStyle::Destructive)
            .on_response(move |t: &mut Tuna, answer, _| {
                t.bluetooth.forgetting = None;
                if answer != "forget" {
                    return;
                }
                t.bluetooth.open = None;
                if let Some(adapter) = adapter(&t.bus) {
                    let call = Call::new(BLUEZ, adapter.path, ADAPTER, "RemoveDevice");
                    t.bus
                        .tell(call.args((path(&of),)), "Couldn’t forget this device");
                }
            }),
    )
}

/// An adapter and two devices.
#[cfg(test)]
pub fn sample(bus: &mut Bus) {
    let text = |s: &str| s.to_variant();
    let adapter = [("Alias", text("tuna")), ("Powered", true.to_variant())];
    bus.put(BLUEZ, "/org/bluez/hci0", ADAPTER, adapter);
    let mouse = [
        ("Alias", text("Mouse")),
        ("Icon", text("input-mouse")),
        ("Paired", true.to_variant()),
        ("Connected", true.to_variant()),
        ("Address", text("AA:BB")),
    ];
    bus.put(BLUEZ, "/org/bluez/hci0/dev_1", DEVICE, mouse);
    let new = [
        ("Alias", text("Buds")),
        ("Name", text("Buds")),
        ("Icon", text("audio-headset")),
    ];
    bus.put(BLUEZ, "/org/bluez/hci0/dev_2", DEVICE, new);
    // No name: only an address, which isn't worth a row.
    bus.put(
        BLUEZ,
        "/org/bluez/hci0/dev_3",
        DEVICE,
        [("Alias", text("CC-DD"))],
    );
}
