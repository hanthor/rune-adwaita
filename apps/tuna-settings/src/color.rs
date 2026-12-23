//! Colour profiles, through colord.

use adw::prelude::*;

use crate::Tuna;
use crate::bus::{COLORD, Call, Object, path};
use crate::panels::group;
use crate::picker::{Item, Picker};

pub const DEVICE: &str = "org.freedesktop.ColorManager.Device";
pub const PROFILE: &str = "org.freedesktop.ColorManager.Profile";

fn device_name(device: &Object<'_>) -> String {
    let (vendor, model) = (device.string("Vendor"), device.string("Model"));
    let name = if model.starts_with(&vendor) {
        model
    } else {
        format!("{vendor} {model}")
    };
    match (name.trim(), device.bool("Embedded")) {
        (_, true) if device.string("Kind") == "display" => "Built-in Screen".into(),
        ("", _) => device.string("DeviceId"),
        (name, _) => name.into(),
    }
}

fn profile_name(profile: &Object<'_>) -> String {
    let title = profile.string("Title");
    if !title.is_empty() {
        return title;
    }
    let file = profile.string("Filename");
    let file = file.rsplit('/').next().unwrap_or_default().to_owned();
    if file.is_empty() {
        profile.string("ProfileId")
    } else {
        file
    }
}

pub fn panel(t: &Tuna, mut page: Page<Tuna>) -> Page<Tuna> {
    let mut devices: Vec<_> = t.bus.objects(COLORD, DEVICE).collect();
    if devices.is_empty() {
        let about =
            "Screens, printers, scanners and cameras whose colors can be corrected are shown here.";
        return Page::status(
            "Color Management",
            StatusPage::new("preferences-color-symbolic", "No Devices").description(about),
        );
    }
    let order = ["display", "printer", "scanner", "camera", "webcam"];
    let place = |kind: String| order.iter().position(|k| *k == kind).unwrap_or(order.len());
    devices.sort_by_key(|d| (place(d.string("Kind")), device_name(d)));
    for device in devices {
        let profiles = device.links("Profiles");
        let on = device.bool("Enabled");
        let kind = match device.string("Kind").as_str() {
            "display" => "Screen",
            "printer" => "Printer",
            "scanner" => "Scanner",
            "camera" | "webcam" => "Camera",
            _ => "Device",
        };
        let at = device.path.to_owned();
        let mut group = group(&device_name(&device)).description(kind).row(
            SwitchRow::new(format!("color-on-{at}"), "Correct Colors")
                .active(on)
                .on_toggle({
                    let at = at.clone();
                    move |t: &mut Tuna, on, _| {
                        let call = Call::new(COLORD, at.as_str(), DEVICE, "SetEnabled").args((on,));
                        t.bus.tell(call, "Couldn’t change the color correction");
                    }
                }),
        );
        for (i, profile) in profiles.iter().enumerate() {
            let name = match t.bus.object(COLORD, profile, PROFILE) {
                Some(profile) => profile_name(&profile),
                None => continue,
            };
            let call =
                |method| Call::new(COLORD, at.as_str(), DEVICE, method).args((path(profile),));
            let (choose, remove) = (call("MakeProfileDefault"), call("RemoveProfile"));
            let mark = CheckButton::new(format!("color-use-{at}-{profile}"), "", i == 0).radio();
            let choose = std::rc::Rc::new(move |t: &mut Tuna| {
                t.bus.tell(choose.clone(), "Couldn’t use the color profile");
            });
            let pressed = choose.clone();
            let remove = Button::icon(
                format!("color-remove-{at}-{profile}"),
                "edit-delete-symbolic",
                "Remove",
            )
            .style(ButtonStyle::Flat)
            .on_press(move |t: &mut Tuna, _| {
                t.bus
                    .tell(remove.clone(), "Couldn’t remove the color profile")
            });
            group = group.row(
                ActionRow::new(format!("color-{at}-{profile}"), name)
                    .prefix(mark.on_toggle(move |t: &mut Tuna, _, _| pressed(t)))
                    .button(remove)
                    .enabled(on)
                    .on_activated(move |t: &mut Tuna, _| choose(t)),
            );
        }
        let add = ButtonRow::new(format!("color-add-{at}"), "Add Profile…");
        page = page.group(
            group.row(
                add.enabled(on)
                    .on_activated(move |t: &mut Tuna, ev| choose_profile(t, &at, ev)),
            ),
        );
    }
    page.group(
        PreferencesGroup::new()
            .description("A profile made for a device by its maker, or by measuring it, gives the truest colors.")
            .row(ButtonRow::new("color-import", "Import Profile…").on_activated(|_: &mut Tuna, ev| {
                ev.open_file("Import Profile", &[("Color Profiles", &["icc", "icm"])], |t: &mut Tuna, file, _| {
                    // colord notices new ones in this folder.
                    let dir = gio::glib::user_data_dir().join("icc");
                    t.bus.background(move || crate::wallpaper::keep(&file, &dir), |_, kept, ev| {
                        ev.toast(match kept {
                            Ok(_) => "Imported. It can now be added to a device.",
                            Err(_) => "Couldn’t import the color profile",
                        });
                    });
                });
            })),
    )
}

/// Offers the profiles that fit the device and aren't used for it yet.
fn choose_profile(t: &mut Tuna, at: &str, ev: &mut Event<'_>) {
    let Some(device) = t.bus.object(COLORD, at, DEVICE) else {
        return;
    };
    let used = device.links("Profiles");
    let kind = match device.string("Kind").as_str() {
        "display" => "display-device",
        "printer" => "output-device",
        _ => "input-device",
    };
    let space = device.string("Colorspace");
    let fits = |p: &Object<'_>| {
        // Working spaces such as sRGB fit anything.
        let kinds = [kind, "colorspace-conversion"];
        kinds.contains(&p.string("Kind").as_str())
            && (space.is_empty() || space == "unknown" || p.string("Colorspace") == space)
    };
    let mut items: Vec<_> = t
        .bus
        .objects(COLORD, PROFILE)
        .filter(|p| !used.iter().any(|u| u == p.path) && fits(p))
        .map(|p| Item::new(p.path, profile_name(&p)))
        .collect();
    if items.is_empty() {
        return ev.toast("No other profile fits this device");
    }
    items.sort_by(|a, b| a.title.cmp(&b.title));
    let at = at.to_owned();
    t.picker = Some(Picker::new(
        "Add Profile",
        items,
        "",
        move |t, profile, _| {
            let call =
                Call::new(COLORD, at.as_str(), DEVICE, "AddProfile").args(("hard", path(&profile)));
            t.bus.tell(call, "Couldn’t add the color profile");
        },
    ));
}

#[cfg(test)]
pub fn sample(bus: &mut crate::bus::Bus) {
    use gio::glib::prelude::*;
    let device = [
        ("Model", "DELL U2720Q".to_variant()),
        ("Kind", "display".to_variant()),
        ("Colorspace", "rgb".to_variant()),
        ("Enabled", true.to_variant()),
        ("Profiles", vec![path("/p/a"), path("/p/b")].to_variant()),
    ];
    bus.put(COLORD, "/d/1", DEVICE, device);
    for (at, title) in [
        ("/p/a", "Automatic"),
        ("/p/b", "Measured"),
        ("/p/c", "sRGB"),
    ] {
        let profile = [
            ("Title", title.to_variant()),
            ("Kind", "display-device".to_variant()),
            ("Colorspace", "rgb".to_variant()),
        ];
        bus.put(COLORD, at, PROFILE, profile);
    }
}
