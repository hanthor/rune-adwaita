//! Pairing a phone through Valent.
//!
//! The page lists what Valent finds. Choosing a phone opens its page in Valent, which shows the
//! key to compare with the phone's and asks before pairing, so nothing is paired from here.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use adw::ui::Signal;
use gio::glib::Variant;
use gio::glib::variant::ToVariant;

use crate::Setup;
use crate::dbus::{self, Call, Side};
use crate::network;

/// Tuna's build of Valent, as Ohio preinstalls it, then upstream's.
const APPS: [(&str, &str); 2] = [
    ("org.tunaos.valent", "/org/tunaos/valent"),
    ("ca.andyholmes.Valent", "/ca/andyholmes/Valent"),
];
const DEVICE_INTERFACE: &str = "ca.andyholmes.Valent.Device";
/// Ohio's order to install Valent on first boot.
const PREINSTALL: &str = "/usr/share/flatpak/preinstall.d/org.tunaos.valent.preinstall";
const DOWNLOAD: &str = "https://kdeconnect.kde.org/download.html";
const EVERY: Duration = Duration::from_secs(2);

const CONNECTED: u32 = 1;
const PAIRED: u32 = 2;
const PAIRING: u32 = 4 | 8;

#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub state: u32,
}

pub trait Backend: Send + Sync {
    /// Whether this computer has Valent, or will once its first install ends.
    fn offered(&self) -> bool;
    /// What Valent knows of, starting it where needed. None while it isn't installed.
    fn devices(&self) -> Option<Vec<Device>>;
    fn open_device(&self, id: &str) -> Result<(), String>;
}

struct System;

pub fn system() -> Arc<dyn Backend> {
    Arc::new(System)
}

fn lookup(dictionary: &Variant, key: &str) -> Option<Variant> {
    let entry = dictionary
        .iter()
        .find(|e| e.child_value(0).str() == Some(key))?;
    let value = entry.child_value(1);
    Some(if value.is::<Variant>() {
        value.as_variant()?
    } else {
        value
    })
}

fn parse_devices(managed_objects: &Variant) -> Vec<Device> {
    let device = |object: Variant| {
        let properties = lookup(&object.child_value(1), DEVICE_INTERFACE)?;
        let text = |name| {
            lookup(&properties, name)
                .and_then(|v| v.str().map(str::to_owned))
                .unwrap_or_default()
        };
        Some(Device {
            id: text("Id"),
            name: text("Name"),
            icon: text("IconName"),
            state: lookup(&properties, "State").and_then(|v| v.get::<u32>())?,
        })
    };
    let mut devices: Vec<_> = managed_objects.iter().filter_map(device).collect();
    // A device that is neither here nor paired is one seen earlier.
    devices.retain(|d| d.state & (CONNECTED | PAIRED) != 0);
    devices.sort_by(|a, b| (&a.name, &a.id).cmp(&(&b.name, &b.id)));
    devices
}

impl Backend for System {
    fn offered(&self) -> bool {
        Path::new(PREINSTALL).exists()
            || APPS
                .iter()
                .any(|(app, _)| gio::DesktopAppInfo::new(&format!("{app}.desktop")).is_some())
    }

    fn devices(&self) -> Option<Vec<Device>> {
        APPS.iter().find_map(|(name, path)| {
            let list = Call {
                side: Side::Session,
                name,
                path,
                interface: "org.freedesktop.DBus.ObjectManager",
                method: "GetManagedObjects",
            };
            let answer = dbus::call(&list, None).ok()?;
            Some(parse_devices(&answer.try_child_value(0)?))
        })
    }

    fn open_device(&self, id: &str) -> Result<(), String> {
        let mut failure = String::from("Valent is not installed.");
        for (name, path) in APPS {
            let activate = Call {
                side: Side::Session,
                name,
                path,
                interface: "org.freedesktop.Application",
                method: "ActivateAction",
            };
            let platform = std::collections::HashMap::<String, Variant>::new();
            let args = ("window", vec![id.to_variant()], platform).to_variant();
            match dbus::call(&activate, Some(&args)) {
                Ok(_) => return Ok(()),
                Err(e) => failure = e,
            }
        }
        Err(failure)
    }
}

#[derive(Default)]
pub struct State {
    /// None until Valent has answered.
    found: Option<Option<Vec<Device>>>,
    rows: usize,
    /// Ends the watch of an earlier visit.
    watch: Arc<AtomicU64>,
    error: String,
}

const CODE: &str = "phone/phone_code";
const DEVICES: &str = "phone/phone_devices";
const STATUS: &str = "phone/phone_status";
const SPINNER: &str = "phone/phone_spinner";

pub const NOT_INSTALLED: &str = "Valent, which connects your phone, isn’t installed yet. It \
                                 installs in the background after the first start. You can pair \
                                 your phone later from Quick Settings.";
pub const OFFLINE: &str = "Connect to the same network as your phone to find it. You can also \
                           pair it later from Quick Settings.";
const SEARCHING: &str = "Looking for phones on your network…";

pub fn shows(app: &Setup) -> bool {
    app.services.phone.offered()
}

fn paired(app: &Setup) -> bool {
    let devices = app.phone.found.as_ref().and_then(Option::as_ref);
    devices.is_some_and(|d| d.iter().any(|d| d.state & PAIRED != 0))
}

pub fn complete(app: &Setup) -> bool {
    paired(app)
}

pub fn enter(app: &mut Setup, ev: &mut adw::Event<'_>) {
    app.ui.set(CODE, "data", DOWNLOAD);
    app.phone.error.clear();
    sync(app);
    let backend = app.services.phone.clone();
    let watch = app.phone.watch.clone();
    let visit = watch.fetch_add(1, Ordering::SeqCst) + 1;
    let Some(handle) = app.handle() else {
        return app.background(ev, move || backend.devices(), |s, found, _| show(s, found));
    };
    std::thread::spawn(move || {
        while watch.load(Ordering::SeqCst) == visit {
            let found = backend.devices();
            let current = watch.clone();
            handle.update(move |s, _| {
                if current.load(Ordering::SeqCst) == visit {
                    show(s, found);
                    s.refresh();
                }
            });
            std::thread::sleep(EVERY);
        }
    });
}

pub fn stop(app: &mut Setup) {
    app.phone.watch.fetch_add(1, Ordering::SeqCst);
}

fn show(app: &mut Setup, found: Option<Vec<Device>>) {
    let found = Some(found);
    if app.phone.found != found {
        app.phone.found = found;
        sync(app);
    }
}

fn subtitle(device: &Device) -> &'static str {
    match device.state {
        s if s & PAIRED != 0 && s & CONNECTED != 0 => "Paired",
        s if s & PAIRED != 0 => "Paired, not connected",
        s if s & PAIRING != 0 => "Confirm the key in Valent and on the phone",
        _ => "Choose to pair",
    }
}

pub fn sync(app: &mut Setup) {
    for index in 0..app.phone.rows {
        app.ui.remove(&format!("phone_{index}"));
    }
    let found = app.phone.found.clone();
    let devices = found.clone().flatten().unwrap_or_default();
    for (index, device) in devices.iter().enumerate() {
        let row = format!("phone_{index}");
        app.ui.append(DEVICES, "PhoneRow", &row);
        // The row reads its title as markup.
        let name = gio::glib::markup_escape_text(&device.name);
        app.ui.set(&row, "title", name.to_string());
        app.ui.set(&row, "subtitle", subtitle(device));
        if !device.icon.is_empty() {
            app.ui
                .set(&format!("{row}/icon"), "icon-name", device.icon.clone());
        }
        app.ui
            .connect(&row, "activated", &format!("phone:{}", device.id));
    }
    app.phone.rows = devices.len();
    let offline = network::offline(app);
    let (searching, status) = match &found {
        _ if !app.phone.error.is_empty() => (false, app.phone.error.clone()),
        Some(None) => (false, NOT_INSTALLED.to_owned()),
        _ if !devices.is_empty() => (false, String::new()),
        _ if offline => (false, OFFLINE.to_owned()),
        _ => (true, SEARCHING.to_owned()),
    };
    app.ui.set(STATUS, "visible", !status.is_empty());
    app.ui.set(STATUS, "label", status);
    app.ui.set(SPINNER, "visible", searching);
}

pub fn signal(app: &mut Setup, signal: &Signal, ev: &mut adw::Event<'_>) -> bool {
    let Some(("phone", id)) = signal.handler.split_once(':') else {
        return false;
    };
    let (backend, id) = (app.services.phone.clone(), id.to_owned());
    app.background(
        ev,
        move || backend.open_device(&id),
        |s, opened, _| {
            s.phone.error = match opened {
                Ok(()) => String::new(),
                Err(e) => {
                    eprintln!("Couldn’t open Valent: {e}");
                    "Valent could not be opened.".to_owned()
                }
            };
            sync(s);
        },
    );
    true
}

#[cfg(test)]
pub use tests::fake;

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use adw::testing::Tester;
    use gio::glib::VariantTy;

    use super::*;
    use crate::{Mode, Services, Settings, Step};

    #[derive(Default)]
    pub struct Fake {
        pub missing: bool,
        pub devices: Mutex<Option<Vec<Device>>>,
        opened: Mutex<Vec<String>>,
    }

    impl Backend for Fake {
        fn offered(&self) -> bool {
            !self.missing
        }

        fn devices(&self) -> Option<Vec<Device>> {
            self.devices.lock().unwrap().clone()
        }

        fn open_device(&self, id: &str) -> Result<(), String> {
            self.opened.lock().unwrap().push(id.to_owned());
            Ok(())
        }
    }

    pub fn fake() -> Arc<dyn Backend> {
        Arc::new(Fake {
            devices: Mutex::new(Some(Vec::new())),
            ..Default::default()
        })
    }

    fn phone(state: u32) -> Device {
        Device {
            id: "abc".into(),
            name: "Ada’s <phone>".into(),
            icon: "phone-symbolic".into(),
            state,
        }
    }

    fn page(devices: Option<Vec<Device>>) -> (Tester<Setup>, Arc<Fake>) {
        let fake = Arc::new(Fake {
            devices: Mutex::new(devices),
            ..Default::default()
        });
        let mode = Mode::ExistingUser;
        let pages = crate::steps::plan(mode, &Default::default(), false);
        let mut services = Services::fake();
        services.phone = fake.clone();
        let mut setup = Setup::new(mode, pages, Settings::memory(), services, None);
        setup.open(Step::Phone);
        let mut t = Tester::new(setup, (1024.0, 900.0));
        t.act(Setup::start);
        (t, fake)
    }

    fn status(t: &Tester<Setup>) -> String {
        t.app().ui.string("phone/phone_status", "label")
    }

    #[test]
    fn without_valent_yet_the_page_says_so_and_can_be_skipped() {
        let (mut t, _) = page(None);
        assert_eq!(status(&t), NOT_INSTALLED);
        t.click("setup_skip");
        assert_eq!(t.app().step(), Step::Assistant);
    }

    #[test]
    fn a_found_phone_opens_in_valent_to_be_paired_there() {
        let (mut t, fake) = page(Some(vec![phone(CONNECTED)]));
        assert!(t.has("setup_skip"));
        t.click("phone_0");
        assert_eq!(*fake.opened.lock().unwrap(), ["abc"]);
    }

    #[test]
    fn a_paired_phone_offers_next() {
        let (t, _) = page(Some(vec![phone(CONNECTED | PAIRED)]));
        assert!(t.has("setup_forward"));
        assert_eq!(t.app().ui.string("phone_0", "subtitle"), "Paired");
    }

    #[test]
    fn devices_are_read_and_old_ones_left_out() {
        let reply = Variant::parse(
            Some(VariantTy::new("a{oa{sa{sv}}}").unwrap()),
            "{'/org/tunaos/valent/Device/a': {'ca.andyholmes.Valent.Device': {\
                'Id': <'a'>, 'Name': <'Pixel'>, 'IconName': <'phone-symbolic'>, \
                'State': <uint32 1>}},\
              '/org/tunaos/valent/Device/b': {'ca.andyholmes.Valent.Device': {\
                'Id': <'b'>, 'Name': <'Old'>, 'IconName': <''>, 'State': <uint32 0>}}}",
        )
        .unwrap();
        assert_eq!(
            parse_devices(&reply),
            [Device {
                id: "a".into(),
                name: "Pixel".into(),
                icon: "phone-symbolic".into(),
                state: CONNECTED,
            }]
        );
    }
}
