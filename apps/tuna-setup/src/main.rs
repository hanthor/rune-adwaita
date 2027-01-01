//! Setup for Tuna Desktop, after GNOME Initial Setup, made with rune-adwaita.
//!
//! `tuna-setup [--existing-user] [--page ID] [--try FILE]`. Without `--existing-user` it sets up a new
//! computer: language, keyboard, network, privacy, time zone and the first account, then logs
//! that account in. With it, it walks a person through their first login. `--try` shows what an extension's
//! manifest that isn't installed adds.

mod account;
mod accounts;
mod assistant;
mod dbus;
mod done;
mod gdm;
mod gis;
mod greeting;
mod i18n;
mod intro;
mod items;
mod keyboard;
mod language;
mod locale;
mod network;
mod omp;
mod osinfo;
mod overlays;
mod parental;
mod password;
mod phone;
mod privacy;
mod qr;
mod software;
mod stamps;
mod steps;
mod tailscale;
mod timezone;

use std::sync::Arc;

use adw::Preferences;
use adw::prelude::*;
use adw::ui::{Signal, Ui, UiApp};

pub use items::Item;
pub use steps::{Mode, Step};

const COLOR_SCHEME: Key = Key {
    schema: "org.gnome.desktop.interface",
    path: None,
    name: "color-scheme",
};

pub struct Services {
    pub language: Arc<dyn language::Backend>,
    pub keyboard: Arc<dyn keyboard::Backend>,
    pub locale: Arc<dyn locale::Backend>,
    pub network: Arc<dyn network::Backend>,
    pub privacy: Arc<dyn privacy::Backend>,
    pub timezone: Arc<dyn timezone::Backend>,
    pub software: Arc<dyn software::Backend>,
    pub account: Arc<dyn account::Backend>,
    pub password: Arc<dyn password::Backend>,
    pub accounts: Arc<dyn accounts::Backend>,
    pub assistant: Arc<dyn assistant::Backend>,
    pub login: Arc<dyn gdm::Backend>,
    pub tailscale: Arc<dyn tailscale::Backend>,
    pub phone: Arc<dyn phone::Backend>,
}

impl Services {
    fn system() -> Self {
        Self {
            language: language::system(),
            keyboard: keyboard::system(),
            locale: locale::system(),
            network: network::system(),
            privacy: privacy::system(),
            timezone: timezone::system(),
            software: software::system(),
            account: account::system(),
            password: password::system(),
            accounts: accounts::system(),
            assistant: assistant::system(),
            login: gdm::system(),
            tailscale: tailscale::system(),
            phone: phone::system(),
        }
    }

    #[cfg(test)]
    fn fake() -> Self {
        Self {
            language: language::fake(),
            keyboard: keyboard::fake(),
            locale: locale::fake(),
            network: network::fake(),
            privacy: privacy::fake(),
            timezone: timezone::fake(),
            software: software::fake(),
            account: account::fake(),
            password: password::fake(),
            accounts: accounts::fake(),
            assistant: assistant::fake(),
            login: gdm::fake(),
            tailscale: tailscale::fake(),
            phone: phone::fake(),
        }
    }
}

pub struct Setup {
    pub ui: Ui,
    pub settings: Settings,
    pub services: Services,
    handle: Option<Handle<Setup>>,
    mode: Mode,
    pages: Vec<Step>,
    step: Step,
    /// A page is still working on what Next asked of it.
    applying: bool,
    /// Nothing is saved, as under GNOME Initial Setup's `UNDER_JHBUILD`.
    pub mock: bool,
    pub language: language::State,
    pub keyboard: keyboard::State,
    pub network: network::State,
    pub privacy: privacy::State,
    pub timezone: timezone::State,
    pub software: software::State,
    pub account: account::State,
    pub password: password::State,
    pub parental: parental::State,
    pub accounts: accounts::State,
    pub assistant: assistant::State,
    pub tailscale: tailscale::State,
    pub phone: phone::State,
    pub done: done::State,
    overlays: overlays::State,
    finished: bool,
    config_home: std::path::PathBuf,
}

impl Setup {
    fn new(
        mode: Mode,
        pages: Vec<Step>,
        settings: Settings,
        services: Services,
        handle: Option<Handle<Setup>>,
    ) -> Self {
        let step = pages.first().copied().unwrap_or(Step::Done);
        let mut setup = Self {
            ui: intro::style(account::style(gis::load()))
                .painter("CcTimezoneMap", timezone::paint_map)
                .painter("GisBubbleWidget", timezone::paint_bubble)
                .painter("GtkLevelBar", password::paint_strength)
                .painter("QrCode", qr::paint),
            settings,
            services,
            handle,
            mode,
            pages,
            step,
            applying: false,
            mock: false,
            language: Default::default(),
            keyboard: Default::default(),
            network: Default::default(),
            privacy: Default::default(),
            timezone: Default::default(),
            software: Default::default(),
            account: Default::default(),
            password: Default::default(),
            parental: Default::default(),
            accounts: Default::default(),
            assistant: Default::default(),
            tailscale: Default::default(),
            phone: Default::default(),
            done: Default::default(),
            overlays: Default::default(),
            finished: false,
            config_home: stamps::config_home(),
        };
        intro::wire(&mut setup.ui);
        language::wire(&mut setup.ui);
        keyboard::wire(&mut setup.ui);
        network::wire(&mut setup.ui);
        account::wire(&mut setup.ui);
        password::wire(&mut setup.ui);
        parental::wire(&mut setup.ui);
        done::wire(&mut setup.ui);
        setup.show_step();
        setup
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    pub fn step(&self) -> Step {
        self.step
    }

    pub fn finished(&self) -> bool {
        self.finished
    }

    pub fn handle(&self) -> Option<Handle<Setup>> {
        self.handle.clone()
    }

    /// Shows the language picked on the first page in what code wrote.
    pub fn relocalize(&mut self) {
        gis::fill_page_headers(&mut self.ui);
        self.refresh();
    }

    /// Looks at what decides which pages show.
    pub fn start(&mut self, ev: &mut Event<'_>) {
        // Also without its page, for the offline notice.
        network::probe(self, ev);
        if self.pages.contains(&Step::Software) {
            software::probe(self);
        }
        self.enter(ev);
        self.refresh();
    }

    /// Runs `job` on a thread of its own and hands its result to `then`; without a running app
    /// (tests) both run at once.
    pub fn background<T: Send + 'static>(
        &mut self,
        ev: &mut Event<'_>,
        job: impl FnOnce() -> T + Send + 'static,
        then: impl FnOnce(&mut Setup, T, &mut Event<'_>) + Send + 'static,
    ) {
        match self.handle.clone() {
            Some(handle) => {
                std::thread::spawn(move || {
                    let result = job();
                    handle.update(move |s, ev| {
                        then(s, result, ev);
                        s.refresh();
                    });
                });
            }
            None => then(self, job(), ev),
        }
    }

    /// Whether this run has something to show on the page. GNOME Initial Setup hides the pages
    /// that don't apply as it goes.
    fn shows(&self, step: Step) -> bool {
        match step {
            Step::Network => network::shows(self),
            Step::Software => software::shows(self),
            Step::Password => !account::enterprise(self),
            Step::Tailscale => tailscale::shows(self),
            Step::Phone => phone::shows(self),
            Step::ParentalControls | Step::ParentPassword => account::parental(self),
            _ => true,
        }
    }

    // By position in GNOME's order, so that `--page` can open a page this run would leave out.
    fn next_step(&self) -> Option<Step> {
        let at = self.step.place();
        let mut later = self.pages.iter().copied().filter(|s| s.place() > at);
        later.find(|s| self.shows(*s))
    }

    fn previous_step(&self) -> Option<Step> {
        let at = self.step.place();
        let mut earlier = self.pages.iter().copied().filter(|s| s.place() < at);
        earlier.rfind(|s| self.shows(*s))
    }

    /// Whether the page has what it needs for Next.
    fn complete(&self) -> bool {
        match self.step {
            Step::Network => network::complete(self),
            Step::Account => account::complete(self),
            Step::Password => password::complete(self),
            Step::ParentPassword => password::parent_complete(self),
            Step::Accounts => accounts::complete(self),
            Step::Assistant => assistant::complete(self),
            Step::Tailscale => tailscale::complete(self),
            Step::Phone => phone::complete(self),
            _ => true,
        }
    }

    /// Whether the page offers Skip while it isn't complete.
    fn skippable(&self) -> bool {
        matches!(
            self.step,
            Step::Network | Step::Accounts | Step::Tailscale | Step::Phone | Step::Assistant
        )
    }

    fn go(&mut self, step: Step, ev: &mut Event<'_>) {
        match self.step {
            Step::Tailscale => tailscale::stop(self),
            Step::Phone => phone::stop(self),
            _ => {}
        }
        self.step = step;
        self.show_step();
        self.enter(ev);
        self.refresh();
    }

    /// The page called `id`, whether or not this run has it.
    fn find(&self, id: &str) -> Option<Step> {
        Step::find(id).or_else(|| self.pages.iter().copied().find(|s| s.id() == id))
    }

    fn open(&mut self, step: Step) {
        self.step = step;
        self.show_step();
    }

    fn show_step(&mut self) {
        let step = self.step;
        self.ui.set("setup_pages", "visible-child-name", step.id());
        self.refresh();
    }

    /// Brings the header bar up to date, as GNOME Initial Setup's assistant does when a page
    /// changes its mind.
    pub fn refresh(&mut self) {
        let title = match overlays::title(self, self.step) {
            Some(theirs) => theirs.to_owned(),
            None => i18n::tr(self.step.title()),
        };
        self.ui.set("setup_title", "label", title);
        overlays::relabel(self);
        // The last page and the welcome page have no buttons of the header's own.
        let own = matches!(self.step, Step::Done | Step::Intro);
        let complete = self.complete();
        let skip = !own && !complete && self.skippable();
        let applying = self.applying;
        let back = !own && !applying && self.previous_step().is_some();
        self.ui.set("setup_back", "visible", back);
        self.ui.set("setup_cancel", "visible", applying);
        self.ui.set("setup_spinner", "visible", applying);
        self.ui.set("setup_spinner", "spinning", applying);
        self.ui.set("setup_skip", "visible", skip);
        self.ui.set("setup_forward", "visible", !own && !skip);
        self.ui
            .set("setup_forward", "sensitive", complete && !applying);
        network::show_offline(self);
        // Both pages say what a missing connection means for them.
        match self.step {
            Step::Tailscale => tailscale::sync(self),
            Step::Phone => phone::sync(self),
            _ => {}
        }
    }

    fn enter(&mut self, ev: &mut Event<'_>) {
        overlays::enter(self);
        match self.step {
            Step::Intro => {}
            Step::Welcome => language::enter(self, ev),
            Step::Keyboard => keyboard::enter(self, ev),
            Step::Network => network::enter(self, ev),
            Step::Privacy => privacy::enter(self, ev),
            Step::Timezone => timezone::enter(self, ev),
            Step::Software => software::enter(self, ev),
            Step::Account => account::enter(self, ev),
            Step::Password => password::enter(self, ev, false),
            Step::ParentalControls => parental::enter(self, ev),
            Step::ParentPassword => password::enter(self, ev, true),
            Step::Accounts => accounts::enter(self, ev),
            Step::Assistant => assistant::enter(self, ev),
            Step::Tailscale => tailscale::enter(self, ev),
            Step::Phone => phone::enter(self, ev),
            Step::Done => done::enter(self, ev),
            Step::Extra(_) => {}
        }
    }

    /// Does what the page asks before going on. False when it goes on later, by
    /// [`apply_done`](Self::apply_done).
    fn apply(&mut self, ev: &mut Event<'_>) -> bool {
        overlays::apply(self);
        match self.step {
            Step::Welcome => language::apply(self),
            Step::Keyboard => keyboard::apply(self),
            Step::Privacy => privacy::apply(self),
            Step::Timezone => timezone::apply(self),
            Step::Software => software::apply(self),
            Step::Account => return account::apply(self, ev),
            Step::Accounts => accounts::apply(self),
            Step::Assistant => assistant::apply(self),
            _ => {}
        }
        true
    }

    fn advance(&mut self, ev: &mut Event<'_>) {
        if self.applying || !self.complete() {
            return;
        }
        // Set first: what goes on later may be done before `apply` returns.
        self.applying = true;
        if self.apply(ev) {
            self.apply_done(ev, true);
        } else {
            self.refresh();
        }
    }

    fn skip(&mut self, ev: &mut Event<'_>) {
        if self.step == Step::Assistant {
            assistant::stop_omp(self);
        }
        self.leave_forward(ev);
    }

    fn leave_forward(&mut self, ev: &mut Event<'_>) {
        match self.next_step() {
            Some(next) => self.go(next, ev),
            // A run without a summary page ends after its last page.
            None => self.finish(ev),
        }
    }

    /// Ends what [`apply`](Self::apply) put off.
    pub fn apply_done(&mut self, ev: &mut Event<'_>, ok: bool) {
        if !std::mem::take(&mut self.applying) {
            return;
        }
        if ok {
            self.leave_forward(ev);
        } else {
            self.refresh();
        }
    }

    fn cancel(&mut self) {
        if std::mem::take(&mut self.applying) {
            account::cancel(self);
            self.refresh();
        }
    }

    fn back(&mut self, ev: &mut Event<'_>) {
        if let Some(previous) = self.previous_step() {
            self.go(previous, ev);
        }
    }

    /// Setup is over, though the window may stay.
    pub fn set_finished(&mut self) {
        self.finished = true;
    }

    pub fn write_stamps(&self) {
        stamps::write_in(&self.config_home, self.mode);
    }

    pub fn finish(&mut self, ev: &mut Event<'_>) {
        self.write_stamps();
        self.finished = true;
        ev.close();
    }
}

impl UiApp for Setup {
    fn ui(&mut self) -> &mut Ui {
        &mut self.ui
    }

    fn signal(&mut self, signal: &Signal, ev: &mut Event<'_>) {
        match signal.handler.as_str() {
            "next" => self.advance(ev),
            "skip" => self.skip(ev),
            "previous" => self.back(ev),
            "cancel_apply" => self.cancel(),
            "overlay_activated" => overlays::activated(self, signal, ev),
            _ => {
                let handled = match self.step {
                    Step::Intro => intro::signal(self, signal, ev),
                    Step::Welcome => language::signal(self, signal, ev),
                    Step::Keyboard => keyboard::signal(self, signal, ev),
                    Step::Network => network::signal(self, signal, ev),
                    Step::Privacy => privacy::signal(self, signal, ev),
                    Step::Timezone => timezone::signal(self, signal, ev),
                    Step::Software => software::signal(self, signal, ev),
                    Step::Account => account::signal(self, signal, ev),
                    Step::Password | Step::ParentPassword => password::signal(self, signal, ev),
                    Step::ParentalControls => parental::signal(self, signal, ev),
                    Step::Accounts => accounts::signal(self, signal, ev),
                    Step::Assistant => assistant::signal(self, signal, ev),
                    Step::Tailscale => tailscale::signal(self, signal, ev),
                    Step::Phone => phone::signal(self, signal, ev),
                    Step::Done => done::signal(self, signal, ev),
                    Step::Extra(_) => false,
                };
                if handled {
                    self.refresh();
                }
            }
        }
    }
}

impl App for Setup {
    fn view(&self, _: &ViewCx) -> Window<Self> {
        self.ui.window("window")
    }

    /// GNOME Initial Setup asks libadwaita to prefer light: dark only where the settings ask.
    fn preferences(&self, mut system: Preferences) -> Preferences {
        system.dark = self.settings.string(COLOR_SCHEME) == "prefer-dark";
        system
    }

    /// GNOME Initial Setup's mnemonics: Alt+N Next, Alt+S Skip and Alt+P Previous. On its network
    /// and time zone pages Enter goes on too, once Next would.
    fn key(&mut self, key: &adw::rune::edit::KeyEvent, ev: &mut Event<'_>) -> bool {
        let enter_goes_on = matches!(self.step, Step::Network | Step::Timezone);
        if key.key == adw::rune::edit::Key::Enter && enter_goes_on && self.complete() {
            self.advance(ev);
            return true;
        }
        let adw::rune::edit::Key::Text(text) = &key.key else {
            return false;
        };
        if !key.mods.alt {
            return false;
        }
        let shown = |s: &Self, button: &str| s.ui.bool(button, "visible");
        match text.to_lowercase().as_str() {
            "n" if shown(self, "setup_forward") => self.advance(ev),
            "s" if shown(self, "setup_skip") => self.skip(ev),
            // The welcome page's "_Start Setup".
            "s" if self.step == Step::Intro => self.leave_forward(ev),
            "p" if shown(self, "setup_back") => self.back(ev),
            "c" if matches!(self.step, Step::Password | Step::ParentPassword) => {
                password::focus_confirm(self, ev);
            }
            _ => return false,
        }
        true
    }

    fn closing(&mut self) {
        // New-account setup that was cut short runs again.
        if !self.finished && self.mode == Mode::ExistingUser {
            self.write_stamps();
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mode = if args.iter().any(|a| a == "--existing-user") {
        Mode::ExistingUser
    } else {
        Mode::NewUser
    };
    let first = tuna_overlay::option(&args, "--page");
    let extensions = tuna_overlay::all(tuna_overlay::option(&args, "--try").as_deref());
    // SAFETY: nothing else runs yet. LANGUAGE would override the language picked here.
    unsafe { std::env::remove_var("LANGUAGE") };
    let set_up = stamps::done_in(&stamps::config_home());
    let pages = steps::plan(mode, &steps::Vendor::system(), set_up);
    i18n::use_language("");
    Application::new("org.tunaos.Setup", "Initial Setup")
        .size(1024.0, 768.0)
        .run(move |handle| {
            adw::icon::add(ICONS.iter().copied());
            let mut setup = Setup::new(
                mode,
                pages,
                Settings::system().with_schema_dirs(tuna_overlay::schema_dirs()),
                Services::system(),
                Some(handle.clone()),
            );
            setup.mock = std::env::var_os("UNDER_JHBUILD").is_some();
            overlays::extend(&mut setup, &extensions);
            if let Some(first) = first.and_then(|id| setup.find(&id)) {
                setup.open(first);
            }
            handle.update(Setup::start);
            setup
        });
}

include!(concat!(env!("OUT_DIR"), "/icons.rs"));

#[cfg(test)]
mod tests {
    use adw::testing::Tester;

    use super::*;

    /// A run in `mode` with everything imitated, on `step`.
    pub fn start_in(mode: Mode, step: Step) -> Tester<Setup> {
        let pages = steps::plan(mode, &steps::Vendor::default(), false);
        start_with(mode, pages, step)
    }

    fn start_with(mode: Mode, pages: Vec<Step>, step: Step) -> Tester<Setup> {
        let mut setup = Setup::new(mode, pages, Settings::memory(), Services::fake(), None);
        setup.config_home = std::env::temp_dir().join(format!(
            "tuna-setup-test-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        setup.open(step);
        let mut t = Tester::new(setup, (1024.0, 900.0));
        t.act(Setup::start);
        t
    }

    /// A run in `mode` from its first page, with an extension of the system that has `tables`.
    pub fn start_with_extensions(mode: Mode, tables: &str) -> Tester<Setup> {
        let pages = steps::plan(mode, &steps::Vendor::default(), false);
        let mut setup = Setup::new(mode, pages, Settings::memory(), Services::fake(), None);
        setup.config_home = std::env::temp_dir().join(format!(
            "tuna-setup-test-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let extension = tuna_overlay::parse(
            &format!(
                "api = 1\nid = \"org.example.Test\"\nname = \"Test\"\n\
             capabilities = [\"extend-setup\"]\n{tables}"
            ),
            true,
        );
        let mut extension = extension.expect("valid");
        extension.tried = true;
        overlays::extend(&mut setup, &[extension]);
        let mut t = Tester::new(setup, (1024.0, 900.0));
        t.act(Setup::start);
        t
    }

    /// An existing account, with every personal page to walk, as `--page` can open any of them.
    pub fn start(step: Step) -> Tester<Setup> {
        use Step::*;
        let pages = vec![
            Welcome, Keyboard, Privacy, Timezone, Accounts, Tailscale, Phone, Assistant, Done,
        ];
        start_with(Mode::ExistingUser, pages, step)
    }

    #[test]
    fn a_complete_page_offers_next_and_not_skip() {
        let t = start(Step::Privacy);
        assert!(t.has("setup_forward"));
        assert!(!t.has("setup_skip"));
    }

    #[test]
    fn online_accounts_and_the_assistant_can_be_skipped() {
        for step in [Step::Accounts, Step::Assistant] {
            let t = start(step);
            assert!(t.has("setup_skip"), "{}", step.id());
            assert!(!t.has("setup_forward"), "{}", step.id());
        }
    }

    #[test]
    fn next_and_skip_walk_a_first_login_in_order() {
        let mut t = start_in(Mode::ExistingUser, Step::Privacy);
        let mut seen = vec![t.app().step()];
        loop {
            if t.has("setup_forward") {
                t.click("setup_forward");
            } else if t.has("setup_skip") {
                t.click("setup_skip");
            } else {
                break;
            }
            seen.push(t.app().step());
        }
        assert_eq!(
            seen,
            steps::plan(Mode::ExistingUser, &steps::Vendor::default(), false)
        );
    }

    #[test]
    fn a_first_login_after_new_account_setup_ends_without_a_second_summary() {
        let pages = steps::plan(Mode::ExistingUser, &steps::Vendor::default(), true);
        let mut t = start_with(Mode::ExistingUser, pages, Step::Assistant);
        t.click("setup_skip");
        assert!(t.app().finished());
        assert_eq!(t.app().step(), Step::Assistant);
    }

    #[test]
    fn the_first_and_last_pages_cannot_go_back() {
        assert!(!start(Step::Done).has("setup_back"));
        let first_login = |step| start_in(Mode::ExistingUser, step);
        assert!(!first_login(Step::Privacy).has("setup_back"));
        assert!(first_login(Step::Accounts).has("setup_back"));
    }

    #[test]
    fn a_page_opened_by_name_leads_on_into_the_run() {
        let mut t = start_in(Mode::ExistingUser, Step::Keyboard);
        t.click("setup_forward");
        assert_eq!(t.app().step(), Step::Privacy);
    }
}
