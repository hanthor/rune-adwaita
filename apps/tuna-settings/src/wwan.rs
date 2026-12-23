//! Mobile broadband: the modem through ModemManager, its connections through NetworkManager.

use std::collections::HashMap;

use adw::prelude::*;
use gio::glib::Variant;

use crate::Tuna;
use crate::bus::{Call, MODEMS, NETWORK, Object};
use crate::network::{self, connection_row, saved, set};
use crate::panels::group;
use crate::picker::{Item, Picker};

const MODEM: &str = "org.freedesktop.ModemManager1.Modem";
const CELL: &str = "org.freedesktop.ModemManager1.Modem.Modem3gpp";
const SIM: &str = "org.freedesktop.ModemManager1.Sim";
/// NetworkManager's kind of device.
const MODEM_KIND: u32 = 8;
const LOCKED: i32 = 2;
const PUK: u32 = 4;

/// What is typed in the panel.
#[derive(Default)]
pub struct State {
    pin: String,
    new_pin: String,
}

/// The generations of network in a set of modes.
fn modes(set: u32) -> String {
    let all = [(2, "2G"), (4, "3G"), (8, "4G"), (16, "5G")];
    let named: Vec<_> = all
        .iter()
        .filter(|(bit, _)| set & bit != 0)
        .map(|m| m.1)
        .collect();
    named.join(", ")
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

fn state(modem: &Object<'_>, cell: Option<&Object<'_>>) -> String {
    let text = match modem.get::<i32>("State").unwrap_or_default() {
        i32::MIN..=-1 => "Not working. Is there a SIM card?",
        LOCKED => "SIM card is locked",
        3 | 4 => "Off",
        8..=11 => {
            let operator = cell.map(|c| c.string("OperatorName")).unwrap_or_default();
            let (signal, _) = modem
                .get::<(u32, bool)>("SignalQuality")
                .unwrap_or_default();
            let parts = [
                operator,
                technology(modem.uint("AccessTechnologies")).into(),
                format!("Signal {signal}%"),
            ];
            return parts
                .into_iter()
                .filter(|p| !p.is_empty())
                .collect::<Vec<_>>()
                .join(" · ");
        }
        7 => "Looking for a network…",
        _ => "Starting…",
    };
    text.into()
}

/// Whether the computer has a modem.
pub fn has_modem(t: &Tuna) -> bool {
    t.bus.objects(MODEMS, MODEM).next().is_some()
}

pub fn panel(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let modems: Vec<_> = t.bus.objects(MODEMS, MODEM).collect();
    if modems.is_empty() {
        let status = StatusPage::new(
            "network-cellular-offline-symbolic",
            "No Mobile Broadband Modem",
        );
        return Page::status(
            "Mobile Network",
            status.description(
                "Plug in a modem or a phone’s SIM card adapter to use a mobile network.",
            ),
        );
    }
    let on = network::manager(&t.bus).is_some_and(|m| m.bool("WwanEnabled"));
    let page = page.group(
        PreferencesGroup::new().row(
            SwitchRow::new("wwan-on", "Mobile Network")
                .active(on)
                .on_toggle(|t: &mut Tuna, on, _| {
                    let call =
                        Call::set(NETWORK, network::ROOT, network::MANAGER, "WwanEnabled", on);
                    t.bus.tell(call, "Couldn’t switch the mobile network");
                }),
        ),
    );
    modems
        .iter()
        .fold(page, |page, modem| one(t, page, modem, on))
}

fn one(t: &Tuna, page: Page<Tuna>, modem: &Object<'_>, on: bool) -> Page<Tuna> {
    let at = modem.path.to_owned();
    let cell = t.bus.object(MODEMS, modem.path, CELL);
    let sim_path = modem.link("Sim");
    let sim = sim_path
        .as_deref()
        .and_then(|s| t.bus.object(MODEMS, s, SIM));
    let name = [modem.string("Manufacturer"), modem.string("Model")].join(" ");
    let status = ActionRow::new(format!("modem-{at}"), "Status").value(state(modem, cell.as_ref()));
    let page = page.group(group(name.trim()).row(status));
    if modem.get::<i32>("State") == Some(LOCKED) {
        return page.group(unlock(t, modem, sim_path));
    }
    let device = network::devices(&t.bus, MODEM_KIND).find(|d| d.string("Udi") == at);
    let Some(device) = device.filter(|_| on) else {
        return page;
    };
    let available = device.links("AvailableConnections");
    let plans: Vec<_> = saved(&t.bus)
        .filter(|c| available.iter().any(|a| a == c.path))
        .collect();
    let page = plans
        .iter()
        .fold(page, |page, c| page.group(plan(t, c, device.path)));
    let on_device = device.path.to_owned();
    let none = plans.is_empty();
    let page = page.group(
        PreferencesGroup::new()
            .description(if none {
                "The access point’s name comes from the company that made the SIM card."
            } else {
                ""
            })
            .row(
                EntryRow::new(format!("apn-new-{at}"), "Add Access Point (APN)").on_apply(
                    move |t: &mut Tuna, apn, _| {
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
                            &on_device,
                            None,
                            "Couldn’t add the access point",
                        );
                    },
                ),
            ),
    );
    let page = page.group(radio(modem, cell.as_ref()));
    let page = match (sim_path.clone(), &cell) {
        (Some(sim), Some(cell)) => page.group(lock(t, sim, cell)),
        _ => page,
    };
    let fact = |title: &str, text: String| {
        ActionRow::new(format!("{title}-{at}"), title)
            .visible(!text.is_empty())
            .value(text)
    };
    let numbers: Vec<String> = modem.get("OwnNumbers").unwrap_or_default();
    page.group(
        group("Modem Details")
            .row(fact("Phone Number", numbers.join(", ")))
            .row(fact(
                "SIM Card",
                sim.map(|s| s.string("SimIdentifier")).unwrap_or_default(),
            ))
            .row(fact("IMEI", modem.string("EquipmentIdentifier")))
            .row(fact("Firmware", modem.string("Revision"))),
    )
}

fn plan(t: &Tuna, c: &Object<'_>, device: &str) -> PreferencesGroup<Tuna> {
    let (of, roam) = (c.path.to_owned(), c.path.to_owned());
    PreferencesGroup::new()
        .row(connection_row(t, c, device, None))
        .row(
            EntryRow::new(format!("apn-{of}"), "Access Point (APN)")
                .text(c.string("gsm.apn"))
                .on_apply(move |t: &mut Tuna, apn, _| {
                    network::update(t, &of, |all| set(all, "gsm", "apn", apn.trim()));
                }),
        )
        .row(
            SwitchRow::new(format!("roaming-{roam}"), "Data Roaming")
                .subtitle("Use other companies’ networks, which can cost more")
                .active(!c.bool("gsm.home-only"))
                .on_toggle(move |t: &mut Tuna, on, _| {
                    network::update(t, &roam, |all| set(all, "gsm", "home-only", !on));
                }),
        )
}

fn radio(modem: &Object<'_>, cell: Option<&Object<'_>>) -> PreferencesGroup<Tuna> {
    let at = modem.path.to_owned();
    let mut supported: Vec<(u32, u32)> = modem.get("SupportedModes").unwrap_or_default();
    // The newest first, and with the most to fall back on.
    supported.sort_by_key(|(all, _)| std::cmp::Reverse(*all));
    let name = |(all, first): (u32, u32)| match modes(first) {
        first if first.is_empty() => modes(all),
        first => format!("{} (Prefers {first})", modes(all)),
    };
    let key = |(all, first): (u32, u32)| format!("{all}/{first}");
    let now: (u32, u32) = modem.get("CurrentModes").unwrap_or_default();
    let choices: Vec<_> = supported
        .iter()
        .map(|m| Choice::new(key(*m), name(*m)))
        .collect();
    let set_modes = at.clone();
    let operator = cell.map(|c| c.string("OperatorName")).unwrap_or_default();
    PreferencesGroup::new()
        .row(
            ComboRow::new(format!("modes-{at}"), "Network Mode", choices)
                .selected(key(now))
                .visible(supported.len() > 1)
                .on_select(move |t: &mut Tuna, id, _| {
                    let pair = id
                        .split_once('/')
                        .and_then(|(a, b)| Some((a.parse::<u32>().ok()?, b.parse::<u32>().ok()?)));
                    if let Some(pair) = pair {
                        let call = Call::new(MODEMS, set_modes.as_str(), MODEM, "SetCurrentModes")
                            .args((pair,));
                        t.bus.tell(call, "Couldn’t change the network mode");
                    }
                }),
        )
        .row(
            NavigationRow::new(format!("operator-{at}"), "Network")
                .value(operator)
                .visible(cell.is_some())
                .on_activated(move |t: &mut Tuna, ev| look(t, &at, ev)),
        )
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
        "Enter the SIM card’s PIN to use it."
    };
    let ready = if puk {
        t.wwan.pin.len() == 8 && is_pin(&t.wwan.pin) && is_pin(&t.wwan.new_pin)
    } else {
        is_pin(&t.wwan.pin)
    };
    group("Unlock SIM Card")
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
    PreferencesGroup::new().row(
        ExpanderRow::new("sim-lock", "SIM Card Lock")
            .subtitle(if locked {
                "Asks for a PIN when the modem starts"
            } else {
                "Off"
            })
            .row(pin_entry(t, "sim-pin", "Current PIN"))
            .row(
                ButtonRow::new(
                    "sim-toggle",
                    if locked {
                        "Turn Off Lock"
                    } else {
                        "Turn On Lock"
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
            ),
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
        assert_eq!(modes(4 | 8 | 16), "3G, 4G, 5G");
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
