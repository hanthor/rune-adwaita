//! The System panel: this computer's name, region, clock, updates and remote logins.

use std::process::Command;

use adw::prelude::*;
use gio::glib;

use crate::bus::{ACCOUNTS, Call, HOSTNAME, LOCALE, LOGIN, PROPERTIES, SHELL, TIMEDATE};
use crate::keys::{calendar, datetime, interface, updates};
use crate::panels::{group, id, switch};
use crate::picker::{Item, Picker};
use crate::{Tuna, about, users};

const HOST: &str = "org.freedesktop.hostname1";
const HOST_PATH: &str = "/org/freedesktop/hostname1";
const LOCALE1: &str = "org.freedesktop.locale1";
const LOCALE_PATH: &str = "/org/freedesktop/locale1";
const TIME: &str = "org.freedesktop.timedate1";
const TIME_PATH: &str = "/org/freedesktop/timedate1";
const LOGIN_PATH: &str = "/org/freedesktop/login1";
const MANAGER: &str = "org.freedesktop.login1.Manager";

/// What the panel remembers between frames.
#[derive(Default)]
pub struct State {
    /// The languages installed, once they have been read.
    pub languages: Vec<Item>,
    /// Whether people can log in with SSH, once known; none when there is no server.
    pub ssh: Option<bool>,
    /// Whether updates are installed automatically; none when the system has no timer for it.
    pub auto_updates: Option<bool>,
    facts: about::Facts,
    /// The version of GNOME Shell.
    shell: String,
    /// Whether the clock is being set.
    clock: bool,
    /// Whether this computer can restart into its firmware settings.
    firmware: bool,
    /// Whether that restart is being asked about.
    firmware_ask: bool,
    /// Where each time zone is, once it was read.
    places: std::collections::HashMap<String, String>,
}

/// Runs a command away from the interface and passes on what it printed; none when it failed.
pub fn run(
    t: &Tuna,
    command: Command,
    then: impl FnOnce(&mut Tuna, Option<String>, &mut Event<'_>) + Send + 'static,
) {
    t.bus.background(move || output(command), then);
}

fn output(mut command: Command) -> Option<String> {
    let done = command.stdin(std::process::Stdio::null()).output();
    let done = done
        .inspect_err(|e| eprintln!("tuna-settings: {command:?}: {e}"))
        .ok()?;
    if !done.status.success() {
        eprintln!(
            "tuna-settings: {command:?}: {}",
            String::from_utf8_lossy(&done.stderr).trim()
        );
        return None;
    }
    Some(String::from_utf8_lossy(&done.stdout).into_owned())
}

/// Reads what the System panels show and no service tells.
pub fn refresh(t: &mut Tuna) {
    if t.system.languages.is_empty() {
        t.bus
            .background(languages, |t, found, _| t.system.languages = found);
    }
    let mut enabled = Command::new("systemctl");
    enabled.args(["is-enabled", SSH[0], SSH[1]]);
    // It fails when either is missing or disabled, so its answer is read whatever its status.
    let ask = move || {
        enabled
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
            .ok()
    };
    t.bus.background(ask, |t, said, _| {
        t.system.ssh = said.and_then(|s| ssh_state(&s))
    });
    let mut enabled = Command::new("systemctl");
    enabled.args(["is-enabled", AUTO_UPDATES]);
    // As above: "disabled" comes with a failing status.
    let ask = move || {
        enabled
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
            .ok()
    };
    t.bus.background(ask, |t, said, _| {
        t.system.auto_updates = said.and_then(|s| unit_state(&s))
    });
}

/// The timer behind Automatic Updates, shipped by the system image.
const AUTO_UPDATES: &str = "tuna-update.timer";

fn unit_state(said: &str) -> Option<bool> {
    match said.trim() {
        "enabled" | "enabled-runtime" => Some(true),
        "disabled" => Some(false),
        _ => None,
    }
}

/// What the server is called by most systems, and by Debian's.
const SSH: [&str; 2] = ["sshd.service", "ssh.service"];

fn ssh_state(said: &str) -> Option<bool> {
    let mut states = said
        .lines()
        .filter(|l| matches!(*l, "enabled" | "disabled" | "enabled-runtime"));
    let first = states.next()?;
    Some(first.starts_with("enabled") || states.any(|s| s.starts_with("enabled")))
}

pub fn panel(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let go = |id: &'static str, icon: &str, title: &str, about: &str| {
        NavigationRow::new(format!("open-{id}"), title)
            .subtitle(about)
            .icon(format!("org.gnome.Settings-{icon}-symbolic"))
            .on_activated(move |t: &mut Tuna, ev| t.open(id, ev))
    };
    page.group(
        PreferencesGroup::new()
            .row(go(
                "region",
                "region",
                "Region & Language",
                "System language and localization",
            ))
            .row(go(
                "datetime",
                "time",
                "Date & Time",
                "Time zone and clock settings",
            ))
            .row(go(
                "users",
                "users",
                "Users",
                "Add and remove accounts, change password",
            ))
            .row(
                go(
                    "remote-desktop",
                    "remote-desktop",
                    "Remote Desktop",
                    "Allow this device to be used remotely",
                )
                .visible(t.settings.has(crate::keys::remote_desktop::ENABLED)),
            )
            .row(go(
                "secure-shell",
                "secure-shell",
                "Secure Shell",
                "SSH network access",
            ))
            .row(
                go(
                    "drives",
                    "system",
                    "Drives",
                    "Mount other drives when the computer starts",
                )
                .icon("drive-harddisk-symbolic"),
            )
            .row(go(
                "about",
                "about",
                "About",
                "Hardware details and software versions",
            ))
            .row(
                go(
                    "updates",
                    "updates",
                    "Software Updates",
                    "Look for updates to apps and the system",
                )
                .icon("system-update-symbolic")
                .visible(t.settings.has(updates::ENABLED)),
            ),
    )
}

pub fn updates_page(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let times = [
        ("60", "Every Hour"),
        ("360", "Every 6 Hours"),
        ("1440", "Every Day"),
        ("10080", "Every Week"),
    ];
    let sources = t.settings.strings(updates::SOURCES);
    let source = |name: &'static str, title: &str| {
        SwitchRow::new(format!("updates-{name}"), title)
            .active(sources.iter().any(|s| s == name))
            .visible(t.settings.has(updates::SOURCES))
            .enabled(t.settings.is_writable(updates::SOURCES) && t.settings.bool(updates::ENABLED))
            .on_toggle(move |t: &mut Tuna, on, ev| {
                let mut all = t.settings.strings(updates::SOURCES);
                all.retain(|s| s != name);
                if on {
                    all.push(name.into());
                }
                t.set(ev, |s| s.set_strings(updates::SOURCES, &all));
            })
    };
    page.group(
        PreferencesGroup::new().row(
            SwitchRow::new("updates-automatic", "Automatic Updates")
                .subtitle("Install app and system updates in the background. System updates take effect after a restart.")
                .active(t.system.auto_updates == Some(true))
                .visible(t.system.auto_updates.is_some())
                .on_toggle(|t: &mut Tuna, on, _| {
                    // systemctl asks for a password by itself, through the desktop.
                    let way = if on { "enable" } else { "disable" };
                    let mut command = Command::new("systemctl");
                    command.args([way, "--now", AUTO_UPDATES]);
                    run(t, command, |t, done, ev| {
                        if done.is_none() {
                            ev.toast("Couldn’t switch Automatic Updates");
                        }
                        refresh(t);
                    });
                }),
        ),
    )
    .group(
        PreferencesGroup::new()
            .row(
                SwitchRow::new(id(updates::ENABLED), "Show Waiting Updates")
                    .subtitle("Tell when there is something to install")
                    .bind(&t.settings, updates::ENABLED),
            )
            .row(
                ComboRow::new(id(updates::INTERVAL), "Check", times)
                    .bind_number(&t.settings, updates::INTERVAL),
            ),
    )
    .group(
        PreferencesGroup::new()
            .title("Look For")
            .row(source("flatpak", "App Updates"))
            .row(source("image", "System Updates")),
    )
}

pub fn secure_shell(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let on = t.system.ssh == Some(true);
    let name = hostname(t);
    page.group(
        PreferencesGroup::new()
            .description("Lets people with an account here log in from other computers. It is a risk with weak passwords.")
            .row(SwitchRow::new("ssh", "Secure Shell").active(on).enabled(t.system.ssh.is_some()).on_toggle(
                |t: &mut Tuna, on, _| {
                    // systemctl asks for a password by itself, through the desktop.
                    let way = if on { "enable" } else { "disable" };
                    let script = "for s in \"$2\" \"$3\"; do systemctl cat \"$s\" >/dev/null 2>&1 \
                                  && exec systemctl \"$1\" --now \"$s\"; done; exit 1";
                    let mut command = Command::new("sh");
                    command.args(["-c", script, "sh", way, SSH[0], SSH[1]]);
                    run(t, command, move |t, done, ev| {
                        if done.is_none() {
                            ev.toast("Couldn’t switch Secure Shell");
                        }
                        refresh(t);
                    });
                },
            ))
            .row(
                ActionRow::new("ssh-command", "Login Command")
                    .value(format!("ssh {name}"))
                    .visible(on),
            ),
    )
}

pub fn hostname(t: &Tuna) -> String {
    let host = t
        .bus
        .object(HOSTNAME, HOST_PATH, HOST)
        .map(|h| h.string("Hostname"));
    host.filter(|h| !h.is_empty())
        .unwrap_or_else(|| glib::host_name().to_string())
}

/// A network name made of a name for people: letters, digits and single dashes.
fn network_name(name: &str) -> String {
    let plain: String = name
        .to_lowercase()
        .replace(['\'', '’'], "")
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let parts: Vec<_> = plain.split('-').filter(|p| !p.is_empty()).collect();
    let mut name = parts.join("-");
    name.truncate(63);
    if name.is_empty() {
        "localhost".into()
    } else {
        name.trim_end_matches('-').into()
    }
}

/// Changes what this computer is called, for people and on the network.
pub fn rename(t: &mut Tuna, name: &str) {
    let set = |method, name: &str| Call::new(HOSTNAME, HOST_PATH, HOST, method).args((name, true));
    let network = network_name(name);
    // One question for the password at a time.
    t.bus.call(
        set("SetPrettyHostname", name),
        move |t, answer, ev| match answer {
            Ok(_) => t.bus.tell(
                set("SetStaticHostname", &network),
                "Couldn’t change the network name",
            ),
            Err(_) => ev.toast("Couldn’t change the device name"),
        },
    );
}

/// Reads what the About page shows.
pub fn enter_about(t: &mut Tuna) {
    let can = Call::new(LOGIN, LOGIN_PATH, MANAGER, "CanRebootToFirmwareSetup");
    t.bus.call(can, |t, answer, _| {
        let answer = answer.ok().and_then(|a| a.get::<(String,)>());
        t.system.firmware = answer.is_some_and(|(a,)| firmware_offered(&a));
    });
    t.bus
        .background(about::facts, |t, facts, _| t.system.facts = facts);
    // The shell only answers this one, so it isn't followed.
    let ask = Call::new(SHELL, "/org/gnome/Shell", PROPERTIES, "Get");
    t.bus.call(
        ask.args(("org.gnome.Shell", "ShellVersion")),
        |t, answer, _| {
            let version = answer.ok().and_then(|a| a.get::<(glib::Variant,)>());
            t.system.shell = version.and_then(|(v,)| v.get()).unwrap_or_default();
        },
    );
}

/// logind says "challenge" when an administrator's password will do.
fn firmware_offered(answer: &str) -> bool {
    matches!(answer, "yes" | "challenge")
}

fn firmware_setup(on: bool) -> Call {
    Call::new(LOGIN, LOGIN_PATH, MANAGER, "SetRebootToFirmwareSetup").args((on,))
}

/// Asks logind to go to the firmware settings at the next start, then restarts.
fn restart_to_firmware(t: &mut Tuna) {
    t.bus.call(firmware_setup(true), |t, answer, ev| {
        if let Err(why) = answer {
            eprintln!("tuna-settings: firmware setup: {why}");
            ev.toast("Couldn’t restart to the firmware settings");
            return;
        }
        let restart = Call::new(LOGIN, LOGIN_PATH, MANAGER, "Reboot").args((true,));
        t.bus.call(restart, |t, answer, ev| {
            if let Err(why) = answer {
                eprintln!("tuna-settings: restart: {why}");
                ev.toast("Couldn’t restart");
                // A later restart must not end up in the firmware by surprise.
                t.bus.tell(
                    firmware_setup(false),
                    "The next restart opens the firmware settings",
                );
            }
        });
    });
}

pub fn question(t: &Tuna) -> Option<AlertDialog<Tuna>> {
    if !t.system.firmware_ask {
        return None;
    }
    let body = "The computer restarts now and opens its firmware settings. Save your work first.";
    Some(
        AlertDialog::new("Restart to Firmware Settings?", body)
            .response("cancel", "Cancel", ResponseStyle::Default)
            .response("restart", "Restart", ResponseStyle::Destructive)
            .on_response(|t: &mut Tuna, answer, _| {
                t.system.firmware_ask = false;
                if answer == "restart" {
                    restart_to_firmware(t);
                }
            }),
    )
}

pub fn about_page(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let host = t.bus.object(HOSTNAME, HOST_PATH, HOST);
    let known = |name: &str| host.map(|h| h.string(name)).unwrap_or_default();
    let about::Facts {
        software,
        hardware,
        logo,
    } = &t.system.facts;
    let mut software = software.clone();
    if !t.system.shell.is_empty() {
        software.insert(0, ("GNOME Shell Version".into(), t.system.shell.clone()));
    }
    let mut add = |title: &str, value: String| {
        if !value.is_empty() {
            software.push((title.into(), value));
        }
    };
    let kernel = [known("KernelName"), known("KernelRelease")];
    if kernel.iter().all(|k| !k.is_empty()) {
        add("Kernel Version", kernel.join(" "));
    }
    add("Firmware Version", known("FirmwareVersion"));
    let mut hardware = hardware.clone();
    let vendor = known("HardwareVendor");
    let model = known("HardwareModel");
    if !model.is_empty() {
        let both = if model.starts_with(&vendor) {
            model
        } else {
            format!("{vendor} {model}")
        };
        hardware.retain(|(title, _)| title != "Model");
        hardware.insert(0, ("Model".into(), both));
    }
    let rows = |facts: &[(String, String)]| {
        let row = |(title, value): &(String, String)| {
            ActionRow::new(format!("about-{title}"), title.clone())
                .subtitle(value.clone())
                .property()
        };
        facts.iter().map(row).collect::<Vec<_>>()
    };
    let copied: Vec<_> = hardware
        .iter()
        .chain(&software)
        .map(|(title, value)| format!("{title}: {value}"))
        .collect();
    let donate = Button::new("donate", "Donate")
        .style(ButtonStyle::Suggested)
        .on_press(|t: &mut Tuna, _| {
            let page = "https://donate.gnome.org/";
            t.bus.run(vec!["gio".into(), "open".into(), page.into()]);
        });
    page.group(PreferencesGroup::new().widget(adw::vbox(0.0).child(crate::art::Logo(logo.clone()))))
        .group(
            PreferencesGroup::new().row(
                ActionRow::new("support", "Support GNOME")
                    .subtitle("GNOME needs your help. Please donate today.")
                    .button(donate),
            ),
        )
        .group(PreferencesGroup::new().row(crate::sharing::name_row(t)))
        .group(group("Software Information").rows(rows(&software)))
        .group(group("Hardware Information").rows(rows(&hardware)))
        .group(
            PreferencesGroup::new().row(
                ButtonRow::new("firmware-restart", "Restart to Firmware Settings…")
                    .visible(t.system.firmware)
                    .on_activated(|t: &mut Tuna, _| t.system.firmware_ask = true),
            ),
        )
        .group(
            PreferencesGroup::new().row(
                ButtonRow::new("copy-about", "Copy")
                    .icon("edit-copy-symbolic")
                    .on_activated(move |_, ev| {
                        ev.tx.copy(copied.join("\n"));
                        ev.toast("Details copied to clipboard");
                    }),
            ),
        )
}

/// The day weeks begin with, from Sunday: the one chosen, or else the locale's.
pub fn week_start(chosen: &str) -> i32 {
    let days = [
        "sunday",
        "monday",
        "tuesday",
        "wednesday",
        "thursday",
        "friday",
        "saturday",
    ];
    if let Some(day) = days.iter().position(|d| *d == chosen) {
        return day as i32;
    }
    let mut ask = Command::new("locale");
    ask.args(["first_weekday", "week-1stday"]);
    let said = output(ask).unwrap_or_default();
    let mut said = said.lines().map(|l| l.trim().parse::<i32>().unwrap_or(0));
    let day = said.next().unwrap_or(1);
    // The days are counted from this one, which is a Sunday or a Monday.
    let from = i32::from(said.next() == Some(19_971_201));
    (day - 1 + from).rem_euclid(7)
}

/// The languages that are installed, by their own names.
fn languages() -> Vec<Item> {
    let all = output({
        let mut c = Command::new("locale");
        c.arg("-a");
        c
    });
    let mut found: Vec<Item> = Vec::new();
    for locale in all.unwrap_or_default().lines() {
        let (base, encoding) = locale.split_once('.').unwrap_or((locale, ""));
        // Only Unicode ones, as GNOME shows.
        if !matches!(
            encoding.to_lowercase().split('@').next(),
            Some("utf8" | "utf-8")
        ) || matches!(base, "C" | "POSIX")
        {
            continue;
        }
        let mut names = Command::new("locale");
        names
            .env("LC_ALL", locale)
            .args(["-k", "lang_name", "country_name"]);
        let names = output(names).unwrap_or_default();
        let name = |key: &str| {
            let line = names
                .lines()
                .find_map(|l| l.strip_prefix(key)?.strip_prefix('='))?;
            Some(line.trim_matches('"').to_owned()).filter(|n| !n.is_empty())
        };
        let title = name("lang_name").unwrap_or_else(|| base.to_owned());
        let id = locale.replace("utf8", "UTF-8");
        found.push(
            Item::new(id, capital(&title)).subtitle(name("country_name").unwrap_or_default()),
        );
    }
    found.sort_by_key(|i| (i.title.to_lowercase(), i.subtitle.clone()));
    found.dedup();
    found
}

fn capital(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

/// The language's name, with its country if it is installed for more than one.
pub fn language_name(t: &Tuna, locale: &str) -> String {
    let all = &t.system.languages;
    match installed(all, locale) {
        Some(i)
            if i.subtitle.is_empty() || all.iter().filter(|l| l.title == i.title).count() < 2 =>
        {
            i.title.clone()
        }
        Some(i) => format!("{} ({})", i.title, i.subtitle),
        None if locale.is_empty() => "Unspecified".into(),
        None => locale.into(),
    }
}

/// The country whose formats a locale has.
fn country_name(t: &Tuna, locale: &str) -> String {
    match installed(&t.system.languages, locale) {
        Some(i) if !i.subtitle.is_empty() => i.subtitle.clone(),
        _ => language_name(t, locale),
    }
}

fn installed<'a>(all: &'a [Item], locale: &str) -> Option<&'a Item> {
    let plain = |l: &str| l.to_lowercase().replace("utf-8", "utf8");
    all.iter().find(|i| plain(&i.id) == plain(locale))
}

/// Lets an account's language be chosen.
pub fn pick_language(t: &mut Tuna, of: String, now: String) {
    let items = t.system.languages.clone();
    t.picker = Some(Picker::new("Language", items, now, move |t, id, ev| {
        let call = Call::new(ACCOUNTS, of.as_str(), users::USER, "SetLanguage").args((id,));
        t.bus.tell(call, "Couldn’t change the language");
        ev.toast("It is used from the next login");
    }));
}

fn system_locale(t: &Tuna, name: &str) -> Option<String> {
    let all: Vec<String> = t.bus.object(LOCALE, LOCALE_PATH, LOCALE1)?.get("Locale")?;
    all.iter()
        .find_map(|l| Some(l.strip_prefix(name)?.strip_prefix('=')?.to_owned()))
}

fn people(t: &Tuna) -> usize {
    let all = t.bus.objects(ACCOUNTS, users::USER);
    all.filter(|u| !u.bool("SystemAccount")).count()
}

/// Changes this account's language or formats.
fn mine(t: &mut Tuna, method: &'static str, locale: &str) {
    let Some(me) = users::me(&t.bus) else {
        return;
    };
    let call = Call::new(ACCOUNTS, me.path, users::USER, method).args((locale,));
    t.bus.tell(call, "Couldn’t change the language");
    if people(t) == 1 {
        // The login screen follows its only user.
        match method {
            "SetLanguage" => self::locale(t, &["LANG"], locale),
            _ => self::locale(t, &FORMATS, locale),
        }
    }
}

pub fn region(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let me = users::me(&t.bus);
    let of = |property: &str| me.map(|m| m.string(property)).filter(|l| !l.is_empty());
    let system = system_locale(t, "LANG").unwrap_or_default();
    let language = of("Language").unwrap_or_else(|| system.clone());
    let formats = of("FormatsLocale").unwrap_or_else(|| language.clone());
    let pick = |key: &str, title: &'static str, now: String, set: fn(&mut Tuna, String)| {
        let current = now.clone();
        let shown = if title == "Formats" {
            country_name(t, &now)
        } else {
            language_name(t, &now)
        };
        NavigationRow::new(key, title)
            .value(shown)
            .on_activated(move |t: &mut Tuna, _| {
                let items = t.system.languages.clone();
                t.picker = Some(Picker::new(
                    title,
                    items,
                    current.clone(),
                    move |t, id, ev| {
                        set(t, id);
                        ev.toast("Log out and in again to use it everywhere");
                    },
                ));
            })
    };
    let page = page
        .description(
            "The language setting is used for interface text and web pages. Formats are used for \
             numbers, dates, and currencies.",
        )
        .group(
            group("Your Account")
                .row(
                    pick("language", "Language", language, |t, id| {
                        mine(t, "SetLanguage", &id)
                    })
                    .enabled(me.is_some()),
                )
                .row(
                    pick("formats", "Formats", formats, |t, id| {
                        mine(t, "SetFormatsLocale", &id)
                    })
                    .enabled(me.is_some()),
                ),
        );
    // With one account, the login screen follows it.
    if people(t) == 1 && me.is_some() {
        return page;
    }
    let time = system_locale(t, "LC_TIME").unwrap_or_else(|| system.clone());
    page.group(
        group("Login Screen")
            .row(pick("system-language", "Language", system, |t, id| {
                locale(t, &["LANG"], &id)
            }))
            .row(pick("system-formats", "Formats", time, |t, id| {
                locale(t, &FORMATS, &id)
            })),
    )
}

/// What says how things are written, apart from the language.
const FORMATS: [&str; 5] = [
    "LC_TIME",
    "LC_NUMERIC",
    "LC_MONETARY",
    "LC_MEASUREMENT",
    "LC_PAPER",
];

/// Changes some of the system's locale; the rest is kept.
fn locale(t: &mut Tuna, names: &[&str], to: &str) {
    let old = t
        .bus
        .object(LOCALE, LOCALE_PATH, LOCALE1)
        .and_then(|l| l.get::<Vec<String>>("Locale"));
    let mut all = old.unwrap_or_default();
    all.retain(|l| !names.iter().any(|n| l.split('=').next() == Some(n)));
    all.extend(names.iter().map(|n| format!("{n}={to}")));
    let call = Call::new(LOCALE, LOCALE_PATH, LOCALE1, "SetLocale").args((all, true));
    t.bus
        .tell(call, "Couldn’t change the login screen’s language");
}

/// The time zones and what is known by their name.
fn zones() -> Vec<Item> {
    let table = std::fs::read_to_string("/usr/share/zoneinfo/tzdata.zi").unwrap_or_default();
    zones_in(&table)
}

fn zones_in(table: &str) -> Vec<Item> {
    let mut all: Vec<Item> = table
        .lines()
        .filter_map(|line| {
            let mut words = line.split_ascii_whitespace();
            match (words.next()?, words.next()?, words.next()) {
                ("Z", name, _) => Some(name),
                ("L", _, Some(alias)) => Some(alias),
                _ => None,
            }
        })
        .filter(|z| z.contains('/') && !z.starts_with("Etc/") && !z.starts_with("US/"))
        .map(|z| {
            let (area, city) = z.rsplit_once('/').unwrap_or(("", z));
            Item::new(z, city.replace('_', " ")).subtitle(area.replace('_', " ").replace('/', ", "))
        })
        .collect();
    all.push(Item::new("UTC", "UTC").subtitle("Universal time"));
    all.sort_by(|a, b| a.title.cmp(&b.title));
    all
}

fn zone_of(name: &str) -> glib::TimeZone {
    glib::TimeZone::new(Some(name).filter(|n| !n.is_empty()))
}

fn in_zone(zone: &str, unix: i64) -> Option<glib::DateTime> {
    glib::DateTime::from_unix_utc(unix)
        .ok()?
        .to_timezone(&zone_of(zone))
        .ok()
}

/// The country each time zone is in, by its name.
fn places() -> std::collections::HashMap<String, String> {
    let read = |name: &str| {
        let path = format!("/usr/share/zoneinfo/{name}");
        std::fs::read_to_string(path).unwrap_or_default()
    };
    let countries = read("iso3166.tab");
    let countries: std::collections::HashMap<_, _> = countries
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .collect();
    let zones = read("zone.tab");
    let place = |line: &str| {
        let mut parts = line.split('\t');
        let country = countries.get(parts.next()?)?;
        Some((parts.nth(1)?.to_owned(), (*country).to_owned()))
    };
    zones.lines().filter_map(place).collect()
}

/// Reads what the Date & Time page needs.
pub fn enter_time(t: &mut Tuna) {
    t.bus
        .background(places, |t, found, _| t.system.places = found);
}

fn zone(t: &Tuna) -> String {
    let service = t.bus.object(TIMEDATE, TIME_PATH, TIME);
    service.map(|s| s.string("Timezone")).unwrap_or_default()
}

fn now(zone: &str) -> Option<glib::DateTime> {
    in_zone(zone, glib::DateTime::now_utc().ok()?.to_unix())
}

pub fn date_time(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let s = &t.settings;
    let service = t.bus.object(TIMEDATE, TIME_PATH, TIME);
    let zone = zone(t);
    let ntp = service.is_some_and(|s| s.bool("NTP"));
    let can_ntp = service.is_some_and(|s| s.bool("CanNTP"));
    let automatic = s.has(datetime::AUTOMATIC_ZONE) && s.bool(datetime::AUTOMATIC_ZONE);
    let now = now(&zone);
    let write = |format: &str| {
        let written = now.as_ref().and_then(|d| d.format(format).ok());
        written
            .map(|w| w.trim().replace("  ", " "))
            .unwrap_or_default()
    };
    let clock = interface::CLOCK_FORMAT;
    let halves = s.has(clock) && s.string(clock) == "12h";
    let date = write(if halves {
        "%e %B %Y, %l:%M %p"
    } else {
        "%e %B %Y, %R"
    });
    let city = zone.rsplit('/').next().unwrap_or("").replace('_', " ");
    let city = match t.system.places.get(&zone) {
        Some(country) => format!("{city}, {country}"),
        None => city,
    };
    let picked = zone.clone();
    let days = [
        ("default", "Locale Default"),
        ("monday", "Monday"),
        ("tuesday", "Tuesday"),
        ("wednesday", "Wednesday"),
        ("thursday", "Thursday"),
        ("friday", "Friday"),
        ("saturday", "Saturday"),
        ("sunday", "Sunday"),
    ];
    page.group(
        PreferencesGroup::new()
            .row(
                SwitchRow::new("ntp", "Automatic Date & Time")
                    .subtitle("Requires internet access")
                    .active(ntp)
                    .visible(can_ntp)
                    .on_toggle(|t: &mut Tuna, on, _| {
                        let call = Call::new(TIMEDATE, TIME_PATH, TIME, "SetNTP").args((on, true));
                        t.bus.tell(call, "Couldn’t change how the clock is set");
                    }),
            )
            .row(
                NavigationRow::new("clock", "Date & Time")
                    .value(date)
                    .enabled(service.is_some() && !ntp)
                    .on_activated(|t: &mut Tuna, _| t.system.clock = true),
            ),
    )
    .group(
        PreferencesGroup::new()
            .row(
                SwitchRow::new(id(datetime::AUTOMATIC_ZONE), "Automatic Time Zone")
                    .subtitle("Requires location services enabled and internet access")
                    .bind(s, datetime::AUTOMATIC_ZONE),
            )
            .row(
                NavigationRow::new("time-zone", "Time Zone")
                    .value(format!("{} ({city})", write("%Z")))
                    .enabled(service.is_some() && !automatic)
                    .on_activated(move |t: &mut Tuna, _| {
                        t.picker = Some(Picker::new(
                            "Select Time Zone",
                            zones(),
                            picked.clone(),
                            |t, zone, _| {
                                let call = Call::new(TIMEDATE, TIME_PATH, TIME, "SetTimezone")
                                    .args((zone, true));
                                t.bus.tell(call, "Couldn’t change the time zone");
                            },
                        ));
                    }),
            ),
    )
    .group(
        PreferencesGroup::new()
            .row(
                ActionRow::new("time-format", "Time Format")
                    .visible(s.has(clock))
                    .toggle_group(
                        ToggleGroup::new(
                            id(clock),
                            "Time Format",
                            [("24h", "24-hour"), ("12h", "AM / PM")],
                        )
                        .active(if halves { "12h" } else { "24h" })
                        .enabled(s.is_writable(clock))
                        .on_select(|t: &mut Tuna, to, ev| {
                            t.set(ev, |s| s.set_string(interface::CLOCK_FORMAT, &to));
                        }),
                    ),
            )
            .row(
                ComboRow::new(id(calendar::WEEK_START), "First Day of the Week", days)
                    .bind(s, calendar::WEEK_START),
            ),
    )
    .group(
        group("Clock & Calendar")
            .description("Control how the time and date is shown in the top bar")
            .row(switch(t, interface::CLOCK_WEEKDAY, "Week Day"))
            .row(switch(t, interface::CLOCK_DATE, "Date"))
            .row(switch(t, interface::CLOCK_SECONDS, "Seconds"))
            .row(
                switch(t, calendar::WEEK_NUMBERS, "Week Numbers")
                    .subtitle("Shown in the dropdown calendar"),
            ),
    )
}

/// One of the parts of a date and time: year, month, day, hour and minute.
type Parts = [i32; 5];

fn parts(time: &glib::DateTime) -> Parts {
    let (y, m, d) = time.ymd();
    [y, m, d, time.hour(), time.minute()]
}

/// The time with one part changed. A day that the month doesn't have becomes its last.
fn changed(
    zone: &glib::TimeZone,
    now: &glib::DateTime,
    part: usize,
    to: i32,
) -> Option<glib::DateTime> {
    let mut all = parts(now);
    all[part] = to;
    let [y, m, d, hour, minute] = all;
    let seconds = if part < 3 { now.seconds() } else { 0.0 };
    let last = (d - 3).max(1)..=d;
    last.rev()
        .find_map(|d| glib::DateTime::new(zone, y, m, d, hour, minute, seconds).ok())
}

fn set_clock(t: &mut Tuna, part: usize, to: i32) {
    let zone = zone(t);
    let Some(new) = now(&zone).and_then(|now| changed(&zone_of(&zone), &now, part, to)) else {
        return;
    };
    let call = Call::new(TIMEDATE, TIME_PATH, TIME, "SetTime");
    let call = call.args((new.to_unix() * 1_000_000, false, true));
    t.bus.tell(call, "Couldn’t set the clock");
}

/// Sets the clock.
pub fn dialog(t: &Tuna) -> Option<Dialog<Tuna>> {
    if !t.system.clock {
        return None;
    }
    let [y, m, d, hour, minute] = parts(&now(&zone(t))?);
    let number = |key: &str, title: &str, part: usize, now: i32, range: (i32, i32)| {
        SpinRow::new(key, title, range.0.into(), range.1.into())
            .value(now.into())
            .on_change(move |t: &mut Tuna, to, _| set_clock(t, part, to as i32))
    };
    let months = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let months = (1..)
        .zip(months)
        .map(|(n, m)| Choice::new(n.to_string(), m));
    let last = (28..=31)
        .rev()
        .find(|d| glib::DateTime::from_local(y, m, *d, 0, 0, 0.0).is_ok());
    let groups = [
        PreferencesGroup::new()
            .row(number("clock-hour", "Hour", 3, hour, (0, 23)))
            .row(number("clock-minute", "Minute", 4, minute, (0, 59))),
        PreferencesGroup::new()
            .row(number("clock-year", "Year", 0, y, (1970, 9999)))
            .row(
                ComboRow::new("clock-month", "Month", months)
                    .selected(m.to_string())
                    .on_select(|t: &mut Tuna, to, _| {
                        if let Ok(to) = to.parse() {
                            set_clock(t, 1, to);
                        }
                    }),
            )
            .row(number("clock-day", "Day", 2, d, (1, last.unwrap_or(31)))),
    ];
    Some(
        Dialog::preferences("Date & Time", groups)
            .size(360.0, 0.0)
            .on_close(|t: &mut Tuna, _| t.system.clock = false),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_for_the_network() {
        assert_eq!(network_name("James’s Laptop (2)"), "jamess-laptop-2");
        assert_eq!(network_name("¡!"), "localhost");
        assert_eq!(network_name(&"a".repeat(80)).len(), 63);
    }

    #[test]
    fn zone_table() {
        let zones = zones_in(
            "# version\nZ Europe/Paris 0:9:21 - LMT\nL Europe/Paris Europe/Monaco\nR x\nZ America/New_York -4 - LMT\nZ Etc/GMT 0 - GMT",
        );
        let titles: Vec<_> = zones.iter().map(|z| z.title.as_str()).collect();
        assert_eq!(titles, ["Monaco", "New York", "Paris", "UTC"]);
    }

    #[test]
    fn clock_parts() {
        let utc = zone_of("UTC");
        let now = glib::DateTime::new(&utc, 2024, 1, 31, 8, 5, 9.0).expect("a time");
        let to = |part, to| changed(&utc, &now, part, to).map(|d| parts(&d));
        assert_eq!(to(1, 2), Some([2024, 2, 29, 8, 5]));
        assert_eq!(to(3, 20), Some([2024, 1, 31, 20, 5]));
        assert_eq!(to(1, 13), None);
    }

    #[test]
    fn firmware_settings_are_offered_and_asked_about() {
        assert!(firmware_offered("yes") && firmware_offered("challenge"));
        assert!(!firmware_offered("no") && !firmware_offered("na"));
        let tuna = Tuna::new(
            crate::Settings::memory(),
            crate::bus::Bus::fake(),
            Some("about"),
        );
        let mut t = adw::testing::Tester::new(tuna, (980.0, 1400.0));
        assert!(!t.has("firmware-restart"));
        t.act(|t, _| t.system.firmware = true);
        t.app().bus.calls();
        t.click("firmware-restart");
        assert!(t.reads("Save your work first."));
        // Nothing is asked of the computer before the answer.
        assert!(t.app().bus.calls().is_empty());
        t.act(|t, _| restart_to_firmware(t));
        let asked: Vec<_> = t.app().bus.calls().iter().map(|c| c.method).collect();
        assert_eq!(asked, ["SetRebootToFirmwareSetup"]);
    }

    #[test]
    fn timer_states() {
        assert_eq!(unit_state("enabled\n"), Some(true));
        assert_eq!(unit_state("disabled\n"), Some(false));
        assert_eq!(unit_state("masked\n"), None);
        assert_eq!(unit_state("not-found\n"), None);
    }

    #[test]
    fn ssh_states() {
        assert_eq!(ssh_state("disabled\nnot-found\n"), Some(false));
        assert_eq!(ssh_state("not-found\nenabled\n"), Some(true));
        assert_eq!(ssh_state("not-found\nnot-found\n"), None);
    }
}
