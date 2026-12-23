//! The Power panel. Batteries come from UPower, and modes from the power profiles service.

use std::collections::HashMap;

use adw::Build;
use adw::prelude::*;
use gio::glib::Variant;
use rune::{El, col, row, text};

use crate::Tuna;
use crate::bus::{BRIGHTNESS, Bus, Call, HOSTNAME, LOGIN, Object, PROFILES, SENSORS, UPOWER};
use crate::keys::*;
use crate::panels::{combo, duration, group, id, switch, time};

const DEVICE: &str = "org.freedesktop.UPower.Device";
const MODES: &str = "org.freedesktop.UPower.PowerProfiles";
const MODES_PATH: &str = "/org/freedesktop/UPower/PowerProfiles";

const BATTERY: u32 = 2;
const UPS: u32 = 3;

/// What the computer can do, from logind.
#[derive(Default)]
pub struct State {
    /// Without a password.
    suspends: bool,
    /// The actions there are for the power button.
    actions: Vec<&'static str>,
    /// The time before the screen blanks, to go back to.
    blank: f64,
}

pub fn enter(t: &mut Tuna) {
    t.bus
        .follow(&[UPOWER, PROFILES, BRIGHTNESS, SENSORS, HOSTNAME]);
    for (method, action) in [
        ("CanSuspend", "suspend"),
        ("CanPowerOff", "interactive"),
        ("CanHibernate", "hibernate"),
    ] {
        let call = Call::new(
            LOGIN,
            "/org/freedesktop/login1",
            "org.freedesktop.login1.Manager",
            method,
        );
        t.bus.call(call, move |t, answer, _| {
            let can: String = answer
                .ok()
                .and_then(|a| a.try_child_value(0)?.get())
                .unwrap_or_default();
            let now = matches!(can.as_str(), "yes" | "inhibited" | "inhibitor-blocked");
            if action == "suspend" {
                t.power.suspends = now;
            }
            t.power.actions.retain(|a| *a != action);
            if now || can.starts_with("challenge") {
                t.power.actions.push(action);
            }
        });
    }
}

fn batteries(bus: &Bus) -> impl Iterator<Item = Object<'_>> {
    let all = bus
        .objects(UPOWER, DEVICE)
        .filter(|d| d.uint("Type") == BATTERY);
    // The display device sums up the others.
    all.filter(|d| {
        d.bool("PowerSupply")
            && d.get::<bool>("IsPresent") != Some(false)
            && !d.path.ends_with("/DisplayDevice")
    })
}

fn supplies(bus: &Bus) -> impl Iterator<Item = Object<'_>> {
    bus.objects(UPOWER, DEVICE)
        .filter(|d| d.uint("Type") == UPS && !d.path.ends_with("/DisplayDevice"))
}

/// Whether this computer runs on a battery at times.
pub fn portable(bus: &Bus) -> bool {
    batteries(bus).next().is_some() || supplies(bus).next().is_some()
}

fn state(battery: &Object<'_>) -> String {
    let left = |property: &str| {
        let seconds = battery.get::<i64>(property)?;
        // To the nearest minute.
        let minutes = (seconds as f64 / 60.0).round();
        (minutes > 0.0).then(|| duration(minutes * 60.0))
    };
    let low = battery.get::<f64>("Percentage").unwrap_or(0.0) < 20.0;
    match (
        battery.uint("State"),
        left("TimeToFull"),
        left("TimeToEmpty"),
    ) {
        (1, Some(full), _) => format!("{full} until fully charged"),
        (1, None, _) => "Charging".into(),
        (2, _, Some(empty)) if low => format!("Caution: {empty} remaining"),
        (2, _, Some(empty)) => format!("{empty} remaining"),
        (2 | 6, ..) => "Discharging".into(),
        (3, ..) => "Empty".into(),
        (4, ..) => "Fully charged".into(),
        (5, ..) => "Not charging".into(),
        _ => String::new(),
    }
}

/// What a device is called that doesn't say.
fn kind(device: &Object<'_>) -> &'static str {
    match device.uint("Type") {
        UPS => "Uninterruptible power supply",
        5 => "Wireless mouse",
        6 => "Wireless keyboard",
        7 => "Personal digital assistant",
        8 => "Cellphone",
        9 => "Media player",
        10 => "Tablet",
        11 => "Computer",
        12 => "Gaming input device",
        _ => "Battery",
    }
}

/// How full something is.
struct LevelBar(f64);

impl Widget<Tuna> for LevelBar {
    fn build(self: Box<Self>, b: &mut Build<'_, Tuna>) -> El {
        let s = b.style;
        let color = match self.0 {
            p if p <= 3.0 => rune::Color::srgb(0xe01b24),
            p if p <= 10.0 => rune::Color::srgb(0xe5a50a),
            _ => s.accent_bg,
        };
        let full = (self.0 / 100.0).clamp(0.0, 1.0) as f32;
        row()
            .grow(1.0)
            .h(8.0)
            .radius(4.0)
            .clip_rounded(4.0)
            .fill(s.trough())
            .child(
                rune::el()
                    .w(0.0)
                    .grow(full.max(0.0001))
                    .h(8.0)
                    .radius(4.0)
                    .fill(color),
            )
            .child(rune::el().w(0.0).grow((1.0 - full).max(0.0001)).h(8.0))
    }
}

/// A battery with its level.
struct BatteryRow {
    key: String,
    /// None for the only battery, whose state is under the bar.
    name: Option<String>,
    icon: Option<String>,
    percent: f64,
    state: String,
}

impl BatteryRow {
    fn new(device: &Object<'_>, name: Option<String>) -> Self {
        let supply = matches!(device.uint("Type"), BATTERY | UPS);
        Self {
            key: format!("battery-{}", device.path),
            name,
            icon: Some(device.string("IconName")).filter(|i| supply && !i.is_empty()),
            percent: device.get("Percentage").unwrap_or(0.0),
            state: state(device),
        }
    }
}

impl Row<Tuna> for BatteryRow {
    fn info(&self) -> adw::RowInfo {
        adw::RowInfo {
            key: self.key.clone(),
            title: self.name.clone().unwrap_or_else(|| "Battery".into()),
            subtitle: Some(self.state.clone()),
            visible: true,
        }
    }

    fn build(self: Box<Self>, b: &mut Build<'_, Tuna>) -> El {
        let s = b.style;
        let info = self.info();
        let level = format!("{:.0} %", self.percent.floor());
        let words = |t: &str| text(t.to_owned()).font(s.body());
        let bar = Box::new(LevelBar(self.percent)).build(b);
        let e = col()
            .key(self.key)
            .role("group")
            .label(info.title)
            .w_full()
            .px(14.0)
            .pt(18.0)
            .pb(16.0)
            .gap(10.0);
        match self.name {
            None => e.child(row().w_full().child(bar)).child(
                row()
                    .w_full()
                    .child(words(&self.state).grow(1.0))
                    .child(words(&level)),
            ),
            Some(name) => {
                let mut line = row().w_full().items_center().gap(12.0).child(words(&name));
                if let Some(icon) = self.icon {
                    line = line.child(adw::icon::symbolic(&icon, 16.0, s.dimmed()));
                }
                let line = line.child(words(&level).color(s.dimmed())).child(bar);
                e.child(line)
            }
        }
    }
}

/// A note about something above it.
fn note(key: String, about: String) -> ActionRow<Tuna> {
    ActionRow::new(key, about).prefix(Image::new("info-outline-symbolic").size(24.0))
}

pub fn panel(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let portable = portable(&t.bus);
    if !portable {
        let page = general(t, page, false);
        let page = saving(t, page, false);
        return page.group(general_group(t, false)).group(caffeine(t));
    }
    let views = [
        View::new("general", "General").icon("org.gnome.Settings-power-symbolic"),
        View::new("saving", "Power Saving").icon("power-saving-symbolic"),
    ];
    let (page, view) = t.views(page, "power", views);
    if view == "saving" {
        return saving(t, page, true).group(caffeine(t));
    }
    general(t, page, true).group(general_group(t, true))
}

/// Batteries, charging, devices and power modes.
fn general(t: &Tuna, page: Page<Tuna>, portable: bool) -> Page<Tuna> {
    let own: Vec<_> = batteries(&t.bus).collect();
    let supplies: Vec<_> = supplies(&t.bus).collect();
    let all = t.bus.objects(UPOWER, DEVICE);
    let sum = all.into_iter().find(|d| d.path.ends_with("/DisplayDevice"));
    let on_ups = sum.as_ref().is_some_and(|d| d.uint("Type") == UPS) || own.is_empty();
    let title = match own.len() {
        _ if on_ups => "UPS",
        0 | 1 => "Battery Level",
        _ => "Battery Levels",
    };
    let mut levels = group(title);
    if on_ups {
        levels = levels.rows(supplies.iter().map(|d| BatteryRow::new(d, None)));
    } else if own.len() == 1 {
        levels = levels.rows(own.iter().map(|d| BatteryRow::new(d, None)));
    } else {
        levels = levels
            .rows(sum.iter().map(|d| BatteryRow::new(d, None)))
            .rows(own.iter().enumerate().map(|(i, d)| {
                let name = if i == 0 { "Main" } else { "Extra" };
                BatteryRow::new(d, Some(name.into()))
            }));
    }
    let page = if portable { page.group(levels) } else { page };
    let limits: Vec<_> = own
        .iter()
        .filter(|b| b.bool("ChargeThresholdSupported"))
        .collect();
    let page = if limits.is_empty() {
        page
    } else {
        page.group(charging(&limits))
    };
    let mut others: Vec<_> = t
        .bus
        .objects(UPOWER, DEVICE)
        .filter(|d| {
            let supply = d.uint("Type") == BATTERY && d.bool("PowerSupply");
            d.uint("Type") >= BATTERY
                && !supply
                && !(on_ups && d.uint("Type") == UPS)
                && !d.path.ends_with("/DisplayDevice")
        })
        .collect();
    others.sort_by_key(|d| d.uint("Type"));
    let page = if others.is_empty() {
        page
    } else {
        page.group(group("Connected Devices").rows(others.iter().map(|d| {
            let model = Some(d.string("Model")).filter(|m| !m.is_empty());
            BatteryRow::new(d, Some(model.unwrap_or_else(|| kind(d).into())))
        })))
    };
    modes(t, page)
}

fn general_group(t: &Tuna, portable: bool) -> PreferencesGroup<Tuna> {
    let mut actions: Vec<_> = [
        ("suspend", "Suspend"),
        ("interactive", "Power Off"),
        ("hibernate", "Hibernate"),
    ]
    .into_iter()
    .filter(|(id, _)| t.power.actions.contains(id))
    .collect();
    // The button isn't for settings where it only has one.
    let several = !actions.is_empty();
    actions.push(("nothing", "Nothing"));
    let hosted = |kinds: &[&str]| kinds.contains(&chassis(t).as_str());
    let button = combo(t, power::POWER_BUTTON, "Power Button Behavior", &actions)
        .visible(several && !hosted(&["vm", "tablet", "handset"]));
    let percentage = switch(t, interface::BATTERY_PERCENTAGE, "Show Battery Percentage")
        .subtitle("Show exact charge level in the top bar")
        .visible(portable);
    group("General").row(button).row(percentage)
}

fn chassis(t: &Tuna) -> String {
    let host = t.bus.object(
        HOSTNAME,
        "/org/freedesktop/hostname1",
        "org.freedesktop.hostname1",
    );
    host.map(|h| h.string("Chassis")).unwrap_or_default()
}

fn suspend(t: &Tuna, key: Key, title: &str) -> SwitchRow<Tuna> {
    let s = &t.settings;
    SwitchRow::new(id(key), title)
        .active(s.string(key) != "nothing")
        .visible(s.has(key))
        .enabled(s.is_writable(key))
        .on_toggle(move |t: &mut Tuna, on, ev| {
            t.set(ev, |s| {
                s.set_string(key, if on { "suspend" } else { "nothing" })
            });
        })
}

fn saving(t: &Tuna, page: Page<Tuna>, portable: bool) -> Page<Tuna> {
    let s = &t.settings;
    let part = |service, path, property| {
        t.bus
            .objects(service, path)
            .next()
            .is_some_and(|o| o.bool(property))
    };
    let dims = part(BRIGHTNESS, BRIGHTNESS.name, "HasBrightnessControl");
    let light = part(SENSORS, SENSORS.name, "HasAmbientLight");
    let mut screen = Vec::new();
    if dims && light {
        screen.push(
            switch(t, power::AMBIENT, "Automatic Screen Brightness")
                .subtitle("Adjust screen brightness to the surrounding light"),
        );
    }
    if dims {
        screen.push(
            switch(t, power::DIM, "Dim Screen")
                .subtitle("Reduce screen brightness when the device is inactive"),
        );
    }
    if batteries(&t.bus).next().is_some() && t.bus.runs(PROFILES) {
        screen.push(
            switch(t, power::SAVER_ON_LOW, "Automatic Power Saver")
                .subtitle("Turn on power saver mode when battery power is low"),
        );
    }
    let title = |on: bool| if on && !portable { "Power Saving" } else { "" };
    let named = |title: &str| {
        if title.is_empty() {
            PreferencesGroup::new()
        } else {
            group(title)
        }
    };
    let first = named(title(!screen.is_empty()));
    let blank = named(title(screen.is_empty()));
    let blanks = s.number(session::IDLE_DELAY) > 0.0;
    let delay = time(
        t,
        session::IDLE_DELAY,
        "Delay",
        &[60.0, 120.0, 180.0, 240.0, 300.0, 480.0, 600.0, 720.0, 900.0],
        None,
    );
    let delay = if blanks {
        delay
    } else {
        delay.selected(back(t).to_string()).enabled(false)
    };
    let page = page
        .group(first.rows(screen).row(combo(
            t,
            brightness::FLOOR,
            "Lowest Screen Brightness",
            &[
                ("gnome", "Comfortable"),
                ("minimum", "As Dim as Possible"),
                ("off", "Off"),
            ],
        )))
        .group(
            blank
                .row(
                    SwitchRow::new("blank", "Automatic Screen Blank")
                        .subtitle("Turn the screen off after a period of inactivity")
                        .active(blanks)
                        .visible(s.has(session::IDLE_DELAY))
                        .enabled(s.is_writable(session::IDLE_DELAY))
                        .on_toggle(|t: &mut Tuna, on, ev| {
                            let to = if on { back(t) } else { 0.0 };
                            t.power.blank = t.settings.number(session::IDLE_DELAY);
                            t.set(ev, |s| s.set_number(session::IDLE_DELAY, to));
                        }),
                )
                .row(delay),
        );
    let phone = ["tablet", "watch", "handset"].contains(&chassis(t).as_str());
    let times: &[f64] = if phone {
        &[60.0, 120.0, 300.0, 600.0]
    } else {
        &[
            900.0, 1200.0, 1500.0, 1800.0, 2700.0, 3600.0, 4800.0, 5400.0, 6000.0, 7200.0,
        ]
    };
    if !t.power.suspends || chassis(t) == "vm" {
        return page;
    }
    let on = |key| s.string(key) != "nothing";
    let wait = |key, on| time(t, key, "Delay", times, None).enabled(on);
    let page = if portable {
        page.group(
            group("Automatic Suspend")
                .row(suspend(t, power::BATTERY_TYPE, "On Battery Power"))
                .row(wait(power::BATTERY_TIMEOUT, on(power::BATTERY_TYPE))),
        )
    } else {
        page
    };
    let plugged = if portable {
        "When Plugged In"
    } else {
        "Automatic Suspend"
    };
    let page = page.group(
        PreferencesGroup::new()
            .row(suspend(t, power::AC_TYPE, plugged))
            .row(wait(power::AC_TIMEOUT, on(power::AC_TYPE))),
    );
    if on(power::AC_TYPE) && (!portable || on(power::BATTERY_TYPE)) {
        return page;
    }
    page.group(PreferencesGroup::new().row(note(
        "suspend-note".into(),
        "Disabling automatic suspend will result in higher power consumption. It is recommended \
         to keep automatic suspend enabled."
            .into(),
    )))
}

/// The time before the screen blanks when it does again.
fn back(t: &Tuna) -> f64 {
    if t.power.blank > 0.0 {
        t.power.blank
    } else {
        300.0
    }
}

fn caffeine(t: &Tuna) -> PreferencesGroup<Tuna> {
    crate::panels::caffeine_group(t)
}

fn charging(batteries: &[&Object<'_>]) -> PreferencesGroup<Tuna> {
    let limited = batteries.iter().any(|b| b.bool("ChargeThresholdEnabled"));
    let choice = |on: bool, key: &str, title: &str, about: &str| {
        let paths: Vec<_> = batteries.iter().map(|b| b.path.to_owned()).collect();
        RadioRow::new(key, title)
            .subtitle(about)
            .active(limited == on)
            .on_activated(move |t: &mut Tuna, _| {
                for path in &paths {
                    let call = Call::new(UPOWER, path, DEVICE, "EnableChargeThreshold");
                    t.bus.tell(call.args((on,)), "Couldn’t change charging");
                }
            })
    };
    group("Battery Charging")
        .row(choice(
            false,
            "charge-full",
            "Maximize Charge",
            "Uses all battery capacity. Degrades batteries more quickly.",
        ))
        .row(choice(
            true,
            "charge-preserve",
            "Preserve Battery Health",
            "Increases battery longevity by maintaining lower charge levels",
        ))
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
    let known = [
        (
            "performance",
            "Performance",
            "High performance and power usage",
        ),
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
    let page = page.group(group("Power Mode").rows(rows));
    let mut notes = Vec::new();
    match service.string("PerformanceDegraded").as_str() {
        "" => {}
        "high-operating-temperature" => notes.push(
            "Performance mode temporarily disabled due to high operating temperature".to_owned(),
        ),
        "lap-detected" => notes.push(
            "Lap detected: performance mode temporarily unavailable. Move the device to a stable \
             surface to restore."
                .into(),
        ),
        _ => notes.push("Performance mode temporarily disabled".into()),
    }
    let holds: Vec<HashMap<String, Variant>> =
        service.get("ActiveProfileHolds").unwrap_or_default();
    for hold in holds {
        let word = |name| hold.get(name).and_then(|v: &Variant| v.str());
        let Some(app) = word("ApplicationId") else {
            continue;
        };
        let mode = match word("Profile") {
            Some("power-saver") if app == "org.gnome.SettingsDaemon.Power" => {
                notes.push(
                    "Power saver enabled due to low battery. Previous mode will be restored when \
                     battery is charged."
                        .into(),
                );
                continue;
            }
            Some("power-saver") => "Power Saver",
            _ => "Performance",
        };
        notes.push(format!("{mode} mode activated by “{}”", t.app_name(app)));
    }
    if notes.is_empty() {
        return page;
    }
    let notes = notes
        .into_iter()
        .enumerate()
        .map(|(i, about)| note(format!("mode-note-{i}"), about));
    page.group(PreferencesGroup::new().rows(notes))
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
    fn states() {
        let mut bus = Bus::fake();
        sample(&mut bus);
        assert_eq!(
            batteries(&bus).map(|b| state(&b)).collect::<Vec<_>>(),
            ["2 hours 5 minutes remaining"]
        );
    }
}
