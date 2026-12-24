//! Mobile broadband: the modem through ModemManager, its connections through NetworkManager.

use std::collections::HashMap;

use adw::prelude::*;
use gio::glib::Variant;

use crate::Tuna;
use crate::bus::{Call, MODEMS, NETWORK, Object};
use crate::network::{self, saved, set};
use crate::panels::group;
use crate::picker::{Item, Picker};

const MODEM: &str = "org.freedesktop.ModemManager1.Modem";
const CELL: &str = "org.freedesktop.ModemManager1.Modem.Modem3gpp";
const SIM: &str = "org.freedesktop.ModemManager1.Sim";
/// NetworkManager's kind of device.
const MODEM_KIND: u32 = 8;
const LOCKED: i32 = 2;
const PUK: u32 = 4;

/// What is typed in the panel, and its open dialog.
#[derive(Default)]
pub struct State {
    pin: String,
    new_pin: String,
    /// The dialog, and the modem it is about.
    open: Option<(Open, String)>,
    /// The chosen network mode.
    mode: String,
}

#[derive(Clone, Copy, PartialEq)]
enum Open {
    Unlock,
    Mode,
    Points,
    Lock,
    Details,
}

/// The generations of network in a set of modes, and the one it prefers.
fn modes(set: u32, first: u32) -> String {
    let all = [(2, "2G"), (4, "3G"), (8, "4G"), (16, "5G")];
    let named: Vec<_> = all.iter().filter(|(bit, _)| set & bit != 0).collect();
    match named.as_slice() {
        [] => "Unknown".into(),
        [(_, only)] => format!("{only} Only"),
        named => named
            .iter()
            .map(|(bit, name)| match first & bit {
                0 => (*name).to_owned(),
                _ => format!("{name} (Preferred)"),
            })
            .collect::<Vec<_>>()
            .join(", "),
    }
}

/// What the modem is connected with now.
fn technology(set: u32) -> &'static str {
    match set {
        s if s & 0x8000 != 0 => "5G",
        s if s & 0x4000 != 0 => "4G",
        s if s & 0x3e0 != 0 => "3G",
        s if s & 0x1e != 0 => "2G",
        _ => "",
    }
}

/// Whether it is in a network, in GNOME Settings' words.
fn registration(state: u32) -> &'static str {
    match state {
        0 => "Not Registered",
        1 | 6 | 9 => "Registered",
        2 => "Searching",
        3 => "Denied",
        5 | 7 | 10 => "Roaming",
        _ => "Unknown",
    }
}

/// Whether the computer has a modem.
pub fn has_modem(t: &Tuna) -> bool {
    t.bus.objects(MODEMS, MODEM).next().is_some()
}

pub fn panel(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let on = network::manager(&t.bus).is_some_and(|m| m.bool("WwanEnabled"));
    let grounded = network::grounded(&t.bus);
    let switch = Switch::new("wwan-on", "Enable Mobile Network", on)
        .enabled(!grounded)
        .on_toggle(|t: &mut Tuna, on, _| {
            let call = Call::set(NETWORK, network::ROOT, network::MANAGER, "WwanEnabled", on);
            t.bus.tell(call, "Couldn’t switch the mobile network");
        });
    let modems: Vec<_> = t.bus.objects(MODEMS, MODEM).collect();
    let status = |status| Page::status("Mobile Network", status);
    let page = if grounded {
        status(
            StatusPage::new("airplane-mode-symbolic", "Airplane Mode On")
                .description("Wireless Wan is disabled when airplane mode is on")
                .button(network::airplane_off("wwan-airplane")),
        )
    } else if !on || modems.is_empty() {
        status(
            StatusPage::new("network-cellular-offline-symbolic", "No WWAN Adapter Found")
                .description("Make sure you have a Wireless Wan/Cellular device"),
        )
    } else if let [modem] = modems.as_slice()
        && let Some(status) = waiting(modem)
    {
        Page::status("Mobile Network", status)
    } else {
        let many = modems.len() > 1;
        modems.iter().enumerate().fold(page, |page, (i, modem)| {
            one(t, page, modem, many.then_some(i + 1))
        })
    };
    page.header_end(switch)
}

/// What a modem needs before it can be used.
fn waiting(modem: &Object<'_>) -> Option<StatusPage<Tuna>> {
    match modem.get::<i32>("State") {
        Some(LOCKED) => {
            let at = modem.path.to_owned();
            let unlock = Button::new(format!("unlock-{at}"), "Unlock")
                .style(ButtonStyle::Suggested)
                .on_press(move |t: &mut Tuna, _| show(t, Open::Unlock, &at));
            Some(StatusPage::new("auth-sim-locked-symbolic", "SIM Locked").button(unlock))
        }
        Some(..=-1) => Some(
            StatusPage::new("auth-sim-missing-symbolic", "No SIM")
                .description("Insert a SIM card to use this modem"),
        ),
        _ => None,
    }
}

fn show(t: &mut Tuna, what: Open, modem: &str) {
    t.wwan = State {
        open: Some((what, modem.to_owned())),
        ..State::default()
    };
}

/// The modem's connections, the one in use first, and its device.
fn points<'a>(t: &'a Tuna, modem: &str) -> (Vec<Object<'a>>, Option<Object<'a>>) {
    let device = network::devices(&t.bus, MODEM_KIND).find(|d| d.string("Udi") == modem);
    let available = device.as_ref().map(|d| d.links("AvailableConnections"));
    let available = available.unwrap_or_default();
    let mut found: Vec<_> = saved(&t.bus)
        .filter(|c| available.iter().any(|a| a == c.path))
        .collect();
    found.sort_by_key(|c| !network::is_active(&t.bus, c.path));
    (found, device)
}

fn one(t: &Tuna, page: Page<Tuna>, modem: &Object<'_>, number: Option<usize>) -> Page<Tuna> {
    let at = modem.path.to_owned();
    let heading = match number {
        Some(n) => format!("SIM {n}"),
        None => "Network".into(),
    };
    if let Some(status) = waiting(modem) {
        return page.group(group(&heading).widget(status.compact()));
    }
    let cell = t.bus.object(MODEMS, modem.path, CELL);
    let (points, device) = points(t, modem.path);
    let using = points.first();
    let on = using.is_some_and(|c| network::is_active(&t.bus, c.path));
    let open = |what: Open| {
        let at = at.clone();
        move |t: &mut Tuna, _: &mut Event<'_>| show(t, what, &at)
    };
    let (of, roams) = (
        using.map(|c| c.path.to_owned()).unwrap_or_default(),
        using.map(|c| c.path.to_owned()).unwrap_or_default(),
    );
    let to = device.map(|d| d.path.to_owned()).unwrap_or_default();
    let data = group(&heading)
        .enabled(using.is_some())
        .row(
            SwitchRow::new(format!("data-{at}"), "Mobile Data")
                .subtitle("Access data using mobile network")
                .active(on)
                .on_toggle(move |t: &mut Tuna, on, _| {
                    network::update(t, &of, |all| set(all, "connection", "autoconnect", on));
                    if on {
                        network::activate(&t.bus, &of, &to);
                    } else {
                        network::deactivate(&t.bus, &of);
                    }
                }),
        )
        .row(
            SwitchRow::new(format!("roaming-{at}"), "Data Roaming")
                .subtitle("Use mobile data when roaming")
                .active(using.is_some_and(|c| !c.bool("gsm.home-only")))
                .on_toggle(move |t: &mut Tuna, on, _| {
                    network::update(t, &roams, |all| set(all, "gsm", "home-only", !on));
                }),
        );
    let (now, first): (u32, u32) = modem.get("CurrentModes").unwrap_or_default();
    let operator = cell.as_ref().map(|c| c.string("OperatorName"));
    let scanned = at.clone();
    let radio = PreferencesGroup::new()
        .row(
            NavigationRow::new(format!("modes-{at}"), "Network Mode")
                .value(modes(now, first))
                .on_activated(open(Open::Mode)),
        )
        .row(
            NavigationRow::new(format!("operator-{at}"), "Network")
                .value(operator.unwrap_or_default())
                .on_activated(move |t: &mut Tuna, ev| look(t, &scanned, ev)),
        );
    let locked = cell.is_some_and(|c| c.uint("EnabledFacilityLocks") & 1 != 0);
    let advanced = group("Advanced")
        .row(
            NavigationRow::new(format!("points-{at}"), "Access Point Names")
                .enabled(!is_unknown(t, &at))
                .on_activated(open(Open::Points)),
        )
        .row(
            NavigationRow::new(format!("lock-{at}"), "SIM Lock")
                .subtitle("Lock SIM with PIN")
                .value(if locked { "Enabled" } else { "Disabled" })
                .on_activated(open(Open::Lock)),
        )
        .row(
            NavigationRow::new(format!("details-{at}"), "Modem Details")
                .on_activated(open(Open::Details)),
        );
    page.group(data).group(radio).group(advanced)
}

/// Whether NetworkManager doesn't know the modem.
fn is_unknown(t: &Tuna, modem: &str) -> bool {
    network::devices(&t.bus, MODEM_KIND).all(|d| d.string("Udi") != modem)
}

pub fn dialog(t: &Tuna) -> Option<Dialog<Tuna>> {
    let (what, at) = t.wwan.open.as_ref()?;
    let modem = t.bus.object(MODEMS, at, MODEM)?;
    let sim = modem.link("Sim");
    let cell = t.bus.object(MODEMS, at, CELL);
    let close = |t: &mut Tuna, _: &mut Event<'_>| t.wwan = State::default();
    let dialog = match what {
        Open::Unlock => Dialog::preferences("Unlock SIM card", [unlock(t, &modem, sim)]),
        Open::Mode => mode_dialog(t, &modem),
        Open::Points => points_dialog(t, at),
        Open::Lock => Dialog::preferences("SIM Lock", [lock(t, sim?, &cell?)]),
        Open::Details => details(&modem, cell.as_ref()),
    };
    let height = match what {
        Open::Unlock => 0.0,
        _ => 480.0,
    };
    Some(dialog.size(400.0, height).on_close(close))
}

fn details(modem: &Object<'_>, cell: Option<&Object<'_>>) -> Dialog<Tuna> {
    let fact = |title: &str, text: String| {
        let row = ActionRow::new(format!("modem-{title}"), title).property();
        let missing = text.is_empty();
        row.subtitle(if missing { "Unknown".into() } else { text })
    };
    let (signal, _): (u32, bool) = modem.get("SignalQuality").unwrap_or_default();
    let numbers: Vec<String> = modem.get("OwnNumbers").unwrap_or_default();
    let state = cell.and_then(|c| c.get::<u32>("RegistrationState"));
    let status = group("Modem Status")
        .row(fact(
            "Carrier",
            cell.map(|c| c.string("OperatorName")).unwrap_or_default(),
        ))
        .row(fact(
            "Network Type",
            technology(modem.uint("AccessTechnologies")).into(),
        ))
        .row(fact("Signal Strength", format!("{signal}%")))
        .row(fact(
            "Network Status",
            registration(state.unwrap_or(4)).into(),
        ))
        .row(fact("Own Number", numbers.join(", ")));
    let device = group("Device Details")
        .row(fact("Manufacturer", modem.string("Manufacturer")))
        .row(fact("Model", modem.string("Model")))
        .row(fact("Firmware Version", modem.string("Revision")))
        .row(fact("IMEI", modem.string("EquipmentIdentifier")));
    Dialog::preferences("Modem Details", [status, device])
}

fn mode_dialog(t: &Tuna, modem: &Object<'_>) -> Dialog<Tuna> {
    let key = |(all, first): (u32, u32)| format!("{all}/{first}");
    let mut supported: Vec<(u32, u32)> = modem.get("SupportedModes").unwrap_or_default();
    // The newest first, and with the most to fall back on.
    supported.sort_by_key(|(all, _)| std::cmp::Reverse(*all));
    let now = key(modem.get("CurrentModes").unwrap_or_default());
    let chosen = if t.wwan.mode.is_empty() {
        &now
    } else {
        &t.wwan.mode
    };
    let rows = supported.iter().map(|mode| {
        let id = key(*mode);
        RadioRow::new(format!("mode-{id}"), modes(mode.0, mode.1))
            .active(id == *chosen)
            .on_activated(move |t: &mut Tuna, _| t.wwan.mode = id.clone())
    });
    let at = modem.path.to_owned();
    let cancel =
        Button::new("mode-cancel", "Cancel").on_press(|t: &mut Tuna, _| t.wwan = State::default());
    let pick = Button::new("mode-set", "Set")
        .style(ButtonStyle::Suggested)
        .on_press(move |t: &mut Tuna, _| {
            let mode = std::mem::take(&mut t.wwan).mode;
            let pair = mode
                .split_once('/')
                .and_then(|(a, b)| Some((a.parse::<u32>().ok()?, b.parse::<u32>().ok()?)));
            if let Some(pair) = pair {
                let call = Call::new(MODEMS, at.as_str(), MODEM, "SetCurrentModes").args((pair,));
                t.bus.tell(call, "Couldn’t change the network mode");
            }
        });
    Dialog::preferences("Network Mode", [PreferencesGroup::new().rows(rows)]).answers(cancel, pick)
}

fn points_dialog(t: &Tuna, modem: &str) -> Dialog<Tuna> {
    let (points, device) = points(t, modem);
    let device = device.map(|d| d.path.to_owned()).unwrap_or_default();
    let rows = points.iter().map(|c| {
        let (of, to) = (c.path.to_owned(), device.clone());
        RadioRow::new(format!("point-{of}"), c.string("connection.id"))
            .subtitle(c.string("gsm.apn"))
            .active(network::is_active(&t.bus, c.path))
            .on_activated(move |t: &mut Tuna, _| network::activate(&t.bus, &of, &to))
    });
    let mut groups = vec![PreferencesGroup::new().rows(rows)];
    if let Some(c) = points.first() {
        let field = |section: &'static str, key: &'static str, title: &str| {
            let of = c.path.to_owned();
            EntryRow::new(format!("{key}-{of}"), title)
                .text(c.string(&format!("{section}.{key}")))
                .on_apply(move |t: &mut Tuna, text, _| {
                    network::update(t, &of, |all| set(all, section, key, text.trim()));
                })
        };
        groups.push(
            PreferencesGroup::new()
                .row(field("connection", "id", "Name"))
                .row(field("gsm", "apn", "APN"))
                .row(field("gsm", "username", "Username")),
        );
    }
    let add =
        EntryRow::new("apn-new", "Add Access Point (APN)").on_apply(move |t: &mut Tuna, apn, _| {
            let apn = apn.trim();
            if apn.is_empty() {
                return;
            }
            let mut sections = HashMap::new();
            set(&mut sections, "connection", "id", format!("Mobile ({apn})"));
            set(&mut sections, "connection", "type", "gsm");
            set(&mut sections, "gsm", "apn", apn);
            network::add(
                &t.bus,
                sections,
                &device,
                None,
                "Couldn’t add the access point",
            );
        });
    groups.push(PreferencesGroup::new().row(add));
    Dialog::preferences("Access Points", groups)
}

/// Has the modem look for networks, which takes a minute or two, and offers what it finds.
fn look(t: &mut Tuna, at: &str, ev: &mut Event<'_>) {
    ev.toast("Looking for networks. This can take two minutes.");
    let modem = at.to_owned();
    t.bus
        .call(Call::new(MODEMS, at, CELL, "Scan"), move |t, answer, ev| {
            let Some((found,)) = answer
                .ok()
                .and_then(|a| a.get::<(Vec<HashMap<String, Variant>>,)>())
            else {
                ev.toast("Couldn’t look for networks");
                return;
            };
            let (items, now) = operators(&found);
            t.picker = Some(Picker::new("Network", items, now, move |t, code, _| {
                let call = Call::new(MODEMS, modem.as_str(), CELL, "Register").args((code,));
                t.bus.tell(call, "Couldn’t join this network");
            }));
        });
}

/// The networks found, and the one in use. Each is there once, whatever its technologies.
fn operators(found: &[HashMap<String, Variant>]) -> (Vec<Item>, String) {
    let mut seen = Vec::new();
    let mut items = vec![Item::new("", "Automatic")];
    let mut now = String::new();
    for one in found {
        let text = |key: &str| {
            one.get(key)
                .and_then(|v| v.get::<String>())
                .unwrap_or_default()
        };
        let (code, name) = (text("operator-code"), text("operator-long"));
        let status = one
            .get("status")
            .and_then(|v| v.get::<u32>())
            .unwrap_or_default();
        // 3 is forbidden to this SIM card.
        if code.is_empty() || status == 3 || seen.contains(&code) {
            continue;
        }
        if status == 2 {
            now = code.clone();
        }
        items.push(Item::new(
            code.clone(),
            if name.is_empty() { code.clone() } else { name },
        ));
        seen.push(code);
    }
    (items, now)
}

fn pin_entry(t: &Tuna, key: &str, title: &str) -> EntryRow<Tuna> {
    EntryRow::new(key, title)
        .secret()
        .text(t.wwan.pin.clone())
        .on_change(|t: &mut Tuna, text, _| t.wwan.pin = text)
}

fn new_entry(t: &Tuna) -> EntryRow<Tuna> {
    EntryRow::new("sim-new-pin", "New PIN")
        .secret()
        .text(t.wwan.new_pin.clone())
        .on_change(|t: &mut Tuna, text, _| t.wwan.new_pin = text)
}

fn is_pin(text: &str) -> bool {
    (4..=8).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_digit())
}

/// Sends what was typed to the SIM card, and forgets it.
fn send(t: &mut Tuna, call: Call, done: &'static str) {
    t.wwan = State::default();
    t.bus.call(call, move |_, answer, ev| {
        ev.toast(match answer {
            Ok(_) => done.to_owned(),
            Err(why) => format!("The SIM card refused: {why}"),
        });
    });
}

fn unlock(t: &Tuna, modem: &Object<'_>, sim: Option<String>) -> PreferencesGroup<Tuna> {
    let puk = modem.uint("UnlockRequired") == PUK;
    let retries: HashMap<u32, u32> = modem.get("UnlockRetries").unwrap_or_default();
    let left = retries.get(&modem.uint("UnlockRequired"));
    let left = left
        .map(|n| format!(" {n} tries are left."))
        .unwrap_or_default();
    let about = if puk {
        "The PIN was wrong too often. The PUK came with the SIM card, or from the company that made it."
    } else {
        "Enter PIN to unlock your SIM card."
    };
    let ready = if puk {
        t.wwan.pin.len() == 8 && is_pin(&t.wwan.pin) && is_pin(&t.wwan.new_pin)
    } else {
        is_pin(&t.wwan.pin)
    };
    PreferencesGroup::new()
        .description(format!("{about}{left}"))
        .row(pin_entry(t, "sim-pin", if puk { "PUK" } else { "PIN" }))
        .row(new_entry(t).visible(puk))
        .row(
            ButtonRow::new("sim-unlock", "Unlock")
                .enabled(ready && sim.is_some())
                .on_activated(move |t: &mut Tuna, _| {
                    let Some(sim) = &sim else { return };
                    let (pin, new) = (t.wwan.pin.clone(), t.wwan.new_pin.clone());
                    let call = if puk {
                        Call::new(MODEMS, sim.as_str(), SIM, "SendPuk").args((pin, new))
                    } else {
                        Call::new(MODEMS, sim.as_str(), SIM, "SendPin").args((pin,))
                    };
                    send(t, call, "Unlocked");
                }),
        )
}

fn lock(t: &Tuna, sim: String, cell: &Object<'_>) -> PreferencesGroup<Tuna> {
    let locked = cell.uint("EnabledFacilityLocks") & 1 != 0;
    let known = is_pin(&t.wwan.pin);
    let (toggle, change) = (sim.clone(), sim);
    PreferencesGroup::new()
        .description("Enter current PIN to change SIM lock settings")
        .row(pin_entry(t, "sim-pin", "Current PIN"))
        .row(
            ButtonRow::new(
                "sim-toggle",
                if locked {
                    "Don’t Lock SIM with PIN"
                } else {
                    "Lock SIM with PIN"
                },
            )
            .enabled(known)
            .on_activated(move |t: &mut Tuna, _| {
                let args = (t.wwan.pin.clone(), !locked);
                send(
                    t,
                    Call::new(MODEMS, toggle.as_str(), SIM, "EnablePin").args(args),
                    "Changed the SIM card’s lock",
                );
            }),
        )
        .row(new_entry(t).visible(locked))
        .row(
            ButtonRow::new("sim-change", "Change PIN")
                .visible(locked)
                .enabled(known && is_pin(&t.wwan.new_pin))
                .on_activated(move |t: &mut Tuna, _| {
                    let args = (t.wwan.pin.clone(), t.wwan.new_pin.clone());
                    send(
                        t,
                        Call::new(MODEMS, change.as_str(), SIM, "ChangePin").args(args),
                        "Changed the PIN",
                    );
                }),
        )
}

#[cfg(test)]
pub fn sample(bus: &mut crate::bus::Bus, locked: bool) {
    use crate::bus::path;
    use gio::glib::prelude::*;
    bus.put(
        MODEMS,
        "/m/0",
        MODEM,
        [
            ("Manufacturer", "Quectel".to_variant()),
            ("Model", "EM05-G".to_variant()),
            ("State", if locked { LOCKED } else { 11 }.to_variant()),
            ("UnlockRequired", 2u32.to_variant()),
            ("UnlockRetries", HashMap::from([(2u32, 3u32)]).to_variant()),
            ("SignalQuality", (72u32, true).to_variant()),
            ("AccessTechnologies", 0x4000u32.to_variant()),
            ("SupportedModes", vec![(4u32, 0u32), (12, 8)].to_variant()),
            ("CurrentModes", (12u32, 8u32).to_variant()),
            ("Sim", path("/s/0").to_variant()),
        ],
    );
    bus.put(
        MODEMS,
        "/m/0",
        CELL,
        [
            ("OperatorName", "Example Mobile".to_variant()),
            ("EnabledFacilityLocks", 1u32.to_variant()),
        ],
    );
    bus.put(
        MODEMS,
        "/s/0",
        SIM,
        [("SimIdentifier", "8949000000000000000".to_variant())],
    );
    bus.put(
        NETWORK,
        "/d/wwan",
        "org.freedesktop.NetworkManager.Device",
        [
            ("DeviceType", MODEM_KIND.to_variant()),
            ("Udi", "/m/0".to_variant()),
            ("Managed", true.to_variant()),
            ("AvailableConnections", vec![path("/s/wwan")].to_variant()),
        ],
    );
    bus.put(
        NETWORK,
        "/s/wwan",
        crate::bus::PROFILE,
        [
            ("connection.id", "Mobile".to_variant()),
            ("connection.type", "gsm".to_variant()),
            ("gsm.apn", "internet".to_variant()),
            ("gsm.home-only", true.to_variant()),
        ],
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use gio::glib::prelude::*;

    #[test]
    fn names() {
        assert_eq!(modes(4 | 8 | 16, 8), "3G, 4G (Preferred), 5G");
        assert_eq!(modes(8, 0), "4G Only");
        assert_eq!(
            (technology(0xc000), technology(0x20), technology(0)),
            ("5G", "3G", "")
        );
        assert!(is_pin("0000") && !is_pin("12") && !is_pin("12a4") && !is_pin("123456789"));
    }

    #[test]
    fn operators_once() {
        let one = |code: &str, status: u32| {
            HashMap::from([
                ("operator-code".to_owned(), code.to_variant()),
                (
                    "operator-long".to_owned(),
                    format!("Net {code}").to_variant(),
                ),
                ("status".to_owned(), status.to_variant()),
            ])
        };
        let (items, now) = operators(&[one("1", 1), one("2", 2), one("2", 2), one("3", 3)]);
        assert_eq!((items.len(), now.as_str()), (3, "2"));
    }
}
