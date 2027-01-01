//! What Tuna Desktop's extensions add to and change in Tuna Settings and Tuna Setup.
//!
//! An extension says it in its manifest ([`overlay`]), and the apps draw it with their own
//! widgets. Nothing of an extension runs in them. What counts is the same as in Tuna Desktop's
//! shell: the extension is on, the person hasn't taken the permission away, and a manifest in a
//! folder that isn't root's is the person's own, which may add to Settings and no more.

mod find;
pub mod overlay;

use std::cell::RefCell;
use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;

use adw::prelude::*;

pub use find::{Dir, dirs, load, parse};
pub use overlay::{
    Group, Overlay, Row, SettingsChange, SettingsPage, SetupChange, SetupPage, When,
};

const ENABLED: Key = Key::new("org.tuna.shell.extensions", "enabled-extensions");
const REVOKED: Key = Key::new("org.tuna.shell.extensions", "revoked-capabilities");
const DISABLE_USER: Key = Key::new("org.tuna.shell.extensions", "disable-user-extensions");

/// What lets an extension into Settings.
pub const SETTINGS: &str = "extend-settings";
/// What lets an extension into Setup.
pub const SETUP: &str = "extend-setup";

/// An extension with something for Settings or Setup.
#[derive(Clone, Debug, PartialEq)]
pub struct Extension {
    pub id: String,
    pub name: String,
    /// Came with the system, rather than from the person.
    pub system: bool,
    /// Given on the command line to be tried, so it is on whatever the settings say.
    pub tried: bool,
    capabilities: Vec<String>,
    /// The schema of the rows that name none.
    schema: Option<String>,
    pub overlay: Overlay,
}

impl Extension {
    /// Whether it is on and may use `capability`.
    pub fn may(&self, settings: &Settings, capability: &str) -> bool {
        if !self.capabilities.iter().any(|c| c == capability) {
            return false;
        }
        if self.tried {
            return true;
        }
        let revoked: BTreeMap<String, Vec<String>> = settings
            .variant(REVOKED)
            .and_then(|v| v.get())
            .unwrap_or_default();
        settings.strings(ENABLED).contains(&self.id)
            && (self.system || !settings.bool(DISABLE_USER))
            && !revoked
                .get(&self.id)
                .is_some_and(|taken| taken.iter().any(|c| c == capability))
    }

    /// The setting a row is about.
    pub fn key(&self, row: &Row) -> Option<Key> {
        Some(Key {
            schema: kept(row.schema.as_ref().or(self.schema.as_ref())?),
            path: row.path.as_deref().map(kept),
            name: kept(row.key.as_ref()?),
        })
    }

    /// The schemas of everything it shows, to follow.
    pub fn schemas(&self) -> impl Iterator<Item = (&'static str, Option<&'static str>)> {
        let o = &self.overlay;
        let groups = (o.settings_pages.iter().flat_map(|p| &p.groups))
            .chain(o.settings_changes.iter().flat_map(|c| &c.groups))
            .chain(o.setup_pages.iter().flat_map(|p| &p.groups))
            .chain(o.setup_changes.iter().flat_map(|c| &c.groups));
        let rows = groups.flat_map(|g| &g.rows);
        let rows = rows.chain(o.settings_changes.iter().flat_map(|c| &c.rows));
        rows.filter_map(|r| self.key(r)).map(|k| (k.schema, k.path))
    }
}

/// How a row shows its setting.
#[derive(Clone, Debug, PartialEq)]
pub enum Control {
    Switch,
    /// Values and what they are called. A number's are as `f64` writes them.
    Combo {
        choices: Vec<(String, String)>,
        number: bool,
    },
    Number {
        min: f64,
        max: f64,
        step: f64,
        digits: usize,
        slider: bool,
    },
    Entry,
}

/// What fits the type of `key` and, as far as that allows, what `row` asks for. None when the
/// key isn't installed or has a type that no row shows.
pub fn control(settings: &Settings, key: Key, row: &Row) -> Option<Control> {
    use overlay::Widget;
    let named = |values: Vec<String>| {
        let name = |v: &String| row.choices.iter().find(|c| c.value == *v);
        let named = values.iter().map(|v| {
            let label = name(v).map_or_else(|| in_words(v), |c| c.label.clone());
            (v.clone(), label)
        });
        // With names for some, the others aren't offered.
        let some = row.choices.is_empty();
        let all: Vec<_> = named.collect();
        let kept = all.into_iter().filter(|(v, _)| some || name(v).is_some());
        kept.collect::<Vec<_>>()
    };
    let kind = settings.kind(key);
    Some(match kind.as_str() {
        "b" => Control::Switch,
        "s" => {
            let allowed = settings.choices(key);
            let choices = if allowed.is_empty() {
                let own = row.choices.iter();
                own.map(|c| (c.value.clone(), c.label.clone())).collect()
            } else {
                named(allowed)
            };
            if choices.is_empty() || row.widget == Some(Widget::Entry) {
                Control::Entry
            } else {
                Control::Combo {
                    choices,
                    number: false,
                }
            }
        }
        "y" | "n" | "q" | "i" | "u" | "x" | "t" | "d" => {
            let numbers = row.choices.iter().filter_map(|c| {
                let value: f64 = c.value.trim().parse().ok()?;
                Some((value.to_string(), c.label.clone()))
            });
            let choices: Vec<_> = numbers.collect();
            if !choices.is_empty() {
                return Some(Control::Combo {
                    choices,
                    number: true,
                });
            }
            let most = f64::from(i32::MAX);
            let fits = match kind.as_str() {
                "y" => (0.0, 255.0),
                "n" => (f64::from(i16::MIN), f64::from(i16::MAX)),
                "q" => (0.0, f64::from(u16::MAX)),
                "u" | "t" => (0.0, most),
                _ => (-most, most),
            };
            let range = settings.range(key);
            let bounded = range.is_some() || (row.min.is_some() && row.max.is_some());
            let (low, high) = range.unwrap_or(fits);
            let min = row.min.map_or(low, |m| m.clamp(low, high));
            let max = row.max.map_or(high, |m| m.clamp(low, high)).max(min);
            let whole = kind != "d";
            let step = row.step.unwrap_or(if whole { 1.0 } else { 0.05 });
            Control::Number {
                min,
                max,
                step: if whole { step.round().max(1.0) } else { step },
                digits: if whole { 0 } else { 2 },
                slider: bounded && row.widget == Some(Widget::Slider),
            }
        }
        _ => return None,
    })
}

/// `only-active` as "Only active".
fn in_words(value: &str) -> String {
    let words = value.replace(['-', '_'], " ");
    let mut letters = words.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => words,
    }
}

/// Starts a program of an extension's row, as the person and without a shell.
pub fn run(words: &[String]) -> Result<(), String> {
    let (program, arguments) = words.split_first().ok_or("nothing to run")?;
    let mut child = std::process::Command::new(program)
        .args(arguments)
        .stdin(std::process::Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    // Collected when it ends, so that it doesn't linger.
    std::thread::spawn(move || child.wait());
    Ok(())
}

/// The value of the option called `name`, as in `--try FILE`.
pub fn option(args: &[String], name: &str) -> Option<String> {
    args.iter().skip_while(|a| *a != name).nth(1).cloned()
}

/// Every extension there is, and the one to try, if any. What can't be read is said on stderr.
pub fn all(try_out: Option<&str>) -> Vec<Extension> {
    let (mut all, mut problems) = load(&dirs());
    if let Some(file) = try_out {
        match find::read(&PathBuf::from(file), true) {
            Ok(Some(tried)) => {
                all.retain(|e| e.id != tried.id);
                all.push(Extension {
                    tried: true,
                    ..tried
                });
            }
            Ok(None) => problems.push((file.into(), "has nothing for Settings or Setup".into())),
            Err(why) => problems.push((file.into(), why)),
        }
    }
    for (path, why) in problems {
        eprintln!("{}: {why}", path.display());
    }
    all
}

/// Where extensions keep their schemas, which aren't among the system's.
pub fn schema_dirs() -> Vec<PathBuf> {
    let own = std::env::var_os("TUNA_EXTENSION_SCHEMA_DIR").map(PathBuf::from);
    let system = PathBuf::from("/usr/share/tuna/extensions/schemas");
    own.into_iter().chain([system]).collect()
}

/// Keeps a text for good, once: keys and pages hold static ones.
pub fn kept(text: &str) -> &'static str {
    thread_local!(static TEXTS: RefCell<HashSet<&'static str>> = RefCell::default());
    TEXTS.with_borrow_mut(|texts| {
        texts.get(text).copied().unwrap_or_else(|| {
            let text: &'static str = text.to_owned().leak();
            texts.insert(text);
            text
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const DARK: &str = "schema = \"org.gnome.desktop.interface\"\nkey = \"color-scheme\"\n";

    fn row(text: &str) -> Row {
        toml::from_str(&format!("title = \"R\"\n{text}")).unwrap()
    }

    #[test]
    fn controls_follow_the_type_of_the_key() {
        let s = Settings::memory();
        let interface = |name| Key::new("org.gnome.desktop.interface", name);
        if !s.has(interface("color-scheme")) {
            return println!("not checked: GNOME's schemas aren't installed");
        }
        let of = |name, text: &str| control(&s, interface(name), &row(text));
        assert_eq!(of("enable-animations", ""), Some(Control::Switch));
        // A widget that doesn't fit is the one that does.
        assert_eq!(
            of("enable-animations", "widget = \"spin\""),
            Some(Control::Switch)
        );
        assert_eq!(of("font-name", ""), Some(Control::Entry));
        let Some(Control::Combo { choices, number }) = of("color-scheme", "") else {
            panic!("an enum is a list to choose from");
        };
        assert!(!number && choices.contains(&("prefer-dark".into(), "Prefer dark".into())));
        // Only the named ones, and of those only what the key can hold.
        let named = "choices = [{ value = \"prefer-dark\", label = \"Dark\" }, \
                     { value = \"no-such\", label = \"No\" }]";
        let Some(Control::Combo { choices, .. }) = of("color-scheme", named) else {
            panic!("still a list");
        };
        assert_eq!(choices, [("prefer-dark".to_owned(), "Dark".to_owned())]);
        // The schema's own range wins.
        let wide = "widget = \"slider\"\nmin = 0\nmax = 100";
        let Some(Control::Number {
            min, max, slider, ..
        }) = of("text-scaling-factor", wide)
        else {
            panic!("a number");
        };
        assert!(min >= 0.5 && max <= 3.0 && slider);
        assert_eq!(of("no-such-key", ""), None);
    }

    #[test]
    fn a_row_takes_the_schema_of_the_manifest() {
        let extension = Extension {
            id: "org.example.A".into(),
            name: "A".into(),
            system: true,
            tried: true,
            capabilities: vec![SETTINGS.into()],
            schema: Some("org.example.a".into()),
            overlay: Overlay::default(),
        };
        let key = extension.key(&row("key = \"b\"")).unwrap();
        assert_eq!((key.schema, key.name), ("org.example.a", "b"));
        let key = extension.key(&row(DARK)).unwrap();
        assert_eq!(key.schema, "org.gnome.desktop.interface");
        assert!(extension.key(&row("")).is_none());
        let s = Settings::memory();
        assert!(extension.may(&s, SETTINGS) && !extension.may(&s, SETUP));
    }
}
