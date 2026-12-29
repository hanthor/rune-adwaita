use std::ffi::{CStr, CString, c_char, c_int};

const LC_MESSAGES: c_int = 5;
const DOMAIN: &CStr = c"gnome-initial-setup";

unsafe extern "C" {
    fn setlocale(category: c_int, locale: *const c_char) -> *const c_char;
    fn dgettext(domain: *const c_char, message: *const c_char) -> *const c_char;
    fn bind_textdomain_codeset(domain: *const c_char, codeset: *const c_char) -> *const c_char;
}

pub fn welcome(locale: &str) -> String {
    translate(locale, c"Welcome").unwrap_or_else(|| "Welcome".to_owned())
}

fn translate(locale: &str, message: &CStr) -> Option<String> {
    let locale = CString::new(locale).ok()?;
    // SAFETY: called on the UI thread only; the previous locale is copied before it is replaced.
    unsafe {
        let before = CStr::from_ptr(setlocale(LC_MESSAGES, std::ptr::null())).to_owned();
        if setlocale(LC_MESSAGES, locale.as_ptr()).is_null() {
            return None;
        }
        bind_textdomain_codeset(DOMAIN.as_ptr(), c"UTF-8".as_ptr());
        let found = dgettext(DOMAIN.as_ptr(), message.as_ptr());
        let text = CStr::from_ptr(found).to_str().ok().map(str::to_owned);
        setlocale(LC_MESSAGES, before.as_ptr());
        text
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_locale_that_is_not_installed_greets_in_english() {
        assert_eq!(super::welcome("xx_XX.UTF-8"), "Welcome");
    }
}
