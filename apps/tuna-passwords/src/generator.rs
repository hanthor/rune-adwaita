//! Making passwords, and judging them.

/// What a password is made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Recipe {
    pub length: usize,
    pub upper: bool,
    pub lower: bool,
    pub digits: bool,
    pub symbols: bool,
    /// Leaves out letters and digits that look like others.
    pub clear: bool,
}

impl Default for Recipe {
    fn default() -> Self {
        Self {
            length: 20,
            upper: true,
            lower: true,
            digits: true,
            symbols: true,
            clear: false,
        }
    }
}

const ALIKE: &str = "0O1lI|B8G6";

impl Recipe {
    fn kinds(&self) -> Vec<Vec<char>> {
        let kinds = [
            (self.upper, "ABCDEFGHIJKLMNOPQRSTUVWXYZ"),
            (self.lower, "abcdefghijklmnopqrstuvwxyz"),
            (self.digits, "0123456789"),
            (self.symbols, "!\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~"),
        ];
        let wanted = kinds.iter().filter(|(on, _)| *on);
        wanted
            .map(|(_, all)| {
                all.chars()
                    .filter(|c| !self.clear || !ALIKE.contains(*c))
                    .collect()
            })
            .collect()
    }

    /// A random password with at least one of each kind, or an empty one if there is no kind.
    pub fn make(&self) -> String {
        let kinds = self.kinds();
        if kinds.is_empty() {
            return String::new();
        }
        let all = kinds.concat();
        // Trying again until every kind is in it keeps each such password as likely as another.
        loop {
            let password: String = (0..self.length.max(kinds.len()))
                .map(|_| all[below(all.len())])
                .collect();
            if kinds.iter().all(|kind| password.contains(&kind[..])) {
                return password;
            }
        }
    }
}

/// A random number below `most`, each as likely as the others.
fn below(most: usize) -> usize {
    let most = most as u32;
    let fair = u32::MAX - u32::MAX % most;
    loop {
        // There is no going on without random numbers.
        let n = getrandom::u32().expect("the system gives random numbers");
        if n < fair {
            return (n % most) as usize;
        }
    }
}

/// How hard a password is to guess, from 0 to 4, and a word for it.
pub fn strength(password: &str) -> (u8, &'static str) {
    if password.is_empty() {
        return (0, "");
    }
    // It gets slow with long ones, which are strong already.
    let start: String = password.chars().take(64).collect();
    let score = u8::from(zxcvbn::zxcvbn(&start, &[]).score());
    (
        score,
        ["Very weak", "Weak", "Fair", "Good", "Strong"][usize::from(score)],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_password_has_every_kind_and_nothing_else() {
        let recipe = Recipe {
            length: 8,
            clear: true,
            ..Recipe::default()
        };
        for _ in 0..200 {
            let password = recipe.make();
            assert_eq!(password.chars().count(), 8);
            assert!(!password.contains(|c| ALIKE.contains(c)));
            assert!(password.contains(|c: char| c.is_ascii_uppercase()));
            assert!(password.contains(|c: char| c.is_ascii_lowercase()));
            assert!(password.contains(|c: char| c.is_ascii_digit()));
            assert!(password.contains(|c: char| c.is_ascii_punctuation()));
        }
        let digits = Recipe {
            upper: false,
            lower: false,
            symbols: false,
            length: 4,
            ..Recipe::default()
        };
        assert!(digits.make().chars().all(|c| c.is_ascii_digit()));
    }

    #[test]
    fn no_kind_gives_no_password() {
        let none = Recipe {
            upper: false,
            lower: false,
            digits: false,
            symbols: false,
            ..Recipe::default()
        };
        assert_eq!(none.make(), "");
    }

    #[test]
    fn a_known_password_is_weak_and_a_made_one_strong() {
        assert_eq!(strength("password1").0, 0);
        assert_eq!(strength(&Recipe::default().make()).1, "Strong");
    }
}
