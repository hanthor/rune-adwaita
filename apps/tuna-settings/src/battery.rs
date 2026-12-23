//! The parts of the Power panel that come from UPower and the power profiles service.

use std::collections::HashMap;

use adw::Build;
use adw::prelude::*;
use gio::glib::Variant;
use rune::{El, col};

use crate::Tuna;
use crate::bus::{Bus, Call, Object, PROFILES, UPOWER};

const DEVICE: &str = "org.freedesktop.UPower.Device";
const MODES: &str = "org.freedesktop.UPower.PowerProfiles";
const MODES_PATH: &str = "/org/freedesktop/UPower/PowerProfiles";

const BATTERY: u32 = 2;

fn batteries(bus: &Bus) -> impl Iterator<Item = Object<'_>> {
    let all = bus
        .objects(UPOWER, DEVICE)
        .filter(|d| d.uint("Type") == BATTERY);
    all.filter(|d| d.bool("PowerSupply") && d.get::<bool>("IsPresent") != Some(false))
}

/// Whether this computer runs on a battery at times.
pub fn portable(bus: &Bus) -> bool {
    batteries(bus).next().is_some()
}

/// "2 hours 5 minutes".
fn span(seconds: i64) -> String {
    let minutes = seconds / 60;
    let (h, m) = (minutes / 60, minutes % 60);
    let unit = |n: i64, unit: &str| format!("{n} {unit}{}", if n == 1 { "" } else { "s" });
    match (h, m) {
        (0, m) => unit(m, "minute"),
        (h, 0) => unit(h, "hour"),
        (h, m) => format!("{} {}", unit(h, "hour"), unit(m, "minute")),
    }
}

fn state(battery: &Object<'_>) -> String {
    let left = |property: &str| battery.get::<i64>(property).filter(|s| *s >= 60);
    match (
        battery.uint("State"),
        left("TimeToFull"),
        left("TimeToEmpty"),
    ) {
        (1, Some(full), _) => format!("{} until fully charged", span(full)),
        (1, None, _) => "Charging".into(),
        (2, _, Some(empty)) => format!("{} remaining", span(empty)),
        (3, ..) => "Empty".into(),
        (4, ..) => "Fully charged".into(),
        (5, ..) => "Not charging".into(),
        _ => String::new(),
    }
}

fn icon(device: &Object<'_>) -> &'static str {
    match device.uint("Type") {
        BATTERY => "battery-good-symbolic",
        3 => "uninterruptible-power-supply-symbolic",
        5 => "input-mouse-symbolic",
        6 => "input-keyboard-symbolic",
        8 => "phone-symbolic",
        10 => "input-tablet-symbolic",
        12 => "input-gaming-symbolic",
        17..=19 => "audio-headphones-symbolic",
        _ => "battery-good-symbolic",
    }
}

/// A short bar, as wide on every row.
struct Level(f64);

impl Widget<Tuna> for Level {
    fn build(self: Box<Self>, b: &mut Build<'_, Tuna>) -> El {
        let bar = ProgressBar::new(self.0 / 100.0);
        col()
            .w(120.0)
            .child(Widget::<Tuna>::build(Box::new(bar), b))
    }
}

fn level(key: String, title: String, device: &Object<'_>) -> ActionRow<Tuna> {
    let percent = device.get::<f64>("Percentage").unwrap_or(0.0);
    ActionRow::new(key, title)
        .icon(icon(device))
        .suffix(Level(percent))
        .value(format!("{percent:.0} %"))
}

/// What comes before the settings: batteries, charging and power modes.
pub fn groups(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let own: Vec<_> = batteries(&t.bus).collect();
    let several = own.len() > 1;
    let rows = own.iter().enumerate().map(|(i, b)| {
        let title = if several {
            format!("Battery {}", i + 1)
        } else {
            "Battery".into()
        };
        level(format!("battery-{}", b.path), title, b).subtitle(state(b))
    });
    let page = if own.is_empty() {
        page
    } else {
        page.group(PreferencesGroup::new().rows(rows))
    };
    let mut others: Vec<_> = t
        .bus
        .objects(UPOWER, DEVICE)
        .filter(|d| d.uint("Type") > BATTERY && !d.string("Model").is_empty())
        .collect();
    others.sort_by_key(|d| d.string("Model"));
    let rows = others
        .iter()
        .map(|d| level(format!("device-{}", d.path), d.string("Model"), d));
    let page = if others.is_empty() {
        page
    } else {
        page.group(
            PreferencesGroup::new()
                .title("Connected Devices")
                .rows(rows),
        )
    };
    let page = match own.iter().find(|b| b.bool("ChargeThresholdSupported")) {
        Some(battery) => page.group(charging(battery)),
        None => page,
    };
    modes(t, page)
}

fn charging(battery: &Object<'_>) -> PreferencesGroup<Tuna> {
    let limited = battery.bool("ChargeThresholdEnabled");
    let (full, preserved) = (battery.path.to_owned(), battery.path.to_owned());
    let call =
        |of: &str, on: bool| Call::new(UPOWER, of, DEVICE, "EnableChargeThreshold").args((on,));
    let end = battery.uint("ChargeEndThreshold");
    let about = match end {
        1..=99 => format!("Charges to about {end} % so that the battery lasts for more years"),
        _ => "Charges less so that the battery lasts for more years".into(),
    };
    PreferencesGroup::new()
        .title("Battery Charging")
        .row(
            RadioRow::new("charge-full", "Maximize Charge")
                .subtitle("Uses all battery capacity")
                .active(!limited)
                .on_activated(move |t: &mut Tuna, _| {
                    t.bus.tell(call(&full, false), "Couldn’t change charging")
                }),
        )
        .row(
            RadioRow::new("charge-preserve", "Preserve Battery Health")
                .subtitle(about)
                .active(limited)
                .on_activated(move |t: &mut Tuna, _| {
                    t.bus
                        .tell(call(&preserved, true), "Couldn’t change charging")
                }),
        )
}

fn modes(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let Some(service) = t.bus.object(PROFILES, MODES_PATH, MODES) else {
        return page;
    };
    let now = service.string("ActiveProfile");
    let all: Vec<HashMap<String, Variant>> = service.get("Profiles").unwrap_or_default();
    let has = |id: &str| {
        all.iter()
            .any(|p| p.get("Profile").and_then(|v| v.str()) == Some(id))
    };
    let slowed = match service.string("PerformanceDegraded").as_str() {
        "" => "High performance and power usage",
        "lap-detected" => "Slower for now: the computer is on someone’s lap",
        "high-operating-temperature" => "Slower for now: the computer is hot",
        _ => "Slower for now",
    };
    let known = [
        ("performance", "Performance", slowed),
        (
            "balanced",
            "Balanced",
            "Standard performance and power usage",
        ),
        (
            "power-saver",
            "Power Saver",
            "Reduced performance and power usage",
        ),
    ];
    let rows = known
        .into_iter()
        .filter(|(id, ..)| has(id))
        .map(|(id, title, about)| {
            RadioRow::new(format!("mode-{id}"), title)
                .subtitle(about)
                .active(now == id)
                .on_activated(move |t: &mut Tuna, _| {
                    let call = Call::set(PROFILES, MODES_PATH, MODES, "ActiveProfile", id);
                    t.bus.tell(call, "Couldn’t change the power mode");
                })
        });
    page.group(PreferencesGroup::new().title("Power Mode").rows(rows))
}

#[cfg(test)]
pub fn sample(bus: &mut Bus) {
    use gio::glib::prelude::*;
    let battery = [
        ("Type", BATTERY.to_variant()),
        ("PowerSupply", true.to_variant()),
        ("Percentage", 61.0.to_variant()),
        ("State", 2u32.to_variant()),
        ("TimeToEmpty", 7500i64.to_variant()),
        ("ChargeThresholdSupported", true.to_variant()),
    ];
    bus.put(UPOWER, "/p/1", DEVICE, battery);
    let one = |id: &str| HashMap::from([("Profile", id.to_variant())]);
    let modes = [
        ("ActiveProfile", "balanced".to_variant()),
        (
            "Profiles",
            vec![one("power-saver"), one("balanced")].to_variant(),
        ),
    ];
    bus.put(PROFILES, MODES_PATH, MODES, modes);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spans() {
        assert_eq!(span(60), "1 minute");
        assert_eq!(span(7500), "2 hours 5 minutes");
        assert_eq!(span(3600), "1 hour");
        let mut bus = Bus::fake();
        sample(&mut bus);
        assert_eq!(
            batteries(&bus).map(|b| state(&b)).collect::<Vec<_>>(),
            ["2 hours 5 minutes remaining"]
        );
    }
}
