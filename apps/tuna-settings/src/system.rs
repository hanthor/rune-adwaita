//! The System panel: this computer's name, region, clock, updates and remote logins.

use std::process::Command;

use adw::prelude::*;
use gio::glib;

use crate::bus::{ACCOUNTS, Call, HOSTNAME, LOCALE, TIMEDATE};
use crate::keys::{calendar, datetime, interface, updates};
use crate::panels::{combo, group, id, switch};
use crate::picker::{Item, Picker};
use crate::{Tuna, about, users};

const HOST: &str = "org.freedesktop.hostname1";
const HOST_PATH: &str = "/org/freedesktop/hostname1";
const LOCALE1: &str = "org.freedesktop.locale1";
const LOCALE_PATH: &str = "/org/freedesktop/locale1";
const TIME: &str = "org.freedesktop.timedate1";
const TIME_PATH: &str = "/org/freedesktop/timedate1";

/// What the panel remembers between frames.
#[derive(Default)]
pub struct State {
    /// The languages installed, once they have been read.
    pub languages: Vec<Item>,
    /// Whether people can log in with SSH, once known; none when there is no server.
    pub ssh: Option<bool>,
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
    let go = |id: &'static str, title: &str, about: &str| {
        NavigationRow::new(format!("open-{id}"), title)
            .subtitle(about)
            .on_activated(move |t: &mut Tuna, ev| t.open(id, ev))
    };
    page.group(
        PreferencesGroup::new()
            .row(
                go("region", "Region & Language", "System language and formats")
                    .icon("preferences-desktop-locale-symbolic"),
            )
            .row(
                go("datetime", "Date & Time", "Time zone and clock settings")
                    .icon("preferences-system-time-symbolic"),
            )
            .row(
                go("users", "Users", "Add and remove accounts, change password")
                    .icon("system-users-symbolic"),
            )
            .row(
                go(
                    "updates",
                    "Updates",
                    "Look for new versions of apps and the system",
                )
                .icon("software-update-available-symbolic")
                .visible(t.settings.has(updates::ENABLED)),
            )
            .row(
                go(
                    "remote-desktop",
                    "Remote Desktop",
                    "See and use this screen from elsewhere",
                )
                .icon("preferences-desktop-remote-desktop-symbolic")
                .visible(t.settings.has(crate::keys::remote_desktop::ENABLED)),
            )
            .row(
                go("secure-shell", "Secure Shell", "SSH network access")
                    .icon("network-server-symbolic")
                    .visible(t.system.ssh.is_some()),
            )
            .row(
                go("about", "About", "Hardware details and software versions")
                    .icon("help-about-symbolic"),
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

/// The name for people, or the network's.
fn device_name(t: &Tuna) -> String {
    let pretty = t
        .bus
        .object(HOSTNAME, HOST_PATH, HOST)
        .map(|h| h.string("PrettyHostname"));
    pretty
        .filter(|h| !h.is_empty())
        .unwrap_or_else(|| hostname(t))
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

pub fn about_page(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let facts = about::facts();
    let can_rename = t.bus.object(HOSTNAME, HOST_PATH, HOST).is_some();
    let name = device_name(t);
    let device = EntryRow::new("device-name", "Device Name")
        .text(name.clone())
        .on_apply(|t: &mut Tuna, text, _| {
            let set = |method, name: &str| {
                Call::new(HOSTNAME, HOST_PATH, HOST, method).args((name, true))
            };
            let network = network_name(&text);
            // One question for the password at a time.
            t.bus.call(
                set("SetPrettyHostname", &text),
                move |t, answer, ev| match answer {
                    Ok(_) => t.bus.tell(
                        set("SetStaticHostname", &network),
                        "Couldn’t change the network name",
                    ),
                    Err(_) => ev.toast("Couldn’t change the device name"),
                },
            );
        });
    let rows = facts
        .iter()
        .filter(|(title, _)| !(can_rename && *title == "Device Name"))
        .map(|(title, value)| {
            ActionRow::new(format!("about-{title}"), *title).value(value.clone())
        });
    let copied: Vec<_> = facts
        .iter()
        .map(|(title, value)| format!("{title}: {value}"))
        .collect();
    let page = if can_rename {
        page.group(PreferencesGroup::new().row(device))
    } else {
        page
    };
    page.group(PreferencesGroup::new().rows(rows))
        .group(PreferencesGroup::new().row(
            ButtonRow::new("copy-about", "Copy System Details").on_activated(move |_, ev| {
                ev.tx.copy(copied.join("\n"));
                ev.toast("Copied");
            }),
        ))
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

/// A locale's name, if it is installed; otherwise its code.
fn language_name(t: &Tuna, locale: &str) -> String {
    let plain = |l: &str| l.to_lowercase().replace("utf-8", "utf8");
    let item = t
        .system
        .languages
        .iter()
        .find(|i| plain(&i.id) == plain(locale));
    match item {
        Some(i) if i.subtitle.is_empty() => i.title.clone(),
        Some(i) => format!("{} ({})", i.title, i.subtitle),
        None if locale.is_empty() => "Unspecified".into(),
        None => locale.into(),
    }
}

fn system_locale(t: &Tuna, name: &str) -> Option<String> {
    let all: Vec<String> = t.bus.object(LOCALE, LOCALE_PATH, LOCALE1)?.get("Locale")?;
    all.iter()
        .find_map(|l| Some(l.strip_prefix(name)?.strip_prefix('=')?.to_owned()))
}

/// Changes this account's language or formats.
fn mine(t: &mut Tuna, method: &'static str, locale: &str) {
    let Some(me) = users::me(&t.bus) else {
        return;
    };
    let call = Call::new(ACCOUNTS, me.path, users::USER, method).args((locale,));
    t.bus.tell(call, "Couldn’t change the language");
}

pub fn region(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let me = users::me(&t.bus);
    let of = |property: &str| me.map(|m| m.string(property)).filter(|l| !l.is_empty());
    let system = system_locale(t, "LANG").unwrap_or_default();
    let language = of("Language").unwrap_or_else(|| system.clone());
    let formats = of("FormatsLocale").unwrap_or_else(|| language.clone());
    let pick = |key: &str, title: &'static str, now: String, set: fn(&mut Tuna, String)| {
        let current = now.clone();
        NavigationRow::new(key, title)
            .value(language_name(t, &now))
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
    let page = page.group(
        PreferencesGroup::new()
            .title("Your Account")
            .row(
                pick("language", "Language", language, |t, id| {
                    mine(t, "SetLanguage", &id)
                })
                .visible(me.is_some()),
            )
            .row(
                pick("formats", "Formats", formats, |t, id| {
                    mine(t, "SetFormatsLocale", &id)
                })
                .visible(me.is_some()),
            )
            .description(if me.is_some() {
                ""
            } else {
                "The accounts service isn’t running."
            }),
    );
    page.group(PreferencesGroup::new().title("Login Screen").row(pick(
        "system-language",
        "Language",
        system.clone(),
        |t, id| {
            // The other settings, such as LC_TIME, are kept.
            let old = t
                .bus
                .object(LOCALE, LOCALE_PATH, LOCALE1)
                .and_then(|l| l.get::<Vec<String>>("Locale"));
            let mut all: Vec<_> = old
                .unwrap_or_default()
                .into_iter()
                .filter(|l| !l.starts_with("LANG="))
                .collect();
            all.push(format!("LANG={id}"));
            let call = Call::new(LOCALE, LOCALE_PATH, LOCALE1, "SetLocale").args((all, true));
            t.bus
                .tell(call, "Couldn’t change the login screen’s language");
        },
    )))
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

pub fn date_time(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let service = t.bus.object(TIMEDATE, TIME_PATH, TIME);
    let zone = service.map(|s| s.string("Timezone")).unwrap_or_default();
    let ntp = service.is_some_and(|s| s.bool("NTP"));
    let can_ntp = service.is_some_and(|s| s.bool("CanNTP"));
    let automatic =
        t.settings.has(datetime::AUTOMATIC_ZONE) && t.settings.bool(datetime::AUTOMATIC_ZONE);
    let unix = glib::DateTime::now_utc().map_or(0, |d| d.to_unix());
    let now = in_zone(&zone, unix);
    let write = |now: &Option<glib::DateTime>, format: &str| {
        now.as_ref()
            .and_then(|d| d.format(format).ok())
            .map(String::from)
            .unwrap_or_default()
    };
    let set = |key: &str, title: &str, now: String, read: Read| {
        let zone = zone.clone();
        EntryRow::new(key, title)
            .text(now)
            .visible(service.is_some() && !ntp)
            .on_apply(move |t: &mut Tuna, text, ev| {
                let unix = glib::DateTime::now_utc().map_or(0, |d| d.to_unix());
                let Some(new) =
                    in_zone(&zone, unix).and_then(|now| read(&zone_of(&zone), &now, &text))
                else {
                    return ev.toast("That isn’t a date or time");
                };
                let call = Call::new(TIMEDATE, TIME_PATH, TIME, "SetTime");
                let call = call.args((new.to_unix() * 1_000_000, false, true));
                t.bus.tell(call, "Couldn’t set the clock");
            })
    };
    let picked = zone.clone();
    let offset = write(&now, "%Z (UTC%:z)");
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
            .row(set(
                "date",
                "Date (Year-Month-Day)",
                write(&now, "%Y-%m-%d"),
                with_date,
            ))
            .row(set("time", "Time", write(&now, "%H:%M"), with_time)),
    )
    .group(
        PreferencesGroup::new()
            .row(
                SwitchRow::new(id(datetime::AUTOMATIC_ZONE), "Automatic Time Zone")
                    .subtitle("Requires location services enabled and internet access")
                    .bind(&t.settings, datetime::AUTOMATIC_ZONE),
            )
            .row(
                NavigationRow::new("time-zone", "Time Zone")
                    .subtitle(offset)
                    .value(zone.rsplit('/').next().unwrap_or("").replace('_', " "))
                    .visible(service.is_some())
                    .enabled(!automatic)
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
        group("Clock and Calendar")
            .row(combo(
                t,
                interface::CLOCK_FORMAT,
                "Time Format",
                &[("24h", "24-hour"), ("12h", "AM / PM")],
            ))
            .row(switch(t, interface::CLOCK_WEEKDAY, "Week Day"))
            .row(switch(t, interface::CLOCK_DATE, "Date"))
            .row(switch(t, interface::CLOCK_SECONDS, "Seconds"))
            .row(switch(t, calendar::WEEK_NUMBERS, "Week Numbers")),
    )
}

/// Reads what was typed, given the time zone and the time now.
type Read = fn(&glib::TimeZone, &glib::DateTime, &str) -> Option<glib::DateTime>;

fn with_date(zone: &glib::TimeZone, now: &glib::DateTime, text: &str) -> Option<glib::DateTime> {
    let mut parts = text
        .trim()
        .splitn(3, ['-', '/', '.'])
        .map(|p| p.trim().parse::<i32>().ok());
    let (y, m, d) = (parts.next()??, parts.next()??, parts.next()??);
    let (hour, minute) = (now.hour(), now.minute());
    glib::DateTime::new(zone, y, m, d, hour, minute, now.seconds()).ok()
}

fn with_time(zone: &glib::TimeZone, now: &glib::DateTime, text: &str) -> Option<glib::DateTime> {
    let hours = crate::displays::hours(text)?;
    let minutes = (hours * 60.0).round() as i32;
    let (y, m, d) = now.ymd();
    glib::DateTime::new(zone, y, m, d, minutes / 60, minutes % 60, 0.0).ok()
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
    fn dates_are_checked() {
        let utc = zone_of("UTC");
        let now = in_zone("UTC", 1_700_000_000).expect("a time");
        assert_eq!(
            with_date(&utc, &now, "2024-02-29").map(|d| d.ymd()),
            Some((2024, 2, 29))
        );
        assert!(
            with_date(&utc, &now, "2023-02-29").is_none()
                && with_date(&utc, &now, "soon").is_none()
        );
        assert_eq!(
            with_time(&utc, &now, "8:05 pm").map(|d| (d.hour(), d.minute())),
            Some((20, 5))
        );
    }

    #[test]
    fn ssh_states() {
        assert_eq!(ssh_state("disabled\nnot-found\n"), Some(false));
        assert_eq!(ssh_state("not-found\nenabled\n"), Some(true));
        assert_eq!(ssh_state("not-found\nnot-found\n"), None);
    }
}
