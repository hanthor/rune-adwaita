//! First-login setup for Tuna Desktop, made with rune-adwaita.
//!
//! `tuna-setup [--existing-user] [--page ID]` walks through the pages of GNOME Initial Setup's
//! first-login mode and writes its stamp files when it ends.

mod accounts;
mod assistant;
mod dbus;
mod done;
mod greeting;
mod header;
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

    pub fn find(id: &str) -> Option<Step> {
        Step::ALL.into_iter().find(|s| s.id() == id)
    }

    fn position(self) -> usize {
        Step::ALL.iter().position(|s| *s == self).unwrap_or(0)
    }

    fn next(self) -> Option<Step> {
        Step::ALL.get(self.position() + 1).copied()
    }

    fn previous(self) -> Option<Step> {
        self.position().checked_sub(1).map(|i| Step::ALL[i])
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
    pub settings: Settings,
    pub services: Services,
    handle: Option<Handle<Setup>>,
    step: Step,
    pub language: language::State,
    pub keyboard: keyboard::State,
    pub privacy: privacy::State,
    pub timezone: timezone::State,
    pub accounts: accounts::State,
    pub assistant: assistant::State,
    finished: bool,
}

impl Setup {
    fn new(settings: Settings, services: Services, handle: Option<Handle<Setup>>) -> Self {
        Self {
            settings,
            services,
            handle,
            step: Step::Welcome,
            language: Default::default(),
            keyboard: Default::default(),
            privacy: Default::default(),
            timezone: Default::default(),
            accounts: Default::default(),
            assistant: Default::default(),
            finished: false,
        }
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
        self.enter(ev);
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
        if let Some(next) = self.step.next() {
            self.go(next, ev);
        }
    }

    fn back(&mut self, ev: &mut Event<'_>) {
        if let Some(previous) = self.step.previous() {
            self.go(previous, ev);
        }
    }

    pub fn finish(&mut self, ev: &mut Event<'_>) {
        stamps::write_all();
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

    fn body(&self) -> Container<Setup> {
        match self.step {
            Step::Welcome => language::view(self),
            Step::Keyboard => keyboard::view(self),
            Step::Privacy => privacy::view(self),
            Step::Timezone => timezone::view(self),
            Step::Accounts => accounts::view(self),
            Step::Assistant => assistant::view(self),
            Step::Done => done::view(self),
        }
    }
}

impl App for Setup {
    fn view(&self, _: &ViewCx) -> Window<Self> {
        let step = self.step;
        let mut page = Page::content(step.title(), self.body()).without_window_buttons();
        if step.previous().is_some() && step != Step::Done {
            page = page.header_start(
                Button::new("back", "Previous").on_press(|s: &mut Setup, ev| s.back(ev)),
            );
        }
        if step != Step::Done {
            page = page
                .header_end(
                    Button::new("skip", "Skip").on_press(|s: &mut Setup, ev| s.advance(false, ev)),
                )
                .header_end(
                    Button::new("next", "Next")
                        .style(ButtonStyle::Suggested)
                        .enabled(self.can_continue())
                        .on_press(|s: &mut Setup, ev| s.advance(true, ev)),
                );
        }
        Window::new(page)
    }

    fn closing(&mut self) {
        if !self.finished {
            stamps::write_all();
        }
    }
}

fn main() {
    let first = std::env::args()
        .skip_while(|a| a != "--page")
        .nth(1)
        .and_then(|id| Step::find(&id));
    Application::new("org.tunaos.Setup", "Initial Setup")
        .size(800.0, 600.0)
        .run(move |handle| {
            adw::icon::add(ICONS.iter().copied());
            let mut setup =
                Setup::new(Settings::system(), Services::system(), Some(handle.clone()));
            setup.step = first.unwrap_or(Step::Welcome);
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
        setup.step = step;
        Tester::new(setup, (800.0, 700.0))
    }

    #[test]
    fn every_page_but_the_last_is_skippable() {
        for step in Step::ALL {
            let t = start(step);
            assert_eq!(t.has("skip"), step != Step::Done, "{}", step.id());
        }
    }

    #[test]
    fn next_walks_the_pages_in_order() {
        let mut t = start(Step::Welcome);
        let mut seen = vec![t.app().step()];
        while t.has("next") {
            t.click("next");
            seen.push(t.app().step());
        }
        assert_eq!(seen, Step::ALL);
    }

    #[test]
    fn the_last_page_cannot_go_back() {
        assert!(!start(Step::Done).has("back"));
        assert!(!start(Step::Welcome).has("back"));
        assert!(start(Step::Keyboard).has("back"));
    }
}
