//! The encrypted disk the system starts from.
//!
//! What anyone may read is read here directly. Reading the LUKS header and changing how the disk
//! unlocks need an administrator, so `tuna-settings --disk-helper` is run through polkit
//! (`pkexec`): one [`Request`] on its standard input, one [`Answer`] on its standard output.
//! Passwords only travel that way, never in arguments. The helper finds the disk itself, so that
//! it can't be pointed at another one.

use std::io::{Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{Value, json};

/// The argument that makes `tuna-settings` the helper.
pub const HELPER: &str = "--disk-helper";

/// Ohio's Secure Boot tool, and the certificate it enrolls.
pub const SECURE_BOOT_TOOL: &str = "/usr/libexec/dakota-secure-boot";
pub const SECURE_BOOT_CERT: &str = "/usr/lib/dakota/secure-boot/dakota-secure-boot.der";

/// What is asked of the helper.
#[derive(Clone, PartialEq)]
pub enum Request {
    /// How the disk unlocks.
    Status,
    /// Let the security chip unlock the disk, replacing what it was set up with before.
    Enroll { secret: String, pin: Option<String> },
    /// Stop the security chip from unlocking the disk.
    Disable { secret: String },
    /// Make a new recovery key, replacing any before it that isn’t the one given.
    Recovery { secret: String },
    /// Replace the passphrase, or add one when the recovery key is given.
    Passphrase { secret: String, new: String },
    /// Set up Secure Boot with Ohio's key.
    SecureBoot,
}

impl Request {
    fn to_json(&self) -> Value {
        match self {
            Self::Status => json!({ "do": "status" }),
            Self::Enroll { secret, pin } => json!({ "do": "enroll", "secret": secret, "pin": pin }),
            Self::Disable { secret } => json!({ "do": "disable", "secret": secret }),
            Self::Recovery { secret } => json!({ "do": "recovery", "secret": secret }),
            Self::Passphrase { secret, new } => {
                json!({ "do": "passphrase", "secret": secret, "new": new })
            }
            Self::SecureBoot => json!({ "do": "secure-boot" }),
        }
    }

    fn from_json(value: &Value) -> Option<Self> {
        let text = |key: &str| value[key].as_str().map(str::to_owned);
        Some(match value["do"].as_str()? {
            "status" => Self::Status,
            "enroll" => Self::Enroll {
                secret: text("secret")?,
                pin: text("pin"),
            },
            "disable" => Self::Disable {
                secret: text("secret")?,
            },
            "recovery" => Self::Recovery {
                secret: text("secret")?,
            },
            "passphrase" => Self::Passphrase {
                secret: text("secret")?,
                new: text("new")?,
            },
            "secure-boot" => Self::SecureBoot,
            _ => return None,
        })
    }
}

/// How the disk unlocks, from its header.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Unlock {
    /// `Some` when the security chip can unlock it: whether it asks for a PIN.
    pub chip: Option<bool>,
    pub recovery: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Answer {
    /// How the disk unlocks now, after whatever was done.
    pub unlock: Option<Unlock>,
    /// The new recovery key.
    pub key: Option<String>,
    /// What went less than well, for people.
    pub warning: Option<String>,
}

impl Answer {
    fn to_json(&self) -> Value {
        let unlock = self
            .unlock
            .as_ref()
            .map(|u| json!({ "chip": u.chip, "recovery": u.recovery }));
        json!({ "unlock": unlock, "key": self.key, "warning": self.warning })
    }

    fn from_json(value: &Value) -> Self {
        let unlock = &value["unlock"];
        Self {
            unlock: unlock.is_object().then(|| Unlock {
                chip: unlock["chip"].as_bool(),
                recovery: unlock["recovery"].as_bool().unwrap_or_default(),
            }),
            key: value["key"].as_str().map(str::to_owned),
            warning: value["warning"].as_str().map(str::to_owned),
        }
    }
}

/// What can be seen of this computer without being an administrator.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Computer {
    /// The LUKS volume the system starts from.
    pub device: Option<PathBuf>,
    /// Whether Secure Boot is on; `None` without UEFI.
    pub secure_boot: Option<bool>,
    /// Whether there is a TPM 2.0 security chip.
    pub chip: bool,
    /// Whether the tools that change how the disk unlocks are installed.
    pub tools: bool,
    /// Where Ohio's Secure Boot key stands, on a system that has one.
    pub key: Option<Key>,
}

/// Ohio's Secure Boot key.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Key {
    Missing,
    /// Waiting to be confirmed when the computer next starts.
    Pending,
    Enrolled,
}

impl Computer {
    pub fn read() -> Self {
        const EFI: &str =
            "/sys/firmware/efi/efivars/SecureBoot-8be4df61-93ca-11d2-aa0d-00e098032b8c";
        let version = std::fs::read_to_string("/sys/class/tpm/tpm0/tpm_version_major");
        Self {
            device: device(),
            // Four bytes of attributes, then the value.
            secure_boot: std::fs::read(EFI)
                .ok()
                .and_then(|v| v.get(4).map(|b| *b == 1)),
            chip: version.is_ok_and(|v| v.trim() == "2"),
            tools: found("systemd-cryptenroll") && found("cryptsetup") && found("pkexec"),
            key: key(),
        }
    }
}

fn found(program: &str) -> bool {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path).any(|d| d.join(program).is_file())
}

fn output(program: &str, args: &[&str]) -> Option<String> {
    let done = Command::new(program)
        .args(args)
        .env("LC_ALL", "C")
        .output()
        .ok()?;
    let mut said = String::from_utf8_lossy(&done.stdout).into_owned();
    said.push_str(&String::from_utf8_lossy(&done.stderr));
    Some(said)
}

fn key() -> Option<Key> {
    if !Path::new(SECURE_BOOT_TOOL).is_file() || !Path::new(SECURE_BOOT_CERT).is_file() {
        return None;
    }
    // Without the flag mokutil calls a key the kernel was built with enrolled.
    let test = output(
        "mokutil",
        &["--ignore-keyring", "--test-key", SECURE_BOOT_CERT],
    )?;
    if test.contains("already enrolled") {
        return Some(Key::Enrolled);
    }
    let pending = output("mokutil", &["--list-new"])?;
    Some(if pending.trim().is_empty() {
        Key::Missing
    } else {
        Key::Pending
    })
}

/// The UUID of the LUKS volume the kernel was told to unlock.
fn named(cmdline: &str) -> Option<&str> {
    cmdline.split_whitespace().find_map(|arg| {
        let value = arg
            .strip_prefix("rd.luks.uuid=")
            .or_else(|| arg.strip_prefix("rd.luks.name="))?;
        let uuid = value.split('=').next()?.trim_start_matches("luks-");
        let plain = uuid.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-');
        (!uuid.is_empty() && plain).then_some(uuid)
    })
}

/// The LUKS volume under what `lsblk -nrpso PATH,TYPE` lists: a device, then what it is on.
fn under(listed: &str) -> Option<&str> {
    let lines: Vec<_> = listed.lines().filter_map(|l| l.split_once(' ')).collect();
    let crypt = lines.iter().position(|(_, kind)| *kind == "crypt")?;
    lines.get(crypt + 1).map(|(path, _)| *path)
}

/// The LUKS volume the system starts from, as `ujust toggle-tpm2` found it.
fn device() -> Option<PathBuf> {
    let cmdline = std::fs::read_to_string("/proc/cmdline").unwrap_or_default();
    let by_name = named(&cmdline)
        .and_then(|uuid| std::fs::canonicalize(format!("/dev/disk/by-uuid/{uuid}")).ok());
    by_name.or_else(|| {
        // Where the initramfs finds the disk by itself. On an image-based system `/` is an
        // overlay, and `/sysroot` is what is on the disk.
        ["/sysroot", "/"].iter().find_map(|at| {
            let source = output("findmnt", &["-nvo", "SOURCE", at])?;
            let source = source.trim();
            if !source.starts_with("/dev/") {
                return None;
            }
            let listed = output("lsblk", &["-nrpso", "PATH,TYPE", source])?;
            under(&listed).map(PathBuf::from)
        })
    })
}

/// Asks the helper, waiting for the administrator to agree. The error is for people.
pub fn ask(request: &Request) -> Result<Answer, String> {
    let helper = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut child = Command::new("pkexec")
        .arg(helper)
        .arg(HELPER)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| "Changing this needs pkexec, which isn’t installed.".to_owned())?;
    if let Some(mut to) = child.stdin.take() {
        // A refused request closes the pipe; the exit status says why.
        let _ = to.write_all(request.to_json().to_string().as_bytes());
    }
    let done = child.wait_with_output().map_err(|e| e.to_string())?;
    let said: Value = serde_json::from_slice(&done.stdout).unwrap_or_default();
    if done.status.success() {
        return Ok(Answer::from_json(&said));
    }
    Err(match (said["error"].as_str(), done.status.code()) {
        (Some(error), _) => error.to_owned(),
        // pkexec: the question was closed, or the answer was no.
        (None, Some(126 | 127)) => "Not authorized.".to_owned(),
        _ => "Something went wrong.".to_owned(),
    })
}

/// The helper's side: runs as the administrator.
pub fn serve() {
    let mut asked = String::new();
    let request = std::io::stdin()
        .take(64 * 1024)
        .read_to_string(&mut asked)
        .ok()
        .and_then(|_| serde_json::from_str(&asked).ok())
        .and_then(|v| Request::from_json(&v));
    let done = match request {
        Some(Request::SecureBoot) => secure_boot(),
        Some(request) => match device() {
            Some(device) => Disk(device).handle(request),
            None => Err("The disk this system starts from isn’t encrypted.".to_owned()),
        },
        None => Err("Not a request.".to_owned()),
    };
    match done {
        Ok(answer) => println!("{}", answer.to_json()),
        Err(error) => {
            println!("{}", json!({ "error": error }));
            std::process::exit(1);
        }
    }
}

fn secure_boot() -> Result<Answer, String> {
    let done = Command::new(SECURE_BOOT_TOOL)
        .args(["enroll", "--yes"])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| e.to_string())?;
    if done.status.success() {
        Ok(Answer {
            warning: warnings(&done.stderr),
            ..Answer::default()
        })
    } else {
        Err(last_line(&done.stderr))
    }
}

/// The lines the Secure Boot tool warns with.
fn warnings(said: &[u8]) -> Option<String> {
    let said = String::from_utf8_lossy(said);
    let lines: Vec<_> = said
        .lines()
        .filter_map(|l| l.trim().strip_prefix("Warning: "))
        .collect();
    (!lines.is_empty()).then(|| lines.join("\n"))
}

fn last_line(said: &[u8]) -> String {
    let said = String::from_utf8_lossy(said);
    let line = said.lines().rev().find(|l| !l.trim().is_empty());
    line.unwrap_or("Something went wrong.").trim().to_owned()
}

/// The key slot in what `cryptsetup open --test-passphrase --verbose` says.
fn slot(said: &str) -> Option<String> {
    let rest = said.split_once("Key slot ")?.1;
    let slot = rest.split_whitespace().next()?;
    slot.bytes()
        .all(|b| b.is_ascii_digit())
        .then(|| slot.to_owned())
}

/// A password in a file only the administrator can read, in memory, removed when dropped.
struct Secret(PathBuf);

impl Secret {
    fn new(text: &str) -> Result<Self, String> {
        let name = gio::glib::uuid_string_random();
        let dir = if Path::new("/run").metadata().is_ok() && is_root() {
            PathBuf::from("/run")
        } else {
            std::env::temp_dir()
        };
        let path = dir.join(format!("tuna-disk-{name}"));
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)
            .map_err(|e| e.to_string())?;
        let secret = Self(path);
        file.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
        Ok(secret)
    }

    fn path(&self) -> &str {
        self.0.to_str().unwrap_or_default()
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn is_root() -> bool {
    std::os::unix::fs::MetadataExt::uid(&match std::fs::metadata("/proc/self") {
        Ok(me) => me,
        Err(_) => return false,
    }) == 0
}

/// Without it `cryptsetup` lets the security chip open the disk, and then takes any password for
/// the right one.
const NO_CHIP: &str = "--disable-external-tokens";

/// A LUKS volume.
struct Disk(PathBuf);

/// The key slots of a header, by what opens them.
#[derive(Debug, Default, PartialEq)]
struct Slots {
    all: Vec<String>,
    chip: Vec<String>,
    pin: bool,
    recovery: Vec<String>,
    /// Those of any token, so that what's left are passphrases.
    token: Vec<String>,
}

impl Slots {
    /// From `cryptsetup luksDump --dump-json-metadata`.
    fn parse(header: &str) -> Option<Self> {
        let header: Value = serde_json::from_str(header).ok()?;
        let mut slots = Self {
            all: header["keyslots"].as_object()?.keys().cloned().collect(),
            ..Self::default()
        };
        for token in header["tokens"].as_object()?.values() {
            let of = token["keyslots"].as_array().into_iter().flatten();
            let of: Vec<String> = of.filter_map(|s| s.as_str().map(str::to_owned)).collect();
            match token["type"].as_str() {
                Some("systemd-tpm2") => {
                    slots.pin |= token["tpm2-pin"].as_bool().unwrap_or_default();
                    slots.chip.extend(of.clone());
                }
                Some("systemd-recovery") => slots.recovery.extend(of.clone()),
                _ => {}
            }
            slots.token.extend(of);
        }
        Some(slots)
    }

    fn unlock(&self) -> Unlock {
        Unlock {
            chip: (!self.chip.is_empty()).then_some(self.pin),
            recovery: !self.recovery.is_empty(),
        }
    }

    /// Whether something that can be typed opens the disk, with or without the chip.
    fn typed(&self) -> bool {
        let by_token = |s: &String| self.token.contains(s);
        !self.recovery.is_empty() || self.all.iter().any(|s| !by_token(s))
    }
}

impl Disk {
    fn path(&self) -> &str {
        self.0.to_str().unwrap_or_default()
    }

    fn slots(&self) -> Result<Slots, String> {
        let done = Command::new("cryptsetup")
            .args(["luksDump", "--dump-json-metadata", self.path()])
            .output()
            .map_err(|e| e.to_string())?;
        let slots = done
            .status
            .success()
            .then(|| Slots::parse(&String::from_utf8_lossy(&done.stdout)));
        slots
            .flatten()
            .ok_or_else(|| "This disk’s encryption is too old to change here (LUKS1).".to_owned())
    }

    /// The key slot `secret` opens.
    fn opens(&self, secret: &Secret) -> Result<String, String> {
        let done = Command::new("cryptsetup")
            .args([
                "open",
                "--test-passphrase",
                "--verbose",
                NO_CHIP,
                "--key-file",
            ])
            .args([secret.path(), self.path()])
            .env("LC_ALL", "C")
            .output()
            .map_err(|e| e.to_string())?;
        if !done.status.success() {
            return Err(match done.status.code() {
                Some(2) => "That passphrase or recovery key is wrong.".to_owned(),
                _ => last_line(&done.stderr),
            });
        }
        // Which slot it is decides what may be removed, so not knowing is a failure.
        slot(&String::from_utf8_lossy(&done.stdout))
            .ok_or_else(|| "Couldn’t tell which key this is, so nothing was changed.".to_owned())
    }

    /// Ohio's Secure Boot tool notes a disk whose chip key it has to seal again after a restart.
    /// Once the key is set up or removed here, that note is stale.
    fn forget_reseal(&self) {
        let done = Command::new("cryptsetup")
            .args(["luksUUID", self.path()])
            .output();
        if let Ok(done) = done {
            let uuid = String::from_utf8_lossy(&done.stdout);
            let uuid = uuid.trim();
            if !uuid.is_empty() {
                let note = Path::new("/var/lib/dakota-secure-boot/tpm-reseal").join(uuid);
                let _ = std::fs::remove_file(note);
            }
        }
    }

    fn enrol(&self, args: &[&str], pin: Option<&str>) -> Result<String, String> {
        let mut command = Command::new("systemd-cryptenroll");
        command.args(args).arg(self.path()).stdin(Stdio::null());
        if let Some(pin) = pin {
            command.env("NEWPIN", pin);
        }
        let done = command.output().map_err(|e| e.to_string())?;
        if done.status.success() {
            Ok(String::from_utf8_lossy(&done.stdout).trim().to_owned())
        } else {
            Err(last_line(&done.stderr))
        }
    }

    fn cryptsetup(&self, args: &[&str]) -> Result<(), String> {
        let done = Command::new("cryptsetup")
            .args(args)
            .stdin(Stdio::null())
            .output()
            .map_err(|e| e.to_string())?;
        if done.status.success() {
            Ok(())
        } else {
            Err(last_line(&done.stderr))
        }
    }

    fn handle(&self, request: Request) -> Result<Answer, String> {
        let slots = self.slots()?;
        let mut key = None;
        match request {
            Request::Status | Request::SecureBoot => {}
            Request::Enroll { secret, pin } => {
                let secret = Secret::new(&secret)?;
                self.opens(&secret)?;
                if pin.as_deref() == Some("") {
                    return Err("The PIN is empty.".to_owned());
                }
                let unlock = format!("--unlock-key-file={}", secret.path());
                let with_pin = format!("--tpm2-with-pin={}", pin.is_some());
                // The same binding as `ujust toggle-tpm2`: the Secure Boot state (PCR 7). The new
                // key is added before the old ones are removed.
                self.enrol(
                    &[
                        &unlock,
                        "--wipe-slot=tpm2",
                        "--tpm2-device=auto",
                        "--tpm2-pcrs=7",
                        // A policy file left on the disk is not picked up by itself.
                        "--tpm2-pcrlock=",
                        &with_pin,
                    ],
                    pin.as_deref(),
                )?;
                self.forget_reseal();
            }
            Request::Disable { secret } => {
                let secret = Secret::new(&secret)?;
                self.opens(&secret)?;
                if !slots.typed() {
                    return Err(
                        "Only the security chip opens this disk. Set a passphrase first."
                            .to_owned(),
                    );
                }
                self.enrol(&["--wipe-slot=tpm2"], None)?;
                self.forget_reseal();
            }
            Request::Recovery { secret } => {
                let secret = Secret::new(&secret)?;
                let slot = self.opens(&secret)?;
                let unlock = format!("--unlock-key-file={}", secret.path());
                let mut args = vec![unlock.as_str(), "--recovery-key"];
                // Whoever typed the recovery key may have nothing else to type, and the new one
                // can be lost before it is written down: the old one stays then.
                if !slots.recovery.contains(&slot) {
                    args.push("--wipe-slot=recovery");
                }
                key = Some(self.enrol(&args, None)?);
            }
            Request::Passphrase { secret, new } => {
                if new.chars().count() < 8 {
                    return Err("Use eight characters or more.".to_owned());
                }
                let (secret, new) = (Secret::new(&secret)?, Secret::new(&new)?);
                let slot = self.opens(&secret)?;
                // Changing the recovery key's slot would take the recovery key away.
                let action = if slots.recovery.contains(&slot) {
                    "luksAddKey"
                } else {
                    "luksChangeKey"
                };
                self.cryptsetup(&[
                    action,
                    NO_CHIP,
                    "--batch-mode",
                    "--key-file",
                    secret.path(),
                    self.path(),
                    new.path(),
                ])?;
            }
        }
        Ok(Answer {
            unlock: Some(self.slots()?.unlock()),
            key,
            warning: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_kernel_names_the_disk() {
        assert_eq!(named("quiet rd.luks.uuid=luks-ab12-cd"), Some("ab12-cd"));
        assert_eq!(named("rd.luks.name=ab12=root rw"), Some("ab12"));
        assert_eq!(named("rd.luks.uuid=../../sda"), None);
        assert_eq!(named("quiet splash"), None);
    }

    #[test]
    fn the_disk_is_under_the_mapping() {
        let listed = "/dev/mapper/root crypt\n/dev/nvme0n1p3 part\n/dev/nvme0n1 disk\n";
        assert_eq!(under(listed), Some("/dev/nvme0n1p3"));
        let lvm =
            "/dev/mapper/vg-root lvm\n/dev/mapper/luks-1 crypt\n/dev/sda2 part\n/dev/sda disk\n";
        assert_eq!(under(lvm), Some("/dev/sda2"));
        assert_eq!(under("/dev/sda2 part\n/dev/sda disk\n"), None);
    }

    #[test]
    fn headers_say_how_it_unlocks() {
        let header = r#"{"keyslots":{"0":{},"1":{},"2":{}},"tokens":{
            "0":{"type":"systemd-tpm2","keyslots":["1"],"tpm2-pin":true},
            "1":{"type":"systemd-recovery","keyslots":["2"]}}}"#;
        let slots = Slots::parse(header).unwrap();
        assert_eq!(
            slots.unlock(),
            Unlock {
                chip: Some(true),
                recovery: true
            }
        );
        assert!(slots.typed());
        // Only the chip: turning it off would leave no way in.
        let header =
            r#"{"keyslots":{"1":{}},"tokens":{"0":{"type":"systemd-tpm2","keyslots":["1"]}}}"#;
        let slots = Slots::parse(header).unwrap();
        assert_eq!(slots.unlock().chip, Some(false));
        assert!(!slots.typed());
    }

    #[test]
    fn what_the_tools_say_is_read() {
        assert_eq!(slot("Key slot 2 unlocked.\n"), Some("2".into()));
        assert_eq!(slot("Command successful.\n"), None);
        let said = b"noise\nWarning: one\nWarning: two\n";
        assert_eq!(warnings(said).as_deref(), Some("one\ntwo"));
        assert_eq!(warnings(b"updated x\n"), None);
    }

    #[test]
    fn requests_and_answers_cross() {
        for request in [
            Request::Status,
            Request::Enroll {
                secret: "a b\"c".into(),
                pin: Some("1234".into()),
            },
            Request::Passphrase {
                secret: "a".into(),
                new: "b".into(),
            },
        ] {
            let text = request.to_json().to_string();
            let back = Request::from_json(&serde_json::from_str(&text).unwrap());
            assert!(back == Some(request));
        }
        let answer = Answer {
            unlock: Some(Unlock {
                chip: None,
                recovery: true,
            }),
            key: Some("abc".into()),
            warning: Some("careful".into()),
        };
        assert_eq!(Answer::from_json(&answer.to_json()), answer);
    }

    /// The helper's own steps on a disk made in a file. Needs cryptsetup; the chip is tested in a
    /// virtual machine.
    #[test]
    fn a_disk_is_changed() {
        if !found("cryptsetup") || !found("systemd-cryptenroll") {
            return println!("not checked: cryptsetup isn't installed");
        }
        let image = Secret::new("").unwrap();
        std::fs::File::options()
            .write(true)
            .open(image.path())
            .and_then(|f| f.set_len(32 << 20))
            .unwrap();
        let first = Secret::new("first passphrase").unwrap();
        let disk = Disk(image.0.clone());
        disk.cryptsetup(&[
            "luksFormat",
            "--batch-mode",
            "--pbkdf",
            "pbkdf2",
            "--pbkdf-force-iterations",
            "1000",
            "--key-file",
            first.path(),
            disk.path(),
        ])
        .unwrap();
        let wrong = disk.handle(Request::Recovery {
            secret: "nope".into(),
        });
        assert_eq!(
            wrong.unwrap_err(),
            "That passphrase or recovery key is wrong."
        );
        let made = disk
            .handle(Request::Recovery {
                secret: "first passphrase".into(),
            })
            .unwrap();
        let key = made.key.unwrap();
        assert!(made.unlock.unwrap().recovery);
        // Made with the recovery key itself, the old one stays.
        let again = disk
            .handle(Request::Recovery {
                secret: key.clone(),
            })
            .unwrap()
            .key
            .unwrap();
        disk.opens(&Secret::new(&key).unwrap())
            .expect("the old key");
        // Made with the passphrase, it replaces the others.
        let last = disk
            .handle(Request::Recovery {
                secret: "first passphrase".into(),
            })
            .unwrap()
            .key
            .unwrap();
        for gone in [&key, &again] {
            assert!(disk.opens(&Secret::new(gone).unwrap()).is_err());
        }
        let again = last;
        disk.handle(Request::Passphrase {
            secret: "first passphrase".into(),
            new: "second passphrase".into(),
        })
        .unwrap();
        assert!(disk.opens(&first).is_err());
        // With the recovery key the passphrase is added, and the key keeps working.
        disk.handle(Request::Passphrase {
            secret: again.clone(),
            new: "third passphrase".into(),
        })
        .unwrap();
        for works in [again.as_str(), "second passphrase", "third passphrase"] {
            disk.opens(&Secret::new(works).unwrap()).expect(works);
        }
    }
}
