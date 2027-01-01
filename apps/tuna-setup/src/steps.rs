//! Which pages show, in GNOME Initial Setup's order, and what its `vendor.conf` leaves out.

use std::path::Path;

/// New-account setup, before anyone can log in, or a person's first login.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    NewUser,
    ExistingUser,
}

/// A page an extension adds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Extra {
    pub id: &'static str,
    pub title: &'static str,
    /// The page of this app it comes somewhere after, and where among those that do.
    pub place: (usize, usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// GNOME Initial Setup's welcome page, which shows only when the language page doesn't.
    Intro,
    /// The language page, titled Welcome.
    Welcome,
    Keyboard,
    Network,
    Privacy,
    Timezone,
    Software,
    Account,
    Password,
    ParentalControls,
    ParentPassword,
    Accounts,
    Tailscale,
    Phone,
    Assistant,
    Done,
    Extra(Extra),
}

impl Step {
    pub const ALL: [Step; 16] = [
        Step::Intro,
        Step::Welcome,
        Step::Keyboard,
        Step::Network,
        Step::Privacy,
        Step::Timezone,
        Step::Software,
        Step::Account,
        Step::Password,
        Step::ParentalControls,
        Step::ParentPassword,
        Step::Accounts,
        Step::Tailscale,
        Step::Phone,
        Step::Assistant,
        Step::Done,
    ];

    /// The name of the page in this app's files and on its command line.
    pub fn id(self) -> &'static str {
        match self {
            Step::Intro => "intro",
            Step::Welcome => "welcome",
            Step::Keyboard => "keyboard",
            Step::Network => "network",
            Step::Privacy => "privacy",
            Step::Timezone => "timezone",
            Step::Software => "software",
            Step::Account => "account",
            Step::Password => "password",
            Step::ParentalControls => "parental",
            Step::ParentPassword => "parent_password",
            Step::Accounts => "accounts",
            Step::Tailscale => "tailscale",
            Step::Phone => "phone",
            Step::Assistant => "assistant",
            Step::Done => "done",
            Step::Extra(page) => page.id,
        }
    }

    /// The name of the page in `vendor.conf`.
    pub fn vendor_id(self) -> &'static str {
        match self {
            Step::Intro => "welcome",
            Step::Welcome => "language",
            Step::ParentalControls => "parental_controls",
            Step::Accounts => "online_accounts",
            Step::Assistant => "ai_assistant",
            Step::Done => "summary",
            other => other.id(),
        }
    }

    /// The title in the header bar, before translation.
    pub fn title(self) -> &'static str {
        match self {
            Step::Intro => "Setup",
            Step::Welcome => "Welcome",
            Step::Keyboard => "Typing",
            Step::Network => "Network",
            Step::Privacy => "Privacy",
            Step::Timezone => "Time Zone",
            Step::Software => "Third-Party Repositories",
            Step::Account => "About You",
            Step::Password | Step::ParentPassword => "Password",
            Step::ParentalControls => "Parental Controls",
            Step::Accounts => "Connect Your Online Accounts",
            Step::Tailscale => "Tailscale",
            Step::Phone => "Your Phone",
            Step::Assistant => "AI Assistant",
            Step::Done => "Setup Complete",
            Step::Extra(page) => page.title,
        }
    }

    /// Where the page is in GNOME's order.
    pub fn place(self) -> (usize, usize) {
        match self {
            Step::Extra(page) => page.place,
            own => (Step::ALL.iter().position(|s| *s == own).unwrap_or(0), 0),
        }
    }

    pub fn find(id: &str) -> Option<Step> {
        Step::ALL.into_iter().find(|s| s.id() == id)
    }

    fn in_new_user_mode(self) -> bool {
        // A new account gets these at its first login, so that sign-ins land in its home.
        !matches!(
            self,
            Step::Accounts | Step::Tailscale | Step::Phone | Step::Assistant
        )
    }
}

const VENDOR_FILES: [&str; 2] = [
    "/etc/gnome-initial-setup/vendor.conf",
    "/usr/share/gnome-initial-setup/vendor.conf",
];

/// The `[pages]` group of GNOME Initial Setup's `vendor.conf`.
#[derive(Default, Debug, PartialEq)]
pub struct Vendor {
    skip: Vec<String>,
    new_user_only: Vec<String>,
    existing_user_only: Vec<String>,
}

impl Vendor {
    /// The image's or vendor's file: the first of the two that is there.
    pub fn system() -> Self {
        VENDOR_FILES
            .iter()
            .find_map(|file| std::fs::read_to_string(Path::new(file)).ok())
            .map(|text| Self::parse(&text))
            .unwrap_or_default()
    }

    pub fn parse(text: &str) -> Self {
        let mut vendor = Self::default();
        let mut group = "";
        for line in text.lines().map(str::trim) {
            if let Some(name) = line.strip_prefix('[') {
                group = name.trim_end_matches(']');
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            if group != "pages" || line.starts_with('#') {
                continue;
            }
            let list: Vec<String> = value
                .split(';')
                .map(str::trim)
                .filter(|p| !p.is_empty())
                .map(str::to_owned)
                .collect();
            match key.trim() {
                "skip" => vendor.skip = list,
                "new_user_only" => vendor.new_user_only = list,
                "existing_user_only" => vendor.existing_user_only = list,
                _ => {}
            }
        }
        vendor
    }

    fn skips(&self, step: Step, mode: Mode) -> bool {
        let listed = |list: &[String]| list.iter().any(|p| p == step.vendor_id());
        listed(&self.skip)
            || match mode {
                Mode::NewUser => listed(&self.existing_user_only),
                Mode::ExistingUser => listed(&self.new_user_only),
            }
    }
}

/// The pages a run walks through. `set_up` says that new-account setup made this account.
pub fn plan(mode: Mode, vendor: &Vendor, set_up: bool) -> Vec<Step> {
    let language_skipped = vendor.skips(Step::Welcome, mode);
    Step::ALL
        .into_iter()
        .filter(|&step| match mode {
            Mode::NewUser => step.in_new_user_mode(),
            // Whatever made the account asked for language, keyboard and time zone. New-account
            // setup asked about privacy too, and handed the answers to the account.
            Mode::ExistingUser => match step {
                // New-account setup also showed the summary, so it is not shown twice.
                Step::Privacy | Step::Done => !set_up,
                Step::Accounts | Step::Tailscale | Step::Phone | Step::Assistant => true,
                _ => false,
            },
        })
        .filter(|&step| match step {
            Step::Intro => language_skipped,
            // Kept even where `vendor.conf` skips it: in new-account setup it is what saves.
            Step::Done => true,
            _ => !vendor.skips(step, mode),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(plan: &[Step]) -> Vec<&'static str> {
        plan.iter().map(|s| s.id()).collect()
    }

    #[test]
    fn a_new_account_goes_through_gnomes_pages_in_gnomes_order() {
        let plan = plan(Mode::NewUser, &Vendor::default(), false);
        assert_eq!(
            ids(&plan),
            [
                "welcome",
                "keyboard",
                "network",
                "privacy",
                "timezone",
                "software",
                "account",
                "password",
                "parental",
                "parent_password",
                "done"
            ]
        );
    }

    #[test]
    fn a_first_login_after_new_account_setup_only_adds_what_it_left_out() {
        let plan = plan(Mode::ExistingUser, &Vendor::default(), true);
        assert_eq!(ids(&plan), ["accounts", "tailscale", "phone", "assistant"]);
    }

    #[test]
    fn a_first_login_of_an_account_made_elsewhere_asks_about_privacy_first() {
        let plan = plan(Mode::ExistingUser, &Vendor::default(), false);
        assert_eq!(
            ids(&plan),
            [
                "privacy",
                "accounts",
                "tailscale",
                "phone",
                "assistant",
                "done"
            ]
        );
    }

    #[test]
    fn vendor_conf_skips_pages_by_gnomes_names() {
        let vendor = Vendor::parse(
            "# comment\n[pages]\nskip=language;privacy;\nexisting_user_only=keyboard\n",
        );
        let plan = plan(Mode::NewUser, &vendor, false);
        assert_eq!(plan.first(), Some(&Step::Intro));
        assert!(!plan.contains(&Step::Privacy));
        assert!(!plan.contains(&Step::Keyboard));
        assert!(plan.contains(&Step::Network));
    }
}
