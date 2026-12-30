//! The About You page: a local account, or an enterprise login.

mod names;
mod realmd;
mod users;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use adw::Shell;
use adw::prelude::*;
use adw::rune::{El, SubtreeCaptureOptions};
use adw::ui::{Signal, Ui};
use gio::prelude::*;

use crate::Setup;
use crate::i18n::{tr, trf};
use realmd::{DiscoverError, JoinError, Owner, Realm};
use users::{Picture, Plan, Users};

/// How long GNOME Initial Setup waits after a keystroke before it judges what is typed.
const VALIDATION_DELAY: Duration = Duration::from_millis(600);

/// The account setup made, which the last page logs in.
#[derive(Clone, Debug)]
pub struct Created {
    pub username: String,
    pub uid: u32,
    pub password: String,
}

/// What makes the account and sets its password, run off the UI thread by the last page.
pub type SaveJob = Box<dyn FnOnce() -> Result<Created, String> + Send>;

pub trait Backend: Send + Sync {
    fn username_used(&self, username: &str) -> bool;
    /// The pictures to choose from. The directories of the settings come before the system's.
    fn faces(&self, chosen_dirs: &[String]) -> Vec<PathBuf>;
    fn parental_controls_installed(&self) -> bool;
    fn hostname(&self) -> String;
    fn set_hostname(&self, name: &str) -> Result<(), String>;
    /// The domains realmd knows of, or `None` without realmd.
    fn realms(&self) -> Option<Vec<Realm>>;
    fn discover(
        &self,
        input: &str,
        cancellable: &gio::Cancellable,
    ) -> Result<Vec<Realm>, DiscoverError>;
    fn join(
        &self,
        realm: &Realm,
        owner: Owner,
        name: &str,
        password: &str,
        cancellable: &gio::Cancellable,
    ) -> Result<(), JoinError>;
    fn permit(
        &self,
        realm: &Realm,
        login: &str,
        cancellable: &gio::Cancellable,
    ) -> Result<(), String>;
    /// Follows whether there is a network, from now on.
    fn watch_network(&self, changed: Box<dyn Fn(bool) + Send + Sync>);
    fn users(&self) -> Arc<dyn Users>;
}

struct System;

pub fn system() -> Arc<dyn Backend> {
    Arc::new(System)
}

impl Backend for System {
    fn username_used(&self, username: &str) -> bool {
        names::is_used(username)
    }

    fn faces(&self, chosen_dirs: &[String]) -> Vec<PathBuf> {
        faces_in(chosen_dirs.iter().map(PathBuf::from), true).unwrap_or_else(|| {
            let dirs = gio::glib::system_data_dirs();
            let dirs = dirs.into_iter().map(|d| d.join("pixmaps/faces"));
            faces_in(dirs, false).unwrap_or_default()
        })
    }

    fn parental_controls_installed(&self) -> bool {
        crate::parental::installed()
    }

    fn hostname(&self) -> String {
        gio::glib::host_name().to_string()
    }

    fn set_hostname(&self, name: &str) -> Result<(), String> {
        realmd::set_hostname(name)
    }

    fn realms(&self) -> Option<Vec<Realm>> {
        realmd::known()
    }

    fn discover(
        &self,
        input: &str,
        cancellable: &gio::Cancellable,
    ) -> Result<Vec<Realm>, DiscoverError> {
        realmd::discover(input, cancellable)
    }

    fn join(
        &self,
        realm: &Realm,
        owner: Owner,
        name: &str,
        password: &str,
        cancellable: &gio::Cancellable,
    ) -> Result<(), JoinError> {
        realmd::join(realm, owner, name, password, cancellable)
    }

    fn permit(
        &self,
        realm: &Realm,
        login: &str,
        cancellable: &gio::Cancellable,
    ) -> Result<(), String> {
        realmd::permit(realm, login, cancellable)
    }

    fn watch_network(&self, changed: Box<dyn Fn(bool) + Send + Sync>) {
        // The monitor tells of changes in the main context it was made in.
        std::thread::spawn(move || {
            let context = gio::glib::MainContext::new();
            let _ = context.with_thread_default(|| {
                let monitor = gio::NetworkMonitor::default();
                changed(monitor.is_network_available());
                monitor.connect_network_changed(move |_, available| changed(available));
                gio::glib::MainLoop::new(Some(&context), false).run();
            });
        });
    }

    fn users(&self) -> Arc<dyn Users> {
        Arc::new(users::System)
    }
}

/// The pictures in the first directory that has any, or in `all` of them.
fn faces_in(dirs: impl Iterator<Item = PathBuf>, all: bool) -> Option<Vec<PathBuf>> {
    let mut faces = Vec::new();
    for dir in dirs.filter(|d| !d.as_os_str().is_empty()) {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let shown = |path: &PathBuf| {
            // Old faces are kept by links for the accounts that have them.
            let old = std::fs::read_link(path).is_ok_and(|to| to.starts_with("legacy"));
            path.is_file() && !old
        };
        let mut found: Vec<_> = entries.flatten().map(|e| e.path()).filter(shown).collect();
        found.sort();
        faces.extend(found);
        if !faces.is_empty() && !all {
            break;
        }
    }
    (!faces.is_empty()).then_some(faces)
}

/// Whose account is set up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Kind {
    #[default]
    Local,
    Enterprise,
}

/// An enterprise login on its way.
struct Attempt {
    realm: Option<Realm>,
    cancellable: gio::Cancellable,
    /// An administrator has been asked for already.
    prompted: bool,
}

#[derive(Default)]
pub struct State {
    kind: Kind,
    valid_name: bool,
    valid_username: bool,
    /// The username was typed rather than made from the name.
    custom_username: bool,
    /// Counts what is typed, so that only the last of the waits checks it.
    typed: u64,
    started: bool,
    faces: Vec<PathBuf>,
    /// The face chosen, or none for the initials.
    face: Option<PathBuf>,
    /// The initials as the page drew them.
    initials: Option<Picture>,
    offline: bool,
    realms: Vec<Realm>,
    /// The person has typed or picked a domain.
    domain_chosen: bool,
    attempt: Option<Attempt>,
    /// The domain's account, once this computer knows it.
    cached: Option<Created>,
}

const FULL_NAME: &str = "fullname_row";
const USERNAME: &str = "username_row";
const AVATAR: &str = "avatar_image";
const PARENTAL_SWITCH: &str = "enable_parental_controls_switch_row";
const DOMAIN: &str = "account/page_enterprise/domain";
const LOGIN: &str = "account/page_enterprise/login";
const PASSWORD: &str = "account/page_enterprise/password";
const HEADER: &str = "account/page_local/header";
const AVATAR_SIZE: f32 = 128.0;

pub fn wire(ui: &mut Ui) {
    for (object, signal, handler) in [
        (FULL_NAME, "notify::text", "fullname_changed"),
        (FULL_NAME, "leave", "account_left"),
        (FULL_NAME, "entry-activated", "account_confirm"),
        (USERNAME, "notify::text", "username_changed"),
        (USERNAME, "leave", "account_left"),
        (USERNAME, "entry-activated", "account_confirm"),
        (PARENTAL_SWITCH, "notify::active", "account_left"),
        ("page_toggle", "toggled", "toggle_mode"),
        (DOMAIN, "changed", "domain_changed"),
        (LOGIN, "changed", "login_changed"),
        (PASSWORD, "changed", "domain_password_changed"),
        ("join_password", "changed", "domain_password_changed"),
        ("button_ok", "clicked", "join_continue"),
        ("button_cancel", "clicked", "join_cancel"),
        ("join_dialog", "closed", "join_cancel"),
    ] {
        ui.connect(object, signal, handler);
    }
    ui.set_object("avatar_button", "popover", "photo_dialog");
    ui.add_css_class("remove_avatar_button", "destructive-action");
    ui.set(
        HEADER,
        "subtitle",
        "We need a few details to complete setup.",
    );
    // Until realmd answers.
    ui.set("offline_stack", "visible", false);
}

/// GNOME Initial Setup's stylesheet for the page: room around the buttons on the avatar.
pub fn style(ui: Ui) -> Ui {
    ui.css_class("cutout-button", |s, e: El| {
        e.size(38.0, 38.0)
            .px(2.0)
            .py(2.0)
            .radius(19.0)
            .fill(s.window_bg)
    })
    .css_class("face-button", |_, e: El| e.px(6.0).py(6.0).radius(12.0))
}

/// Runs `then` after the time GNOME Initial Setup waits for more typing. Without a running
/// app (tests) nothing waits, and only leaving a field or Enter checks it.
pub fn later(app: &Setup, then: impl FnOnce(&mut Setup, &mut adw::Event<'_>) + Send + 'static) {
    let Some(handle) = app.handle() else {
        return;
    };
    std::thread::spawn(move || {
        std::thread::sleep(VALIDATION_DELAY);
        handle.update(move |s, ev| {
            then(s, ev);
            s.refresh();
        });
    });
}

pub fn username(app: &Setup) -> String {
    app.ui.string(USERNAME, "text")
}

pub fn full_name(app: &Setup) -> String {
    app.ui.string(FULL_NAME, "text")
}

/// Shows the person's picture or initials on another page.
pub fn show_avatar(app: &mut Setup, avatar: &str) {
    let (name, image) = (full_name(app), app.ui.string(AVATAR, "custom-image"));
    app.ui.set(avatar, "text", name);
    app.ui.set(avatar, "custom-image", image);
}

fn focus(app: &Setup, entry: &str, ev: &mut adw::Event<'_>) {
    if let Some(key) = app.ui.key(entry) {
        ev.tx.focus(format!("{key}-entry"), true);
    }
}

pub fn enter(app: &mut Setup, ev: &mut adw::Event<'_>) {
    if !std::mem::replace(&mut app.account.started, true) {
        start(app, ev);
    }
    show_kind(app);
    validate(app);
    match app.account.kind {
        Kind::Local => focus(app, FULL_NAME, ev),
        Kind::Enterprise => focus(app, DOMAIN, ev),
    }
}

fn start(app: &mut Setup, ev: &mut adw::Event<'_>) {
    crate::gis::fill_page_headers(&mut app.ui);
    let backend = app.services.account.clone();
    // Where `vendor.conf` leaves the page out, there is nothing for the switch to lead to.
    let installed =
        app.pages.contains(&crate::Step::ParentalControls) && backend.parental_controls_installed();
    app.ui
        .set("enable_parental_controls_group", "visible", installed);

    let dirs = Key::new("org.gnome.desktop.interface", "avatar-directories");
    app.account.faces = backend.faces(&app.settings.strings(dirs));
    for (i, face) in app.account.faces.iter().enumerate() {
        let button = format!("face-{i}");
        app.ui.append("photo_dialog/flowbox", "FaceButton", &button);
        let name = face.file_stem().unwrap_or_default().to_string_lossy();
        app.ui.set(&button, "name", name.into_owned());
        app.ui
            .set(&button, "file", face.to_string_lossy().into_owned());
    }

    if let Some(handle) = app.handle() {
        backend.watch_network(Box::new(move |available| {
            handle.update(move |s, _| {
                s.account.offline = !available;
                show_kind(s);
            });
        }));
    }
    probe_realms(app, ev);
}

/// Looks for realmd, without which there is no enterprise login, and for the network's own
/// domain.
fn probe_realms(app: &mut Setup, ev: &mut adw::Event<'_>) {
    let backend = app.services.account.clone();
    app.background(
        ev,
        move || backend.realms(),
        |s, realms, ev| {
            let Some(realms) = realms else {
                return;
            };
            s.ui.set("offline_stack", "visible", true);
            add_realms(s, realms);
            let backend = s.services.account.clone();
            s.background(
                ev,
                move || backend.discover("", &gio::Cancellable::new()),
                |s, realms, _| add_realms(s, realms.unwrap_or_default()),
            );
        },
    );
}

fn add_realms(app: &mut Setup, realms: Vec<Realm>) {
    for realm in realms {
        // realmd may know several ways to use a domain, and names the one it prefers first.
        if app.account.realms.iter().any(|r| r.name == realm.name) {
            continue;
        }
        if realm.configured && !app.account.domain_chosen {
            let at = app.account.realms.len() as f64;
            app.ui.set(DOMAIN, "active", at);
            app.ui.set(DOMAIN, "text", realm.name.clone());
        }
        app.account.realms.push(realm);
    }
    let names: Vec<_> = app.account.realms.iter().map(|r| r.name.clone()).collect();
    app.ui.set_strings(DOMAIN, names);
}

fn show_kind(app: &mut Setup) {
    let (page, enterprise) = match app.account.kind {
        Kind::Local => ("account/page_local", false),
        Kind::Enterprise => ("account/page_enterprise", true),
    };
    app.ui.set_object("account/stack", "visible-child", page);
    app.ui.set("page_toggle", "active", enterprise);
    // Offline, someone who has already chosen it can still go back.
    let below = if app.account.offline && !enterprise {
        "offline_label"
    } else {
        "page_toggle"
    };
    app.ui.set_object("offline_stack", "visible-child", below);
}

fn wants_parental_controls(app: &Setup) -> bool {
    app.ui.bool("enable_parental_controls_group", "visible")
        && app.ui.bool(PARENTAL_SWITCH, "active")
}

fn validate(app: &mut Setup) {
    app.account.typed += 1;
    let (name, username) = (full_name(app), username(app));
    let parental = wants_parental_controls(app);
    let backend = app.services.account.clone();
    let used = |n: &str| backend.username_used(n);
    let (valid, tip) = names::check_username(&username, parental, &used);
    app.account.valid_name = names::is_valid_name(&name);
    app.account.valid_username = valid;
    app.ui
        .set("fullname_validity_icon", "visible", app.account.valid_name);
    app.ui.set("username_validity_icon", "visible", valid);
    app.ui.set("username_explanation", "label", tip);
}

fn show_initials(app: &mut Setup) {
    let name = Some(full_name(app)).filter(|n| !n.is_empty());
    let name = name.unwrap_or_else(|| username(app));
    app.ui.set(AVATAR, "text", name);
}

fn full_name_changed(app: &mut Setup) {
    if !app.account.custom_username {
        let name = full_name(app);
        let parental = wants_parental_controls(app);
        let backend = app.services.account.clone();
        let used = |n: &str| backend.username_used(n);
        let username = names::generate_username(&name, parental, &used);
        app.ui.set(USERNAME, "text", username.unwrap_or_default());
    }
    app.ui.set("fullname_validity_icon", "visible", false);
    app.account.valid_name = false;
    wait_and_validate(app);
}

fn wait_and_validate(app: &mut Setup) {
    app.ui.set("username_validity_icon", "visible", false);
    app.account.valid_username = false;
    show_initials(app);
    app.account.typed += 1;
    let typed = app.account.typed;
    later(app, move |s, _| {
        if s.account.typed == typed {
            validate(s);
        }
    });
}

fn choose_face(app: &mut Setup, face: Option<PathBuf>) {
    let image = face.as_deref().map(Path::to_string_lossy);
    let image = image.unwrap_or_default().into_owned();
    app.ui.set(AVATAR, "custom-image", image);
    app.ui
        .set("remove_avatar_button", "visible", face.is_some());
    app.account.face = face;
}

pub fn complete(app: &Setup) -> bool {
    match app.account.kind {
        Kind::Local => app.account.valid_name && app.account.valid_username,
        Kind::Enterprise => [LOGIN, DOMAIN]
            .iter()
            .all(|entry| names::is_valid_name(&app.ui.string(entry, "text"))),
    }
}

/// False when it goes on later, by `Setup::apply_done`.
pub fn apply(app: &mut Setup, ev: &mut adw::Event<'_>) -> bool {
    match app.account.kind {
        Kind::Local => draw_initials(app, ev),
        Kind::Enterprise => {
            start_enterprise(app, ev);
            false
        }
    }
}

/// Has the initials drawn for the account's picture, as GNOME Initial Setup does while the
/// page still shows. True when there is nothing to wait for.
fn draw_initials(app: &mut Setup, ev: &mut adw::Event<'_>) -> bool {
    if app.account.face.is_some() || app.handle().is_none() {
        return true;
    }
    app.account.initials = None;
    let options = SubtreeCaptureOptions::new().scale(users::PICTURE_SIZE as f32 / AVATAR_SIZE);
    ev.tx
        .capture_subtree_with(AVATAR, options, |shell: &mut Shell<Setup>, drawn, tx| {
            shell.act(tx, |s, ev| {
                match drawn {
                    Ok(pixels) => {
                        let (w, h) = pixels.size();
                        s.account.initials = Some(Picture::Generated(w, h, pixels.rgba()));
                    }
                    Err(e) => eprintln!("Couldn’t draw the initials: {e}"),
                }
                s.apply_done(ev, true);
            });
        });
    // A picture isn't worth getting stuck for.
    later(app, |s, ev| {
        if s.account.kind == Kind::Local {
            s.apply_done(ev, true);
        }
    });
    false
}

pub fn cancel(app: &mut Setup) {
    if let Some(attempt) = app.account.attempt.take() {
        attempt.cancellable.cancel();
    }
    app.ui.close("join_dialog");
    app.ui.set("page_toggle", "sensitive", true);
}

/// Ends the attempt to log in to a domain.
fn end(app: &mut Setup, ev: &mut adw::Event<'_>, ok: bool) {
    app.account.attempt = None;
    app.ui.set("page_toggle", "sensitive", true);
    app.apply_done(ev, ok);
}

fn show_error(app: &mut Setup, heading: &str, body: &str) {
    app.ui.set("account_error", "heading", tr(heading));
    app.ui.set("account_error", "body", body);
    app.ui.present("account_error");
}

/// Marks a field whose content was refused, and says why.
fn mark(app: &mut Setup, entry: &str, problem: Option<&str>) {
    let icon = problem.map_or("", |_| "dialog-warning-symbolic");
    app.ui.set(entry, "secondary-icon-name", icon);
    app.ui.set(
        entry,
        "secondary-icon-tooltip-text",
        problem.unwrap_or_default(),
    );
}

/// Runs a step of the attempt on a thread; what it finds is dropped once the attempt is
/// given up.
fn step<T: Send + 'static>(
    app: &mut Setup,
    ev: &mut adw::Event<'_>,
    job: impl FnOnce(&dyn Backend, &gio::Cancellable) -> T + Send + 'static,
    then: impl FnOnce(&mut Setup, T, &mut adw::Event<'_>) + Send + 'static,
) {
    let Some(attempt) = &app.account.attempt else {
        return;
    };
    let (cancellable, given_up) = (attempt.cancellable.clone(), attempt.cancellable.clone());
    let backend = app.services.account.clone();
    app.background(
        ev,
        move || job(&*backend, &cancellable),
        move |s, found, ev| {
            if !given_up.is_cancelled() {
                then(s, found, ev);
            }
        },
    );
}

fn start_enterprise(app: &mut Setup, ev: &mut adw::Event<'_>) {
    app.ui.set("page_toggle", "sensitive", false);
    let picked = app.ui.number(DOMAIN, "active");
    let known = app.ui.get(DOMAIN, "active").is_some() && picked >= 0.0;
    let realm = known
        .then(|| app.account.realms.get(picked as usize).cloned())
        .flatten();
    app.account.attempt = Some(Attempt {
        realm: realm.clone(),
        cancellable: gio::Cancellable::new(),
        prompted: false,
    });
    if let Some(realm) = realm {
        return log_in(app, realm, ev);
    }
    let domain = app.ui.string(DOMAIN, "text");
    step(
        app,
        ev,
        move |backend, cancellable| backend.discover(&domain, cancellable),
        |s, found, ev| {
            let problem = match found.map(|realms| realms.into_iter().next()) {
                Ok(Some(realm)) => {
                    if let Some(attempt) = &mut s.account.attempt {
                        attempt.realm = Some(realm.clone());
                    }
                    return log_in(s, realm, ev);
                }
                Ok(None) | Err(DiscoverError::NotFound) => tr("No such domain or realm found"),
                Err(DiscoverError::NoMembership) => {
                    tr("Cannot automatically join this type of domain")
                }
                Err(DiscoverError::Other(message)) => message,
            };
            mark(s, DOMAIN, Some(&problem));
            focus(s, DOMAIN, ev);
            end(s, ev, false);
        },
    );
}

/// Joins the domain as the person whose account it is, unless this computer is in it already.
fn log_in(app: &mut Setup, realm: Realm, ev: &mut adw::Event<'_>) {
    if realm.configured {
        permit(app, realm, ev);
    } else if realm.takes_password_of(Owner::User) {
        let name = app.ui.string(LOGIN, "text");
        let password = app.ui.string(PASSWORD, "text");
        join(app, realm, Owner::User, name, password, ev);
    } else {
        ask_administrator(app, &realm, None, ev);
    }
}

fn join(
    app: &mut Setup,
    realm: Realm,
    owner: Owner,
    name: String,
    password: String,
    ev: &mut adw::Event<'_>,
) {
    let joined = realm.clone();
    step(
        app,
        ev,
        move |backend, cancellable| backend.join(&realm, owner, &name, &password, cancellable),
        move |s, result, ev| match result {
            Ok(()) => permit(s, joined, ev),
            Err(JoinError::Other(message)) => {
                show_error(s, "Failed to join domain", &message);
                end(s, ev, false);
            }
            Err(refused) => ask_administrator(s, &joined, Some(refused), ev),
        },
    );
}

/// Asks for someone who may add computers to the domain, and why again when they were asked
/// before.
fn ask_administrator(
    app: &mut Setup,
    realm: &Realm,
    error: Option<JoinError>,
    ev: &mut adw::Event<'_>,
) {
    let hostname = app.services.account.hostname();
    let Some(attempt) = &mut app.account.attempt else {
        return;
    };
    let again = std::mem::replace(&mut attempt.prompted, true);
    app.ui.set("join_password", "text", "");
    app.ui.set("join_domain", "label", realm.domain.clone());
    app.ui.set("join_computer", "text", hostname);
    app.ui.remove_css_class("join_password", "error");
    mark(app, "join_name", None);
    mark(app, "join_computer", None);
    let mut first = "join_password";
    match error.filter(|_| again) {
        None if !again && !realm.administrator.is_empty() => {
            let administrator = realm.administrator.clone();
            app.ui.set("join_name", "text", administrator);
        }
        None => first = "join_name",
        Some(JoinError::BadHostname(problem)) => mark(app, "join_computer", Some(&problem)),
        Some(problem) => mark(app, "join_name", Some(problem.message())),
    }
    app.ui.present("join_dialog");
    focus(app, first, ev);
}

fn join_as_administrator(app: &mut Setup, ev: &mut adw::Event<'_>) {
    app.ui.close("join_dialog");
    let attempt = app.account.attempt.as_ref();
    let Some(realm) = attempt.and_then(|a| a.realm.clone()) else {
        return;
    };
    let computer = app.ui.string("join_computer", "text");
    if computer == app.services.account.hostname() {
        return join_with_dialog(app, realm, ev);
    }
    step(
        app,
        ev,
        move |backend, _| backend.set_hostname(&computer),
        move |s, result, ev| match result {
            Ok(()) => join_with_dialog(s, realm, ev),
            Err(e) => ask_administrator(s, &realm, Some(JoinError::Other(e)), ev),
        },
    );
}

fn join_with_dialog(app: &mut Setup, realm: Realm, ev: &mut adw::Event<'_>) {
    if !realm.takes_password_of(Owner::Administrator) {
        show_error(app, "No supported way to authenticate with this domain", "");
        return end(app, ev, false);
    }
    let name = app.ui.string("join_name", "text");
    let password = app.ui.string("join_password", "text");
    join(app, realm, Owner::Administrator, name, password, ev);
}

/// Lets the account log in here, and has AccountsService know it.
fn permit(app: &mut Setup, realm: Realm, ev: &mut adw::Event<'_>) {
    let user = app.ui.string(LOGIN, "text");
    let password = app.ui.string(PASSWORD, "text");
    let language = app.language.selected().to_owned();
    let login = realm.login(&user).unwrap_or(user);
    step(
        app,
        ev,
        move |backend, cancellable| {
            backend
                .permit(&realm, &login, cancellable)
                .map_err(|e| ("Failed to register account", e))?;
            let users = backend.users();
            users::save_enterprise(&*users, &login, &password, &language, cancellable)
                .map_err(|e| ("Failed to cache account", e))
        },
        |s, result, ev| match result {
            Ok(created) => {
                s.account.cached = Some(created);
                end(s, ev, true);
            }
            Err((heading, message)) => {
                show_error(s, heading, &message);
                end(s, ev, false);
            }
        },
    );
}

pub fn signal(app: &mut Setup, signal: &Signal, ev: &mut adw::Event<'_>) -> bool {
    match signal.handler.as_str() {
        "fullname_changed" => full_name_changed(app),
        "username_changed" => {
            app.account.custom_username = !username(app).is_empty();
            wait_and_validate(app);
        }
        "account_left" => validate(app),
        "account_confirm" => {
            validate(app);
            app.advance(ev);
        }
        "face_chosen" => {
            let face = signal.object.strip_prefix("face-");
            let face = face.and_then(|i| app.account.faces.get(i.parse::<usize>().ok()?));
            choose_face(app, face.cloned());
            ev.close_popover();
        }
        "on_remove_avatar_button_clicked" => choose_face(app, None),
        "toggle_mode" => {
            app.account.kind = if app.ui.bool("page_toggle", "active") {
                Kind::Enterprise
            } else {
                Kind::Local
            };
            show_kind(app);
            let first = match app.account.kind {
                Kind::Local => FULL_NAME,
                Kind::Enterprise => DOMAIN,
            };
            focus(app, first, ev);
        }
        "domain_changed" => {
            app.account.domain_chosen = true;
            mark(app, DOMAIN, None);
        }
        "login_changed" => mark(app, LOGIN, None),
        "domain_password_changed" => {
            app.ui.remove_css_class(PASSWORD, "error");
            app.ui.remove_css_class("join_password", "error");
        }
        "join_continue" => join_as_administrator(app, ev),
        "join_cancel" => {
            app.ui.close("join_dialog");
            end(app, ev, false);
        }
        "account_error_response" => app.ui.close("account_error"),
        _ => return false,
    }
    true
}

pub fn enterprise(app: &Setup) -> bool {
    app.account.kind == Kind::Enterprise
}

/// Whether a parent restricts the account. Enterprise accounts have none.
pub fn parental(app: &Setup) -> bool {
    !enterprise(app) && wants_parental_controls(app)
}

pub fn save_job(app: &mut Setup) -> Option<SaveJob> {
    if enterprise(app) {
        // Page by page, everything is done already.
        let created = app.account.cached.clone()?;
        return Some(Box::new(move || Ok(created)));
    }
    let username = username(app);
    if username.is_empty() {
        // The page was left out.
        return None;
    }
    let face = app.account.face.clone().map(Picture::Face);
    let plan = Plan {
        failed: trf("Failed to create user '%s': ", &username),
        username,
        full_name: full_name(app),
        password: crate::password::own(app),
        language: app.language.selected().to_owned(),
        picture: face.or_else(|| app.account.initials.clone()),
        parent: parental(app).then(|| users::Parent {
            full_name: tr("Administrator"),
            password: crate::password::parents(app),
            filter: crate::parental::filter(app),
            failed: tr("Failed to create parent user: "),
        }),
    };
    let users = app.services.account.users();
    Some(Box::new(move || users::save(&*users, &plan)))
}

#[cfg(test)]
pub fn fake() -> Arc<dyn Backend> {
    Arc::new(tests::Fake::default())
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use adw::rune::edit::Key as Press;
    use adw::testing::Tester;

    use super::*;
    use crate::tests::start_in;
    use crate::{Mode, Step};

    pub struct Fake {
        pub realms: Option<Vec<Realm>>,
        pub found: Result<Vec<Realm>, DiscoverError>,
        /// What joining answers, one after another; then it works.
        pub refuses: Mutex<Vec<JoinError>>,
        pub permit_fails: bool,
        pub joined: Mutex<Vec<String>>,
        pub hostname: Mutex<String>,
        pub users: Arc<users::Fake>,
    }

    impl Default for Fake {
        fn default() -> Self {
            Self {
                realms: None,
                found: Err(DiscoverError::NotFound),
                refuses: Mutex::default(),
                permit_fails: false,
                joined: Mutex::default(),
                hostname: Mutex::new("tuna".into()),
                users: Arc::default(),
            }
        }
    }

    impl Backend for Fake {
        fn username_used(&self, username: &str) -> bool {
            username == "root"
        }

        fn faces(&self, _: &[String]) -> Vec<PathBuf> {
            vec!["/faces/cat.jpg".into(), "/faces/tuna.jpg".into()]
        }

        fn parental_controls_installed(&self) -> bool {
            true
        }

        fn hostname(&self) -> String {
            self.hostname.lock().unwrap().clone()
        }

        fn set_hostname(&self, name: &str) -> Result<(), String> {
            *self.hostname.lock().unwrap() = name.into();
            Ok(())
        }

        fn realms(&self) -> Option<Vec<Realm>> {
            self.realms.clone()
        }

        fn discover(&self, input: &str, _: &gio::Cancellable) -> Result<Vec<Realm>, DiscoverError> {
            if input.is_empty() {
                return Err(DiscoverError::NotFound);
            }
            self.found.clone()
        }

        fn join(
            &self,
            realm: &Realm,
            owner: Owner,
            name: &str,
            password: &str,
            _: &gio::Cancellable,
        ) -> Result<(), JoinError> {
            let asked = format!("{} {owner:?} {name} {password}", realm.name);
            self.joined.lock().unwrap().push(asked);
            let mut refuses = self.refuses.lock().unwrap();
            if refuses.is_empty() {
                Ok(())
            } else {
                Err(refuses.remove(0))
            }
        }

        fn permit(&self, _: &Realm, _: &str, _: &gio::Cancellable) -> Result<(), String> {
            if self.permit_fails {
                Err("not allowed".into())
            } else {
                Ok(())
            }
        }

        fn watch_network(&self, _: Box<dyn Fn(bool) + Send + Sync>) {}

        fn users(&self) -> Arc<dyn Users> {
            self.users.clone()
        }
    }

    fn page_with(fake: Fake) -> (Tester<Setup>, Arc<Fake>) {
        let fake = Arc::new(fake);
        let backend = fake.clone();
        let mut t = start_in(Mode::NewUser, Step::Account);
        t.act(move |s, ev| {
            s.services.account = backend;
            probe_realms(s, ev);
        });
        (t, fake)
    }

    fn page() -> Tester<Setup> {
        page_with(Fake::default()).0
    }

    fn write(t: &mut Tester<Setup>, entry: &str, text: &str) {
        let key = t.app().ui.key(entry).unwrap();
        t.click(&format!("{key}-entry"));
        t.type_text(text);
    }

    fn next(t: &Tester<Setup>) -> bool {
        t.app().ui.bool("setup_forward", "sensitive")
    }

    fn shown(t: &Tester<Setup>, object: &str) -> bool {
        t.app().ui.bool(object, "visible")
    }

    #[test]
    fn a_name_makes_a_username_and_both_are_checked_after_typing() {
        let mut t = page();
        t.type_text("Ada Lovelace");
        assert_eq!(username(t.app()), "adalovelace", "the name has the focus");
        assert_eq!(t.app().ui.string(AVATAR, "text"), "Ada Lovelace");
        assert!(!next(&t) && !shown(&t, "fullname_validity_icon"));
        t.click("username_row-entry");
        assert!(next(&t));
        assert!(shown(&t, "fullname_validity_icon") && shown(&t, "username_validity_icon"));
        let tip = "This will be used to name your home folder and can’t be changed.";
        assert_eq!(t.app().ui.string("username_explanation", "label"), tip);
    }

    #[test]
    fn a_username_someone_typed_is_kept() {
        let mut t = page();
        write(&mut t, USERNAME, "root");
        write(&mut t, FULL_NAME, "Ada");
        assert_eq!(username(t.app()), "root");
        t.click("username_row-entry");
        let tip = t.app().ui.string("username_explanation", "label");
        assert!(tip.starts_with("Sorry"), "{tip}");
        assert!(!next(&t) && !shown(&t, "username_validity_icon"));
        for _ in 0..4 {
            t.press(Press::Backspace);
        }
        assert_eq!(username(t.app()), "");
        write(&mut t, FULL_NAME, " Byron");
        assert_eq!(username(t.app()), "adabyron", "emptied, it follows again");
    }

    #[test]
    fn enter_goes_on_once_both_are_good() {
        let mut t = page();
        t.press(Press::Enter);
        assert_eq!(t.app().step(), Step::Account);
        t.type_text("Ada");
        t.press(Press::Enter);
        assert_eq!(t.app().step(), Step::Password);
        assert!(t.reads("Set a Password for Ada"));
    }

    #[test]
    fn a_face_can_be_chosen_and_removed() {
        let mut t = page();
        assert!(!t.has("remove_avatar_button"));
        t.click("avatar_button");
        t.click("face-1");
        assert!(!t.has("face-1"), "the popover closes");
        let image = |t: &Tester<Setup>| t.app().ui.string(AVATAR, "custom-image");
        assert_eq!(image(&t), "/faces/tuna.jpg");
        t.click("remove_avatar_button");
        assert_eq!(image(&t), "");
        assert!(!t.has("remove_avatar_button"));
    }

    #[test]
    fn faces_come_from_the_first_place_that_has_any() {
        let root = std::env::temp_dir().join(format!("tuna-faces-{}", std::process::id()));
        let (empty, faces, more) = (root.join("a"), root.join("b"), root.join("c"));
        for dir in [&empty, &faces, &more] {
            std::fs::create_dir_all(dir.join("legacy")).unwrap();
        }
        for file in ["b/yellow.jpg", "b/bike.jpg", "b/legacy/old.jpg", "c/x.png"] {
            std::fs::write(root.join(file), "").unwrap();
        }
        std::os::unix::fs::symlink("legacy/old.jpg", faces.join("old.jpg")).unwrap();
        let dirs = || [&empty, &faces, &more].into_iter().cloned();
        let names = |all| -> Vec<_> {
            let found = faces_in(dirs(), all).unwrap().into_iter();
            found
                .map(|f| f.file_name().unwrap().to_string_lossy().into_owned())
                .collect()
        };
        assert_eq!(names(false), ["bike.jpg", "yellow.jpg"]);
        assert_eq!(names(true), ["bike.jpg", "yellow.jpg", "x.png"]);
        assert_eq!(faces_in([empty].into_iter(), true), None);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn parental_controls_add_two_pages_and_the_parents_account() {
        let (mut t, fake) = page_with(Fake::default());
        t.type_text("Ada");
        t.click(PARENTAL_SWITCH);
        t.click("setup_forward");
        t.type_text("secret");
        write(&mut t, "own_password/confirm_entry", "secret");
        t.press(Press::Enter);
        assert_eq!(t.app().step(), Step::ParentalControls);
        t.click("restrict_web_browsers");
        t.click("setup_forward");
        assert_eq!(t.app().step(), Step::ParentPassword);
        t.type_text("parent");
        write(&mut t, "parent_password/confirm_entry", "parent");
        t.press(Press::Enter);
        assert_eq!(t.app().step(), Step::Done);
        let asked = fake.users.asked();
        assert!(asked[0].starts_with("create administrator"));
        assert!(asked.contains(&"create ada (Ada) admin=false".into()));
        assert!(asked.contains(&"ada: Password(\"secret\")".into()));
        assert!(asked.iter().any(|a| a.contains("x-scheme-handler/http")));
        assert_eq!(asked.last().unwrap(), "administrator: Password(\"parent\")");
    }

    #[test]
    fn without_parental_controls_the_account_is_made_on_the_last_page() {
        let (mut t, fake) = page_with(Fake::default());
        t.type_text("Ada");
        t.press(Press::Enter);
        t.type_text("secret");
        write(&mut t, "own_password/confirm_entry", "secret");
        assert!(fake.users.asked().is_empty());
        t.press(Press::Enter);
        assert_eq!(t.app().step(), Step::Done);
        assert_eq!(fake.users.asked()[0], "create ada (Ada) admin=true");
    }

    #[test]
    fn an_account_that_cannot_be_made_is_told_in_a_dialog() {
        let users = users::Fake {
            fails_at: Some("create"),
            ..users::Fake::default()
        };
        let (mut t, _) = page_with(Fake {
            users: Arc::new(users),
            ..Fake::default()
        });
        t.type_text("Ada");
        t.press(Press::Enter);
        t.type_text("secret");
        write(&mut t, "own_password/confirm_entry", "secret");
        t.press(Press::Enter);
        assert!(t.reads("Setup Failed"));
        assert!(t.reads("Failed to create user 'ada': no"));
    }

    fn enterprise_page(fake: Fake) -> (Tester<Setup>, Arc<Fake>) {
        let (mut t, fake) = page_with(Fake {
            realms: Some(Vec::new()),
            ..fake
        });
        t.click("page_toggle");
        t.type_text("example.com");
        write(&mut t, LOGIN, "ada");
        write(&mut t, PASSWORD, "secret");
        (t, fake)
    }

    const BOTH: [Owner; 2] = [Owner::User, Owner::Administrator];

    #[test]
    fn enterprise_login_needs_realmd_and_a_network() {
        let mut t = page();
        assert!(!t.has("page_toggle"));
        let (mut with, _) = page_with(Fake {
            realms: Some(Vec::new()),
            ..Fake::default()
        });
        assert!(with.has("page_toggle"));
        with.act(|s, _| {
            s.account.offline = true;
            show_kind(s);
        });
        assert!(!with.has("page_toggle"));
        assert!(with.reads("Go online to set up Enterprise Login."));
        assert!(!t.reads("Go online to set up Enterprise Login."));
    }

    #[test]
    fn a_domain_is_joined_with_the_persons_own_password() {
        let (mut t, fake) = enterprise_page(Fake {
            found: Ok(vec![realmd::sample("example.com", &BOTH)]),
            ..Fake::default()
        });
        assert!(next(&t));
        t.click("setup_forward");
        assert_eq!(
            *fake.joined.lock().unwrap(),
            ["example.com User ada secret"]
        );
        assert_eq!(fake.users.asked()[0], "cache ada@example.com");
        assert_eq!(
            t.app().step(),
            Step::Done,
            "there is no password left to set"
        );
        assert!(!fake.users.asked().iter().any(|a| a.starts_with("create")));
    }

    #[test]
    fn a_domain_nobody_knows_is_marked() {
        let (mut t, _) = enterprise_page(Fake::default());
        t.click("setup_forward");
        assert_eq!(t.app().step(), Step::Account);
        let ui = &t.app().ui;
        let icon = ui.string(DOMAIN, "secondary-icon-name");
        assert_eq!(icon, "dialog-warning-symbolic");
        let why = ui.string(DOMAIN, "secondary-icon-tooltip-text");
        assert_eq!(why, "No such domain or realm found");
        assert!(next(&t), "it can be tried again");
        t.type_text("x");
        assert_eq!(t.app().ui.string(DOMAIN, "secondary-icon-name"), "");
    }

    #[test]
    fn an_administrator_is_asked_when_the_person_may_not_join() {
        let realm = Realm {
            administrator: "Admin".into(),
            ..realmd::sample("example.com", &BOTH)
        };
        let wrong = || JoinError::BadLogin("wrong password".into());
        let (mut t, fake) = enterprise_page(Fake {
            found: Ok(vec![realm]),
            refuses: Mutex::new(vec![wrong(), wrong()]),
            ..Fake::default()
        });
        t.click("setup_forward");
        assert!(t.reads("Domain Administrator Login"));
        assert!(!t.reads("wrong password"), "nobody was asked yet");
        t.type_text("hunter2");
        t.click("button_ok");
        assert!(t.reads("Domain Administrator Login"));
        let why = t
            .app()
            .ui
            .string("join_name", "secondary-icon-tooltip-text");
        assert_eq!(why, "wrong password");
        t.type_text("hunter3");
        write(&mut t, "join_computer", "-2");
        t.click("button_ok");
        assert_eq!(fake.hostname(), "tuna-2");
        assert_eq!(
            *fake.joined.lock().unwrap(),
            [
                "example.com User ada secret",
                "example.com Administrator Admin hunter2",
                "example.com Administrator Admin hunter3",
            ]
        );
        assert_eq!(t.app().step(), Step::Done);
    }

    #[test]
    fn cancelling_the_administrators_dialog_goes_back_to_the_page() {
        let (mut t, _) = enterprise_page(Fake {
            found: Ok(vec![realmd::sample("example.com", &[Owner::Administrator])]),
            ..Fake::default()
        });
        t.click("setup_forward");
        assert!(t.has("setup_cancel"));
        t.click("button_cancel");
        assert!(!t.reads("Domain Administrator Login"));
        assert_eq!(t.app().step(), Step::Account);
        assert!(next(&t) && !t.has("setup_cancel"));
    }

    #[test]
    fn other_failures_are_told_in_a_dialog() {
        let found = || Ok(vec![realmd::sample("example.com", &BOTH)]);
        let (mut t, _) = enterprise_page(Fake {
            found: found(),
            refuses: Mutex::new(vec![JoinError::Other("no route".into())]),
            ..Fake::default()
        });
        t.click("setup_forward");
        assert!(t.reads("Failed to join domain") && t.reads("no route"));
        assert_eq!(t.app().step(), Step::Account);
        let (mut t, _) = enterprise_page(Fake {
            found: found(),
            permit_fails: true,
            ..Fake::default()
        });
        t.click("setup_forward");
        assert!(t.reads("Failed to register account") && t.reads("not allowed"));
    }

    #[test]
    fn a_domain_this_computer_is_in_is_filled_in() {
        let realm = Realm {
            configured: true,
            ..realmd::sample("example.com", &[])
        };
        let (mut t, fake) = page_with(Fake {
            realms: Some(vec![realm.clone(), realm]),
            ..Fake::default()
        });
        assert_eq!(t.app().account.realms.len(), 1);
        t.click("page_toggle");
        write(&mut t, LOGIN, "ada");
        t.click("setup_forward");
        assert!(fake.joined.lock().unwrap().is_empty());
        assert_eq!(t.app().step(), Step::Done);
    }
}
