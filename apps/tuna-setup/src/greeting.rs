use crate::i18n;

/// "Welcome!" in the language of `locale`, leaving the chosen language as it was.
pub fn welcome(locale: &str) -> String {
    std::thread::scope(|scope| {
        scope
            .spawn(|| {
                i18n::use_language(locale);
                i18n::tr("Welcome!")
            })
            .join()
            .unwrap_or_else(|_| "Welcome!".to_owned())
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_locale_that_is_not_installed_greets_in_english() {
        assert_eq!(super::welcome("xx_XX.UTF-8"), "Welcome!");
    }
}
