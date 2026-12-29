//! The parental controls page.
//!
//! GNOME Initial Setup shows `MctUserControls` of libmalcontent-ui, which only GTK can. The
//! same restrictions are chosen here from rows of this app's own, and saved the same way.

mod ratings;

use std::collections::HashMap;
use std::path::Path;

use adw::ui::{Signal, Ui};
use gio::glib::{Variant, prelude::*};

use crate::Setup;
use crate::i18n::{tr_from, trf};

const PAGE: &str = "parental/user_controls";
const DOMAIN: &std::ffi::CStr = c"malcontent";

/// What malcontent keeps about an account, to restrict it.
#[derive(Clone, Debug, PartialEq)]
pub struct AppFilter {
    /// Apps by path or Flatpak reference, or types of content.
    blocked: Vec<String>,
    /// The strongest content allowed of each kind; empty for all of it.
    content: Vec<(&'static str, &'static str)>,
    installs: bool,
}

impl Default for AppFilter {
    fn default() -> Self {
        Self {
            blocked: Vec::new(),
            content: Vec::new(),
            installs: true,
        }
    }
}

impl AppFilter {
    /// The properties AccountsService keeps for malcontent, in the order it sets them.
    pub fn properties(&self) -> [(&'static str, Variant); 4] {
        let content: HashMap<_, _> = self.content.iter().copied().collect();
        // False: a list of what is blocked, not of what is allowed.
        [
            ("AppFilter", (false, self.blocked.clone()).to_variant()),
            ("OarsFilter", ("oars-1.1", content).to_variant()),
            ("AllowUserInstallation", self.installs.to_variant()),
            ("AllowSystemInstallation", self.installs.to_variant()),
        ]
    }
}

#[derive(Default)]
pub struct State {
    /// The ages offered after "All Ages".
    ages: Vec<u32>,
    /// The language the ages are in.
    language: String,
}

/// Whether malcontent is installed: AccountsService then keeps its properties of accounts.
/// They show on D-Bus only once there is an account.
pub fn installed() -> bool {
    let dirs = std::env::var("XDG_DATA_DIRS")
        .ok()
        .filter(|d| !d.is_empty());
    let dirs = dirs.unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    let file = "accountsservice/interfaces/com.endlessm.ParentalControls.AppFilter.xml";
    dirs.split(':').any(|d| Path::new(d).join(file).exists())
}

pub fn wire(_: &mut Ui) {}

fn row(name: &str) -> String {
    format!("{PAGE}/{name}")
}

pub fn enter(app: &mut Setup, _: &mut adw::Event<'_>) {
    let name = crate::account::full_name(app);
    let title = trf("Parental Controls for %s", &name);
    app.ui.set("parental/header/title", "label", title);
    let subtitle = crate::i18n::tr("Set restrictions on what this user can run or install.");
    app.ui.set("parental/header/subtitle", "label", subtitle);
    app.ui.set("parental/header/subtitle", "visible", true);
    crate::account::show_avatar(app, "parental/avatar");

    let text = |message: &str| tr_from(DOMAIN, message);
    // Rows read their subtitles as markup.
    let escaped = gio::glib::markup_escape_text(&name);
    let about = |message: &str| text(message).replacen("%s", &escaped, 1);
    for (group, title) in [
        ("usage", "Application Usage Restrictions"),
        ("installation", "Software Installation Restrictions"),
    ] {
        app.ui.set(&row(group), "title", text(title));
    }
    for (name, title, subtitle) in [
        (
            "restrict_web_browsers",
            "Restrict _Web Browsers",
            "Prevents %s from running web browsers. Limited web content may still be available in other applications.",
        ),
        (
            "restrict_installation",
            "Restrict Application _Installation",
            "Prevents %s from installing applications.",
        ),
        (
            "suitability",
            "Application _Suitability",
            "Restricts browsing or installation of applications to applications suitable for certain ages or above.",
        ),
    ] {
        app.ui.set(&row(name), "title", text(title));
        app.ui.set(&row(name), "subtitle", about(subtitle));
    }
    show_ages(app, text("All Ages"));
}

fn show_ages(app: &mut Setup, all: String) {
    let language = app.language.selected().to_owned();
    let ages = ratings::ages(&language);
    let labels = ages.iter().map(|(_, label)| (*label).to_owned());
    app.ui
        .set_strings(&row("suitability"), std::iter::once(all).chain(labels));
    if app.parental.language != language {
        app.ui.set(&row("suitability"), "selected", 0.0);
    }
    app.parental.ages = ages.iter().map(|(age, _)| *age).collect();
    app.parental.language = language;
}

/// What the page is set to.
pub fn filter(app: &Setup) -> AppFilter {
    let on = |name: &str| app.ui.bool(&row(name), "active");
    let selected = app.ui.number(&row("suitability"), "selected") as usize;
    let age = selected
        .checked_sub(1)
        .and_then(|i| app.parental.ages.get(i));
    // Every browser says that it opens these, which is how malcontent finds them.
    let browsers = on("restrict_web_browsers").then(|| "x-scheme-handler/http".to_owned());
    AppFilter {
        blocked: browsers.into_iter().collect(),
        content: age.map(|age| ratings::suitable(*age)).unwrap_or_default(),
        installs: !on("restrict_installation"),
    }
}

pub fn signal(_: &mut Setup, _: &Signal, _: &mut adw::Event<'_>) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use adw::testing::Tester;

    use super::*;
    use crate::tests::start_in;
    use crate::{Mode, Step};

    fn page() -> Tester<Setup> {
        let mut t = start_in(Mode::NewUser, Step::ParentalControls);
        t.act(|s, ev| {
            s.ui.set("fullname_row", "text", "Ada");
            enter(s, ev);
        });
        t
    }

    #[test]
    fn nothing_is_restricted_at_first() {
        let mut t = page();
        assert_eq!(filter(t.app()), AppFilter::default());
        assert!(t.reads("Parental Controls for Ada"));
        assert!(t.reads("Prevents Ada from installing applications."));
        assert!(t.has("setup_forward"), "no choice is asked for");
    }

    #[test]
    fn the_switches_and_the_age_restrict() {
        let mut t = page();
        t.click("restrict_web_browsers");
        t.click("restrict_installation");
        // The ages of no language in particular: 3, 7 and so on.
        t.act(|s, _| s.ui.set("suitability", "selected", 2.0));
        let filter = filter(t.app());
        assert_eq!(filter.blocked, ["x-scheme-handler/http"]);
        assert!(!filter.installs);
        assert!(filter.content.contains(&("violence-fantasy", "moderate")));
    }

    #[test]
    fn malcontents_properties_have_its_types() {
        let filter = AppFilter {
            blocked: vec!["x-scheme-handler/http".into()],
            content: vec![("sex-themes", "none")],
            installs: false,
        };
        let shown = filter
            .properties()
            .map(|(name, value)| format!("{name} {}", value.print(true)));
        assert_eq!(
            shown,
            [
                "AppFilter (false, ['x-scheme-handler/http'])",
                "OarsFilter ('oars-1.1', {'sex-themes': 'none'})",
                "AllowUserInstallation false",
                "AllowSystemInstallation false",
            ]
        );
        let kinds = AppFilter::default().properties();
        assert_eq!(kinds[0].1.type_().as_str(), "(bas)");
        assert_eq!(kinds[1].1.type_().as_str(), "(sa{ss})");
    }
}
