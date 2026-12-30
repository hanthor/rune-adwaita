//! GNOME Initial Setup's own translations, from the catalog its package installs.
//!
//! The language picked on the first page is used by the UI thread alone, as GNOME Initial
//! Setup does with `uselocale`.

use std::cell::Cell;
use std::ffi::{CStr, CString, c_char, c_int, c_void};

const LC_MESSAGES_MASK: c_int = 1 << 5;
const DOMAIN: &CStr = c"gnome-initial-setup";

unsafe extern "C" {
    fn newlocale(mask: c_int, locale: *const c_char, base: *mut c_void) -> *mut c_void;
    fn uselocale(locale: *mut c_void) -> *mut c_void;
    fn freelocale(locale: *mut c_void);
    fn dgettext(domain: *const c_char, message: *const c_char) -> *const c_char;
    fn bind_textdomain_codeset(domain: *const c_char, codeset: *const c_char) -> *const c_char;
}

thread_local!(static CHOSEN: Cell<*mut c_void> = const { Cell::new(std::ptr::null_mut()) });

/// Translates this thread's text into `locale`'s language from now on. Returns false, and
/// changes nothing, when the locale isn't installed.
pub fn use_language(locale: &str) -> bool {
    let Ok(name) = CString::new(locale) else {
        return false;
    };
    // SAFETY: the new locale is made current before the one it replaces is freed, and only
    // locales made here are freed.
    unsafe {
        let new = newlocale(LC_MESSAGES_MASK, name.as_ptr(), std::ptr::null_mut());
        if new.is_null() {
            return false;
        }
        uselocale(new);
        let old = CHOSEN.replace(new);
        if !old.is_null() {
            freelocale(old);
        }
    }
    true
}

/// `message` in the chosen language, or as it is where the catalog doesn't have it.
pub fn tr(message: &str) -> String {
    tr_from(DOMAIN, message)
}

/// [`tr`] from another program's catalog.
pub fn tr_from(domain: &CStr, message: &str) -> String {
    let Ok(id) = CString::new(message) else {
        return message.to_owned();
    };
    if message.is_empty() {
        // The catalog's header is filed under the empty message.
        return String::new();
    }
    // SAFETY: the strings end in NUL, and the answer is copied before anything else runs.
    let found = unsafe {
        bind_textdomain_codeset(domain.as_ptr(), c"UTF-8".as_ptr());
        CStr::from_ptr(dgettext(domain.as_ptr(), id.as_ptr()))
    };
    found.to_str().unwrap_or(message).to_owned()
}

/// [`tr`] for a message the catalog files under a context.
pub fn trc(context: &str, message: &str) -> String {
    let id = format!("{context}\u{4}{message}");
    let found = tr(&id);
    if found == id {
        message.to_owned()
    } else {
        found
    }
}

/// [`tr`] for a message with one `%s`.
pub fn trf(message: &str, argument: &str) -> String {
    tr(message).replacen("%s", argument, 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_locale_that_is_not_installed_changes_nothing() {
        assert!(!use_language("xx_XX.UTF-8"));
        assert_eq!(tr("_Next"), "_Next");
        assert_eq!(tr(""), "");
    }

    #[test]
    fn a_context_is_not_shown() {
        assert_eq!(trc("Wireless access point", "Other…"), "Other…");
    }

    #[test]
    fn an_argument_fills_the_gap() {
        assert_eq!(
            trf("%s is ready to be used.", "Tuna"),
            "Tuna is ready to be used."
        );
    }
}
