//! Drives: which other drives are mounted every time the computer starts.
//!
//! In place of Ohio's `ujust mount-drive`. A drive that is switched on gets a systemd `.mount`
//! unit that is started with the computer, without anything waiting for it. Writing
//! the unit needs an administrator, so `tuna-settings --drive-helper add|remove UUID` is run through
//! polkit (`pkexec`). The helper looks the drive up itself and chooses where it goes, so that
//! nothing typed by anyone reaches the unit.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use adw::prelude::*;
use serde_json::Value;

use crate::Tuna;
use crate::panels::group;

/// The argument that makes `tuna-settings` the helper.
pub const HELPER: &str = "--drive-helper";

const UNITS: &str = "/etc/systemd/system";
/// The first line of every unit written here. Only those are ever changed.
const MARK: &str = "# Added by Tuna Settings. Turn it off there.";

#[derive(Default)]
pub struct State {
    drives: Option<Vec<Drive>>,
    busy: bool,
}

/// A file system that can be mounted at startup, or already is.
#[derive(Clone, Debug, PartialEq)]
pub struct Drive {
    uuid: String,
    kind: String,
    label: String,
    size: u64,
    /// Where the unit written here puts it; none when there is none.
    at: Option<String>,
    /// Where something else mounts it.
    elsewhere: Option<String>,
}

/// Where a mount unit written here puts its drive, and for which drive.
#[derive(Clone, Debug, PartialEq)]
struct Unit {
    file: PathBuf,
    uuid: String,
    at: String,
}

/// Reads how things are, away from the interface.
pub fn enter(t: &mut Tuna) {
    t.bus
        .background(read, |t, drives, _| t.drives.drives = drives);
}

pub fn panel(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let Some(drives) = &t.drives.drives else {
        return page;
    };
    if drives.is_empty() {
        let none =
            "No other drives. A drive appears here once it has been formatted and connected.";
        return page.group(PreferencesGroup::new().description(none));
    }
    let rows = drives
        .iter()
        .map(|d| row(d, t.drives.busy))
        .collect::<Vec<_>>();
    page.group(
        group("Mount at Startup")
            .description(
                "The files are then in the same place every time, for games and other apps.",
            )
            .rows(rows),
    )
}

fn row(drive: &Drive, busy: bool) -> SwitchRow<Tuna> {
    let size = gio::glib::format_size(drive.size);
    let title = match drive.label.as_str() {
        "" => format!("{size} Drive"),
        label => label.to_owned(),
    };
    let about = match (&drive.at, &drive.elsewhere) {
        (Some(at), _) if drive.kind.is_empty() => format!("Not connected · {at}"),
        (Some(at), _) => format!("{size}, {} · {at}", drive.kind),
        (None, Some(at)) => format!("{size}, {} · set up outside Settings at {at}", drive.kind),
        (None, None) => format!("{size}, {}", drive.kind),
    };
    let uuid = drive.uuid.clone();
    SwitchRow::new(format!("drive-{}", drive.uuid), title)
        .subtitle(about)
        .active(drive.at.is_some() || drive.elsewhere.is_some())
        .enabled(!busy && drive.elsewhere.is_none())
        .on_toggle(move |t: &mut Tuna, on, _| change(t, on, uuid.clone()))
}

fn change(t: &mut Tuna, on: bool, uuid: String) {
    t.drives.busy = true;
    t.bus.background(
        move || ask(if on { "add" } else { "remove" }, &uuid),
        |t, done: Result<(), String>, ev| {
            t.drives.busy = false;
            if let Err(why) = done {
                ev.toast(why);
            }
            enter(t);
        },
    );
}

/// Asks the helper, waiting for the administrator to agree. The error is for people.
fn ask(what: &str, uuid: &str) -> Result<(), String> {
    let helper = std::env::current_exe().map_err(|e| e.to_string())?;
    let done = Command::new("pkexec")
        .arg(helper)
        .args([HELPER, what, uuid])
        .stdin(Stdio::null())
        .output()
        .map_err(|_| "Changing this needs pkexec, which isn’t installed.".to_owned())?;
    if done.status.success() {
        return Ok(());
    }
    Err(match done.status.code() {
        // pkexec: the question was closed, or the answer was no.
        Some(126 | 127) => "Not authorized.".to_owned(),
        _ => last_line(&done.stderr),
    })
}

fn last_line(said: &[u8]) -> String {
    let said = String::from_utf8_lossy(said);
    let line = said.lines().rev().find(|l| !l.trim().is_empty());
    line.unwrap_or("Something went wrong.").trim().to_owned()
}

fn read() -> Option<Vec<Drive>> {
    Some(drives(&list()?, &units(), &base()))
}

fn list() -> Option<Value> {
    let done = Command::new("lsblk")
        .args(["--json", "--bytes", "--list", "-o"])
        .arg("UUID,LABEL,FSTYPE,SIZE,MOUNTPOINTS,TYPE,PARTTYPE")
        .stdin(Stdio::null())
        .output()
        .ok()?;
    done.status.success().then_some(())?;
    serde_json::from_slice(&done.stdout).ok()
}

/// `/mnt`, or where it points on an image-based system. Mount units may not go through a link.
fn base() -> String {
    std::fs::canonicalize("/mnt")
        .ok()
        .and_then(|p| p.to_str().map(str::to_owned))
        .unwrap_or_else(|| "/mnt".to_owned())
}

fn units() -> Vec<Unit> {
    let Ok(all) = std::fs::read_dir(UNITS) else {
        return Vec::new();
    };
    all.flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "mount"))
        .filter_map(|file| {
            let text = std::fs::read_to_string(&file).ok()?;
            let (uuid, at) = parse(&text)?;
            Some(Unit { file, uuid, at })
        })
        .collect()
}

/// The drive and place of a unit written here.
fn parse(text: &str) -> Option<(String, String)> {
    if text.lines().next()? != MARK {
        return None;
    }
    let value = |key: &str| text.lines().find_map(|l| l.strip_prefix(key));
    let uuid = value("What=/dev/disk/by-uuid/")?;
    Some((uuid.to_owned(), value("Where=")?.to_owned()))
}

/// The kinds of file system offered: the ones people keep files and games on.
const KINDS: [&str; 6] = ["ext4", "btrfs", "xfs", "vfat", "exfat", "ntfs"];
/// The partition a computer starts from, and the one Windows keeps to itself.
const HIDDEN: [&str; 2] = [
    "c12a7328-f81f-11d2-ba4b-00a0c93ec93b",
    "e3c9e316-0b5c-4db8-817d-f92df00215ae",
];

fn drives(listed: &Value, units: &[Unit], base: &str) -> Vec<Drive> {
    let empty = Vec::new();
    let all = listed["blockdevices"].as_array().unwrap_or(&empty);
    let mut found: Vec<Drive> = Vec::new();
    // One file system can be on several devices, so all of them are looked at together.
    let mut system: Vec<&str> = Vec::new();
    for device in all {
        let Some(uuid) = device["uuid"].as_str().filter(|u| plain(u)) else {
            continue;
        };
        let kind = device["fstype"].as_str().unwrap_or_default();
        let part = device["parttype"].as_str().unwrap_or_default();
        // An opened LUKS volume needs unlocking first, which this doesn't set up.
        if !KINDS.contains(&kind)
            || HIDDEN.contains(&part.to_lowercase().as_str())
            || !matches!(device["type"].as_str(), Some("disk" | "part"))
        {
            system.push(uuid);
            continue;
        }
        let at = units.iter().find(|u| u.uuid == uuid).map(|u| u.at.clone());
        let mut elsewhere = None;
        for mounted in device["mountpoints"].as_array().unwrap_or(&empty) {
            let Some(path) = mounted.as_str() else {
                continue;
            };
            let under = |root: &str| Path::new(path).starts_with(root);
            if under("/run/media") || under("/media") || at.as_deref() == Some(path) {
                continue;
            }
            if under(base) || under("/mnt") {
                elsewhere = Some(path.to_owned());
            } else {
                system.push(uuid);
            }
        }
        if found.iter().all(|d| d.uuid != uuid) {
            found.push(Drive {
                uuid: uuid.to_owned(),
                kind: kind.to_owned(),
                label: device["label"].as_str().unwrap_or_default().to_owned(),
                size: device["size"].as_u64().unwrap_or_default(),
                elsewhere: elsewhere.filter(|_| at.is_none()),
                at,
            });
        }
    }
    found.retain(|d| !system.contains(&d.uuid.as_str()));
    // One that is set up but not here can still be turned off.
    for unit in units {
        if all.iter().all(|d| d["uuid"].as_str() != Some(&unit.uuid)) {
            found.push(Drive {
                uuid: unit.uuid.clone(),
                kind: String::new(),
                label: unit.at.rsplit('/').next().unwrap_or_default().to_owned(),
                size: 0,
                at: Some(unit.at.clone()),
                elsewhere: None,
            });
        }
    }
    found
}

fn plain(uuid: &str) -> bool {
    !uuid.is_empty() && uuid.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// The folder a drive goes in: its label made safe, or else its UUID.
fn folder(label: &str, uuid: &str) -> String {
    let safe: String = label
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    match safe.trim_matches('-') {
        "" => uuid.to_owned(),
        safe => safe.to_owned(),
    }
}

/// The unit for a drive. `owner` is whose the files are on a file system that doesn't say.
fn unit(drive: &Drive, at: &str, owner: Option<(u32, u32)>) -> String {
    let kind = if drive.kind == "ntfs" {
        "ntfs3"
    } else {
        &drive.kind
    };
    let mut options = "nosuid,nodev".to_owned();
    if let ("vfat" | "exfat" | "ntfs", Some((uid, gid))) = (drive.kind.as_str(), owner) {
        options += &format!(",uid={uid},gid={gid}");
    }
    let uuid = &drive.uuid;
    format!(
        "{MARK}\n[Unit]\nDescription=Drive at {at}\n\
         # Nothing waits for it, so a computer without the drive starts as fast as ever.\n\
         DefaultDependencies=no\nAfter=local-fs-pre.target\nBefore=umount.target\n\
         Conflicts=umount.target\n\n[Mount]\nWhat=/dev/disk/by-uuid/{uuid}\n\
         Where={at}\nType={kind}\nOptions={options}\n\
         \n[Install]\nWantedBy=multi-user.target\n"
    )
}

fn run(program: &str, args: &[&str]) -> Result<String, String> {
    let done = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("{program}: {e}"))?;
    if !done.status.success() {
        return Err(last_line(&done.stderr));
    }
    Ok(String::from_utf8_lossy(&done.stdout).trim().to_owned())
}

/// The helper's side: runs as the administrator.
pub fn serve(mut args: impl Iterator<Item = String>) {
    let done = match (args.next().as_deref(), args.next()) {
        (Some("add"), Some(uuid)) => add(&uuid),
        (Some("remove"), Some(uuid)) => remove(&uuid),
        _ => Err("Not a request.".to_owned()),
    };
    if let Err(why) = done {
        eprintln!("{why}");
        std::process::exit(1);
    }
}

fn add(uuid: &str) -> Result<(), String> {
    let base = base();
    let found = drives(&list().ok_or("Couldn’t list the drives.")?, &units(), &base);
    let drive = found
        .into_iter()
        .find(|d| d.uuid == uuid && d.at.is_none() && d.elsewhere.is_none())
        .ok_or("This drive can’t be set up.")?;
    let mut at = format!("{base}/{}", folder(&drive.label, uuid));
    let mut name = run("systemd-escape", &["--path", "--suffix=mount", &at])?;
    // Another drive of the same name, or something a person made, is left alone.
    let taken = |at: &str, name: &str| {
        Path::new(UNITS).join(name).exists()
            || std::fs::read_dir(at).is_ok_and(|mut d| d.next().is_some())
    };
    if taken(&at, &name) {
        at = format!("{at}-{uuid}");
        name = run("systemd-escape", &["--path", "--suffix=mount", &at])?;
        if taken(&at, &name) {
            return Err(format!("{at} is already in use."));
        }
    }
    let owner = std::env::var("PKEXEC_UID")
        .ok()
        .and_then(|u| u.parse::<u32>().ok())
        .and_then(|uid| {
            let gid = run("id", &["-g", &uid.to_string()]).ok()?;
            Some((uid, gid.parse().ok()?))
        });
    let text = unit(&drive, &at, owner);
    let file = Path::new(UNITS).join(&name);
    std::fs::create_dir_all(&at).map_err(|e| e.to_string())?;
    std::fs::write(&file, text).map_err(|e| e.to_string())?;
    let started = run("systemctl", &["daemon-reload"])
        .and_then(|_| run("systemctl", &["enable", "--now", &name]));
    if let Err(why) = started {
        // Nothing half made stays behind.
        let _ = run("systemctl", &["disable", &name]);
        let _ = std::fs::remove_file(&file);
        let _ = std::fs::remove_dir(&at);
        let _ = run("systemctl", &["daemon-reload"]);
        return Err(format!("Couldn’t mount the drive: {why}"));
    }
    Ok(())
}

fn remove(uuid: &str) -> Result<(), String> {
    let unit = units()
        .into_iter()
        .find(|u| u.uuid == uuid)
        .ok_or("Settings didn’t set up this drive.")?;
    let name = unit.file.file_name().and_then(|n| n.to_str());
    let name = name.ok_or("Settings didn’t set up this drive.")?;
    // Stopped first: a drive in use stays set up, rather than half removed.
    run("systemctl", &["stop", name])
        .map_err(|_| "The drive is in use. Close what is using it and try again.".to_owned())?;
    run("systemctl", &["disable", name])?;
    std::fs::remove_file(&unit.file).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_dir(&unit.at);
    run("systemctl", &["daemon-reload"]).map(drop)
}

#[cfg(test)]
mod tests {
    use adw::testing::Tester;
    use serde_json::json;

    use super::*;
    use crate::bus::Bus;

    fn device(uuid: &str, kind: &str, mounted: Option<&str>) -> Value {
        json!({ "uuid": uuid, "fstype": kind, "label": "Games", "size": 1000u64,
                "type": "part", "mountpoints": [mounted], "parttype": null })
    }

    fn found(devices: Vec<Value>, units: &[Unit]) -> Vec<Drive> {
        drives(&json!({ "blockdevices": devices }), units, "/var/mnt")
    }

    #[test]
    fn the_systems_own_drives_are_left_out() {
        let mut boot = device("AAAA-0001", "vfat", None);
        boot["parttype"] = "C12A7328-F81F-11D2-BA4B-00A0C93EC93B".into();
        let devices = vec![
            boot,
            device("b", "ext4", Some("/boot")),
            device("c", "crypto_LUKS", None),
            device("d", "swap", Some("[SWAP]")),
            // A file system on two devices, one of which the system is on.
            device("e", "btrfs", None),
            device("e", "btrfs", Some("/var")),
            device("f", "ext4", None),
            device("g", "ntfs", Some("/run/media/me/Games")),
        ];
        let uuids: Vec<_> = found(devices, &[]).into_iter().map(|d| d.uuid).collect();
        assert_eq!(uuids, ["f", "g"]);
    }

    #[test]
    fn a_drive_set_up_elsewhere_is_told_apart() {
        let ours = Unit {
            file: "/etc/systemd/system/var-mnt-Games.mount".into(),
            uuid: "a".into(),
            at: "/var/mnt/Games".into(),
        };
        let all = found(
            vec![
                device("a", "ext4", Some("/var/mnt/Games")),
                device("b", "ext4", Some("/var/mnt/data")),
            ],
            &[ours],
        );
        assert_eq!(all[0].at.as_deref(), Some("/var/mnt/Games"));
        assert_eq!(all[0].elsewhere, None);
        assert_eq!(all[1].elsewhere.as_deref(), Some("/var/mnt/data"));
    }

    #[test]
    fn a_label_cannot_leave_its_folder_or_add_a_line() {
        assert_eq!(folder("../../etc", "u"), "etc");
        assert_eq!(
            folder("My Games\nOptions=suid", "u"),
            "My-Games-Options-suid"
        );
        assert_eq!(folder("..", "1234-ABCD"), "1234-ABCD");
        assert!(!plain("a/../b") && !plain("a\nb") && plain("1234-ABCD"));
    }

    #[test]
    fn the_unit_is_read_back() {
        let mut drive = found(vec![device("a", "ntfs", None)], &[]).remove(0);
        let text = unit(&drive, "/var/mnt/Games", Some((1000, 1000)));
        assert!(
            text.contains("DefaultDependencies=no") && text.contains("WantedBy=multi-user.target")
        );
        assert!(text.contains("Type=ntfs3\nOptions=nosuid,nodev,uid=1000,gid=1000\n"));
        assert_eq!(parse(&text), Some(("a".into(), "/var/mnt/Games".into())));
        // Someone else's unit is not one of these.
        assert_eq!(parse(&text.replace(MARK, "[Unit]")), None);
        drive.kind = "ext4".into();
        assert!(unit(&drive, "/var/mnt/Games", Some((1000, 1000))).contains("nosuid,nodev\n"));
    }

    #[test]
    fn a_drive_that_is_away_can_still_be_turned_off() {
        let ours = Unit {
            file: "/etc/systemd/system/var-mnt-Games.mount".into(),
            uuid: "a".into(),
            at: "/var/mnt/Games".into(),
        };
        let all = found(Vec::new(), &[ours]);
        assert_eq!(
            (all[0].label.as_str(), all[0].at.is_some()),
            ("Games", true)
        );
    }

    #[test]
    fn switches_show_what_is_mounted() {
        let tuna = Tuna::new(crate::Settings::memory(), Bus::fake(), Some("drives"));
        let mut t = Tester::new(tuna, (980.0, 1400.0));
        let drives = found(vec![device("a", "ext4", Some("/var/mnt/data"))], &[]);
        t.act(|t, _| t.drives.drives = Some(drives));
        assert!(t.reads("set up outside Settings at /var/mnt/data"));
        t.act(|t, _| t.drives.drives = Some(Vec::new()));
        assert!(t.reads("No other drives."));
    }
}
