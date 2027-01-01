//! Rows that show and change a GSettings key.
//!
//! ```no_run
//! # use adw::prelude::*;
//! # struct Prefs { settings: Settings }
//! # impl App for Prefs { fn view(&self, _: &ViewCx) -> Window<Self> {
//! const TAP: Key = Key::new("org.gnome.desktop.peripherals.touchpad", "tap-to-click");
//! let row = SwitchRow::new("tap", "Tap to Click").bind(&self.settings, TAP);
//! # Window::new(Page::new("").group(PreferencesGroup::new().row(row))) } }
//! ```
//!
//! A row whose schema or key isn't installed is hidden, and one an administrator has locked is
//! insensitive, so the same app runs on systems that lack some of what it configures.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::rc::Rc;

use gio::glib::{self, Variant, VariantTy, prelude::*};
use gio::prelude::*;

use crate::app::{App, Event, Handle};
use crate::controls::ToggleGroup;
use crate::rows::{ComboRow, EntryRow, ExpanderRow, SliderRow, SpinRow, SwitchRow};

/// Names one setting.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Key {
    /// The schema id.
    pub schema: &'static str,
    /// Where a relocatable schema is stored.
    pub path: Option<&'static str>,
    /// The key.
    pub name: &'static str,
}

impl Key {
    /// A key of a schema with a fixed path.
    pub const fn new(schema: &'static str, name: &'static str) -> Self {
        Self {
            schema,
            path: None,
            name,
        }
    }

    /// A key of a relocatable schema stored at `path`.
    pub const fn at(schema: &'static str, path: &'static str, name: &'static str) -> Self {
        Self {
            schema,
            path: Some(path),
            name,
        }
    }
}

type Opened = HashMap<(&'static str, Option<&'static str>), Option<gio::Settings>>;

struct Inner {
    /// Where else to look for a schema that isn't among the system's.
    dirs: Vec<PathBuf>,
    backend: Option<gio::SettingsBackend>,
    open: RefCell<Opened>,
}

/// Reads and writes GSettings. Clones share one connection.
#[derive(Clone)]
pub struct Settings(Rc<Inner>);

impl Settings {
    /// The user's settings.
    pub fn system() -> Self {
        Self(Rc::new(Inner {
            dirs: Vec::new(),
            backend: None,
            open: RefCell::default(),
        }))
    }

    /// Settings that start at their defaults and are never saved, for tests and screenshots.
    pub fn memory() -> Self {
        let backend = Some(gio::memory_settings_backend_new());
        Self(Rc::new(Inner {
            dirs: Vec::new(),
            backend,
            open: RefCell::default(),
        }))
    }

    /// Also finds schemas in `dirs`, which hold a `gschemas.compiled`. The system's win.
    pub fn with_schema_dirs(self, dirs: impl IntoIterator<Item = PathBuf>) -> Self {
        Self(Rc::new(Inner {
            dirs: dirs.into_iter().collect(),
            backend: self.0.backend.clone(),
            open: RefCell::default(),
        }))
    }

    fn open(&self, key: Key) -> Option<gio::Settings> {
        let mut open = self.0.open.borrow_mut();
        let settings = open.entry((key.schema, key.path)).or_insert_with(|| {
            let schema = lookup(key.schema, &self.0.dirs)?;
            // GIO aborts the process if a path is missing, or differs from a fixed one.
            match (schema.path(), key.path) {
                (None, None) => return None,
                (Some(fixed), Some(path)) if fixed != path => return None,
                _ => {}
            }
            Some(gio::Settings::new_full(
                &schema,
                self.0.backend.as_ref(),
                key.path,
            ))
        });
        let settings = settings.clone()?;
        settings
            .settings_schema()?
            .has_key(key.name)
            .then_some(settings)
    }

    /// Whether the key is installed.
    pub fn has(&self, key: Key) -> bool {
        self.open(key).is_some()
    }

    /// The keys of a schema with a fixed path, sorted. None when it isn't installed.
    pub fn keys(&self, schema: &'static str) -> Vec<Key> {
        thread_local! {
            static NAMES: RefCell<std::collections::HashSet<&'static str>> = RefCell::default();
        }
        let Some(found) = lookup(schema, &self.0.dirs) else {
            return Vec::new();
        };
        // Leaked once per name, so that `Key` stays `Copy`.
        let name = |n: glib::GString| {
            NAMES.with_borrow_mut(|names| {
                if let Some(n) = names.get(n.as_str()) {
                    return *n;
                }
                let n: &'static str = String::from(n).leak();
                names.insert(n);
                n
            })
        };
        let mut keys: Vec<_> = found.list_keys().into_iter().map(name).collect();
        keys.sort_unstable();
        keys.into_iter().map(|n| Key::new(schema, n)).collect()
    }

    /// Whether the user may change the key.
    pub fn is_writable(&self, key: Key) -> bool {
        self.open(key).is_some_and(|s| s.is_writable(key.name))
    }

    /// The value as it is, for types that have no function here.
    pub fn variant(&self, key: Key) -> Option<Variant> {
        self.value(key)
    }

    /// The value it has until somebody changes it.
    pub fn default_value(&self, key: Key) -> Option<Variant> {
        self.open(key)?.default_value(key.name)
    }

    /// Stores any value; false if the key is missing, locked, or can't hold it.
    pub fn set_variant(&self, key: Key, value: &Variant) -> bool {
        self.set(key, value)
    }

    fn value(&self, key: Key) -> Option<Variant> {
        Some(self.open(key)?.value(key.name))
    }

    /// Stores `value`; false if the key is missing, locked, or can't hold it.
    fn set(&self, key: Key, value: &Variant) -> bool {
        let Some(settings) = self.open(key) else {
            return false;
        };
        let Some(schema) = settings.settings_schema() else {
            return false;
        };
        let slot = schema.key(key.name);
        // GIO treats a value of the wrong type or range as a programming error and aborts.
        slot.value_type() == value.type_()
            && slot.range_check(value)
            && settings.set_value(key.name, value).is_ok()
    }

    /// A boolean key; false when it is missing.
    pub fn bool(&self, key: Key) -> bool {
        self.value(key).and_then(|v| v.get()).unwrap_or(false)
    }

    /// Stores a boolean.
    pub fn set_bool(&self, key: Key, value: bool) -> bool {
        self.set(key, &value.to_variant())
    }

    /// A string or enum key; empty when it is missing.
    pub fn string(&self, key: Key) -> String {
        self.value(key).and_then(|v| v.get()).unwrap_or_default()
    }

    /// Stores a string, or the nick of an enum.
    pub fn set_string(&self, key: Key, value: &str) -> bool {
        self.set(key, &value.to_variant())
    }

    /// A list of strings; empty when it is missing.
    pub fn strings(&self, key: Key) -> Vec<String> {
        self.value(key).and_then(|v| v.get()).unwrap_or_default()
    }

    /// Stores a list of strings.
    pub fn set_strings(&self, key: Key, value: &[String]) -> bool {
        self.set(key, &value.to_variant())
    }

    /// Pairs of strings; empty when it is missing.
    pub fn map(&self, key: Key) -> BTreeMap<String, String> {
        self.value(key).and_then(|v| v.get()).unwrap_or_default()
    }

    /// Stores pairs of strings.
    pub fn set_map(&self, key: Key, value: &BTreeMap<String, String>) -> bool {
        self.set(key, &value.to_variant())
    }

    /// A list of pairs of strings, in order; empty when it is missing.
    pub fn pairs(&self, key: Key) -> Vec<(String, String)> {
        self.value(key).and_then(|v| v.get()).unwrap_or_default()
    }

    /// Stores a list of pairs of strings.
    pub fn set_pairs(&self, key: Key, value: &[(String, String)]) -> bool {
        self.set(key, &value.to_variant())
    }

    /// The GVariant type of the key, e.g. `as`; empty when it is missing.
    pub fn kind(&self, key: Key) -> String {
        self.value(key)
            .map(|v| v.type_().as_str().to_owned())
            .unwrap_or_default()
    }

    /// A key of any number type; 0 when it is missing.
    pub fn number(&self, key: Key) -> f64 {
        self.value(key).and_then(|v| number(&v)).unwrap_or(0.0)
    }

    /// Stores a number as the key's own type.
    pub fn set_number(&self, key: Key, value: f64) -> bool {
        let Some(now) = self.value(key) else {
            return false;
        };
        // `as` saturates, and the range check in `set` has the last word.
        let whole = value.round();
        let value = match now.type_().as_str() {
            "y" => (whole as u8).to_variant(),
            "n" => (whole as i16).to_variant(),
            "q" => (whole as u16).to_variant(),
            "i" => (whole as i32).to_variant(),
            "u" => (whole as u32).to_variant(),
            "x" => (whole as i64).to_variant(),
            "t" => (whole as u64).to_variant(),
            "d" => value.to_variant(),
            _ => return false,
        };
        self.set(key, &value)
    }

    /// The smallest and largest number the schema allows, if it says.
    pub fn range(&self, key: Key) -> Option<(f64, f64)> {
        let (kind, detail) = self.schema_range(key)?;
        if kind != "range" {
            return None;
        }
        Some((
            number(&detail.child_value(0))?,
            number(&detail.child_value(1))?,
        ))
    }

    /// The values the schema allows, for an enum or a string with choices.
    pub fn choices(&self, key: Key) -> Vec<String> {
        match self.schema_range(key) {
            Some((kind, detail)) if kind == "enum" => detail.get().unwrap_or_default(),
            _ => Vec::new(),
        }
    }

    fn schema_range(&self, key: Key) -> Option<(String, Variant)> {
        let range = self.open(key)?.settings_schema()?.key(key.name).range();
        Some((
            range.child_value(0).get()?,
            range.child_value(1).as_variant()?,
        ))
    }

    /// The one-line summary in the schema.
    pub fn summary(&self, key: Key) -> Option<String> {
        self.open(key)?
            .settings_schema()?
            .key(key.name)
            .summary()
            .map(Into::into)
    }

    /// Whether the user has set the key.
    pub fn is_set(&self, key: Key) -> bool {
        self.open(key)
            .is_some_and(|s| s.user_value(key.name).is_some())
    }

    /// Goes back to the default.
    pub fn reset(&self, key: Key) {
        if let Some(settings) = self.open(key).filter(|s| s.is_writable(key.name)) {
            settings.reset(key.name);
        }
    }

    /// Redraws the app when another program changes any of the `schemas` (id and, for
    /// relocatable ones, path). Call it once, from [`crate::Application::run`]'s `init`.
    ///
    /// Works with dconf, which desktops use. Changes to the keyfile backend, which sandboxed
    /// apps may use, aren't heard yet.
    pub fn watch<A: App>(
        &self,
        handle: Handle<A>,
        schemas: impl IntoIterator<Item = (&'static str, Option<&'static str>)>,
    ) {
        if self.0.backend.is_some() {
            return;
        }
        let schemas: Vec<_> = schemas.into_iter().collect();
        let dirs = self.0.dirs.clone();
        // Rune's loop doesn't run GLib's, and sleeps while nothing happens, so changes are
        // heard on a thread that wakes it.
        let run = move || {
            let context = glib::MainContext::new();
            let _ = context.with_thread_default(|| {
                let watched: Vec<_> = schemas
                    .into_iter()
                    .filter_map(|(id, path)| {
                        let schema = lookup(id, &dirs)?;
                        if schema.path().is_none() && path.is_none() {
                            return None;
                        }
                        let none = None::<&gio::SettingsBackend>;
                        let settings = gio::Settings::new_full(&schema, none, path);
                        let handle = handle.clone();
                        settings.connect_changed(None, move |_, _| handle.update(|_, _| {}));
                        // GSettings only reports keys that were read after connecting.
                        for key in schema.list_keys() {
                            settings.value(&key);
                        }
                        Some(settings)
                    })
                    .collect();
                glib::MainLoop::new(Some(&context), false).run();
                drop(watched);
            });
        };
        // Without the thread the app still works, but doesn't follow outside changes live.
        let _ = std::thread::Builder::new()
            .name("gsettings".into())
            .spawn(run);
    }

    /// Lets GSettings update what it has cached. Call it from [`App::poll`].
    pub fn pump(&self) {
        let context = glib::MainContext::default();
        while context.iteration(false) {}
    }

    /// Waits until everything set so far is saved. Call it from [`App::closing`].
    pub fn sync(&self) {
        gio::Settings::sync();
    }
}

/// The user's font for interfaces; empty when the system has no such setting.
pub(crate) fn font_name() -> String {
    thread_local! {
        static SYSTEM: Settings = Settings::system();
    }
    SYSTEM.with(|s| s.string(Key::new("org.gnome.desktop.interface", "font-name")))
}

fn lookup(id: &str, dirs: &[PathBuf]) -> Option<gio::SettingsSchema> {
    let system = gio::SettingsSchemaSource::default();
    let found = system.as_ref().and_then(|s| s.lookup(id, true));
    found.or_else(|| {
        dirs.iter().find_map(|dir| {
            let source = gio::SettingsSchemaSource::from_directory(dir, system.as_ref(), false);
            source.ok()?.lookup(id, false)
        })
    })
}

fn number(v: &Variant) -> Option<f64> {
    let ty = v.type_();
    Some(match ty.as_str() {
        "y" => v.get::<u8>()? as f64,
        "n" => v.get::<i16>()? as f64,
        "q" => v.get::<u16>()? as f64,
        "i" => v.get::<i32>()? as f64,
        "u" => v.get::<u32>()? as f64,
        "x" => v.get::<i64>()? as f64,
        "t" => v.get::<u64>()? as f64,
        _ if ty == VariantTy::DOUBLE => v.get::<f64>()?,
        _ => return None,
    })
}

fn report(saved: bool, ev: &mut Event<'_>) {
    if !saved {
        ev.toast("Couldn’t save this setting");
    }
}

impl<A: App> SwitchRow<A> {
    /// Shows and changes a boolean key.
    pub fn bind(self, settings: &Settings, key: Key) -> Self {
        let to = settings.clone();
        self.visible(settings.has(key))
            .enabled(settings.is_writable(key))
            .active(settings.bool(key))
            .on_toggle(move |_, on, ev| report(to.set_bool(key, on), ev))
    }

    /// Like [`bind`](Self::bind), for a key that means the opposite of the title.
    pub fn bind_inverted(self, settings: &Settings, key: Key) -> Self {
        let to = settings.clone();
        self.visible(settings.has(key))
            .enabled(settings.is_writable(key))
            .active(!settings.bool(key))
            .on_toggle(move |_, on, ev| report(to.set_bool(key, !on), ev))
    }
}

impl<A: App> ExpanderRow<A> {
    /// Adds a switch that shows and changes a boolean key.
    pub fn bind_enable(self, settings: &Settings, key: Key) -> Self {
        let to = settings.clone();
        self.visible(settings.has(key))
            .enabled(settings.is_writable(key))
            .enable_switch(settings.bool(key), move |_, on, ev| {
                report(to.set_bool(key, on), ev)
            })
    }
}

impl<A: App> ComboRow<A> {
    /// Shows and changes a string or enum key. The choices' ids are its values.
    pub fn bind(self, settings: &Settings, key: Key) -> Self {
        let to = settings.clone();
        self.visible(settings.has(key))
            .enabled(settings.is_writable(key))
            .selected(settings.string(key))
            .on_select(move |_, id, ev| report(to.set_string(key, &id), ev))
    }

    /// Shows and changes a number key. The choices' ids are its values.
    pub fn bind_number(self, settings: &Settings, key: Key) -> Self {
        let to = settings.clone();
        self.visible(settings.has(key))
            .enabled(settings.is_writable(key))
            .selected(settings.number(key).to_string())
            .on_select(move |_, id, ev| {
                report(id.parse().is_ok_and(|n| to.set_number(key, n)), ev);
            })
    }
}

impl<A: App> ToggleGroup<A> {
    /// Shows and changes a string or enum key. The choices' ids are its values.
    pub fn bind(self, settings: &Settings, key: Key) -> Self {
        let to = settings.clone();
        self.enabled(settings.is_writable(key))
            .active(settings.string(key))
            .on_select(move |_, id, ev| report(to.set_string(key, &id), ev))
    }
}

impl<A: App> SpinRow<A> {
    /// Shows and changes a number key of any type.
    pub fn bind(self, settings: &Settings, key: Key) -> Self {
        let to = settings.clone();
        self.visible(settings.has(key))
            .enabled(settings.is_writable(key))
            .value(settings.number(key))
            .on_change(move |_, value, ev| report(to.set_number(key, value), ev))
    }
}

impl<A: App> SliderRow<A> {
    /// Shows and changes a number key of any type.
    pub fn bind(self, settings: &Settings, key: Key) -> Self {
        let to = settings.clone();
        self.visible(settings.has(key))
            .enabled(settings.is_writable(key))
            .value(settings.number(key))
            .on_change(move |_, value, ev| report(to.set_number(key, value), ev))
    }
}

impl<A: App> EntryRow<A> {
    /// Shows and changes a string key.
    pub fn bind(self, settings: &Settings, key: Key) -> Self {
        let to = settings.clone();
        self.visible(settings.has(key))
            .enabled(settings.is_writable(key))
            .text(settings.string(key))
            .on_apply(move |_, text, ev| report(to.set_string(key, &text), ev))
    }
}
