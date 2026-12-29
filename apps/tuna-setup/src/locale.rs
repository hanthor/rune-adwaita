//! The computer's language and keyboard, which new-account setup sets through localed.

use std::sync::Arc;

use gio::glib::prelude::ToVariant;

use crate::dbus::{self, Call, Side};

pub trait Backend: Send + Sync {
    fn set_locale(&self, locale: &str) -> Result<(), String>;
    /// XKB layouts and variants, comma-separated and in the same order.
    fn set_keyboard(&self, layouts: &str, variants: &str) -> Result<(), String>;
}

struct System;

pub fn system() -> Arc<dyn Backend> {
    Arc::new(System)
}

fn localed(method: &'static str) -> Call<'static> {
    Call {
        side: Side::System,
        name: "org.freedesktop.locale1",
        path: "/org/freedesktop/locale1",
        interface: "org.freedesktop.locale1",
        method,
    }
}

impl Backend for System {
    fn set_locale(&self, locale: &str) -> Result<(), String> {
        let value = vec![format!("LANG={locale}")];
        dbus::call(&localed("SetLocale"), Some(&(value, true).to_variant())).map(|_| ())
    }

    fn set_keyboard(&self, layouts: &str, variants: &str) -> Result<(), String> {
        let args = (layouts, "", variants, "", true, true).to_variant();
        dbus::call(&localed("SetX11Keyboard"), Some(&args)).map(|_| ())
    }
}

#[cfg(test)]
#[derive(Default)]
pub struct Fake {
    pub set: std::sync::Mutex<Vec<String>>,
}

#[cfg(test)]
impl Backend for Fake {
    fn set_locale(&self, locale: &str) -> Result<(), String> {
        self.set.lock().unwrap().push(format!("locale {locale}"));
        Ok(())
    }

    fn set_keyboard(&self, layouts: &str, variants: &str) -> Result<(), String> {
        let set = format!("keyboard {layouts} {variants}");
        self.set.lock().unwrap().push(set);
        Ok(())
    }
}

#[cfg(test)]
pub fn fake() -> Arc<dyn Backend> {
    Arc::new(Fake::default())
}
