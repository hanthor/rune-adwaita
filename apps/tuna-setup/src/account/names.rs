//! What GNOME Initial Setup's `um-utils.c` says about names: which are valid, and a username
//! made of a full name.

use std::ffi::{CStr, CString, c_char, c_int, c_void};

use gio::glib;

use crate::i18n::tr;

/// `UT_NAMESIZE` less its closing NUL.
const LONGEST: usize = 31;

/// Valid names have at least one character that isn't a space.
pub fn is_valid_name(name: &str) -> bool {
    name.chars().any(|c| !c.is_whitespace())
}

/// Whether the username can be had, and what to say under it. `used` tells of the accounts
/// there are.
pub fn check_username(
    username: &str,
    parental: bool,
    used: &dyn Fn(&str) -> bool,
) -> (bool, String) {
    if username.is_empty() {
        return (false, tr(HOME_FOLDER));
    }
    let first = username.starts_with(|c: char| c.is_ascii_lowercase());
    let rest = username
        .bytes()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'_' | b'-'));
    let problem = if used(username) {
        "Sorry, that user name isn’t available. Please try another."
    } else if username.len() > LONGEST {
        "The username is too long."
    } else if !first {
        "The username must start with a lower case letter from a-z."
    } else if parental && username == "administrator" {
        "That username isn’t available. Please try another."
    } else if !rest {
        "The username should only consist of lower case letters from a-z, digits, and the following characters: - _"
    } else {
        return (true, tr(HOME_FOLDER));
    };
    (false, tr(problem))
}

const HOME_FOLDER: &str = "This will be used to name your home folder and can’t be changed.";

/// The first good username `um-utils.c` would propose for a full name.
pub fn generate_username(
    name: &str,
    parental: bool,
    used: &dyn Fn(&str) -> bool,
) -> Option<String> {
    // '.' goes too, though it is usually allowed: it comes from abbreviated middle names. '?'
    // stays for now, to mark the words that have no ASCII form.
    let stripped: String = to_ascii(name)
        .to_ascii_lowercase()
        .chars()
        .filter(|c| {
            c.is_ascii_digit() || c.is_ascii_lowercase() || matches!(c, ' ' | '-' | '_' | '?')
        })
        .collect();
    if stripped.is_empty() {
        return None;
    }
    let words: Vec<&str> = stripped.split(' ').collect();

    // All words; the first word and the initials of the others; the initials and the last
    // word; and those two the other way around.
    let mut all = String::new();
    let mut first_and_initials = String::new();
    let mut initials_and_last = String::new();
    let mut initials_and_first = String::new();
    let mut last_and_initials = String::new();
    let (mut first_word, mut last_word) = (String::new(), String::new());
    let (mut real_words, mut parts) = (0, 0);
    for (i, word) in words.iter().enumerate() {
        if word.is_empty() || word.contains('?') {
            continue;
        }
        real_words += 1;
        all.push_str(word);
        // Words linked with dashes are treated alike: all in full, or all shortened.
        if !word.starts_with('-') {
            last_word.clear();
        }
        for part in word.split('-') {
            let Some(initial) = part.chars().next() else {
                continue;
            };
            parts += 1;
            if real_words == 1 {
                first_and_initials.push_str(part);
                first_word.push_str(part);
            } else {
                first_and_initials.push(initial);
                initials_and_first.push(initial);
            }
            if i != words.len() - 1 {
                initials_and_last.push(initial);
                last_and_initials.push(initial);
            }
            last_word.push_str(part);
        }
    }

    let good = |name: &str| {
        !name.starts_with(|c: char| c.is_ascii_digit()) && check_username(name, parental, used).0
    };
    let mut proposals = vec![all];
    if parts > 0 {
        proposals.push(first_and_initials);
    }
    if parts > 1 {
        proposals.extend([
            initials_and_last + &last_word,
            initials_and_first + &first_word,
            last_word.clone() + &last_and_initials,
            last_word,
            first_word,
        ]);
    }
    proposals.into_iter().find(|name| good(name))
}

unsafe extern "C" {
    fn newlocale(mask: c_int, locale: *const c_char, base: *mut c_void) -> *mut c_void;
    fn uselocale(locale: *mut c_void) -> *mut c_void;
    fn freelocale(locale: *mut c_void);
    fn getpwnam(name: *const c_char) -> *const c_void;
}

const LC_CTYPE_MASK: c_int = 1;

/// The name in ASCII, with `?` for what has no likeness there.
///
/// glibc reads the likenesses from the locale's character types. This app never sets those,
/// and without any it knows no accents at all, so the conversion gets a locale of its own.
fn to_ascii(name: &str) -> String {
    let named = ["LC_ALL", "LC_CTYPE", "LANG"]
        .into_iter()
        .find_map(|v| std::env::var(v).ok().filter(|v| !v.is_empty()))
        .filter(|v| v != "C" && v != "POSIX")
        .and_then(|v| CString::new(v).ok());
    let open = |name: &CStr| {
        // SAFETY: the name ends in NUL, and no locale is changed.
        let locale = unsafe { newlocale(LC_CTYPE_MASK, name.as_ptr(), std::ptr::null_mut()) };
        (!locale.is_null()).then_some(locale)
    };
    let locale = named.as_deref().and_then(open);
    let locale = locale.or_else(|| open(c"C.UTF-8"));
    // SAFETY: a valid locale is made current for this thread alone, until the end.
    let before = locale.map(|l| unsafe { uselocale(l) });
    let converted =
        glib::convert_with_fallback(name.as_bytes(), "ASCII//TRANSLIT", "UTF-8", Some("?"));
    if let (Some(locale), Some(before)) = (locale, before) {
        // SAFETY: the one before is current again when this one is freed.
        unsafe {
            uselocale(before);
            freelocale(locale);
        }
    }
    match converted {
        Ok((ascii, _)) => String::from_utf8_lossy(&ascii).into_owned(),
        // Without transliteration, as on musl.
        Err(_) => name
            .chars()
            .map(|c| if c.is_ascii() { c } else { '?' })
            .collect(),
    }
}

/// Whether the system has an account of this name.
pub fn is_used(username: &str) -> bool {
    match CString::new(username) {
        // SAFETY: the name ends in NUL, and the answer isn't read. Only the UI thread asks.
        Ok(name) if !username.is_empty() => !unsafe { getpwnam(name.as_ptr()) }.is_null(),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn from(name: &str) -> Option<String> {
        generate_username(name, false, &|_| false)
    }

    fn without(name: &str, taken: &[&str]) -> Option<String> {
        generate_username(name, false, &|n| taken.contains(&n))
    }

    #[test]
    fn a_username_is_all_the_words_of_a_name() {
        assert_eq!(from("Ada Lovelace").as_deref(), Some("adalovelace"));
        assert_eq!(from("Jean-Luc Picard").as_deref(), Some("jean-lucpicard"));
        assert_eq!(from("J. R. Smith").as_deref(), Some("jrsmith"));
    }

    #[test]
    fn taken_usernames_are_followed_by_the_next_proposal() {
        let name = "Grace Brewster Hopper";
        let mut taken = Vec::new();
        for next in [
            "gracebrewsterhopper",
            "gracebh",
            "gbhopper",
            "bhgrace",
            "hoppergb",
            "hopper",
            "grace",
        ] {
            assert_eq!(without(name, &taken).as_deref(), Some(next));
            taken.push(next);
        }
        assert_eq!(without(name, &taken), None);
    }

    #[test]
    fn long_names_are_shortened() {
        assert_eq!(
            from("Maximiliana Konstantinopolska Wolfeschlegelstein").as_deref(),
            Some("maximilianakw")
        );
    }

    #[test]
    fn letters_lose_their_accents_and_others_drop_their_word() {
        assert_eq!(from("José Müller").as_deref(), Some("josemuller"));
        assert_eq!(from("李小龙 Bruce").as_deref(), Some("bruce"));
        assert_eq!(from("李小龙"), None);
        assert_eq!(from("!!"), None);
    }

    #[test]
    fn a_username_never_starts_with_a_digit() {
        assert_eq!(from("3D Printer").as_deref(), Some("p3d"));
        assert_eq!(from("42"), None);
    }

    #[test]
    fn the_administrator_of_parental_controls_keeps_its_name() {
        assert_eq!(from("Administrator").as_deref(), Some("administrator"));
        assert_eq!(generate_username("Administrator", true, &|_| false), None);
        assert!(!check_username("administrator", true, &|_| false).0);
    }

    #[test]
    fn the_tip_names_the_first_problem() {
        let tip = |name: &str| check_username(name, false, &|n| n == "root").1;
        assert_eq!(tip(""), HOME_FOLDER);
        assert_eq!(tip("ada-2_x"), HOME_FOLDER);
        assert!(tip("root").starts_with("Sorry, that user name"));
        assert_eq!(tip(&"a".repeat(32)), "The username is too long.");
        assert!(tip("Ada").starts_with("The username must start"));
        assert!(tip("2ada").starts_with("The username must start"));
        assert!(tip("ada lovelace").starts_with("The username should only"));
        let ok = |name: &str| check_username(name, false, &|n| n == "root").0;
        assert!(ok("ada-2_x") && ok(&"a".repeat(31)));
        assert!(!ok("") && !ok("root") && !ok("ada.l") && !ok(&"a".repeat(32)));
    }

    #[test]
    fn names_need_more_than_spaces() {
        assert!(is_valid_name("  a"));
        assert!(!is_valid_name("") && !is_valid_name(" \t\u{a0}\u{2003}"));
    }
}
