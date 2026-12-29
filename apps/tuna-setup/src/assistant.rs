use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use adw::prelude::*;

use crate::Setup;
use crate::header::page_header;
use crate::omp::{self, Provider, Session};

const DEFAULT_AGENT: Key = Key::new("org.tuna.shell", "default-agent");

enum Source {
    App(&'static str),
    Program(&'static str),
}

struct Agent {
    id: &'static str,
    name: &'static str,
    source: Source,
}

const fn app(id: &'static str, name: &'static str, app_id: &'static str) -> Agent {
    Agent {
        id,
        name,
        source: Source::App(app_id),
    }
}

const fn cli(id: &'static str, name: &'static str, program: &'static str) -> Agent {
    Agent {
        id,
        name,
        source: Source::Program(program),
    }
}

const APPS: [Agent; 4] = [
    app("agents", "Agents", "org.tunaos.Agents"),
    app("claude-desktop", "Claude", "com.anthropic.ClaudeDesktop"),
    app("codex-desktop", "ChatGPT / Codex", "com.openai.ChatGPT"),
    app("antigravity", "Antigravity", "com.google.Antigravity"),
];

const CLIS: [Agent; 10] = [
    cli("omp", "Oh My Pi", "omp"),
    cli("claude", "Claude Code", "claude"),
    cli("codex", "Codex", "codex"),
    cli("gemini", "Gemini CLI", "gemini"),
    cli("opencode", "OpenCode", "opencode"),
    cli("copilot", "GitHub Copilot CLI", "copilot"),
    cli("agy", "Antigravity", "agy"),
    cli("crush", "Crush", "crush"),
    cli("grok", "Grok", "grok"),
    cli("pi", "Pi", "pi"),
];

const AGENTS_APP: &str = "org.tunaos.Agents";
const SIGN_IN_AGENTS: [&str; 2] = ["agents", "omp"];

pub trait Backend: Send + Sync {
    fn app_installed(&self, app_id: &str) -> bool;
    fn program_path(&self, program: &str) -> Option<PathBuf>;
    fn open_uri(&self, uri: &str);
    fn start_agents_setup(&self) -> Result<(), String>;
    fn start_omp(&self, program: &Path, lines: omp::Lines) -> Result<Box<dyn Session>, String>;
}

struct System;

pub fn system() -> Arc<dyn Backend> {
    Arc::new(System)
}

impl Backend for System {
    fn app_installed(&self, app_id: &str) -> bool {
        gio::DesktopAppInfo::new(&format!("{app_id}.desktop")).is_some()
    }

    fn program_path(&self, program: &str) -> Option<PathBuf> {
        gio::glib::find_program_in_path(program)
    }

    fn open_uri(&self, uri: &str) {
        let uri = uri.to_owned();
        std::thread::spawn(move || {
            if let Err(e) = gio::AppInfo::launch_default_for_uri(&uri, gio::AppLaunchContext::NONE)
            {
                eprintln!("Couldn’t open {uri}: {}", e.message());
            }
        });
    }

    fn start_agents_setup(&self) -> Result<(), String> {
        let mut child = Command::new("flatpak")
            .args(["run", AGENTS_APP, "--setup"])
            .spawn()
            .map_err(|e| e.to_string())?;
        std::thread::spawn(move || child.wait());
        Ok(())
    }

    fn start_omp(&self, program: &Path, lines: omp::Lines) -> Result<Box<dyn Session>, String> {
        omp::spawn(program, lines)
    }
}

#[cfg(test)]
#[derive(Default)]
pub struct Fake {
    apps: Vec<&'static str>,
    programs: Vec<&'static str>,
    sent: Arc<std::sync::Mutex<Vec<String>>>,
    opened: std::sync::Mutex<Vec<String>>,
    agents_setups: std::sync::atomic::AtomicU32,
}

#[cfg(test)]
struct FakeSession(Arc<std::sync::Mutex<Vec<String>>>);

#[cfg(test)]
impl Session for FakeSession {
    fn send(&mut self, line: &str) {
        self.0.lock().unwrap().push(line.to_owned());
    }
}

#[cfg(test)]
impl Backend for Fake {
    fn app_installed(&self, app_id: &str) -> bool {
        self.apps.contains(&app_id)
    }

    fn program_path(&self, program: &str) -> Option<PathBuf> {
        self.programs
            .contains(&program)
            .then(|| PathBuf::from("/usr/bin").join(program))
    }

    fn open_uri(&self, uri: &str) {
        self.opened.lock().unwrap().push(uri.to_owned());
    }

    fn start_agents_setup(&self) -> Result<(), String> {
        self.agents_setups
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(())
    }

    fn start_omp(&self, _: &Path, _: omp::Lines) -> Result<Box<dyn Session>, String> {
        Ok(Box::new(FakeSession(self.sent.clone())))
    }
}

#[cfg(test)]
pub fn fake() -> Arc<dyn Backend> {
    Arc::new(Fake::default())
}

#[derive(Default)]
struct Found {
    installed: Vec<&'static str>,
    omp: Option<PathBuf>,
}

fn probe(backend: &dyn Backend) -> Found {
    let installed = |agent: &&Agent| match agent.source {
        Source::App(app_id) => backend.app_installed(app_id),
        Source::Program(program) => backend.program_path(program).is_some(),
    };
    Found {
        installed: APPS
            .iter()
            .chain(&CLIS)
            .filter(installed)
            .map(|a| a.id)
            .collect(),
        omp: backend.program_path("omp"),
    }
}

#[derive(Default)]
struct Status {
    busy: bool,
    text: String,
}

struct Login {
    request: String,
    provider: String,
}

struct Prompt {
    request: String,
    title: String,
    placeholder: String,
    secret: bool,
    text: String,
}

#[derive(Default)]
struct SignIn {
    session: Option<Box<dyn Session>>,
    generation: u64,
    ready: bool,
    outbox: Vec<String>,
    serial: u64,
    providers: Vec<Provider>,
    provider: String,
    listing: Option<String>,
    login: Option<Login>,
    prompt: Option<Prompt>,
    status: Status,
}

#[derive(Default)]
pub struct State {
    found: Found,
    chosen: Option<&'static str>,
    sign_in: SignIn,
}

impl State {
    fn offers_sign_in(&self) -> bool {
        self.found.omp.is_some() && self.chosen.is_some_and(|id| SIGN_IN_AGENTS.contains(&id))
    }
}

pub fn enter(app: &mut Setup, ev: &mut adw::Event<'_>) {
    let backend = app.services.assistant.clone();
    app.background(
        ev,
        move || probe(backend.as_ref()),
        |s, found, _| {
            s.assistant.found = found;
            if s.assistant.offers_sign_in() {
                list_providers(s, true);
            }
        },
    );
}

pub fn apply(app: &mut Setup) {
    if !app.settings.has(DEFAULT_AGENT) {
        return;
    }
    match app.assistant.chosen {
        Some(id) => app.settings.set_string(DEFAULT_AGENT, id),
        None => {
            app.settings.reset(DEFAULT_AGENT);
            true
        }
    };
    stop_omp(app);
}

pub fn can_continue(_: &Setup) -> bool {
    true
}

fn choose(app: &mut Setup, agent: Option<&'static str>) {
    app.assistant.chosen = agent;
    if app.assistant.offers_sign_in() && app.assistant.sign_in.providers.is_empty() {
        list_providers(app, true);
    }
}

fn next_request(sign_in: &mut SignIn) -> String {
    sign_in.serial += 1;
    format!("gis-{}", sign_in.serial)
}

fn say(sign_in: &mut SignIn, busy: bool, text: impl Into<String>) {
    sign_in.status = Status {
        busy,
        text: text.into(),
    };
}

fn start_omp(app: &mut Setup) -> bool {
    let Some(program) = app.assistant.found.omp.clone() else {
        return false;
    };
    let sign_in = &mut app.assistant.sign_in;
    sign_in.generation += 1;
    sign_in.ready = false;
    sign_in.outbox.clear();
    let generation = sign_in.generation;
    let handle = app.handle();
    let lines: omp::Lines = Box::new(move |line| {
        if let Some(handle) = &handle {
            handle.update(move |s, ev| received(s, generation, line, ev));
        }
    });
    match app.services.assistant.start_omp(&program, lines) {
        Ok(session) => {
            app.assistant.sign_in.session = Some(session);
            true
        }
        Err(e) => {
            eprintln!("Couldn’t start omp: {e}");
            say(
                &mut app.assistant.sign_in,
                false,
                "Could not start Oh My Pi.",
            );
            false
        }
    }
}

pub fn stop_omp(app: &mut Setup) {
    let sign_in = &mut app.assistant.sign_in;
    sign_in.generation += 1;
    sign_in.session = None;
    sign_in.ready = false;
    sign_in.outbox.clear();
    sign_in.listing = None;
    sign_in.login = None;
    sign_in.prompt = None;
    sign_in.status.busy = false;
}

fn send(app: &mut Setup, line: String) -> bool {
    if app.assistant.sign_in.session.is_none() && !start_omp(app) {
        return false;
    }
    let sign_in = &mut app.assistant.sign_in;
    match (&mut sign_in.session, sign_in.ready) {
        (Some(session), true) => session.send(&line),
        _ => sign_in.outbox.push(line),
    }
    true
}

fn reply_cancelled(app: &mut Setup, request: &str) {
    if app.assistant.sign_in.session.is_some() {
        send(app, omp::cancelled_reply(request));
    }
}

fn list_providers(app: &mut Setup, announce: bool) {
    let sign_in = &mut app.assistant.sign_in;
    if sign_in.listing.is_some() {
        return;
    }
    let id = next_request(sign_in);
    sign_in.listing = Some(id.clone());
    if announce {
        say(sign_in, true, "Looking for providers…");
    }
    if !send(app, omp::list_providers_request(&id)) {
        app.assistant.sign_in.listing = None;
    }
}

fn start_login(app: &mut Setup) {
    if app.assistant.sign_in.login.is_some() {
        stop_omp(app);
        say(&mut app.assistant.sign_in, false, "Sign-in cancelled.");
        return;
    }
    let sign_in = &mut app.assistant.sign_in;
    let chosen = sign_in.provider.clone();
    let Some(provider) = sign_in.providers.iter().find(|p| p.id == chosen).cloned() else {
        return;
    };
    let request = next_request(sign_in);
    say(sign_in, true, format!("Signing in to {}…", provider.name));
    sign_in.login = Some(Login {
        request: request.clone(),
        provider: provider.name,
    });
    if !send(app, omp::login_request(&request, &provider.id)) {
        app.assistant.sign_in.login = None;
    }
}

pub fn received(app: &mut Setup, generation: u64, line: Option<String>, _: &mut adw::Event<'_>) {
    if generation != app.assistant.sign_in.generation {
        return;
    }
    match line {
        Some(line) => handle(app, omp::parse(&line)),
        None => {
            let sign_in = &app.assistant.sign_in;
            let waiting = sign_in.login.is_some() || sign_in.listing.is_some();
            stop_omp(app);
            if waiting {
                say(
                    &mut app.assistant.sign_in,
                    false,
                    "Oh My Pi stopped unexpectedly.",
                );
            }
        }
    }
}

fn handle(app: &mut Setup, event: omp::Event) {
    use omp::Event::*;
    let signing_in = app.assistant.sign_in.login.is_some();
    match event {
        Ready => {
            let sign_in = &mut app.assistant.sign_in;
            sign_in.ready = true;
            let queued = std::mem::take(&mut sign_in.outbox);
            for line in queued {
                send(app, line);
            }
        }
        Response { id, outcome } => {
            let sign_in = &app.assistant.sign_in;
            if sign_in.listing.as_deref() == Some(&id) {
                providers_received(app, outcome);
            } else if sign_in.login.as_ref().is_some_and(|l| l.request == id) {
                login_finished(app, outcome);
            }
        }
        OpenUrl { url, instructions } if signing_in => {
            app.services.assistant.open_uri(&url);
            let text =
                instructions.unwrap_or_else(|| "Continue signing in in your web browser.".into());
            say(&mut app.assistant.sign_in, true, text);
        }
        Input {
            id,
            title,
            placeholder,
            secret,
        } if signing_in => {
            if app.assistant.sign_in.prompt.is_some() {
                reply_cancelled(app, &id);
            } else {
                let text = String::new();
                app.assistant.sign_in.prompt = Some(Prompt {
                    request: id,
                    title,
                    placeholder,
                    secret,
                    text,
                });
            }
        }
        Input { id, .. } | Unsupported { id } => reply_cancelled(app, &id),
        Notify(message) if signing_in => say(&mut app.assistant.sign_in, true, message),
        Withdrawn { id } => {
            let sign_in = &mut app.assistant.sign_in;
            if sign_in.prompt.as_ref().is_some_and(|p| p.request == id) {
                sign_in.prompt = None;
            }
        }
        OpenUrl { .. } | Notify(_) | Ignored => {}
    }
}

fn providers_received(app: &mut Setup, outcome: Result<serde_json::Value, String>) {
    let sign_in = &mut app.assistant.sign_in;
    sign_in.listing = None;
    let Ok(data) = outcome else {
        return say(
            sign_in,
            false,
            "Could not list the providers to sign in to.",
        );
    };
    sign_in.providers = omp::providers(&data);
    if !sign_in.providers.iter().any(|p| p.id == sign_in.provider) {
        sign_in.provider = sign_in
            .providers
            .first()
            .map(|p| p.id.clone())
            .unwrap_or_default();
    }
    if sign_in.providers.is_empty() {
        say(sign_in, false, "There are no providers to sign in to.");
    } else if sign_in.status.busy {
        say(sign_in, false, "");
    }
}

fn login_finished(app: &mut Setup, outcome: Result<serde_json::Value, String>) {
    let sign_in = &mut app.assistant.sign_in;
    let provider = sign_in.login.take().map(|l| l.provider).unwrap_or_default();
    sign_in.prompt = None;
    match outcome {
        Ok(_) => {
            say(sign_in, false, format!("Signed in to {provider}."));
            list_providers(app, false);
        }
        Err(e) => say(
            sign_in,
            false,
            format!("Could not sign in to {provider}: {e}"),
        ),
    }
}

fn answer_prompt(app: &mut Setup, accept: bool) {
    let Some(prompt) = app.assistant.sign_in.prompt.take() else {
        return;
    };
    if accept {
        send(app, omp::input_reply(&prompt.request, &prompt.text));
    } else {
        reply_cancelled(app, &prompt.request);
    }
}

fn view_in_software(agent: &Agent, app_id: &'static str) -> Button<Setup> {
    Button::new(format!("software-{}", agent.id), "View in Software").on_press(
        move |s: &mut Setup, _| {
            s.services
                .assistant
                .open_uri(&format!("appstream://{app_id}"))
        },
    )
}

fn choice_row(state: &State, agent: &Agent, recommended: bool) -> RadioRow<Setup> {
    let installed = state.found.installed.contains(&agent.id);
    let id = agent.id;
    let subtitle = match (&agent.source, installed, recommended) {
        (Source::Program(program), ..) => (*program).to_owned(),
        (_, true, true) => "Recommended".into(),
        (_, true, false) => String::new(),
        (_, false, true) => {
            "Recommended. Not installed: you can get it from Software later.".into()
        }
        (_, false, false) => "Not installed: you can get it from Software later.".into(),
    };
    let row = RadioRow::new(format!("agent-{id}"), agent.name)
        .subtitle(subtitle)
        .active(state.chosen == Some(id))
        .on_activated(move |s: &mut Setup, _| {
            if installed {
                choose(s, Some(id));
            }
        });
    match agent.source {
        Source::App(app_id) if !installed => row.suffix(view_in_software(agent, app_id)),
        _ => row,
    }
}

fn agents_group(state: &State) -> PreferencesGroup<Setup> {
    let apps = APPS
        .iter()
        .enumerate()
        .map(|(i, agent)| choice_row(state, agent, i == 0));
    let none = RadioRow::new("agent-none", "None")
        .subtitle("No agent features")
        .active(state.chosen.is_none())
        .on_activated(|s: &mut Setup, _| choose(s, None));
    apps.fold(PreferencesGroup::new().title("Assistant"), |g, row| {
        g.row(row)
    })
    .row(none)
}

fn command_line_group(state: &State) -> Option<PreferencesGroup<Setup>> {
    let found: Vec<_> = CLIS
        .iter()
        .filter(|a| state.found.installed.contains(&a.id))
        .collect();
    if found.is_empty() {
        return None;
    }
    let group = PreferencesGroup::new()
        .title("Command-Line Agents")
        .description("Found on this computer. They open in a terminal.");
    Some(
        found
            .into_iter()
            .fold(group, |g, agent| g.row(choice_row(state, agent, false))),
    )
}

fn agents_setup_group() -> PreferencesGroup<Setup> {
    let open = Button::new("agents-setup", "Set Up").on_press(|s: &mut Setup, ev| {
        if s.services.assistant.start_agents_setup().is_err() {
            ev.toast("Couldn’t start the Agents setup");
        }
    });
    PreferencesGroup::new().row(
        ActionRow::new("agents-setup-row", "Agents Setup")
            .subtitle("Finish setting up the Agents app")
            .button(open),
    )
}

fn status_line(status: &Status) -> Container<Setup> {
    let line = hbox::<Setup>(8.0).centered();
    let line = if status.busy {
        line.child(Spinner::new(16.0))
    } else {
        line
    };
    line.child(Label::new(status.text.clone()).dimmed())
}

fn prompt_view(prompt: &Prompt) -> Container<Setup> {
    let mut field = Entry::new("prompt-entry", prompt.title.clone(), prompt.text.clone())
        .placeholder(prompt.placeholder.clone())
        .on_change(|s: &mut Setup, text, _| {
            if let Some(prompt) = &mut s.assistant.sign_in.prompt {
                prompt.text = text;
            }
        });
    if prompt.secret {
        field = field.secret();
    }
    let answers = hbox::<Setup>(12.0)
        .centered()
        .child(
            Button::new("prompt-cancel", "Cancel")
                .on_press(|s: &mut Setup, _| answer_prompt(s, false)),
        )
        .child(
            Button::new("prompt-continue", "Continue")
                .style(ButtonStyle::Suggested)
                .on_press(|s: &mut Setup, _| answer_prompt(s, true)),
        );
    vbox::<Setup>(12.0)
        .child(Label::new(prompt.title.clone()))
        .child(field)
        .child(answers)
}

fn sign_in_view(sign_in: &SignIn) -> Container<Setup> {
    let signing_in = sign_in.login.is_some();
    let choices = sign_in.providers.iter().map(|p| {
        let label = if p.signed_in {
            format!("{} (signed in)", p.name)
        } else {
            p.name.clone()
        };
        adw::Choice::new(p.id.clone(), label)
    });
    let providers = ComboRow::new("provider", "Provider", choices)
        .selected(sign_in.provider.clone())
        .enabled(!signing_in && !sign_in.providers.is_empty())
        .on_select(|s: &mut Setup, id, _| s.assistant.sign_in.provider = id);
    let button = ButtonRow::new(
        "sign-in",
        if signing_in {
            "Cancel Sign-In"
        } else {
            "Sign In"
        },
    )
    .enabled(signing_in || !sign_in.providers.is_empty())
    .on_activated(|s: &mut Setup, _| start_login(s));
    let group = PreferencesGroup::new()
        .title("Sign In")
        .description(
            "Optionally sign in to a model provider now. Your sign-in is kept in your home folder.",
        )
        .row(providers)
        .row(button);
    let mut view = vbox::<Setup>(12.0).child(group);
    if let Some(prompt) = &sign_in.prompt {
        view = view.child(prompt_view(prompt));
    }
    view.child(status_line(&sign_in.status))
}

pub fn view(app: &Setup) -> Container<Setup> {
    let state = &app.assistant;
    let mut groups = vbox::<Setup>(18.0)
        .child(page_header(
            "system-run-symbolic",
            "AI Assistant",
            "Choose an assistant to help with tasks on this computer. Agent features stay off unless you choose one.",
        ))
        .child(agents_group(state));
    if let Some(group) = command_line_group(state) {
        groups = groups.child(group);
    }
    if state.chosen == Some("agents") {
        groups = groups.child(agents_setup_group());
    }
    if state.offers_sign_in() {
        groups = groups.child(sign_in_view(&state.sign_in));
    }
    let footer = Label::new("Apps that are not installed can be installed later from Software. Nothing is installed now.")
        .dimmed()
        .centered();
    vbox::<Setup>(18.0)
        .margin(12.0, 24.0)
        .child(Clamp::new(groups).max_width(420.0))
        .child(footer)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::Ordering;

    use adw::testing::Tester;

    use super::*;
    use crate::{Services, Step};

    fn fake_with(apps: &[&'static str], programs: &[&'static str]) -> Arc<Fake> {
        Arc::new(Fake {
            apps: apps.to_vec(),
            programs: programs.to_vec(),
            ..Default::default()
        })
    }

    fn assistant_page(fake: &Arc<Fake>) -> Tester<Setup> {
        let mut setup = Setup::new(Settings::memory(), Services::fake(), None);
        setup.step = Step::Assistant;
        let mut t = Tester::new(setup, (800.0, 2400.0));
        let backend = fake.clone();
        t.act(move |s, ev| {
            s.services.assistant = backend;
            enter(s, ev);
        });
        t
    }

    fn feed(t: &mut Tester<Setup>, line: &str) {
        let generation = t.app().assistant.sign_in.generation;
        t.act(|s, ev| received(s, generation, Some(line.to_owned()), ev));
    }

    fn sent(fake: &Fake) -> Vec<serde_json::Value> {
        let lines = fake.sent.lock().unwrap();
        lines
            .iter()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }

    fn default_agent_written(t: &Tester<Setup>) -> Option<Option<String>> {
        let settings = &t.app().settings;
        settings.has(DEFAULT_AGENT).then(|| {
            settings
                .is_set(DEFAULT_AGENT)
                .then(|| settings.string(DEFAULT_AGENT))
        })
    }

    #[test]
    fn none_is_the_default_and_next_writes_nothing() {
        let mut t = assistant_page(&fake_with(&["org.tunaos.Agents"], &[]));
        assert_eq!(t.app().assistant.chosen, None);
        t.click("setup_forward");
        assert_eq!(t.app().step(), Step::Done);
        if let Some(written) = default_agent_written(&t) {
            assert_eq!(written, None);
        }
    }

    #[test]
    fn choosing_agents_then_next_writes_the_default_agent() {
        let mut t = assistant_page(&fake_with(&["org.tunaos.Agents"], &[]));
        t.click("agent-agents");
        t.click("setup_forward");
        if let Some(written) = default_agent_written(&t) {
            assert_eq!(written.as_deref(), Some("agents"));
        }
    }

    #[test]
    fn skipping_writes_nothing() {
        let mut t = assistant_page(&fake_with(&["org.tunaos.Agents"], &[]));
        t.click("agent-agents");
        t.click("setup_skip");
        if let Some(written) = default_agent_written(&t) {
            assert_eq!(written, None);
        }
    }

    #[test]
    fn agents_that_are_not_installed_cannot_be_chosen_but_open_the_software_centre() {
        let fake = fake_with(&[], &["claude"]);
        let mut t = assistant_page(&fake);
        t.click("agent-agents");
        assert_eq!(t.app().assistant.chosen, None);
        t.click("software-agents");
        assert_eq!(
            *fake.opened.lock().unwrap(),
            ["appstream://org.tunaos.Agents"]
        );
        assert!(t.has("agent-claude"));
        assert!(!t.has("agent-gemini"));
        t.click("agent-claude");
        assert_eq!(t.app().assistant.chosen, Some("claude"));
    }

    #[test]
    fn agents_setup_is_handed_off() {
        let fake = fake_with(&["org.tunaos.Agents"], &[]);
        let mut t = assistant_page(&fake);
        assert!(!t.has("agents-setup"));
        t.click("agent-agents");
        t.click("agents-setup");
        assert_eq!(fake.agents_setups.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn sign_in_is_offered_to_omp_and_agents_only_when_omp_exists() {
        let mut t = assistant_page(&fake_with(&["org.tunaos.Agents"], &["claude"]));
        t.click("agent-agents");
        assert!(!t.has("sign-in"));

        let mut t = assistant_page(&fake_with(&["org.tunaos.Agents"], &["omp", "claude"]));
        assert!(!t.has("sign-in"));
        t.click("agent-claude");
        assert!(!t.has("sign-in"));
        t.click("agent-omp");
        assert!(t.has("sign-in"));
    }

    #[test]
    fn signing_in_through_omp() {
        let fake = fake_with(&[], &["omp"]);
        let mut t = assistant_page(&fake);
        t.click("agent-omp");
        assert!(
            sent(&fake).is_empty(),
            "nothing is written before omp is ready"
        );

        feed(&mut t, r#"{"type":"ready"}"#);
        assert_eq!(
            sent(&fake),
            [serde_json::json!({"id": "gis-1", "type": "get_login_providers"})]
        );

        feed(
            &mut t,
            r#"{"type":"response","id":"gis-1","success":true,"data":{"providers":[{"id":"anthropic","name":"Anthropic","available":true}]}}"#,
        );
        t.click("sign-in");
        assert_eq!(
            sent(&fake)[1],
            serde_json::json!({"id": "gis-2", "type": "login", "providerId": "anthropic"})
        );

        feed(
            &mut t,
            r#"{"type":"extension_ui_request","method":"open_url","url":"https://auth.test/x"}"#,
        );
        assert_eq!(*fake.opened.lock().unwrap(), ["https://auth.test/x"]);

        feed(
            &mut t,
            r#"{"type":"extension_ui_request","id":"q1","method":"input","title":"Paste the code"}"#,
        );
        t.click("prompt-continue");
        assert_eq!(
            sent(&fake)[2],
            serde_json::json!({"id": "q1", "type": "extension_ui_response", "value": ""})
        );

        feed(&mut t, r#"{"type":"response","id":"gis-2","success":true}"#);
        assert_eq!(
            t.app().assistant.sign_in.status.text,
            "Signed in to Anthropic."
        );
        assert_eq!(sent(&fake)[3]["type"], "get_login_providers");
    }

    #[test]
    fn a_failed_sign_in_says_why_and_other_dialogs_are_cancelled() {
        let fake = fake_with(&[], &["omp"]);
        let mut t = assistant_page(&fake);
        t.click("agent-omp");
        feed(&mut t, r#"{"type":"ready"}"#);
        feed(
            &mut t,
            r#"{"type":"response","id":"gis-1","success":true,"data":{"providers":[{"id":"openai","name":"OpenAI","available":true}]}}"#,
        );
        t.click("sign-in");

        feed(
            &mut t,
            r#"{"type":"extension_ui_request","id":"c1","method":"confirm"}"#,
        );
        assert_eq!(
            sent(&fake)[2],
            serde_json::json!({"id": "c1", "type": "extension_ui_response", "cancelled": true})
        );

        feed(
            &mut t,
            r#"{"type":"response","id":"gis-2","success":false,"error":"denied"}"#,
        );
        assert_eq!(
            t.app().assistant.sign_in.status.text,
            "Could not sign in to OpenAI: denied"
        );
    }

    #[test]
    fn cancelling_a_sign_in_stops_omp_and_ignores_what_it_says_after() {
        let fake = fake_with(&[], &["omp"]);
        let mut t = assistant_page(&fake);
        t.click("agent-omp");
        let stale = t.app().assistant.sign_in.generation;
        feed(&mut t, r#"{"type":"ready"}"#);
        feed(
            &mut t,
            r#"{"type":"response","id":"gis-1","success":true,"data":{"providers":[{"id":"openai","name":"OpenAI","available":true}]}}"#,
        );
        t.click("sign-in");
        t.click("sign-in");
        assert!(t.app().assistant.sign_in.session.is_none());
        assert_eq!(t.app().assistant.sign_in.status.text, "Sign-in cancelled.");

        t.act(|s, ev| received(s, stale, None, ev));
        assert_eq!(t.app().assistant.sign_in.status.text, "Sign-in cancelled.");
    }
}

pub fn signal(_: &mut Setup, _: &adw::ui::Signal, _: &mut adw::Event<'_>) -> bool {
    false
}
