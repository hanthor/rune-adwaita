use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use adw::prelude::*;
use adw::rune::{Color, El, Pixels, SurfaceFit, col, el, text};
use adw::ui::{Painted, Signal};
use gio::glib::prelude::ToVariant;
use gio::glib::variant::ObjectPath;

use crate::dbus::{self, Call, Side};
use crate::items::matching;
use crate::{Item, Setup};

const LOCATION: Key = Key {
    schema: "org.gnome.system.location",
    path: None,
    name: "enabled",
};
const SHOWN: usize = 5;
const ZONEINFO: &str = "/usr/share/zoneinfo";
const MAP_WIDTH: f32 = 800.0;
const MAP_HEIGHT: f32 = MAP_WIDTH * 409.0 / 800.0;
const PIN_HOT_POINT: (f32, f32) = (8.0, 15.0);
const GEOCLUE: &str = "org.freedesktop.GeoClue2";
const GEOCLUE_CLIENT: &str = "org.freedesktop.GeoClue2.Client";
const CITY_ACCURACY: u32 = 4;
const LOCATE_ATTEMPTS: u32 = 40;
const LOCATE_INTERVAL: Duration = Duration::from_millis(250);

#[derive(Clone, Debug, PartialEq)]
pub struct Zone {
    pub id: String,
    pub city: String,
    pub country: String,
    pub latitude: f64,
    pub longitude: f64,
}

impl Zone {
    fn label(&self) -> String {
        format!("{}, {}", self.city, self.country)
    }
}

pub trait Backend: Send + Sync {
    fn zones(&self) -> Vec<Zone>;
    fn locate(&self) -> Option<(f64, f64)>;
    fn set_timezone(&self, zone: &str) -> Result<(), String>;
}

struct System;

pub fn system() -> Arc<dyn Backend> {
    Arc::new(System)
}

fn read_zoneinfo(name: &str) -> String {
    std::fs::read_to_string(format!("{ZONEINFO}/{name}")).unwrap_or_default()
}

fn tab_rows(text: &str) -> impl Iterator<Item = Vec<&str>> {
    text.lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .map(|l| l.split('\t').collect())
}

fn degrees(part: &str, degree_digits: usize) -> Option<f64> {
    let sign = if part.starts_with('-') { -1.0 } else { 1.0 };
    let digits = part.get(1..)?;
    let number = |from: usize, to: usize| -> Option<f64> { digits.get(from..to)?.parse().ok() };
    let minutes = number(degree_digits, degree_digits + 2)?;
    let seconds = number(degree_digits + 2, degree_digits + 4).unwrap_or(0.0);
    Some(sign * (number(0, degree_digits)? + minutes / 60.0 + seconds / 3600.0))
}

fn coordinates(iso6709: &str) -> Option<(f64, f64)> {
    let split = iso6709.get(1..)?.find(['+', '-'])? + 1;
    let (latitude, longitude) = iso6709.split_at(split);
    Some((degrees(latitude, 2)?, degrees(longitude, 3)?))
}

pub fn parse_zones(zone_tab: &str, countries: &str) -> Vec<Zone> {
    let names: HashMap<&str, &str> = tab_rows(countries)
        .filter_map(|row| Some((*row.first()?, *row.get(1)?)))
        .collect();
    let mut zones: Vec<Zone> = tab_rows(zone_tab)
        .filter_map(|row| {
            let code = row.first()?.split(',').next()?;
            let (latitude, longitude) = coordinates(row.get(1)?)?;
            let id = *row.get(2)?;
            let city = id.rsplit('/').next()?.replace('_', " ");
            let country = names.get(code).copied().unwrap_or(code).to_owned();
            Some(Zone {
                id: id.to_owned(),
                city,
                country,
                latitude,
                longitude,
            })
        })
        .collect();
    zones.sort_by_key(|z| z.city.to_lowercase());
    zones
}

fn distance(zone: &Zone, latitude: f64, longitude: f64) -> f64 {
    let (a, b) = (zone.latitude.to_radians(), latitude.to_radians());
    let across = (zone.longitude - longitude).to_radians();
    let haversine =
        ((b - a) / 2.0).sin().powi(2) + a.cos() * b.cos() * (across / 2.0).sin().powi(2);
    haversine.sqrt().asin()
}

pub fn nearest(zones: &[Zone], latitude: f64, longitude: f64) -> Option<&Zone> {
    zones.iter().min_by(|a, b| {
        distance(a, latitude, longitude).total_cmp(&distance(b, latitude, longitude))
    })
}

fn call<'a>(name: &'a str, path: &'a str, interface: &'a str, method: &'a str) -> Call<'a> {
    Call {
        side: Side::System,
        name,
        path,
        interface,
        method,
    }
}

fn geoclue_position(client: &str) -> Option<(f64, f64)> {
    let location = (0..LOCATE_ATTEMPTS).find_map(|_| {
        std::thread::sleep(LOCATE_INTERVAL);
        let path = dbus::property::<ObjectPath>(
            Side::System,
            GEOCLUE,
            client,
            GEOCLUE_CLIENT,
            "Location",
        )?;
        (path.as_str() != "/").then(|| path.as_str().to_owned())
    })?;
    let read = |name| {
        dbus::property::<f64>(
            Side::System,
            GEOCLUE,
            &location,
            "org.freedesktop.GeoClue2.Location",
            name,
        )
    };
    Some((read("Latitude")?, read("Longitude")?))
}

fn set_client_property(client: &str, name: &str, value: gio::glib::Variant) -> Result<(), String> {
    let set = call(GEOCLUE, client, "org.freedesktop.DBus.Properties", "Set");
    dbus::call(&set, Some(&(GEOCLUE_CLIENT, name, value).to_variant())).map(|_| ())
}

fn locate_with_geoclue() -> Result<Option<(f64, f64)>, String> {
    let get = call(
        GEOCLUE,
        "/org/freedesktop/GeoClue2/Manager",
        "org.freedesktop.GeoClue2.Manager",
        "GetClient",
    );
    let answer = dbus::call(&get, None)?;
    let client = answer
        .try_child_value(0)
        .and_then(|c| c.get::<ObjectPath>())
        .ok_or("no client path")?;
    let client = client.as_str();
    set_client_property(
        client,
        "DesktopId",
        "gnome-initial-setup".to_variant().to_variant(),
    )?;
    set_client_property(
        client,
        "RequestedAccuracyLevel",
        CITY_ACCURACY.to_variant().to_variant(),
    )?;
    dbus::call(&call(GEOCLUE, client, GEOCLUE_CLIENT, "Start"), None)?;
    let position = geoclue_position(client);
    let _ = dbus::call(&call(GEOCLUE, client, GEOCLUE_CLIENT, "Stop"), None);
    Ok(position)
}

impl Backend for System {
    fn zones(&self) -> Vec<Zone> {
        let tab = match read_zoneinfo("zone.tab") {
            tab if tab.is_empty() => read_zoneinfo("zone1970.tab"),
            tab => tab,
        };
        parse_zones(&tab, &read_zoneinfo("iso3166.tab"))
    }

    fn locate(&self) -> Option<(f64, f64)> {
        locate_with_geoclue()
            .map_err(|e| eprintln!("Couldn’t find the location: {e}"))
            .ok()
            .flatten()
    }

    fn set_timezone(&self, zone: &str) -> Result<(), String> {
        let set = call(
            "org.freedesktop.timedate1",
            "/org/freedesktop/timedate1",
            "org.freedesktop.timedate1",
            "SetTimezone",
        );
        dbus::call(&set, Some(&(zone, true).to_variant())).map(|_| ())
    }
}

const SEARCH: &str = "timezone/search_entry/location_search";
const RESULTS: &str = "timezone/search_entry/location_results";
const MAP: &str = "timezone/map";
const SEARCH_BUBBLE: &str = "timezone/search_overlay";
const CITY_ROW: &str = "TimezoneCityRow";
const MAP_CLASS: &str = "CcTimezoneMap";

#[derive(Default)]
pub struct State {
    zones: Vec<Zone>,
    items: Vec<Item>,
    shown: Vec<String>,
    typed: bool,
    selected: Option<String>,
    position: Option<(f64, f64)>,
}

impl State {
    fn zone(&self) -> Option<&Zone> {
        let id = self.selected.as_deref()?;
        self.zones.iter().find(|z| z.id == id)
    }
}

fn show_zone(app: &mut Setup, id: &str) {
    app.timezone.selected = Some(id.to_owned());
    let Some(zone) = app.timezone.zone().cloned() else {
        return;
    };
    app.ui.set(MAP, "selected", true);
    app.ui.set(MAP, "latitude", zone.latitude);
    app.ui.set(MAP, "longitude", zone.longitude);
    app.ui.set(MAP, "label", zone.label());
    app.ui.set(MAP, "zone", zone.id);
    app.ui.set(SEARCH_BUBBLE, "visible", false);
    clear_results(app);
    // Next was waiting for this.
    app.refresh();
}

fn choose_from_search(app: &mut Setup, id: &str) {
    show_zone(app, id);
    let label = app.timezone.zone().map(Zone::label).unwrap_or_default();
    app.ui.set(SEARCH, "text", label);
}

fn choose_from_map(app: &mut Setup, id: &str) {
    show_zone(app, id);
    app.ui.set(SEARCH, "text", "");
}

fn clear_results(app: &mut Setup) {
    for row in app.ui.instances(CITY_ROW) {
        app.ui.remove(&row);
    }
    app.timezone.shown.clear();
    app.ui.set(RESULTS, "visible", false);
}

fn list_matches(app: &mut Setup) {
    clear_results(app);
    let search = app.ui.string(SEARCH, "text");
    if search.trim().is_empty() {
        return;
    }
    let found: Vec<Item> = matching(&app.timezone.items, &search, "")
        .into_iter()
        .take(SHOWN)
        .cloned()
        .collect();
    for (index, item) in found.iter().enumerate() {
        let row = format!("city_{index}");
        app.ui.append(RESULTS, CITY_ROW, &row);
        app.ui.set(&row, "title", item.title.clone());
        app.ui.set(&row, "subtitle", item.subtitle.clone());
        app.timezone.shown.push(item.id.clone());
    }
    app.ui.set(RESULTS, "visible", !found.is_empty());
}

fn detect(app: &mut Setup) {
    let state = &app.timezone;
    if state.selected.is_some() || state.typed {
        return;
    }
    let Some((latitude, longitude)) = state.position else {
        return;
    };
    if let Some(zone) = nearest(&state.zones, latitude, longitude).map(|z| z.id.clone()) {
        choose_from_search(app, &zone);
    }
}

fn location_allowed(app: &Setup) -> bool {
    !app.settings.has(LOCATION) || app.settings.bool(LOCATION)
}

pub fn signal(app: &mut Setup, signal: &Signal, _: &mut adw::Event<'_>) -> bool {
    match (signal.handler.as_str(), signal.name.as_str()) {
        ("search_changed", _) => {
            app.timezone.typed = true;
            list_matches(app);
        }
        ("city_chosen", _) => {
            let index = signal
                .object
                .strip_prefix("city_")
                .and_then(|i| i.parse::<usize>().ok());
            let Some(id) = index.and_then(|i| app.timezone.shown.get(i).cloned()) else {
                return false;
            };
            choose_from_search(app, &id);
        }
        (MAP_CLASS, "pressed") => {
            let (x, y) = pressed_on_picture(app);
            let Some(id) = nearest_to_point(&app.timezone.zones, x, y).map(|z| z.id.clone()) else {
                return false;
            };
            choose_from_map(app, &id);
        }
        _ => return false,
    }
    true
}

pub fn enter(app: &mut Setup, ev: &mut adw::Event<'_>) {
    if !app.timezone.zones.is_empty() {
        return;
    }
    let backend = app.services.timezone.clone();
    app.background(
        ev,
        move || backend.zones(),
        |s, zones, _| {
            s.timezone.items = zones
                .iter()
                .map(|z| Item::new(z.id.clone(), z.city.clone()).subtitle(z.country.clone()))
                .collect();
            s.timezone.zones = zones;
            detect(s);
        },
    );
    if !location_allowed(app) {
        return;
    }
    let backend = app.services.timezone.clone();
    app.background(
        ev,
        move || backend.locate(),
        |s, position, _| {
            s.timezone.position = position;
            detect(s);
        },
    );
}

/// As in GNOME Initial Setup, Next waits for a time zone.
pub fn complete(app: &Setup) -> bool {
    app.timezone.selected.is_some()
}

pub fn apply(app: &mut Setup) {
    let Some(zone) = app.timezone.selected.clone() else {
        return;
    };
    let backend = app.services.timezone.clone();
    let set = move || {
        if let Err(e) = backend.set_timezone(&zone) {
            eprintln!("Couldn’t set the time zone: {e}");
        }
    };
    if app.handle().is_some() {
        std::thread::spawn(set);
    } else {
        set();
    }
}

const MAP_PICTURES: [(&str, &[u8]); 2] = [
    ("map", include_bytes!("../data/pictures/bg.png")),
    ("pin", include_bytes!("../data/pictures/pin.png")),
];

type Loaded = (Pixels, (f32, f32));

fn picture(name: &'static str) -> Option<Loaded> {
    thread_local!(static LOADED: RefCell<HashMap<&'static str, Loaded>> = RefCell::default());
    LOADED.with_borrow_mut(|loaded| {
        if let Some(found) = loaded.get(name) {
            return Some(found.clone());
        }
        let (_, png) = MAP_PICTURES.iter().find(|(n, _)| *n == name)?;
        let (w, h, rgba) =
            adw::rune::raster_rgba_contain(png, 1000, 1000, Default::default()).ok()?;
        let found = (Pixels::from_rgba(w, h, rgba), (w as f32, h as f32));
        loaded.insert(name, found.clone());
        Some(found)
    })
}

pub fn map_point(latitude: f64, longitude: f64) -> (f32, f32) {
    const LEFT_SHIFT_DEGREES: f64 = -6.0;
    const TOP_LATITUDE: f64 = 81.0;
    const BOTTOM_LATITUDE: f64 = -59.0;
    const FULL_RANGE: f64 = 4.606_825_086_76;
    let stretched = |latitude: f64| {
        1.25 * (std::f64::consts::FRAC_PI_4 + 0.4 * latitude.to_radians())
            .tan()
            .ln()
    };
    let top_offset = FULL_RANGE * TOP_LATITUDE / 180.0;
    let range = (stretched(BOTTOM_LATITUDE) - top_offset).abs();
    let x = f64::from(MAP_WIDTH) * ((180.0 + longitude) / 360.0 + LEFT_SHIFT_DEGREES / 180.0);
    let y = (stretched(latitude) - top_offset).abs() / range * f64::from(MAP_HEIGHT);
    (
        (x.floor() as f32).clamp(0.0, MAP_WIDTH),
        (y.floor() as f32).clamp(0.0, MAP_HEIGHT),
    )
}

fn pressed_on_picture(app: &Setup) -> (f32, f32) {
    let number = |property| app.ui.number(MAP, property) as f32;
    let margin = |size: f32, picture: f32| (size - picture).max(0.0) / 2.0;
    (
        number("pressed-x") - margin(number("width"), MAP_WIDTH),
        number("pressed-y") - margin(number("height"), MAP_HEIGHT),
    )
}

fn nearest_to_point(zones: &[Zone], x: f32, y: f32) -> Option<&Zone> {
    let squared_distance = |zone: &Zone| {
        let (zone_x, zone_y) = map_point(zone.latitude, zone.longitude);
        (zone_x - x).powi(2) + (zone_y - y).powi(2)
    };
    zones
        .iter()
        .min_by(|a, b| squared_distance(a).total_cmp(&squared_distance(b)))
}

fn bubble(lines: El) -> El {
    col()
        .px(24.0)
        .py(12.0)
        .radius(9.0)
        .fill(Color::srgb(0x333333).alpha(0.7))
        .child(lines)
}

pub fn paint_bubble(bubble: &Painted<'_>) -> El {
    let white = Color::srgb(0xffffff);
    col()
        .size(240.0 * bubble.style.prefs.text_scale, 160.0)
        .center()
        .gap(12.0)
        .radius(18.0)
        .fill(Color::srgb(0x000000).alpha(0.6))
        .child(adw::icon::symbolic(
            &bubble.string("icon-name"),
            64.0,
            white,
        ))
        .child(
            text(bubble.string("label"))
                .font(bubble.style.heading())
                .color(white),
        )
}

pub fn paint_map(map: &Painted<'_>) -> El {
    let s = map.style;
    let mut frame = el()
        .size(MAP_WIDTH, MAP_HEIGHT)
        .radius(6.0)
        .border(1.0, s.border());
    if let Some((pixels, _)) = picture("map") {
        frame = frame.pixels_fit(&pixels, SurfaceFit::Fit);
    }
    if map.bool("selected", false) {
        frame = pin_zone(map, frame);
    }
    col().w_full().h_full().center().child(frame)
}

fn pin_zone(map: &Painted<'_>, frame: El) -> El {
    let s = map.style;
    let word = |content: String, bold: bool| {
        let font = if bold { s.heading() } else { s.smaller() };
        text(content)
            .font(font)
            .color(Color::srgb(0xffffff))
            .a11y_hidden()
    };
    let (x, y) = map_point(map.number("latitude", 0.0), map.number("longitude", 0.0));
    let label = map.string("label");
    let words = col()
        .child(word(label.clone(), true))
        .child(word(map.string("zone"), false));
    let on_left = x >= MAP_WIDTH / 2.0;
    let bubble_x = if on_left { x - 25.0 - 190.0 } else { x + 25.0 };
    let frame = frame.child(
        bubble(words)
            .absolute(bubble_x.clamp(0.0, MAP_WIDTH - 190.0), (y - 24.0).max(0.0))
            .w(190.0),
    );
    match picture("pin") {
        Some((pixels, (w, h))) => frame.child(
            el().size(w, h)
                .absolute(x - PIN_HOT_POINT.0, y - PIN_HOT_POINT.1)
                .pixels_fit(&pixels, SurfaceFit::Fit)
                .label(format!("Current timezone: {label}")),
        ),
        None => frame,
    }
}

#[cfg(test)]
pub struct Fake {
    pub position: Option<(f64, f64)>,
    pub set: std::sync::Mutex<Vec<String>>,
}

#[cfg(test)]
impl Fake {
    fn at(position: Option<(f64, f64)>) -> Arc<Self> {
        Arc::new(Self {
            position,
            set: Default::default(),
        })
    }
}

#[cfg(test)]
impl Backend for Fake {
    fn zones(&self) -> Vec<Zone> {
        let zone = |id: &str, city: &str, country: &str, latitude, longitude| Zone {
            id: id.into(),
            city: city.into(),
            country: country.into(),
            latitude,
            longitude,
        };
        vec![
            zone("Europe/Berlin", "Berlin", "Germany", 52.5, 13.4),
            zone("America/New_York", "New York", "United States", 40.7, -74.0),
            zone("Asia/Tokyo", "Tokyo", "Japan", 35.7, 139.7),
        ]
    }

    fn locate(&self) -> Option<(f64, f64)> {
        self.position
    }

    fn set_timezone(&self, zone: &str) -> Result<(), String> {
        self.set.lock().unwrap().push(zone.to_owned());
        Ok(())
    }
}

#[cfg(test)]
pub fn fake() -> Arc<dyn Backend> {
    Fake::at(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Step;
    use crate::tests::start;

    fn open(position: Option<(f64, f64)>) -> (adw::testing::Tester<Setup>, Arc<Fake>) {
        let backend = Fake::at(position);
        let mut t = start(Step::Timezone);
        let installed = backend.clone();
        t.act(move |s, ev| {
            s.settings.set_bool(LOCATION, true);
            s.services.timezone = installed;
            s.timezone = State::default();
            enter(s, ev);
        });
        (t, backend)
    }

    fn hint_visible(t: &adw::testing::Tester<Setup>) -> bool {
        t.app().ui.get(SEARCH_BUBBLE, "visible") != Some(false.into())
    }

    fn search_for(t: &mut adw::testing::Tester<Setup>, city: &str) {
        t.click("location_search-entry");
        t.type_text(city);
    }

    #[test]
    fn searching_for_a_city_and_going_on_sets_its_zone() {
        let (mut t, backend) = open(None);
        search_for(&mut t, "tokyo");
        t.click("city_0");
        assert_eq!(t.app().ui.string(SEARCH, "text"), "Tokyo, Japan");
        assert!(!hint_visible(&t));
        t.click("setup_forward");
        assert_eq!(*backend.set.lock().unwrap(), ["Asia/Tokyo"]);
    }

    #[test]
    fn going_back_sets_nothing() {
        let (mut t, backend) = open(None);
        search_for(&mut t, "tokyo");
        t.click("city_0");
        t.click("setup_back");
        assert!(backend.set.lock().unwrap().is_empty());
    }

    #[test]
    fn next_waits_for_a_time_zone() {
        let (mut t, _) = open(None);
        t.click("setup_forward");
        assert_eq!(t.app().step(), Step::Timezone);
        search_for(&mut t, "tokyo");
        t.click("city_0");
        t.click("setup_forward");
        assert_ne!(t.app().step(), Step::Timezone);
    }

    #[test]
    fn the_hint_shows_until_a_city_is_chosen() {
        let (t, _) = open(None);
        assert!(hint_visible(&t));
    }

    #[test]
    fn the_found_location_fills_in_the_nearest_zone() {
        let (mut t, backend) = open(Some((48.9, 2.3)));
        assert_eq!(t.app().timezone.selected.as_deref(), Some("Europe/Berlin"));
        t.click("setup_forward");
        assert_eq!(*backend.set.lock().unwrap(), ["Europe/Berlin"]);
    }

    #[test]
    fn a_chosen_city_is_not_replaced_by_the_found_location() {
        let (mut t, _) = open(None);
        t.act(|s, _| {
            choose_from_search(s, "Asia/Tokyo");
            s.timezone.position = Some((52.5, 13.4));
            detect(s);
        });
        assert_eq!(t.app().timezone.selected.as_deref(), Some("Asia/Tokyo"));
    }

    #[test]
    fn typing_stops_waiting_for_the_found_location() {
        let (mut t, _) = open(None);
        search_for(&mut t, "zzz");
        t.act(|s, _| {
            s.timezone.position = Some((52.5, 13.4));
            detect(s);
        });
        assert_eq!(t.app().timezone.selected, None);
    }

    #[test]
    fn pressing_the_map_picks_the_nearest_zone_and_clears_the_search() {
        let (mut t, _) = open(None);
        search_for(&mut t, "tokyo");
        let (x, y) = map_point(40.7, -74.0);
        t.act(move |s, ev| {
            s.ui.set(MAP, "width", f64::from(MAP_WIDTH) + 200.0);
            s.ui.set(MAP, "height", f64::from(MAP_HEIGHT));
            s.ui.set(MAP, "pressed-x", f64::from(x) + 100.0);
            s.ui.set(MAP, "pressed-y", f64::from(y));
            let pressed = Signal {
                handler: MAP_CLASS.into(),
                object: "map".into(),
                name: "pressed".into(),
                detail: None,
            };
            assert!(signal(s, &pressed, ev));
        });
        assert_eq!(
            t.app().timezone.selected.as_deref(),
            Some("America/New_York")
        );
        assert_eq!(t.app().ui.string(SEARCH, "text"), "");
    }

    #[test]
    fn zone_tab_rows_become_cities_with_countries_and_coordinates() {
        let tab = "# comment\nDE,AT\t+5230+01322\tEurope/Berlin\tmost of Germany\n\
                   US\t+404251-0740023\tAmerica/New_York\tEastern\n";
        let countries = "# c\nDE\tGermany\nUS\tUnited States\n";
        let zones = parse_zones(tab, countries);
        assert_eq!(zones[0].id, "Europe/Berlin");
        assert_eq!(zones[0].country, "Germany");
        assert!((zones[0].latitude - 52.5).abs() < 1e-9);
        assert!((zones[0].longitude - 13.3666).abs() < 1e-3);
        assert_eq!(zones[1].city, "New York");
        assert!((zones[1].longitude + 74.0064).abs() < 1e-3);
    }

    #[test]
    fn nearest_prefers_the_closest_across_the_date_line() {
        let zones = Fake::at(None).zones();
        assert_eq!(nearest(&zones, 35.0, -179.0).unwrap().id, "Asia/Tokyo");
        assert_eq!(nearest(&zones, 40.0, -70.0).unwrap().id, "America/New_York");
        assert!(nearest(&[], 0.0, 0.0).is_none());
    }

    #[test]
    fn the_map_puts_places_where_the_picture_has_them() {
        let (x, y) = map_point(0.0, 0.0);
        assert!((x - MAP_WIDTH * (0.5 - 6.0 / 180.0)).abs() < 1.0);
        assert!(y > MAP_HEIGHT * 0.5 && y < MAP_HEIGHT);
        assert!(map_point(60.0, 10.0).1 < map_point(-30.0, 10.0).1);
    }
}
