//! How good a password is, by libpwquality, as GNOME Initial Setup's `pw-utils.c` asks it.
//!
//! The library is loaded when the page first needs it rather than linked: it brings a
//! dictionary along, and without it setup should still run, with a plainer estimate.

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::sync::OnceLock;

use crate::i18n::trc;

/// What libpwquality says: a score up to 100, or an error below 0.
pub type Score = i32;

const TOO_SHORT: Score = -14;
const EMPTY: Score = -20;
const FEW_CLASSES: Score = -18;
/// `PWQ_SETTING_MIN_LENGTH`.
const MIN_LENGTH: c_int = 3;
const RTLD_NOW: c_int = 2;

unsafe extern "C" {
    fn dlopen(file: *const c_char, mode: c_int) -> *mut c_void;
    fn dlsym(library: *mut c_void, name: *const c_char) -> *mut c_void;
}

type Settings = *mut c_void;
type Default = unsafe extern "C" fn() -> Settings;
type ReadConfig = unsafe extern "C" fn(Settings, *const c_char, *mut *mut c_void) -> c_int;
type GetInt = unsafe extern "C" fn(Settings, c_int, *mut c_int) -> c_int;
type Check = unsafe extern "C" fn(
    Settings,
    *const c_char,
    *const c_char,
    *const c_char,
    *mut *mut c_void,
) -> c_int;

struct Library {
    settings: Settings,
    check: Check,
    min_length: usize,
}

// SAFETY: libpwquality only reads the settings once they are made.
unsafe impl Send for Library {}
// SAFETY: as above.
unsafe impl Sync for Library {}

fn load() -> Option<Library> {
    let error = std::ptr::null_mut;
    // SAFETY: the types are those of pwquality.h, whose ABI the soname stands for, and the
    // library stays loaded.
    unsafe {
        let library = dlopen(c"libpwquality.so.1".as_ptr(), RTLD_NOW);
        if library.is_null() {
            return None;
        }
        let symbol = |name: &CStr| {
            let found = dlsym(library, name.as_ptr());
            (!found.is_null()).then_some(found)
        };
        let new: Default = std::mem::transmute(symbol(c"pwquality_default_settings")?);
        let read: ReadConfig = std::mem::transmute(symbol(c"pwquality_read_config")?);
        let get: GetInt = std::mem::transmute(symbol(c"pwquality_get_int_value")?);
        let check: Check = std::mem::transmute(symbol(c"pwquality_check")?);
        let settings = new();
        if settings.is_null() {
            return None;
        }
        if read(settings, std::ptr::null(), &mut error()) < 0 {
            eprintln!("Couldn’t read libpwquality’s settings; using its own");
        }
        let mut min_length = 0;
        get(settings, MIN_LENGTH, &mut min_length);
        Some(Library {
            settings,
            check,
            min_length: usize::try_from(min_length).unwrap_or(0),
        })
    }
}

/// The score of a password for this account, and the least length the system asks for.
pub fn score(password: &str, username: &str) -> (Score, usize) {
    static LIBRARY: OnceLock<Option<Library>> = OnceLock::new();
    let Some(library) = LIBRARY.get_or_init(load) else {
        return (estimate(password), 8);
    };
    let (Ok(password), Ok(username)) = (CString::new(password), CString::new(username)) else {
        return (0, library.min_length);
    };
    let user = if username.is_empty() {
        std::ptr::null()
    } else {
        username.as_ptr()
    };
    // SAFETY: the strings end in NUL and outlive the call; there is no old password.
    let score = unsafe {
        let old = std::ptr::null();
        let mut detail = std::ptr::null_mut();
        (library.check)(library.settings, password.as_ptr(), old, user, &mut detail)
    };
    (score, library.min_length)
}

/// What stands in for the library where it isn't installed: length and kinds of characters.
fn estimate(password: &str) -> Score {
    let length = password.chars().count();
    let kinds: [fn(char) -> bool; 4] = [
        |c| c.is_lowercase(),
        |c| c.is_uppercase(),
        |c| c.is_numeric(),
        |c| !c.is_alphanumeric(),
    ];
    let kinds = kinds.iter().filter(|k| password.contains(**k)).count();
    match length {
        0 => EMPTY,
        1..8 => TOO_SHORT,
        8..12 if kinds == 1 => FEW_CLASSES,
        _ => (length * 4 + kinds * 8).min(100) as Score,
    }
}

/// The level of the bar under the field, from 0 to 5.
pub fn level(score: Score, password: &str) -> u8 {
    match score {
        _ if score < 0 => u8::from(!password.is_empty()),
        0..50 => 2,
        50..75 => 3,
        75..90 => 4,
        _ => 5,
    }
}

/// How to make the password better.
pub fn hint(score: Score, password: &str, min_length: usize) -> String {
    let score = if !password.is_empty() && password.len() < min_length {
        TOO_SHORT
    } else {
        score
    };
    trc(
        "Password hint",
        match score {
            -21 => "The new password needs to be different from the old one.",
            -16 => {
                "This password is very similar to your last one. Try changing some letters and numbers."
            }
            -9 | -17 => {
                "This password is very similar to your last one. Try changing the password a bit more."
            }
            -25 => "This is a weak password. A password without your user name would be stronger.",
            -26 => "This is a weak password. Try to avoid using your name in the password.",
            -28 => {
                "This is a weak password. Try to avoid some of the words included in the password."
            }
            -22 => "This is a weak password. Try to avoid common words.",
            -15 => "This is a weak password. Try to avoid reordering existing words.",
            -10 => "This is a weak password. Try to use more numbers.",
            -11 => "This is a weak password. Try to use more uppercase letters.",
            -12 => "This is a weak password. Try to use more lowercase letters.",
            -13 => "This is a weak password. Try to use more special characters, like punctuation.",
            FEW_CLASSES => {
                "This is a weak password. Try to use a mixture of letters, numbers and punctuation."
            }
            -19 => "This is a weak password. Try to avoid repeating the same character.",
            -27 => {
                "This is a weak password. Try to avoid repeating the same type of character: you need to mix up letters, numbers and punctuation."
            }
            -29 => "This is a weak password. Try to avoid sequences like 1234 or abcd.",
            TOO_SHORT => {
                "This is a weak password. Try to add more letters, numbers and punctuation."
            }
            EMPTY => "Mix uppercase and lowercase and try to use a number or two.",
            _ => "Adding more letters, numbers and punctuation will make the password stronger.",
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_are_those_of_gnome() {
        assert_eq!(level(EMPTY, ""), 0);
        assert_eq!(level(-22, "password"), 1);
        let levels = [0, 49, 50, 74, 75, 89, 90, 100].map(|s| level(s, "x"));
        assert_eq!(levels, [2, 2, 3, 3, 4, 4, 5, 5]);
    }

    #[test]
    fn a_short_password_is_told_so_whatever_the_library_says() {
        assert!(hint(40, "abc", 8).contains("add more letters"));
        assert!(hint(40, "abcdefgh", 8).starts_with("Adding more"));
        assert!(hint(-22, "abcdefgh", 8).ends_with("common words."));
        assert!(hint(EMPTY, "", 8).starts_with("Mix uppercase"));
    }

    #[test]
    fn without_the_library_length_and_variety_count() {
        assert_eq!(estimate(""), EMPTY);
        assert_eq!(estimate("Ab1!"), TOO_SHORT);
        assert_eq!(estimate("abcdefgh"), FEW_CLASSES);
        assert!(estimate("correct horse battery staple") >= 90);
        assert!((1..75).contains(&estimate("Tuna-2026")));
    }
}
