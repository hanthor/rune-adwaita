//! First-login setup for Tuna Desktop, made with rune-adwaita.
//!
//! `tuna-setup [--existing-user] [--page ID]` walks through the pages of GNOME Initial Setup and
//! writes its stamp files when it ends. With `--existing-user` it leaves out what was asked before
//! the account's first login, as [`Step::after_account`] describes.

mod accounts;
mod assistant;
mod dbus;
mod done;
mod gis;
mod greeting;
mod items;
mod keyboard;
mod language;
mod omp;
mod osinfo;
mod privacy;
mod stamps;
mod timezone;

use std::sync::Arc;

use adw::prelude::*;
use adw::ui::{Signal, Ui, UiApp};

pub use items::Item;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Welcome,
    Keyboard,
    Privacy,
    Timezone,
    Accounts,
    Assistant,
    Done,
}

impl Step {
    pub const ALL: [Step; 7] = [
        Step::Welcome,
        Step::Keyboard,
        Step::Privacy,
        Step::Timezone,
        Step::Accounts,
        Step::Assistant,
        Step::Done,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Step::Welcome => "welcome",
            Step::Keyboard => "keyboard",
            Step::Privacy => "privacy",
            Step::Timezone => "timezone",
            Step::Accounts => "accounts",
            Step::Assistant => "assistant",
            Step::Done => "done",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Step::Welcome => "Welcome",
            Step::Keyboard => "Typing",
            Step::Privacy => "Privacy",
            Step::Timezone => "Time Zone",
            Step::Accounts => "Connect Your Online Accounts",
            Step::Assistant => "AI Assistant",
            Step::Done => "Setup Complete",
        }
    }

    /// The pages for an account that already exists. Whatever made the account (the installer or
    /// GNOME Initial Setup) asked for language, keyboard and time zone. `gis_ran` is whether GNOME
    /// Initial Setup was that: it asks about privacy too and hands the answers to the account.
    pub fn after_account(gis_ran: bool) -> Vec<Step> {
        let mut pages = vec![Step::Accounts, Step::Assistant, Step::Done];
        if !gis_ran {
            pages.insert(0, Step::Privacy);
        }
        pages
    }

    pub fn find(id: &str) -> Option<Step> {
        Step::ALL.into_iter().find(|s| s.id() == id)
    }
}

pub struct Services {
    pub language: Arc<dyn language::Backend>,
    pub keyboard: Arc<dyn keyboard::Backend>,
    pub privacy: Arc<dyn privacy::Backend>,
    pub timezone: Arc<dyn timezone::Backend>,
    pub accounts: Arc<dyn accounts::Backend>,
    pub assistant: Arc<dyn assistant::Backend>,
}

impl Services {
    fn system() -> Self {
        Self {
            language: language::system(),
            keyboard: keyboard::system(),
            privacy: privacy::system(),
            timezone: timezone::system(),
            accounts: accounts::system(),
            assistant: assistant::system(),
        }
    }

    #[cfg(test)]
    fn fake() -> Self {
        Self {
            language: language::fake(),
            keyboard: keyboard::fake(),
            privacy: privacy::fake(),
            timezone: timezone::fake(),
            accounts: accounts::fake(),
            assistant: assistant::fake(),
        }
    }
}

pub struct Setup {
    pub ui: Ui,
    pub settings: Settings,
    pub services: Services,
    handle: Option<Handle<Setup>>,
    step: Step,
    pages: Vec<Step>,
    pub language: language::State,
    pub keyboard: keyboard::State,
    pub privacy: privacy::State,
    pub timezone: timezone::State,
    pub accounts: accounts::State,
    pub assistant: assistant::State,
    finished: bool,
    config_home: std::path::PathBuf,
}

impl Setup {
    fn new(settings: Settings, services: Services, handle: Option<Handle<Setup>>) -> Self {
        let mut setup = Self {
            ui: gis::load()
                .painter("CcTimezoneMap", timezone::paint_map)
                .painter("GisBubbleWidget", timezone::paint_bubble),
            settings,
            services,
            handle,
            step: Step::Welcome,
            pages: Step::ALL.to_vec(),
            language: Default::default(),
            keyboard: Default::default(),
            privacy: Default::default(),
            timezone: Default::default(),
            accounts: Default::default(),
            assistant: Default::default(),
            finished: false,
            config_home: stamps::config_home(),
        };
        language::wire(&mut setup.ui);
        keyboard::wire(&mut setup.ui);
        done::wire(&mut setup.ui);
        setup.show_step();
        setup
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
                    handle.update(move |s, ev| then(s, result, ev));
                });
            }
            None => then(self, job(), ev),
        }
    }

    fn go(&mut self, step: Step, ev: &mut Event<'_>) {
        self.step = step;
        self.show_step();
        self.enter(ev);
    }

    fn open(&mut self, step: Step) {
        self.step = step;
        self.show_step();
    }

    /// Walks only `pages`, from the first of them.
    fn limit_to(&mut self, pages: Vec<Step>) {
        let first = pages[0];
        self.pages = pages;
        self.open(first);
    }

    fn next_step(&self) -> Option<Step> {
        let at = self.pages.iter().position(|s| *s == self.step)?;
        self.pages.get(at + 1).copied()
    }

    fn previous_step(&self) -> Option<Step> {
        let at = self.pages.iter().position(|s| *s == self.step)?;
        at.checked_sub(1).map(|i| self.pages[i])
    }

    fn show_step(&mut self) {
        let step = self.step;
        self.ui.set("setup_pages", "visible-child-name", step.id());
        self.ui.set("setup_title", "label", step.title());
        self.ui.set(
            "setup_back",
            "visible",
            self.previous_step().is_some() && step != Step::Done,
        );
        self.ui.set("setup_skip", "visible", step != Step::Done);
        self.ui.set("setup_forward", "visible", step != Step::Done);
        self.refresh_forward();
    }

    pub fn refresh_forward(&mut self) {
        let can = self.can_continue();
        self.ui.set("setup_forward", "sensitive", can);
    }

    fn enter(&mut self, ev: &mut Event<'_>) {
        match self.step {
            Step::Welcome => language::enter(self, ev),
            Step::Keyboard => keyboard::enter(self, ev),
            Step::Privacy => privacy::enter(self, ev),
            Step::Timezone => timezone::enter(self, ev),
            Step::Accounts => accounts::enter(self, ev),
            Step::Assistant => assistant::enter(self, ev),
            Step::Done => done::enter(self, ev),
        }
    }

    fn leave(&mut self, apply: bool) {
        if !apply {
            if self.step == Step::Assistant {
                assistant::stop_omp(self);
            }
            return;
        }
        match self.step {
            Step::Welcome => language::apply(self),
            Step::Keyboard => keyboard::apply(self),
            Step::Privacy => privacy::apply(self),
            Step::Timezone => timezone::apply(self),
            Step::Accounts => accounts::apply(self),
            Step::Assistant => assistant::apply(self),
            Step::Done => {}
        }
    }

    fn advance(&mut self, apply: bool, ev: &mut Event<'_>) {
        self.leave(apply);
        if let Some(next) = self.next_step() {
            self.go(next, ev);
        }
    }

    fn back(&mut self, ev: &mut Event<'_>) {
        if let Some(previous) = self.previous_step() {
            self.go(previous, ev);
        }
    }

    pub fn finish(&mut self, ev: &mut Event<'_>) {
        stamps::write_all_in(&self.config_home);
        self.finished = true;
        ev.close();
    }

    fn can_continue(&self) -> bool {
        match self.step {
            Step::Welcome => language::can_continue(self),
            Step::Keyboard => keyboard::can_continue(self),
            Step::Timezone => timezone::can_continue(self),
            Step::Assistant => assistant::can_continue(self),
            _ => true,
        }
    }
}

impl UiApp for Setup {
    fn ui(&mut self) -> &mut Ui {
        &mut self.ui
    }

    fn signal(&mut self, signal: &Signal, ev: &mut Event<'_>) {
        match signal.handler.as_str() {
            "next" => self.advance(true, ev),
            "skip" => self.advance(false, ev),
            "previous" => self.back(ev),
            _ => {
                let handled = match self.step {
                    Step::Welcome => language::signal(self, signal, ev),
                    Step::Keyboard => keyboard::signal(self, signal, ev),
                    Step::Privacy => privacy::signal(self, signal, ev),
                    Step::Timezone => timezone::signal(self, signal, ev),
                    Step::Accounts => accounts::signal(self, signal, ev),
                    Step::Assistant => assistant::signal(self, signal, ev),
                    Step::Done => done::signal(self, signal, ev),
                };
                if handled {
                    self.refresh_forward();
                }
            }
        }
    }
}

impl App for Setup {
    fn view(&self, _: &ViewCx) -> Window<Self> {
        self.ui.window("window")
    }

    fn closing(&mut self) {
        if !self.finished {
            stamps::write_all_in(&self.config_home);
        }
    }
}

fn main() {
    let first = std::env::args()
        .skip_while(|a| a != "--page")
        .nth(1)
        .and_then(|id| Step::find(&id));
    let existing_user = std::env::args().any(|a| a == "--existing-user");
    Application::new("org.tunaos.Setup", "Initial Setup")
        .size(800.0, 600.0)
        .run(move |handle| {
            adw::icon::add(ICONS.iter().copied());
            let mut setup =
                Setup::new(Settings::system(), Services::system(), Some(handle.clone()));
            if existing_user && first.is_none() {
                let gis_ran = setup.config_home.join(stamps::DONE).exists();
                setup.limit_to(Step::after_account(gis_ran));
            } else {
                setup.open(first.unwrap_or(Step::Welcome));
            }
            handle.update(Setup::enter);
            setup
        });
}

include!(concat!(env!("OUT_DIR"), "/icons.rs"));

#[cfg(test)]
mod tests {
    use adw::testing::Tester;

    use super::*;

    pub fn start(step: Step) -> Tester<Setup> {
        let mut setup = Setup::new(Settings::memory(), Services::fake(), None);
        setup.config_home =
            std::env::temp_dir().join(format!("tuna-setup-test-{}", std::process::id()));
        setup.open(step);
        let mut t = Tester::new(setup, (800.0, 700.0));
        t.act(|s, ev| s.enter(ev));
        t
    }

    #[test]
    fn every_page_but_the_last_is_skippable() {
        for step in Step::ALL {
            let t = start(step);
            assert_eq!(t.has("setup_skip"), step != Step::Done, "{}", step.id());
        }
    }

    #[test]
    fn next_walks_the_pages_in_order() {
        let mut t = start(Step::Welcome);
        let mut seen = vec![t.app().step()];
        while t.has("setup_forward") {
            t.click("setup_forward");
            seen.push(t.app().step());
        }
        assert_eq!(seen, Step::ALL);
    }

    fn walk(t: &mut Tester<Setup>) -> Vec<Step> {
        let mut seen = vec![t.app().step()];
        while t.has("setup_forward") {
            t.click("setup_forward");
            seen.push(t.app().step());
        }
        seen
    }

    #[test]
    fn an_existing_user_is_not_asked_twice() {
        for (gis_ran, pages) in [
            (
                false,
                vec![Step::Privacy, Step::Accounts, Step::Assistant, Step::Done],
            ),
            (true, vec![Step::Accounts, Step::Assistant, Step::Done]),
        ] {
            let mut t = start(Step::Welcome);
            t.act(|s, ev| {
                s.limit_to(Step::after_account(gis_ran));
                s.enter(ev);
            });
            assert!(!t.has("setup_back"));
            assert_eq!(walk(&mut t), pages);
        }
    }

    #[test]
    fn the_last_page_cannot_go_back() {
        assert!(!start(Step::Done).has("setup_back"));
        assert!(!start(Step::Welcome).has("setup_back"));
        assert!(start(Step::Keyboard).has("setup_back"));
    }
}
