//! Colour profiles, through colord.

use adw::prelude::*;

use crate::Tuna;
use crate::bus::{COLORD, Call, Object, path};
use crate::picker::{Item, Picker};

pub const DEVICE: &str = "org.freedesktop.ColorManager.Device";
pub const PROFILE: &str = "org.freedesktop.ColorManager.Profile";

/// What the panel remembers between frames.
#[derive(Default)]
pub struct State {
    /// Devices whose profiles were shown or hidden.
    open: std::collections::HashMap<String, bool>,
}

fn device_name(device: &Object<'_>) -> String {
    let kind = match device.string("Kind").as_str() {
        "display" if device.bool("Embedded") => return "Built-In Screen".into(),
        "webcam" if device.bool("Embedded") => return "Built-In Webcam".into(),
        "display" => " Monitor",
        "scanner" => " Scanner",
        "camera" => " Camera",
        "printer" => " Printer",
        "webcam" => " Webcam",
        _ => "",
    };
    let names = ["Model", "Vendor", "DeviceId"].map(|n| device.string(n));
    let name = names.into_iter().find(|n| !n.is_empty());
    name.unwrap_or_default() + kind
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

pub fn panel(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let mut devices: Vec<_> = t.bus.objects(COLORD, DEVICE).collect();
    if devices.is_empty() {
        let status = StatusPage::new("preferences-system-devices-symbolic", "No Devices");
        let about = "Unable to detect any devices that can be color managed";
        return Page::status("Color Management", status.description(about));
    }
    let order = ["display", "printer", "scanner", "camera", "webcam"];
    let place = |kind: String| order.iter().position(|k| *k == kind).unwrap_or(order.len());
    devices.sort_by_key(|d| (place(d.string("Kind")), device_name(d)));
    // The only one is open from the start.
    let alone = devices.len() == 1;
    let mut group = PreferencesGroup::new();
    for device in devices {
        let at = device.path.to_owned();
        let name = device_name(&device);
        let profiles = device.links("Profiles");
        let on = device.bool("Enabled");
        let row = ActionRow::new(format!("color-{at}"), name.clone());
        let open = t.color.open.get(&at).copied().unwrap_or(alone);
        let show = {
            let at = at.clone();
            move |t: &mut Tuna, _: &mut Event<'_>| {
                t.color.open.insert(at.clone(), !open);
            }
        };
        let row = row.on_activated(show.clone());
        group = group.row(if profiles.is_empty() {
            // As far from the edge as GNOME has it.
            row.suffix(adw::hbox(0.0).child(Dimmed("Not Calibrated")))
        } else {
            let enabled = at.clone();
            let label = format!("Enable color management for {name}");
            let switch = Switch::new(format!("color-on-{at}"), label, on).on_toggle(
                move |t: &mut Tuna, on, _| {
                    let call =
                        Call::new(COLORD, enabled.as_str(), DEVICE, "SetEnabled").args((on,));
                    t.bus.tell(call, "Couldn’t change the color correction");
                },
            );
            let icon = if open {
                "pan-down-symbolic"
            } else {
                "pan-end-symbolic"
            };
            let label = format!("Show color profiles for {name}");
            row.suffix(switch)
                .suffix(Button::icon(format!("color-show-{at}"), icon, label).on_press(show))
        });
        if !open {
            continue;
        }
        for (i, profile) in profiles.iter().enumerate() {
            let name = match t.bus.object(COLORD, profile, PROFILE) {
                Some(profile) => profile_name(&profile),
                None => continue,
            };
            let call =
                |method| Call::new(COLORD, at.as_str(), DEVICE, method).args((path(profile),));
            let (choose, remove) = (call("MakeProfileDefault"), call("RemoveProfile"));
            let id = format!("color-remove-{at}-{profile}");
            let remove = Button::icon(id, "edit-delete-symbolic", "Remove Profile").on_press(
                move |t: &mut Tuna, _| {
                    t.bus
                        .tell(remove.clone(), "Couldn’t remove the color profile")
                },
            );
            group = group.row(
                RadioRow::new(format!("color-use-{at}-{profile}"), name)
                    .active(i == 0)
                    .suffix(remove)
                    .enabled(on || profiles.is_empty())
                    .on_activated(move |t: &mut Tuna, _| {
                        t.bus.tell(choose.clone(), "Couldn’t use the color profile")
                    }),
            );
        }
        group = group
            .row(
                ButtonRow::new(format!("color-add-{at}"), "Add Profile")
                    .on_activated(move |t: &mut Tuna, ev| choose_profile(t, &at, ev)),
            )
            .row(
                ButtonRow::new(format!("color-import-{}", device.path), "Import Profile…")
                    .on_activated(|_: &mut Tuna, ev| import(ev)),
            );
    }
    page.description(
        "Each device needs an up to date color profile to be color managed — learn more.",
    )
    .description_link("learn more", |t: &mut Tuna, _| {
        let help = "help:gnome-help/color-whyimportant";
        t.bus.run(vec!["gio".into(), "open".into(), help.into()]);
    })
    .group(group)
}

/// Dimmed text a little away from what is after it.
struct Dimmed(&'static str);

impl Widget<Tuna> for Dimmed {
    fn build(self: Box<Self>, b: &mut adw::Build<'_, Tuna>) -> rune::El {
        let s = b.style;
        rune::text(self.0).font(s.body()).color(s.dimmed()).mr(6.0)
    }
}

/// Asks for a profile's file and keeps it for colord to find.
fn import(ev: &mut Event<'_>) {
    let kinds = [("Supported ICC profiles", &["icc", "icm"][..])];
    ev.open_file(
        "Select ICC Profile File",
        &kinds,
        |t: &mut Tuna, file, _| {
            // colord notices new ones in this folder.
            let dir = gio::glib::user_data_dir().join("icc");
            t.bus.background(
                move || crate::wallpaper::keep(&file, &dir),
                |_, kept, ev| {
                    ev.toast(match kept {
                        Ok(_) => "Imported. It can now be added to a device.",
                        Err(_) => "Couldn’t import the color profile",
                    });
                },
            );
        },
    );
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
