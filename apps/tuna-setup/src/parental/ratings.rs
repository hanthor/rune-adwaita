//! Age ratings as AppStream knows them, taken from libappstream 1.0.2 by calling it: the
//! systems of each country, and the age each kind of content is for.

/// The ages a country rates apps for, and what it calls them.
type Ages = &'static [(u32, &'static str)];

/// The international ratings, for countries without a system of their own.
const IARC: Ages = &[(3, "3+"), (7, "7+"), (12, "12+"), (16, "16+"), (18, "18+")];
const PEGI: Ages = &[(3, "3"), (7, "7"), (12, "12"), (16, "16"), (18, "18")];
const PEGI_COUNTRIES: &str = "AD AL AM AT AZ BA BE BG BY CH CY CZ DK EE ES FL FR GB GE GR HR HU \
    IL IN IS IT LT LU LV LZ MC MD ME MK MT NL NO PK PL PT RO RS SE SI SK SM TR UA VA XK ZA";

/// The ratings of the country of a locale such as `pt_BR.UTF-8`.
pub fn ages(locale: &str) -> Ages {
    let country = locale.split(['.', '@']).next().unwrap_or_default();
    let country = country.split_once('_').map_or("", |(_, country)| country);
    match country {
        "AR" => &[(0, "ATP"), (13, "+13"), (18, "+18")],
        "AU" => &[(0, "PG"), (15, "MA15+"), (18, "R18+")],
        "BR" => &[
            (0, "L"),
            (10, "10"),
            (12, "12"),
            (14, "14"),
            (16, "16"),
            (18, "18"),
        ],
        "TW" => &[
            (0, "普通"),
            (6, "保護"),
            (12, "輔12"),
            (15, "輔15"),
            (18, "限制"),
        ],
        "FI" => IARC,
        "DE" => &[(0, "0"), (6, "6"), (12, "12"), (16, "16"), (18, "18")],
        "IR" => &[(3, "+3"), (7, "+7"), (12, "+12"), (15, "+15"), (18, "+18")],
        "JP" => &[(0, "A"), (12, "B"), (15, "C"), (17, "D"), (18, "Z")],
        "NZ" => &[(0, "G"), (13, "R13"), (15, "R15"), (16, "R16"), (18, "R18")],
        "RU" => &[(0, "0+"), (6, "6+"), (12, "12+"), (16, "16+"), (18, "18+")],
        "KR" => &[(0, "ALL"), (12, "12"), (15, "15"), (18, "18")],
        "CA" | "MX" | "US" => &[
            (0, "Early Childhood"),
            (6, "Everyone"),
            (10, "Everyone 10+"),
            (13, "Teen"),
            (17, "Mature"),
            (18, "Adults Only"),
        ],
        _ if PEGI_COUNTRIES.split(' ').any(|c| c == country) => PEGI,
        _ => IARC,
    }
}

/// From which age on mild, moderate and intense content of a kind is suitable.
const CONTENT: [(&str, [u32; 3]); 28] = [
    ("violence-cartoon", [3, 4, 6]),
    ("violence-fantasy", [3, 7, 8]),
    ("violence-realistic", [4, 9, 14]),
    ("violence-bloodshed", [9, 11, 18]),
    ("violence-sexual", [18, 18, 18]),
    ("drugs-alcohol", [11, 13, 16]),
    ("drugs-narcotics", [12, 14, 17]),
    ("drugs-tobacco", [10, 13, 13]),
    ("sex-nudity", [12, 14, 14]),
    ("sex-themes", [13, 14, 15]),
    ("language-profanity", [8, 11, 14]),
    ("language-humor", [3, 8, 14]),
    ("language-discrimination", [9, 10, 11]),
    ("money-advertising", [7, 8, 10]),
    ("money-gambling", [7, 10, 18]),
    ("money-purchasing", [12, 14, 15]),
    ("social-chat", [4, 10, 13]),
    ("social-audio", [15, 15, 15]),
    ("social-contacts", [12, 12, 12]),
    ("social-info", [0, 13, 13]),
    ("social-location", [13, 13, 13]),
    ("sex-homosexuality", [13, 14, 15]),
    ("sex-prostitution", [12, 14, 18]),
    ("sex-adultery", [8, 10, 18]),
    ("sex-appearance", [10, 10, 15]),
    ("violence-worship", [13, 15, 18]),
    ("violence-desecration", [13, 15, 18]),
    ("violence-slavery", [13, 15, 18]),
];

/// The strongest content of each kind that is suitable at `age`, as OARS names it.
pub fn suitable(age: u32) -> Vec<(&'static str, &'static str)> {
    let strongest = |from: [u32; 3]| {
        let levels = from.iter().filter(|f| age >= **f).count();
        ["none", "mild", "moderate", "intense"][levels]
    };
    CONTENT.map(|(kind, from)| (kind, strongest(from))).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn countries_have_their_own_ratings() {
        assert_eq!(ages("en_US.UTF-8")[3], (13, "Teen"));
        assert_eq!(ages("ca_ES.UTF-8@valencia")[0], (3, "3"));
        assert_eq!(ages("de_DE")[1], (6, "6"));
        assert_eq!(ages("vi_VN.UTF-8")[0], (3, "3+"));
        assert_eq!(ages("")[0], (3, "3+"));
    }

    #[test]
    fn content_gets_stronger_with_age() {
        let at = |age, kind| suitable(age).iter().find(|(k, _)| *k == kind).unwrap().1;
        assert_eq!(at(3, "violence-cartoon"), "mild");
        assert_eq!(at(12, "violence-bloodshed"), "moderate");
        assert_eq!(at(17, "violence-sexual"), "none");
        assert!(suitable(18).iter().all(|(_, level)| *level == "intense"));
        for (kind, from) in CONTENT {
            assert!(from.is_sorted(), "{kind}");
        }
    }
}
