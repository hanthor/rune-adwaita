use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use adw::prelude::*;
use adw::ui::Signal;

use crate::Setup;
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

#[derive(Clone, Default, PartialEq)]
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
}

#[derive(Default)]
struct SignIn {
    session: Option<Box<dyn Session>>,
    generation: u64,
    ready: bool,
    outbox: Vec<String>,
    serial: u64,
    providers: Vec<Provider>,
    listing: Option<String>,
    login: Option<Login>,
    prompt: Option<Prompt>,
    prompt_shown: bool,
    status: Status,
}

#[derive(Default)]
pub struct State {
    found: Found,
    rows_for: Option<Found>,
    chosen: Option<&'static str>,
    sign_in: SignIn,
}

impl State {
    fn offers_sign_in(&self) -> bool {
        self.found.omp.is_some() && self.chosen.is_some_and(|id| SIGN_IN_AGENTS.contains(&id))
    }
}

pub fn enter(app: &mut Setup, _: &mut adw::Event<'_>) {
    app.assistant.found = probe(app.services.assistant.as_ref());
    show_choices(app);
    if app.assistant.offers_sign_in() {
        list_providers(app, true);
    }
    sync(app);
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

/// Ohio's page offers Skip until an agent is chosen.
pub fn complete(app: &Setup) -> bool {
    app.assistant.chosen.is_some()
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
    sync(app);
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
    let Some(provider) = selected_provider(app) else {
        return;
    };
    let sign_in = &mut app.assistant.sign_in;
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
    handle_line(app, line);
    sync(app);
}

fn handle_line(app: &mut Setup, line: Option<String>) {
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
                app.assistant.sign_in.prompt = Some(Prompt {
                    request: id,
                    title,
                    placeholder,
                    secret,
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
    let previous = selected_provider(app).map(|p| p.id);
    let sign_in = &mut app.assistant.sign_in;
    sign_in.providers = omp::providers(&data);
    show_providers(app, previous);
    let sign_in = &mut app.assistant.sign_in;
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
    let text = app.ui.string(PROMPT_ENTRY, "text");
    if accept {
        send(app, omp::input_reply(&prompt.request, &text));
    } else {
        reply_cancelled(app, &prompt.request);
    }
}

const APPS_GROUP: &str = "assistant/apps_group";
const CLI_GROUP: &str = "assistant/cli_group";
const SIGNIN_GROUP: &str = "assistant/signin_group";
const PROVIDER_ROW: &str = "assistant/provider_row";
const SIGN_IN_ROW: &str = "assistant/sign_in_row";
const SIGNIN_SPINNER: &str = "assistant/signin_spinner";
const SIGNIN_STATUS: &str = "assistant/signin_status_label";
const AGENTS_SETUP_ROW: &str = "agents-setup-row";
const INPUT_DIALOG: &str = "agent_input_dialog";
const PROMPT_TITLE: &str = "prompt_title";
const PROMPT_ENTRY: &str = "prompt_entry";
const NONE_ID: &str = "none";

fn row_id(agent_id: &str) -> String {
    format!("agent-{agent_id}")
}

fn software_button_id(agent_id: &str) -> String {
    format!("software-{agent_id}")
}

fn choice_subtitle(agent: &Agent, installed: bool, recommended: bool) -> Option<&'static str> {
    match (&agent.source, installed, recommended) {
        (Source::Program(program), ..) => Some(program),
        (_, true, true) => Some("Recommended"),
        (_, true, false) => None,
        (_, false, true) => Some("Recommended. Not installed: you can get it from Software later."),
        (_, false, false) => Some("Not installed: you can get it from Software later."),
    }
}

fn add_choice(
    app: &mut Setup,
    group: &str,
    id: &str,
    title: &str,
    subtitle: Option<&str>,
    available: bool,
    first_check: &mut Option<String>,
) -> String {
    let row = row_id(id);
    let check = format!("{row}/check");
    app.ui.append(group, "AgentRow", &row);
    app.ui.set(&row, "title", title);
    if let Some(subtitle) = subtitle {
        app.ui.set(&row, "subtitle", subtitle);
    }
    app.ui.set(&check, "sensitive", available);
    match first_check {
        Some(first) => app.ui.set_object(&check, "group", first),
        None => *first_check = Some(check.clone()),
    }
    app.ui.connect(&check, "toggled", &format!("choose:{id}"));
    row
}

fn add_software_button(app: &mut Setup, row: &str, agent_id: &str) {
    let button = software_button_id(agent_id);
    app.ui.append(row, "GtkButton", &button);
    app.ui.set(&button, "label", "_View in Software");
    app.ui.set(&button, "use-underline", true);
    app.ui.set(&button, "valign", "center");
    app.ui
        .connect(&button, "clicked", &format!("software:{agent_id}"));
}

fn add_app_choice(app: &mut Setup, agent: &Agent, recommended: bool, first: &mut Option<String>) {
    let installed = app.assistant.found.installed.contains(&agent.id);
    let subtitle = choice_subtitle(agent, installed, recommended);
    let row = add_choice(
        app, APPS_GROUP, agent.id, agent.name, subtitle, installed, first,
    );
    if !installed {
        add_software_button(app, &row, agent.id);
    }
}

fn remove_choices(app: &mut Setup) {
    for agent in APPS.iter().chain(&CLIS) {
        app.ui.remove(&software_button_id(agent.id));
        app.ui.remove(&row_id(agent.id));
    }
    app.ui.remove(&row_id(NONE_ID));
    app.ui.remove(AGENTS_SETUP_ROW);
}

fn show_choices(app: &mut Setup) {
    let found = app.assistant.found.clone();
    if app.assistant.rows_for.as_ref() == Some(&found) {
        return;
    }
    remove_choices(app);
    let mut first = None;
    for (i, agent) in APPS.iter().enumerate() {
        add_app_choice(app, agent, i == 0, &mut first);
    }
    add_choice(
        app,
        APPS_GROUP,
        NONE_ID,
        "None",
        Some("No agent features"),
        true,
        &mut first,
    );
    app.ui
        .append(APPS_GROUP, "AgentsSetupRow", AGENTS_SETUP_ROW);
    let mut any_cli = false;
    for agent in CLIS.iter().filter(|a| found.installed.contains(&a.id)) {
        let subtitle = choice_subtitle(agent, true, false);
        add_choice(
            app, CLI_GROUP, agent.id, agent.name, subtitle, true, &mut first,
        );
        any_cli = true;
    }
    app.ui.set(CLI_GROUP, "visible", any_cli);
    if app
        .assistant
        .chosen
        .is_some_and(|id| !found.installed.contains(&id))
    {
        app.assistant.chosen = None;
    }
    let chosen = app.assistant.chosen.unwrap_or(NONE_ID);
    app.ui
        .set(&format!("{}/check", row_id(chosen)), "active", true);
    app.assistant.rows_for = Some(found);
}

fn selected_provider(app: &Setup) -> Option<Provider> {
    let selected = app.ui.number(PROVIDER_ROW, "selected") as usize;
    app.assistant.sign_in.providers.get(selected).cloned()
}

fn show_providers(app: &mut Setup, keep: Option<String>) {
    let providers = app.assistant.sign_in.providers.clone();
    let names = providers.iter().map(|p| {
        if p.signed_in {
            format!("{} (signed in)", p.name)
        } else {
            p.name.clone()
        }
    });
    app.ui.set_strings(PROVIDER_ROW, names);
    let selected = providers.iter().position(|p| Some(&p.id) == keep.as_ref());
    app.ui
        .set(PROVIDER_ROW, "selected", selected.unwrap_or(0) as f64);
}

fn sync_prompt(app: &mut Setup) {
    let shown = app.assistant.sign_in.prompt_shown;
    match &app.assistant.sign_in.prompt {
        Some(prompt) if !shown => {
            app.ui.set(PROMPT_TITLE, "label", prompt.title.clone());
            app.ui
                .set(PROMPT_ENTRY, "placeholder-text", prompt.placeholder.clone());
            app.ui.set(PROMPT_ENTRY, "visibility", !prompt.secret);
            app.ui.set(PROMPT_ENTRY, "text", "");
            app.ui.present(INPUT_DIALOG);
            app.assistant.sign_in.prompt_shown = true;
        }
        None if shown => {
            app.ui.close(INPUT_DIALOG);
            app.assistant.sign_in.prompt_shown = false;
        }
        _ => {}
    }
}

fn sync(app: &mut Setup) {
    let state = &app.assistant;
    let sign_in = &state.sign_in;
    let signing_in = sign_in.login.is_some();
    let have_providers = !sign_in.providers.is_empty();
    let (busy, text) = (sign_in.status.busy, sign_in.status.text.clone());
    let offers = state.offers_sign_in();
    let agents_chosen = state.chosen == Some("agents");
    let title = if signing_in {
        "_Cancel Sign-In"
    } else {
        "_Sign In"
    };
    app.ui.set(SIGNIN_GROUP, "visible", offers);
    app.ui.set(SIGNIN_SPINNER, "visible", busy);
    app.ui.set(SIGNIN_STATUS, "label", text);
    app.ui.set(SIGN_IN_ROW, "title", title);
    app.ui
        .set(SIGN_IN_ROW, "sensitive", signing_in || have_providers);
    app.ui
        .set(PROVIDER_ROW, "sensitive", !signing_in && have_providers);
    app.ui.set(AGENTS_SETUP_ROW, "visible", agents_chosen);
    sync_prompt(app);
}

fn agent_named(id: &str) -> Option<&'static Agent> {
    APPS.iter().chain(&CLIS).find(|a| a.id == id)
}

fn choose_from_toggle(app: &mut Setup, id: &str) {
    let check = format!("{}/check", row_id(id));
    if !app.ui.bool(&check, "active") {
        return;
    }
    choose(app, agent_named(id).map(|a| a.id));
}

fn open_in_software(app: &mut Setup, id: &str) {
    if let Some(Source::App(app_id)) = agent_named(id).map(|a| &a.source) {
        app.services
            .assistant
            .open_uri(&format!("appstream://{app_id}"));
    }
}

pub fn signal(app: &mut Setup, signal: &Signal, ev: &mut adw::Event<'_>) -> bool {
    match signal.handler.split_once(':') {
        Some(("choose", id)) => choose_from_toggle(app, id),
        Some(("software", id)) => open_in_software(app, id),
        _ => match signal.handler.as_str() {
            "agents_setup" => {
                if app.services.assistant.start_agents_setup().is_err() {
                    ev.toast("Couldn’t start the Agents setup");
                }
            }
            "sign_in_row_activated_cb" => start_login(app),
            "prompt_continue" => answer_prompt(app, true),
            "prompt_cancel" | "prompt_closed" => answer_prompt(app, false),
            _ => return false,
        },
    }
    sync(app);
    true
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
        let mode = crate::Mode::ExistingUser;
        let pages = crate::steps::plan(mode, &Default::default(), false);
        let mut setup = Setup::new(mode, pages, Settings::memory(), Services::fake(), None);
        setup.open(Step::Assistant);
        let mut t = Tester::new(setup, (800.0, 2400.0));
        let backend = fake.clone();
        t.act(move |s, ev| {
            s.services.assistant = backend;
            enter(s, ev);
        });
        t
    }

    fn offers_sign_in(t: &Tester<Setup>) -> bool {
        t.app().ui.bool(SIGNIN_GROUP, "visible")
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
    fn none_is_the_default_and_skip_writes_nothing() {
        let mut t = assistant_page(&fake_with(&["org.tunaos.Agents"], &[]));
        assert_eq!(t.app().assistant.chosen, None);
        t.click("setup_skip");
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
        t.click("agent-none");
        t.click("setup_skip");
        if let Some(written) = default_agent_written(&t) {
            assert_eq!(written, None);
        }
    }

    #[test]
    fn agents_that_are_not_installed_cannot_be_chosen_but_open_the_software_centre() {
        let fake = fake_with(&[], &["claude"]);
        let mut t = assistant_page(&fake);
        assert!(!t.app().ui.bool("agent-agents/check", "sensitive"));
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
        assert!(!t.app().ui.bool(AGENTS_SETUP_ROW, "visible"));
        t.click("agent-agents");
        assert!(t.app().ui.bool(AGENTS_SETUP_ROW, "visible"));
        t.click("agents-setup-row");
        assert_eq!(fake.agents_setups.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn sign_in_is_offered_to_omp_and_agents_only_when_omp_exists() {
        let mut t = assistant_page(&fake_with(&["org.tunaos.Agents"], &["claude"]));
        t.click("agent-agents");
        assert!(!offers_sign_in(&t));

        let mut t = assistant_page(&fake_with(&["org.tunaos.Agents"], &["omp", "claude"]));
        assert!(!offers_sign_in(&t));
        t.click("agent-claude");
        assert!(!offers_sign_in(&t));
        t.click("agent-omp");
        assert!(offers_sign_in(&t));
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
        t.click("sign_in_row");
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
        assert!(t.reads("Paste the code"));
        t.click("prompt_entry-entry");
        t.type_text("abc123");
        t.press(adw::rune::edit::Key::Enter);
        assert!(!t.reads("Paste the code"));
        assert_eq!(
            sent(&fake)[2],
            serde_json::json!({"id": "q1", "type": "extension_ui_response", "value": "abc123"})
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
        t.click("sign_in_row");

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
        t.click("sign_in_row");
        t.click("sign_in_row");
        assert!(t.app().assistant.sign_in.session.is_none());
        assert_eq!(t.app().assistant.sign_in.status.text, "Sign-in cancelled.");

        t.act(|s, ev| received(s, stale, None, ev));
        assert_eq!(t.app().assistant.sign_in.status.text, "Sign-in cancelled.");
    }

    #[test]
    fn closing_the_input_dialog_cancels_the_question() {
        let fake = fake_with(&[], &["omp"]);
        let mut t = assistant_page(&fake);
        t.click("agent-omp");
        feed(&mut t, r#"{"type":"ready"}"#);
        feed(
            &mut t,
            r#"{"type":"response","id":"gis-1","success":true,"data":{"providers":[{"id":"openai","name":"OpenAI","available":true}]}}"#,
        );
        t.click("sign_in_row");
        feed(
            &mut t,
            r#"{"type":"extension_ui_request","id":"q1","method":"input","title":"Code"}"#,
        );
        t.click("prompt_cancel_button");
        assert_eq!(
            sent(&fake)[2],
            serde_json::json!({"id": "q1", "type": "extension_ui_response", "cancelled": true})
        );
    }

    #[test]
    fn the_sign_in_row_turns_into_cancel_while_signing_in() {
        let fake = fake_with(&[], &["omp"]);
        let mut t = assistant_page(&fake);
        t.click("agent-omp");
        assert!(!t.app().ui.bool("sign_in_row", "sensitive"));
        feed(&mut t, r#"{"type":"ready"}"#);
        feed(
            &mut t,
            r#"{"type":"response","id":"gis-1","success":true,"data":{"providers":[{"id":"openai","name":"OpenAI","available":true}]}}"#,
        );
        assert!(t.app().ui.bool("sign_in_row", "sensitive"));
        t.click("sign_in_row");
        assert_eq!(t.app().ui.string("sign_in_row", "title"), "_Cancel Sign-In");
        assert!(!t.app().ui.bool("provider_row", "sensitive"));
    }
}
