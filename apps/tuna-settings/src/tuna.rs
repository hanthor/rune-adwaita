//! Tuna Desktop's own settings that need more than a switch: extensions, window rules, what apps
//! may see, and lists of apps.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use adw::prelude::*;
use gio::glib::{self, Variant, prelude::*};
use gio::prelude::AppInfoExt;

use crate::Tuna;
use crate::keys::*;
use crate::panels::{group, id, open, slider, switch};
use crate::picker::{Item, Picker};

/// What the panels remember between frames.
#[derive(Default)]
pub struct State {
    extensions: Vec<Extension>,
    /// The one that is only turned on once the person says so.
    turning_on: Option<String>,
}

/// A Tuna extension, from its manifest.
#[derive(Clone, Debug, PartialEq)]
struct Extension {
    id: String,
    name: String,
    description: String,
    capabilities: Vec<String>,
    /// What a search starts with to be sent to it.
    prefix: String,
    /// Came with the system, rather than from the person.
    system: bool,
}

/// Lets an extension see what the person types.
const SEARCHES: &str = "add-search-provider";
/// The window with what the shell says of extensions, their logs and their settings.
const WINDOW: &str = "org.tuna.Extensions.desktop";

/// Looks for the extensions there are.
pub fn enter(t: &mut Tuna) {
    let own = glib::user_data_dir();
    t.bus.background(
        move || extensions(&glib::system_data_dirs(), &own),
        |t, all, _| t.tuna.extensions = all,
    );
}

fn extensions(system: &[PathBuf], own: &Path) -> Vec<Extension> {
    let mut all: Vec<Extension> = Vec::new();
    let system = system.iter().map(|d| (d.as_path(), true));
    for (dir, system) in system.chain([(own, false)]) {
        let files = std::fs::read_dir(dir.join("tuna/extensions"));
        for file in files.into_iter().flatten().flatten() {
            let path = file.path();
            // Anything else there, such as a pipe, isn't a manifest and might never end.
            let plain = path.extension().is_some_and(|e| e == "toml") && path.is_file();
            let text = if plain {
                std::fs::read_to_string(&path).ok()
            } else {
                None
            };
            if let Some(found) = text.and_then(|t| manifest(&t, system))
                // The system's copy wins, as in the shell.
                && !all.iter().any(|e| e.id == found.id)
            {
                all.push(found);
            }
        }
    }
    all.sort_by_key(|e| e.name.to_lowercase());
    all
}

fn manifest(text: &str, system: bool) -> Option<Extension> {
    let all: toml::Table = text.parse().ok()?;
    let get = |key: &str| {
        all.get(key)
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_owned()
    };
    let capabilities = all.get("capabilities").and_then(|c| c.as_array());
    let capabilities = capabilities
        .into_iter()
        .flatten()
        .filter_map(|c| Some(c.as_str()?.to_owned()));
    let found = Extension {
        id: get("id"),
        name: get("name"),
        description: get("description"),
        capabilities: capabilities.collect(),
        prefix: get("search-prefix"),
        system,
    };
    (!found.id.is_empty() && !found.name.is_empty()).then_some(found)
}

/// What a capability allows, in words.
fn capability(id: &str) -> (&str, &str) {
    match id {
        "add-indicator" => ("Icon in the Top Bar", ""),
        "add-panel-menu" => ("Menu in the Top Bar", ""),
        "add-quick-settings-toggle" => ("Button in Quick Settings", ""),
        "send-notification" => ("Notifications", ""),
        "set-clipboard" => ("Copy to the Clipboard", "Only what you choose in its menu"),
        "supersede-tray-items" => ("Replace Tray Icons", "Hides the icons it stands in for"),
        "decorate-shell" => ("Mark Parts of the Shell", ""),
        "read-system-status" => (
            "See the System’s Status",
            "Whether a restart is due, and since when it runs",
        ),
        SEARCHES => ("Answer Searches", ""),
        tuna_overlay::SETTINGS => ("Change Settings", "Adds pages and options to this app"),
        tuna_overlay::SETUP => (
            "Change Initial Setup",
            "Adds pages and options to what a new user sees",
        ),
        other => (other, ""),
    }
}

fn sees_searches(e: &Extension) -> String {
    format!("Sees what you type in search after “{}”", e.prefix)
}

fn turn(t: &mut Tuna, ev: &mut Event<'_>, extension: &str, on: bool) {
    let mut all = t.settings.strings(extensions::ENABLED);
    all.retain(|e| e != extension);
    if on {
        all.push(extension.to_owned());
    }
    t.set(ev, |s| s.set_strings(extensions::ENABLED, &all));
}

/// The question before an extension that sees what is typed is turned on.
pub fn question(t: &Tuna) -> Option<AlertDialog<Tuna>> {
    let which = t.tuna.turning_on.as_deref()?;
    let e = t.tuna.extensions.iter().find(|e| e.id == which)?;
    let body = format!(
        "This extension has a sensitive permission:\n{}",
        sees_searches(e)
    );
    let which = e.id.clone();
    Some(
        AlertDialog::new(format!("Turn On {}?", e.name), body)
            .response("cancel", "Cancel", ResponseStyle::Default)
            .response("enable", "Turn On", ResponseStyle::Suggested)
            .on_response(move |t: &mut Tuna, answer, ev| {
                t.tuna.turning_on = None;
                if answer == "enable" {
                    turn(t, ev, &which, true);
                }
            }),
    )
}

pub fn extensions_page(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let s = &t.settings;
    if !s.has(extensions::ENABLED) {
        let status = StatusPage::new("application-x-addon-symbolic", "No Extensions");
        return Page::status(
            "Extensions",
            status.description("Extensions are part of Tuna Desktop, which isn’t installed."),
        );
    }
    let writable = s.is_writable(extensions::ENABLED);
    let enabled = s.strings(extensions::ENABLED);
    let revoked = revoked(s);
    let own_off = s.bool(extensions::DISABLE_USER);
    let rows = t.tuna.extensions.iter().map(|e| {
        let on = enabled.contains(&e.id);
        let taken = revoked.get(&e.id).cloned().unwrap_or_default();
        let which = e.id.clone();
        let asks =
            e.capabilities.iter().any(|c| c == SEARCHES) && !taken.iter().any(|c| c == SEARCHES);
        let row = ExpanderRow::new(format!("extension-{}", e.id), e.name.clone())
            .subtitle(if e.system {
                e.description.clone()
            } else {
                format!("{} · Added by you", e.description)
            })
            .enabled(writable && (e.system || !own_off))
            .enable_switch(on, move |t: &mut Tuna, on, ev| {
                if on && asks {
                    t.tuna.turning_on = Some(which.clone());
                } else {
                    turn(t, ev, &which, on);
                }
            });
        e.capabilities.iter().fold(row, |row, what| {
            let (title, about) = capability(what);
            let about = match what.as_str() {
                SEARCHES => sees_searches(e),
                _ => about.to_owned(),
            };
            let (which, what) = (e.id.clone(), what.clone());
            row.row(
                SwitchRow::new(format!("may-{which}-{what}"), title)
                    .subtitle(about)
                    .active(!taken.contains(&what))
                    .enabled(s.is_writable(extensions::REVOKED))
                    .on_toggle(move |t: &mut Tuna, on, ev| {
                        t.set(ev, |s| {
                            let mut all = revoke(s, &which, &what, !on);
                            all.retain(|_, taken| !taken.is_empty());
                            s.set_variant(extensions::REVOKED, &all.to_variant())
                        });
                    }),
            )
        })
    });
    let none = if t.tuna.extensions.is_empty() {
        "No extensions are installed."
    } else {
        ""
    };
    let window = gio::DesktopAppInfo::new(WINDOW).map(|_| {
        ActionRow::new("extensions-window", "Extensions Window")
            .subtitle("Whether they run, their logs and their own settings")
            .on_activated(|_: &mut Tuna, ev| {
                let info = gio::DesktopAppInfo::new(WINDOW);
                let none = None::<&gio::AppLaunchContext>;
                if !info.is_some_and(|i| i.launch(&[], none).is_ok()) {
                    ev.toast("Couldn’t open the Extensions window");
                }
            })
    });
    page.group(PreferencesGroup::new().description(none).rows(rows))
        .group(PreferencesGroup::new().rows(window))
        .group(
            PreferencesGroup::new().row(
                SwitchRow::new(id(extensions::DISABLE_USER), "Extensions Added by You")
                    .subtitle("Otherwise only those that came with the system can run")
                    .bind_inverted(s, extensions::DISABLE_USER),
            ),
        )
}

fn revoked(s: &Settings) -> BTreeMap<String, Vec<String>> {
    s.variant(extensions::REVOKED)
        .and_then(|v| v.get())
        .unwrap_or_default()
}

fn revoke(s: &Settings, extension: &str, what: &str, taken: bool) -> BTreeMap<String, Vec<String>> {
    let mut all = revoked(s);
    let list = all.entry(extension.to_owned()).or_default();
    list.retain(|c| c != what);
    if taken {
        list.push(what.to_owned());
    }
    all
}

/// Offers the apps that aren't in `used`.
fn pick_app(
    t: &mut Tuna,
    title: &str,
    used: &[String],
    then: impl Fn(&mut Tuna, String, &mut Event<'_>) + 'static,
) {
    let all = t
        .app_names()
        .filter(|(id, _)| !used.iter().any(|u| u == id));
    let items = all.map(|(id, name)| Item::new(id, name)).collect();
    t.picker = Some(Picker::new(title, items, "", then));
}

/// A setting that lists apps.
pub fn app_list(t: &Tuna, key: Key, title: &str, about: &str) -> PreferencesGroup<Tuna> {
    if !t.settings.has(key) {
        return PreferencesGroup::new();
    }
    let writable = t.settings.is_writable(key);
    let rows = t.settings.strings(key).into_iter().map(|app| {
        let name = t.app_name(&app);
        let remove = Button::icon(
            format!("{}-remove-{app}", id(key)),
            "edit-delete-symbolic",
            "Remove",
        )
        .style(ButtonStyle::Flat)
        .enabled(writable)
        .on_press(move |t: &mut Tuna, ev| {
            let mut all = t.settings.strings(key);
            all.retain(|a| *a != app);
            t.set(ev, |s| s.set_strings(key, &all));
        });
        ActionRow::new(format!("{}-{name}", id(key)), name).button(remove)
    });
    group(title).description(about).rows(rows).row(
        ButtonRow::new(format!("{}-add", id(key)), "Add App…")
            .enabled(writable)
            .on_activated(move |t: &mut Tuna, _| {
                let used = t.settings.strings(key);
                pick_app(t, "Add App", &used, move |t, app, ev| {
                    let mut all = t.settings.strings(key);
                    all.push(app);
                    t.set(ev, |s| s.set_strings(key, &all));
                });
            }),
    )
}

/// Which apps may see and use other apps' windows, or what was copied.
pub fn app_access(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let s = &t.settings;
    let part = |title: &str, about: &str, allowed: Key, denied: Key| {
        let (yes, no) = (s.strings(allowed), s.strings(denied));
        let mut apps: Vec<_> = yes.iter().chain(&no).cloned().collect();
        apps.sort();
        apps.dedup();
        let none = apps.is_empty();
        let rows = apps.into_iter().map(|app| {
            // Denied wins, as nothing should be allowed by mistake.
            let now = if no.contains(&app) { "no" } else { "yes" };
            let choices = [
                ("yes", "Allowed"),
                ("no", "Not Allowed"),
                ("ask", "Ask Again"),
            ];
            ComboRow::new(format!("{}-{app}", id(allowed)), t.app_name(&app), choices)
                .selected(now)
                .enabled(s.is_writable(allowed) && s.is_writable(denied))
                .on_select(move |t: &mut Tuna, answer, ev| {
                    for (key, chosen) in [(denied, "no"), (allowed, "yes")] {
                        let mut all = t.settings.strings(key);
                        all.retain(|a| *a != app);
                        if answer == chosen {
                            all.push(app.clone());
                        }
                        t.set(ev, |s| s.set_strings(key, &all));
                    }
                })
        });
        let about = if none {
            format!("{about} No app has asked.")
        } else {
            about.to_owned()
        };
        group(title).description(about).rows(rows)
    };
    page.group(part(
        "Windows",
        "Apps that may see the titles of windows, and focus or close them.",
        launcher::WINDOWS_YES,
        launcher::WINDOWS_NO,
    ))
    .group(part(
        "Clipboard History",
        "Apps that may read and use what you copied.",
        launcher::CLIPBOARD_YES,
        launcher::CLIPBOARD_NO,
    ))
    .group(app_list(
        t,
        launcher::APPS,
        "Launchers",
        "Apps whose windows float in the middle of the screen, above others, like a launcher.",
    ))
}

pub fn blur_popups(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let row = |key, title| switch(t, key, title);
    page.group(
        PreferencesGroup::new()
            .row(row(blur_popup::MENUS, "Menus"))
            .row(row(blur_popup::CALENDAR, "Calendar"))
            .row(row(blur_popup::NOTIFICATIONS, "Notifications"))
            .row(row(blur_popup::OSDS, "Volume and Brightness"))
            .row(row(blur_popup::SWITCHERS, "App Switcher"))
            .row(row(blur_popup::DIALOGS, "Dialogs"))
            .row(row(blur_popup::BEHIND_DIALOGS, "Screen Behind Dialogs"))
            .row(row(blur_popup::CANDIDATES, "Input Method Suggestions"))
            .row(row(blur_popup::KEYBOARD, "On-Screen Keyboard"))
            .row(row(blur_popup::SCREENSHOT, "Screenshot Panel")),
    )
}

pub fn blur_apps(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let all = t.settings.bool(blur_app::ALL);
    let page = page.group(
        PreferencesGroup::new()
            .row(
                switch(t, blur_app::ENABLED, "Blur Behind Apps")
                    .subtitle("Seen through windows that are see-through"),
            )
            .row(switch(t, blur_app::ALL, "Every App").visible(t.settings.bool(blur_app::ENABLED))),
    );
    page.group(if all {
        app_list(t, blur_app::NEVER, "Never Blurred", "")
    } else {
        app_list(t, blur_app::ONLY, "Blurred", "")
    })
}

/// Lists of numbers people write, such as "15, 30, 60".
fn numbers(text: &str) -> Option<Vec<f64>> {
    let words = text.split([',', ';', ' ', '%']).filter(|w| !w.is_empty());
    let all: Vec<f64> = words
        .map(|w| w.parse().ok().filter(|n: &f64| n.is_finite()))
        .collect::<Option<_>>()?;
    (!all.is_empty()).then_some(all)
}

fn written(all: impl IntoIterator<Item = f64>) -> String {
    let one = |n: f64| ((n * 10.0).round() / 10.0).to_string();
    all.into_iter().map(one).collect::<Vec<_>>().join(", ")
}

/// The widths a shortcut goes through, as percentages.
pub fn widths(t: &Tuna) -> EntryRow<Tuna> {
    let key = strip::WIDTHS;
    let now: Vec<f64> = t
        .settings
        .variant(key)
        .and_then(|v| v.get())
        .unwrap_or_default();
    EntryRow::new(id(key), "Widths to Switch Between (Percent of the Screen)")
        .text(written(now.iter().map(|n| n * 100.0)))
        .visible(t.settings.has(key))
        .enabled(t.settings.is_writable(key))
        .on_apply(move |t: &mut Tuna, text, ev| match numbers(&text) {
            Some(all) if all.iter().all(|n| (1.0..=100.0).contains(n)) => {
                let all: Vec<f64> = all.iter().map(|n| n / 100.0).collect();
                t.set(ev, |s| s.set_variant(key, &all.to_variant()));
            }
            _ => ev.toast("Write percentages like 33, 50, 67"),
        })
}

/// How long Caffeine can be turned on for, in minutes.
pub fn caffeine_times(t: &Tuna) -> EntryRow<Tuna> {
    let key = caffeine::TIMES;
    let now: Vec<i32> = t
        .settings
        .variant(key)
        .and_then(|v| v.get())
        .unwrap_or_default();
    EntryRow::new(id(key), "Caffeine Timers (Minutes)")
        .text(written(now.iter().map(|n| f64::from(*n) / 60.0)))
        .visible(t.settings.has(key))
        .enabled(t.settings.is_writable(key))
        .on_apply(move |t: &mut Tuna, text, ev| match numbers(&text) {
            Some(all) if all.iter().all(|n| (1.0..=10080.0).contains(n)) => {
                let all: Vec<i32> = all.iter().map(|n| (n * 60.0).round() as i32).collect();
                t.set(ev, |s| s.set_variant(key, &all.to_variant()));
            }
            _ => ev.toast("Write minutes like 15, 30, 60"),
        })
}

/// Two colours, and maybe an angle: what Tuna draws a ring's gradient from.
fn is_gradient(text: &str) -> bool {
    let words: Vec<_> = text.split_whitespace().collect();
    let color = |w: &str| {
        let digits = w.strip_prefix('#').unwrap_or("");
        matches!(digits.len(), 3 | 4 | 6 | 8) && digits.chars().all(|c| c.is_ascii_hexdigit())
    };
    match words[..] {
        [a, b] => color(a) && color(b),
        [a, b, angle] => color(a) && color(b) && angle.parse::<i32>().is_ok(),
        _ => false,
    }
}

pub fn gradient(t: &Tuna, key: Key, title: &str) -> EntryRow<Tuna> {
    EntryRow::new(id(key), title)
        .bind(&t.settings, key)
        .on_apply(move |t: &mut Tuna, text, ev| {
            let text = text.trim();
            if text.is_empty() || is_gradient(text) {
                t.set(ev, |s| s.set_string(key, text));
            } else {
                ev.toast("Write two colors and an angle, like #7fc8ff #c061cb 45");
            }
        })
}

pub fn animations(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let row = |key, title: &str, default: Option<&str>| {
        let now = t.settings.string(key);
        let mut all: Vec<_> = default
            .map(|d| Choice::new("default", d))
            .into_iter()
            .collect();
        all.extend(
            [("off", "Off"), ("easing", "Smooth"), ("spring", "Springy")]
                .map(|(i, l)| Choice::new(i, l)),
        );
        // With numbers of its own, written elsewhere.
        if now.contains(' ') {
            all.push(Choice::new(now.clone(), format!("Custom: {now}")));
        }
        ComboRow::new(id(key), title, all).bind(&t.settings, key)
    };
    page.group(
        group("Movement")
            .row(row(strip::SWITCH_ANIMATION, "Switching Workspaces", None))
            .row(row(strip::VIEW_ANIMATION, "Scrolling", None))
            .row(row(strip::MOVE_ANIMATION, "Moving Windows", None))
            .row(row(strip::RESIZE_ANIMATION, "Resizing Windows", None)),
    )
    .group(
        group("Windows")
            .row(row(strip::OPEN_ANIMATION, "Opening", Some("Like GNOME")))
            .row(row(strip::CLOSE_ANIMATION, "Closing", Some("Like GNOME"))),
    )
}

type Rule = HashMap<String, Variant>;
const WIDTH: &str = "default-column-width";

fn rules(s: &Settings) -> Vec<Rule> {
    s.variant(strip::RULES)
        .and_then(|v| v.get())
        .unwrap_or_default()
}

fn change_rules(t: &mut Tuna, ev: &mut Event<'_>, f: impl FnOnce(&mut Vec<Rule>)) {
    let mut all = rules(&t.settings);
    f(&mut all);
    t.set(ev, |s| s.set_variant(strip::RULES, &all.to_variant()));
}

pub fn window_rules(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let writable = t.settings.is_writable(strip::RULES);
    let all = rules(&t.settings);
    let text = |rule: &Rule, key: &str| rule.get(key).and_then(|v| v.get::<String>());
    let page = page.group(
        PreferencesGroup::new()
            .description("How wide the windows of an app open in the scrolling layout.")
            .row(
                ButtonRow::new("rule-add", "Add App…")
                    .enabled(writable)
                    .on_activated(|t: &mut Tuna, _| {
                        pick_app(t, "Add App", &[], |t, app, ev| {
                            let width = t.settings.number(strip::DEFAULT_WIDTH);
                            change_rules(t, ev, |all| {
                                let rule = [
                                    ("app-id".to_owned(), app.to_variant()),
                                    (WIDTH.to_owned(), width.to_variant()),
                                ];
                                all.push(rule.into());
                            });
                        });
                    }),
            ),
    );
    all.iter().enumerate().fold(page, |page, (i, rule)| {
        let app = text(rule, "app-id").map(|a| t.app_name(&a));
        let title = text(rule, "title").map(|t| format!("“{t}”"));
        let name: Vec<_> = app.into_iter().chain(title).collect();
        let width = rule.get(WIDTH).and_then(|v| v.get::<f64>());
        let width = SliderRow::new(format!("rule-width-{i}"), "Width", 0.1, 1.0)
            .value(width.unwrap_or(0.5))
            .ends("Narrow", "Full Width")
            .enabled(writable)
            .on_change(move |t: &mut Tuna, width, ev| {
                change_rules(t, ev, |all| {
                    if let Some(rule) = all.get_mut(i) {
                        rule.insert(WIDTH.into(), width.to_variant());
                    }
                });
            });
        let remove = Button::icon(format!("rule-remove-{i}"), "edit-delete-symbolic", "Remove")
            .style(ButtonStyle::Flat)
            .enabled(writable)
            .on_press(move |t: &mut Tuna, ev| {
                change_rules(t, ev, |all| {
                    if i < all.len() {
                        all.remove(i);
                    }
                });
            });
        page.group(group(&name.join(" ")).suffix(remove).row(width))
    })
}

/// Agents with a window of their own, by their `default-agent` value.
const AGENT_APPS: [(&str, &str); 6] = [
    ("", "None"),
    ("agents", "Agents"),
    ("claude-desktop", "Claude"),
    ("codex-desktop", "ChatGPT (Codex)"),
    ("antigravity", "Antigravity"),
    ("opencode-desktop", "OpenCode Desktop"),
];

/// Agents that run in a terminal. They aren't offered, but one that is already set is named.
const TERMINAL_AGENTS: [(&str, &str); 10] = [
    ("omp", "Oh My Pi (Terminal)"),
    ("claude", "Claude Code (Terminal)"),
    ("codex", "Codex (Terminal)"),
    ("gemini", "Gemini CLI (Terminal)"),
    ("opencode", "OpenCode (Terminal)"),
    ("copilot", "GitHub Copilot CLI (Terminal)"),
    ("agy", "Antigravity CLI (Terminal)"),
    ("crush", "Crush (Terminal)"),
    ("grok", "Grok (Terminal)"),
    ("pi", "Pi (Terminal)"),
];

fn agents(now: &str) -> impl Iterator<Item = (&'static str, &'static str)> {
    let set = TERMINAL_AGENTS
        .into_iter()
        .filter(move |(id, _)| *id == now);
    AGENT_APPS.into_iter().chain(set)
}

/// The coding agent the desktop opens.
pub fn agent(t: &Tuna) -> ComboRow<Tuna> {
    let key = tuna_shell::AGENT;
    let all: Vec<_> = agents(&t.settings.string(key)).collect();
    ComboRow::new(id(key), "Coding Agent", all).bind(&t.settings, key)
}

/// The app that shows Flatpak apps' pages.
pub fn store(t: &Tuna) -> NavigationRow<Tuna> {
    let key = app_menu::STORE;
    let now = t.settings.string(key);
    let shown = if now.is_empty() {
        "Automatic".to_owned()
    } else {
        t.app_name(&now)
    };
    NavigationRow::new(id(key), "App Store")
        .subtitle("Shows the details of Flatpak apps")
        .value(shown)
        .visible(t.settings.has(key))
        .enabled(t.settings.is_writable(key))
        .on_activated(move |t: &mut Tuna, _| {
            let now = t.settings.string(key);
            let mut items = vec![Item::new("", "Automatic")];
            items.extend(t.app_names().map(|(id, name)| Item::new(id, name)));
            t.picker = Some(Picker::new("App Store", items, now, move |t, app, ev| {
                t.set(ev, |s| s.set_string(key, &app));
            }));
        })
}

/// Writing by speaking.
pub fn dictation_group(t: &Tuna) -> PreferencesGroup<Tuna> {
    let s = &t.settings;
    let endpoint = s.string(dictation::SERVER);
    let remote = !is_local(&endpoint);
    if !s.has(dictation::SERVER) {
        return PreferencesGroup::new();
    }
    let about = if remote && !s.bool(dictation::REMOTE) {
        "This server isn’t on this computer, so it is not used until that is allowed."
    } else {
        "What you say is written down by a server you choose."
    };
    group("Dictation")
        .description(about)
        .row(EntryRow::new(id(dictation::SERVER), "Server").bind(s, dictation::SERVER))
        .row(EntryRow::new(id(dictation::MODEL), "Model").bind(s, dictation::MODEL))
        .row(
            switch(t, dictation::REMOTE, "Allow Other Computers")
                .subtitle("Your voice may then leave this computer"),
        )
}

fn is_local(url: &str) -> bool {
    let rest = url.split_once("://").map_or("", |u| u.1);
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    // What comes before an "@" is a name, not the server.
    let host = host.rsplit('@').next().unwrap_or_default();
    let host = match host.strip_prefix('[') {
        Some(six) => six.split(']').next().unwrap_or_default(),
        None => host.split(':').next().unwrap_or_default(),
    };
    let loopback = host
        .parse::<std::net::IpAddr>()
        .is_ok_and(|a| a.is_loopback());
    host.eq_ignore_ascii_case("localhost") || loopback
}

/// More about when the dock shows, in Dock Behavior.
pub fn dock_details(t: &Tuna) -> [PreferencesGroup<Tuna>; 2] {
    let s = &t.settings;
    let hides = !s.bool(dock::FIXED);
    let delay = |key, title: &str| {
        SpinRow::new(id(key), title, 0.0, 5.0)
            .step(0.05, 2)
            .bind(s, key)
            .subtitle("Seconds")
            .visible(hides && s.has(key))
    };
    let monitor = dock::MONITOR;
    let now = s.string(monitor);
    let mut screens = vec![Choice::new("primary", "Primary Screen")];
    let known = crate::displays::screens(&t.bus);
    screens.extend(
        known
            .iter()
            .map(|(spec, name)| Choice::new(spec[3].clone(), name.clone())),
    );
    if now != "primary" && !now.is_empty() && !known.iter().any(|k| k.0[3] == now) {
        screens.push(Choice::new(now.clone(), format!("{now} (Not Connected)")));
    }
    [
        group("Timing")
            .row(delay(dock::SHOW_DELAY, "Wait Before Showing"))
            .row(delay(dock::HIDE_DELAY, "Wait Before Hiding"))
            .row(
                slider(
                    t,
                    dock::PUSH,
                    "How Hard to Push",
                    (0.0, 500.0),
                    ("Lightly", "Hard"),
                )
                .visible(hides && s.bool(dock::PRESSURE) && s.has(dock::PUSH)),
            ),
        group("Place")
            .row(
                ComboRow::new(id(monitor), "Screen", screens)
                    .bind(s, monitor)
                    .visible(s.has(monitor) && !s.bool(dock::ALL_MONITORS)),
            )
            .row(slider(
                t,
                dock::LENGTH,
                "Longest Length",
                (0.1, 1.0),
                ("Short", "Whole Edge"),
            )),
    ]
}

/// The pages of the scrolling layout.
pub fn scrolling_pages(t: &Tuna) -> PreferencesGroup<Tuna> {
    let rules = rules(&t.settings).len();
    PreferencesGroup::new()
        .row(
            open("window-rules")
                .subtitle("How wide the windows of an app open")
                .value(if rules > 0 {
                    rules.to_string()
                } else {
                    String::new()
                })
                .visible(t.settings.has(strip::RULES)),
        )
        .row(
            open("animations")
                .subtitle("How windows move")
                .visible(t.settings.has(strip::OPEN_ANIMATION)),
        )
}

#[cfg(test)]
pub fn sample(t: &mut Tuna) {
    let text = "id = \"org.example.Clock\"\nname = \"Clock\"\ncapabilities = [\"add-indicator\", \"send-notification\"]";
    let search = "id = \"org.example.Notes\"\nname = \"Notes\"\ncapabilities = [\"add-search-provider\"]\nsearch-prefix = \"nt \"";
    let all = [text, search].into_iter();
    t.tuna.extensions = all.filter_map(|text| manifest(text, true)).collect();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agents_in_a_terminal_are_only_named_when_already_set() {
        assert!(agents("").eq(AGENT_APPS) && agents("agents").eq(AGENT_APPS));
        let set: Vec<_> = agents("claude").skip(AGENT_APPS.len()).collect();
        assert_eq!(set, [("claude", "Claude Code (Terminal)")]);
    }

    #[test]
    fn lists_of_numbers() {
        assert_eq!(numbers("33.3, 50 67%"), Some(vec![33.3, 50.0, 67.0]));
        assert_eq!(numbers("a"), None);
        assert_eq!(numbers(" "), None);
        assert_eq!(written([1.0 / 3.0 * 100.0, 50.0]), "33.3, 50");
    }

    #[test]
    fn gradients_and_servers() {
        assert!(is_gradient("#fff #000") && is_gradient("#7fc8ff #c061cb 45"));
        assert!(!is_gradient("#fff") && !is_gradient("red blue"));
        assert!(is_local("http://127.0.0.1:8000/v1") && is_local("http://[::1]:80"));
        assert!(!is_local("http://localhost@example.com/"));
        assert!(!is_local("http://127.0.0.1.example.com/") && !is_local("https://example.com"));
    }

    #[test]
    fn manifests() {
        let e = manifest("id = \"a.b\"\nname = \"B\"\n[settings]\nx = 1\n", false).expect("valid");
        assert_eq!((e.id.as_str(), e.system), ("a.b", false));
        assert_eq!(manifest("name = \"B\"", true), None);
    }
}
