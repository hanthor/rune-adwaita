//! Sharing files and media with others on the network.

use std::path::{Path, PathBuf};

use adw::prelude::*;
use gio::glib;

use crate::Tuna;
use crate::bus::{Call, HOSTNAME, SHARING};
use crate::keys::file_sharing;
use crate::panels::{group, open};

const HOST: &str = "org.freedesktop.hostname1";
const HOST_PATH: &str = "/org/freedesktop/hostname1";
const PATH: &str = "/org/gnome/SettingsDaemon/Sharing";
pub const DAEMON: &str = "org.gnome.SettingsDaemon.Sharing";
const FILES: &str = "gnome-user-share-webdav";
const MEDIA: &str = "rygel";

/// What the panel remembers between frames.
#[derive(Default)]
pub struct State {
    password: String,
    /// The folders whose media are shared, once read.
    folders: Vec<String>,
    /// The networks each service may be used on: ids and names.
    networks: Vec<(&'static str, Vec<Network>)>,
}

/// A network a service may be used on.
struct Network {
    id: String,
    name: String,
    /// As NetworkManager calls it.
    kind: String,
}

/// The networks a service is shared on, kept by gnome-settings-daemon.
fn enabled(service: &'static str) -> Key {
    let path = match service {
        FILES => "/org/gnome/settings-daemon/plugins/sharing/gnome-user-share-webdav/",
        _ => "/org/gnome/settings-daemon/plugins/sharing/rygel/",
    };
    Key::at(
        "org.gnome.settings-daemon.plugins.sharing.service",
        path,
        "enabled-connections",
    )
}

pub fn enter(t: &mut Tuna) {
    list(t);
    t.sharing.folders = folders(&config().unwrap_or_default());
}

/// Asks for the names of the networks.
fn list(t: &Tuna) {
    for service in [FILES, MEDIA] {
        let call = Call::new(SHARING, PATH, DAEMON, "ListNetworks").args((service,));
        t.bus.call(call, move |t, answer, _| {
            let all = answer
                .ok()
                .and_then(|a| a.child_value(0).get::<Vec<(String, String, String)>>());
            t.sharing.networks.retain(|n| n.0 != service);
            let all = all
                .into_iter()
                .flatten()
                .map(|(id, name, kind)| Network { id, name, kind })
                .collect();
            t.sharing.networks.push((service, all));
        });
    }
}

fn installed(program: &str) -> bool {
    let libexec =
        ["/usr/libexec", "/usr/lib/gnome-user-share"].map(|d| PathBuf::from(d).join(program));
    glib::find_program_in_path(program).is_some() || libexec.iter().any(|p| p.exists())
}

pub fn panel(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let on = |service| {
        let some = t.sharing.networks.iter();
        let some = some.filter(|n| n.0 == service).any(|n| !n.1.is_empty());
        match (is_on(t, service), some) {
            (true, _) => "Active",
            // Allowed on another network.
            (_, true) => "Enabled",
            _ => "Off",
        }
    };
    let space = adw::Raw(rune::el().h(6.0));
    page.group(
        PreferencesGroup::new()
            .row(name_row(t).autofocus())
            .widget(space),
    )
    .group(
        PreferencesGroup::new()
            .row(
                open("file-sharing")
                    .icon("folder-remote-symbolic")
                    .subtitle("Share files with other devices on the current network")
                    .value(on(FILES)),
            )
            .row(
                open("media-sharing")
                    .icon("applications-multimedia-symbolic")
                    .subtitle("Stream music, photos and videos to devices on the current network")
                    .visible(installed("rygel"))
                    .value(on(MEDIA)),
            ),
    )
}

/// What this computer calls itself, for people.
pub fn device_name(t: &Tuna) -> String {
    let host = t.bus.object(HOSTNAME, HOST_PATH, HOST);
    let name = host.map(|h| (h.string("PrettyHostname"), h.string("Hostname")));
    name.map(|(pretty, plain)| if pretty.is_empty() { plain } else { pretty })
        .unwrap_or_default()
}

/// The field to rename this computer.
pub fn name_row(t: &Tuna) -> EntryRow<Tuna> {
    EntryRow::new("host-name", "Device Name")
        .text(device_name(t))
        .enabled(t.bus.object(HOSTNAME, HOST_PATH, HOST).is_some())
        .on_apply(|t: &mut Tuna, name, _| crate::system::rename(t, &name))
}

/// The network in use, if it is one things may be shared on.
fn current(t: &Tuna) -> Option<(String, String)> {
    let daemon = t.bus.object(SHARING, PATH, DAEMON)?;
    // 3 is available; others are networks that cost money or belong to nobody.
    if daemon.uint("SharingStatus") != 3 {
        return None;
    }
    Some((
        daemon.string("CurrentNetwork"),
        daemon.string("CurrentNetworkName"),
    ))
    .filter(|n| !n.0.is_empty())
}

fn is_on(t: &Tuna, service: &'static str) -> bool {
    current(t).is_some_and(|(id, _)| t.settings.strings(enabled(service)).contains(&id))
}

fn set_shared(t: &Tuna, service: &'static str, network: Option<&str>) {
    let call = match network {
        None => Call::new(SHARING, PATH, DAEMON, "EnableService").args((service,)),
        Some(network) => {
            Call::new(SHARING, PATH, DAEMON, "DisableService").args((service, network))
        }
    };
    t.bus.call(call, |t, answer, ev| {
        if let Err(why) = answer {
            eprintln!("tuna-settings: sharing: {why}");
            ev.toast("Couldn’t change what is shared");
        }
        list(t);
    });
}

/// The switch of a service, and the networks it is used on.
fn service(
    t: &Tuna,
    service: &'static str,
    title: &str,
    there: bool,
) -> (SwitchRow<Tuna>, PreferencesGroup<Tuna>) {
    let current = current(t);
    let id = current.as_ref().map(|c| c.0.clone());
    let on = is_on(t, service);
    let toggle = |key: String, title: String| {
        let used = id.clone();
        SwitchRow::new(key, title)
            .active(on)
            .enabled(there && used.is_some())
            .on_toggle(move |t: &mut Tuna, on, _| {
                set_shared(t, service, used.as_deref().filter(|_| !on))
            })
    };
    let all = t.sharing.networks.iter().filter(|n| n.0 == service);
    let others = all
        .flat_map(|n| &n.1)
        .filter(|n| Some(&n.id) != id.as_ref())
        .map(|n| {
            let network = n.id.clone();
            let remove = Button::icon(
                format!("unshare-{network}"),
                "edit-delete-symbolic",
                "Remove Network",
            )
            .on_press(move |t: &mut Tuna, _| set_shared(t, service, Some(&network)));
            ActionRow::new(format!("shared-{}", n.name), n.name.clone())
                .icon(match n.kind.as_str() {
                    "802-11-wireless" => "network-wireless-offline-symbolic",
                    "802-3-ethernet" => "network-wired-disconnected-symbolic",
                    _ => "network-wired-symbolic",
                })
                .button(remove)
        });
    let daemon = t.bus.object(SHARING, PATH, DAEMON);
    let kind = daemon.map(|d| d.string("CarrierType"));
    let here = current.as_ref().map(|(_, name)| {
        toggle(format!("share-{service}-here"), name.clone()).icon(match kind.as_deref() {
            Some("802-11-wireless") => "network-wireless-signal-excellent-symbolic",
            _ => "network-wired-symbolic",
        })
    });
    let networks = group("Networks")
        .placeholder("No networks available for sharing")
        .rows(here)
        .rows(others);
    (toggle(format!("share-{service}"), title.into()), networks)
}

pub fn files(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let there = installed("gnome-user-share-webdav");
    let (switch, networks) = service(t, FILES, "File Sharing", there);
    // Avahi tells others on the network this name.
    let found = Path::new("/run/avahi-daemon").exists();
    let host = crate::system::hostname(t);
    let address = format!("dav://{host}{}", if found { ".local" } else { "" });
    let copied = address.clone();
    let copy = Button::icon("share-copy", "edit-copy-symbolic", "Copy").on_press(
        move |_: &mut Tuna, ev| {
            ev.tx.copy(copied.clone());
            ev.toast("Address copied to clipboard");
        },
    );
    let public = glib::user_special_dir(glib::UserDirectory::PublicShare);
    let folder = public.unwrap_or_else(|| glib::home_dir().join("Public"));
    let folder = {
        ButtonRow::new("share-folder", "Open Public Folder")
            .end_icon("external-link-symbolic")
            .on_activated(move |t: &mut Tuna, _| {
                let folder = folder.to_string_lossy().into_owned();
                t.bus.run(vec!["gio".into(), "open".into(), folder]);
            })
    };
    let key = file_sharing::PASSWORD;
    let locked = t.settings.string(key) == "always";
    let password = &t.sharing.password;
    // Never read: only its digest is kept.
    let shown = if password.is_empty() {
        "password"
    } else {
        password
    };
    let security = group("Security")
        .row(
            SwitchRow::new("share-password-on", "Require Password")
                .active(locked)
                .visible(t.settings.has(key))
                .enabled(t.settings.is_writable(key))
                .suffix(crate::art::info(
                    "share-password",
                    "Password is required on devices that want to access shared content. People \
                     sign in as “guest”.\nIt may still be possible for devices on this network \
                     to see what content is being shared.",
                ))
                .on_toggle(move |t: &mut Tuna, on, ev| {
                    t.set(ev, |s| {
                        s.set_string(key, if on { "always" } else { "never" })
                    });
                }),
        )
        .row(
            EntryRow::new("share-password", "Password")
                .secret()
                .enabled(locked)
                .text(shown)
                .on_apply(|t: &mut Tuna, password, ev| {
                    let file = password_file();
                    if password.is_empty() || write_private(&file, &digest(&password)).is_err() {
                        return ev.toast("Couldn’t save the password");
                    }
                    t.sharing.password = password;
                }),
        );
    let missing = if there {
        ""
    } else {
        "Needs gnome-user-share, which isn’t installed."
    };
    let about = format!(
        "File sharing allows sharing the Public folder with other devices on the current \
         network. This device will be visible as “{}”.",
        device_name(t)
    );
    page.description(about)
        .group(
            PreferencesGroup::new().row(switch.subtitle(missing)).row(
                ActionRow::new("share-address", "File Sharing Address")
                    .subtitle(address)
                    .property()
                    .button(copy),
            ),
        )
        .group(PreferencesGroup::new().row(folder))
        .group(security)
        .group(networks)
}

fn password_file() -> PathBuf {
    glib::user_config_dir().join("user-share/passwd")
}

/// The password as Apache wants it: a digest made with these exact words.
fn digest(password: &str) -> String {
    let start = "guest:Please log in as the user guest";
    let whole =
        glib::compute_checksum_for_string(glib::ChecksumType::Md5, format!("{start}:{password}"));
    format!("{start}:{}\n", whole.unwrap_or_default())
}

/// Writes a file only its owner can read.
fn write_private(file: &std::path::Path, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    std::fs::create_dir_all(file.parent().expect("a folder"))?;
    let mut options = std::fs::OpenOptions::new();
    let mut to = options
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(file)?;
    // One that was there keeps its mode otherwise.
    to.set_permissions(std::fs::Permissions::from_mode(0o600))?;
    to.write_all(text.as_bytes())
}

pub fn media(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let (switch, networks) = service(t, MEDIA, "Media Sharing", installed("rygel"));
    let switch = PreferencesGroup::new().row(switch);
    let page = page.description(
        "Media sharing allows streaming pictures, music and video to DLNA enabled devices on the \
         current network.",
    );
    let rows = t.sharing.folders.iter().enumerate().map(|(i, folder)| {
        let (title, about) = match folder.as_str() {
            "@MUSIC@" => ("Music".into(), String::new()),
            "@VIDEOS@" => ("Videos".into(), String::new()),
            "@PICTURES@" => ("Pictures".into(), String::new()),
            other => (
                other.rsplit('/').next().unwrap_or(other).to_owned(),
                other.to_owned(),
            ),
        };
        let remove = Button::icon(
            format!("media-remove-{i}"),
            "edit-delete-symbolic",
            "Remove",
        )
        .style(ButtonStyle::Flat)
        .on_press(move |t: &mut Tuna, ev| change_folders(t, ev, |all| drop(all.remove(i))));
        ActionRow::new(format!("media-{i}"), title)
            .subtitle(about)
            .button(remove)
    });
    let folders =
        group("Folders")
            .rows(rows)
            .row(
                ButtonRow::new("media-add", "Add Folder…").on_activated(|_: &mut Tuna, ev| {
                    ev.open_folder("Add Folder", |t: &mut Tuna, folder, ev| {
                        change_folders(t, ev, |all| {
                            let folder = named(&folder);
                            if !all.contains(&folder) {
                                all.push(folder);
                            }
                        });
                    });
                }),
            );
    page.group(switch).group(folders).group(networks)
}

/// A folder as Rygel names it, so that the usual ones may move.
fn named(folder: &std::path::Path) -> String {
    use glib::UserDirectory as D;
    let usual = [
        (D::Music, "@MUSIC@"),
        (D::Videos, "@VIDEOS@"),
        (D::Pictures, "@PICTURES@"),
    ];
    let found = usual
        .iter()
        .find(|(dir, _)| glib::user_special_dir(*dir).as_deref() == Some(folder));
    found.map_or_else(|| folder.to_string_lossy().into_owned(), |f| f.1.into())
}

fn config() -> Option<String> {
    let own = glib::user_config_dir().join("rygel.conf");
    std::fs::read_to_string(own)
        .or_else(|_| std::fs::read_to_string("/etc/rygel.conf"))
        .ok()
}

fn key_file(text: &str) -> glib::KeyFile {
    let file = glib::KeyFile::new();
    // A broken one is written anew.
    let _ = file.load_from_data(text, glib::KeyFileFlags::KEEP_COMMENTS);
    file
}

fn folders(config: &str) -> Vec<String> {
    let list = key_file(config).string_list("MediaExport", "uris");
    list.map(|l| l.iter().map(|s| s.to_string()).collect())
        .unwrap_or_default()
}

/// The same configuration with other folders, and the parts that share them turned on.
fn with_folders(config: &str, folders: &[String]) -> String {
    let file = key_file(config);
    file.set_boolean("general", "upnp-enabled", true);
    file.set_boolean("Tracker", "enabled", false);
    file.set_boolean("Tracker3", "enabled", false);
    file.set_boolean("MediaExport", "enabled", true);
    let escaped = |f: &String| f.replace('\\', "\\\\").replace(';', "\\;") + ";";
    let folders: String = folders.iter().map(escaped).collect();
    file.set_value("MediaExport", "uris", &folders);
    file.to_data().into()
}

fn change_folders(t: &mut Tuna, ev: &mut Event<'_>, f: impl FnOnce(&mut Vec<String>)) {
    let config = config().unwrap_or_default();
    let mut all = folders(&config);
    f(&mut all);
    match write_private(
        &glib::user_config_dir().join("rygel.conf"),
        &with_folders(&config, &all),
    ) {
        Ok(()) => t.sharing.folders = all,
        Err(_) => ev.toast("Couldn’t save the folders"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_folders_are_kept() {
        let old = "# mine\n[general]\nport=5\n[MediaExport]\nuris=@MUSIC@;/media/disk\n";
        assert_eq!(folders(old), ["@MUSIC@", "/media/disk"]);
        let new = with_folders(old, &["@VIDEOS@".into(), "/a;b\\c".into()]);
        assert_eq!(folders(&new), ["@VIDEOS@", "/a;b\\c"]);
        assert!(new.contains("# mine") && new.contains("port=5"));
    }

    #[test]
    fn passwords_are_digested() {
        let line = digest("secret");
        assert!(line.starts_with("guest:Please log in as the user guest:"));
        assert_eq!(line.trim().rsplit(':').next().map(str::len), Some(32));
    }
}
