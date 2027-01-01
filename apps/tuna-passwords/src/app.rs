//! The app: what is open, what is shown, and what happens when something is pressed.

use std::cell::Cell;
use std::collections::HashSet;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use adw::Event;
use adw::prelude::*;
use adw::rune::edit::KeyEvent;
use gio::prelude::FileExt;
use keepass::db::{EntryId, GroupId};

use crate::file::{self, SaveError, SaveJob, Saver};
use crate::store::Store;
use crate::ticker::Ticker;
use crate::vault::{Draft, Scope, Vault};

/// How many entries a list shows before it is asked for more.
pub(crate) const PAGE: usize = 200;

/// What the unlock screen has.
#[derive(Default)]
pub struct Unlock {
    pub path: Option<PathBuf>,
    pub password: String,
    pub key_file: Option<PathBuf>,
    pub error: Option<String>,
    pub busy: bool,
}

/// What is asked for a new database, or to lock one differently.
#[derive(Default)]
pub struct NewKey {
    /// Where the new database goes. None changes the key of the one that is open.
    pub path: Option<PathBuf>,
    pub name: String,
    pub current: String,
    pub password: String,
    pub again: String,
    pub key_file: Option<PathBuf>,
    pub error: Option<String>,
    pub busy: bool,
}

/// An entry being edited.
pub struct Edit {
    pub draft: Draft,
    /// To see whether there is anything to lose.
    pub before: Draft,
}

impl Edit {
    pub fn changed(&self) -> bool {
        self.draft != self.before
    }
}

/// What the page beside the sidebar shows.
pub enum Place {
    List,
    Entry(EntryId),
    Edit(Box<Edit>),
}

/// A window over the others.
pub enum Over {
    Preferences,
    About,
    Shortcuts,
    NewKey(NewKey),
    /// Makes a password for the entry being edited.
    Generator(String),
    /// The name of a new group inside the first, or a new name for the second.
    Group {
        parent: Option<GroupId>,
        rename: Option<GroupId>,
        name: String,
    },
    Versions(EntryId),
}

/// A question.
pub enum Ask {
    Delete(EntryId),
    DeleteGroup(GroupId),
    EmptyBin,
    /// An edit would be lost. What to do then.
    Discard(After),
    Convert,
    /// The file was changed by another program.
    Changed(Box<SaveJob>),
    /// Saving failed.
    Failed(Box<SaveJob>, String),
}

/// What follows once nothing is being edited.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum After {
    Show(Scope),
    Lock,
    Close,
    Open(PathBuf),
    /// Back to the entry, or the list for a new one.
    Back,
}

pub struct Passwords {
    handle: Option<Handle<Self>>,
    saver: Option<Saver>,
    ticker: Option<Ticker>,
    pub store: Store,
    pub unlock: Unlock,
    pub vault: Option<Vault>,
    pub scope: Scope,
    pub search: String,
    pub shown: usize,
    pub place: Place,
    /// Fields whose text is shown in full.
    pub revealed: HashSet<String>,
    pub over: Option<Over>,
    pub ask: Option<Ask>,
    /// What was given to be saved last, and its turn.
    sent: (u64, PathBuf),
    /// The turn that is done.
    done: u64,
    /// The revision that is in the file.
    saved: u64,
    close_when_saved: bool,
    /// When something was last done here.
    used: Cell<Instant>,
    /// The next redraw isn't because of someone.
    ticking: Cell<bool>,
}

impl Passwords {
    /// The app, with what it remembers. Without a handle everything happens at once, for tests.
    pub fn new(store: Store, handle: Option<Handle<Self>>) -> Self {
        adw::icon::add([(
            "open-website-symbolic",
            include_str!("../data/icons/open-website-symbolic.svg"),
        )]);
        let recent = store.recent.first().cloned();
        let unlock = Unlock {
            path: recent.as_ref().map(|r| r.path.clone()),
            key_file: recent.and_then(|r| r.key_file),
            ..Unlock::default()
        };
        let saver = handle.clone().map(|handle| {
            Saver::new(move |job, how| handle.update(move |app, ev| app.was_saved(job, how, ev)))
        });
        let ticker = handle
            .clone()
            .map(|handle| Ticker::new(move || handle.update(|app: &mut Self, ev| app.tick(ev))));
        if let Some(handle) = handle.clone() {
            handle.update(|_, ev| ev.focus_field("password"));
            crate::session::on_lock(move || {
                handle.update(|app: &mut Self, ev| {
                    if app.store.lock_with_screen {
                        app.lock_if_idle(ev);
                    }
                });
            });
        }
        Self {
            handle,
            saver,
            ticker,
            store,
            unlock,
            vault: None,
            scope: Scope::All,
            search: String::new(),
            shown: PAGE,
            place: Place::List,
            revealed: HashSet::new(),
            over: None,
            ask: None,
            sent: (0, PathBuf::new()),
            done: 0,
            saved: 0,
            close_when_saved: false,
            used: Cell::new(Instant::now()),
            ticking: Cell::new(false),
        }
    }

    /// Runs `work` away from the window, then `then` with what it gave.
    fn background<T: Send + 'static>(
        &mut self,
        ev: &mut Event<'_>,
        work: impl FnOnce() -> T + Send + 'static,
        then: impl FnOnce(&mut Self, T, &mut Event<'_>) + Send + 'static,
    ) {
        match self.handle.clone() {
            Some(handle) => {
                std::thread::spawn(move || {
                    let done = work();
                    handle.update(move |app, ev| then(app, done, ev));
                });
            }
            None => then(self, work(), ev),
        }
    }

    // Opening.

    /// Shows a database to unlock.
    pub fn choose(&mut self, path: PathBuf, ev: &mut Event<'_>) {
        self.start_with(path);
        ev.forget_typed("password");
        ev.focus_field("password");
    }

    pub fn start_with(&mut self, path: PathBuf) {
        let known = self.store.recent.iter().find(|r| r.path == path);
        self.unlock = Unlock {
            key_file: known.and_then(|r| r.key_file.clone()),
            path: Some(path),
            ..Unlock::default()
        };
    }

    pub fn open_dialog(&mut self, ev: &mut Event<'_>) {
        let kinds: &[(&str, &[&str])] = &[("KeePass databases", &["kdbx", "kdb"])];
        ev.open_file("Open Database", kinds, |app: &mut Self, path, ev| {
            app.leave(After::Open(path), ev);
        });
    }

    pub fn unlock(&mut self, ev: &mut Event<'_>) {
        let Some(path) = self.unlock.path.clone().filter(|_| !self.unlock.busy) else {
            return;
        };
        if self.saving() {
            // What is in the file is about to change.
            self.unlock.error = Some("Your last changes are still being saved. Try again.".into());
            return;
        }
        let password = zeroize::Zeroizing::new(std::mem::take(&mut self.unlock.password));
        ev.forget_typed("password");
        self.unlock.busy = true;
        self.unlock.error = None;
        let key_file = self.unlock.key_file.clone();
        let (from, key) = (path.clone(), key_file.clone());
        self.background(
            ev,
            move || Vault::open(&from, &password, key.as_deref()),
            move |app, opened, ev| {
                app.unlock.busy = false;
                match opened {
                    // Someone chose another meanwhile.
                    _ if app.unlock.path.as_ref() != Some(&path) => {}
                    Ok(vault) => {
                        app.store.opened(&path, key_file.as_deref());
                        app.show(vault, ev);
                    }
                    Err(e) => {
                        app.unlock.error = Some(e.to_string());
                        ev.focus_field("password");
                    }
                }
            },
        );
    }

    /// Shows an open database.
    pub(crate) fn show(&mut self, vault: Vault, ev: &mut Event<'_>) {
        self.saved = vault.revision;
        self.unlock.path = Some(vault.path.clone());
        self.vault = Some(vault);
        self.over = None;
        self.go(Scope::All, ev);
        // A narrow window shows the entries before the groups.
        ev.show_content(true);
        ev.focus_field("search");
        self.used.set(Instant::now());
        self.schedule();
    }

    pub fn go(&mut self, scope: Scope, _ev: &mut Event<'_>) {
        self.scope = scope;
        self.search.clear();
        self.shown = PAGE;
        self.place = Place::List;
        self.revealed.clear();
    }

    pub fn show_entry(&mut self, id: EntryId) {
        self.revealed.clear();
        self.place = Place::Entry(id);
        self.schedule();
    }

    // Leaving.

    /// Does `after`, but asks first if that would lose an edit.
    pub fn leave(&mut self, after: After, ev: &mut Event<'_>) {
        match &self.place {
            Place::Edit(edit) if edit.changed() => self.ask = Some(Ask::Discard(after)),
            _ => self.follow(after, ev),
        }
    }

    pub(crate) fn follow(&mut self, after: After, ev: &mut Event<'_>) {
        if let Place::Edit(edit) = &self.place {
            let id = edit.draft.id;
            self.place = id.map_or(Place::List, Place::Entry);
            self.forget_edit(ev);
            self.schedule();
        }
        match after {
            After::Back => {}
            After::Show(scope) => self.go(scope, ev),
            After::Lock => self.lock(ev),
            After::Open(path) => {
                self.lock(ev);
                self.choose(path, ev);
            }
            After::Close => self.close(ev),
        }
    }

    fn forget_edit(&mut self, ev: &mut Event<'_>) {
        for key in crate::pages::FIELDS {
            ev.forget_typed(key);
        }
        for n in 0..crate::pages::MOST_FIELDS {
            ev.forget_typed(&format!("field-name-{n}"));
            ev.forget_typed(&format!("field-value-{n}"));
        }
    }

    /// Closes the database. What isn't on the disk yet still gets there.
    pub fn lock(&mut self, ev: &mut Event<'_>) {
        if self.vault.take().is_none() {
            return;
        }
        ev.tx.clear_secret_clipboard();
        self.forget_edit(ev);
        for key in crate::pages::KEY_FIELDS {
            ev.forget_typed(key);
        }
        self.search.clear();
        ev.forget_typed("search");
        self.place = Place::List;
        self.scope = Scope::All;
        self.revealed.clear();
        self.over = None;
        // A question about a file that wasn't saved stays: it holds what would be lost.
        self.ask
            .take_if(|ask| !matches!(ask, Ask::Changed(_) | Ask::Failed(..)));
        let recent = self.store.recent.first();
        self.unlock.key_file = recent.and_then(|r| r.key_file.clone());
        self.unlock.password.clear();
        self.unlock.error = None;
        ev.focus_field("password");
    }

    /// Locks unless that would lose what someone is typing.
    fn lock_if_idle(&mut self, ev: &mut Event<'_>) {
        let typing = match (&self.place, &self.over) {
            (Place::Edit(edit), _) => edit.changed(),
            (_, Some(Over::NewKey(_))) => true,
            _ => false,
        };
        if !typing {
            self.lock(ev);
        }
    }

    fn close(&mut self, ev: &mut Event<'_>) {
        if self.saving() {
            self.close_when_saved = true;
            ev.toast("Saving before closing…");
        } else {
            ev.tx.clear_secret_clipboard();
            ev.close();
        }
    }

    // Time.

    /// When there is something to do next: a new one-time code to show, or locking.
    fn schedule(&self) {
        let Some(ticker) = &self.ticker else {
            return;
        };
        let Some(vault) = &self.vault else {
            return ticker.at(None);
        };
        let lock = self.lock_at();
        let code = match self.place {
            Place::Entry(id) if vault.otp(id).is_some() => {
                Some(Instant::now() + Duration::from_secs(1))
            }
            _ => None,
        };
        ticker.at(lock.into_iter().chain(code).min());
    }

    fn lock_at(&self) -> Option<Instant> {
        let minutes = u64::from(self.store.lock_minutes);
        (minutes > 0).then(|| self.used.get() + Duration::from_secs(60 * minutes))
    }

    pub(crate) fn tick(&mut self, ev: &mut Event<'_>) {
        self.ticking.set(true);
        if self.lock_at().is_some_and(|at| at <= Instant::now()) {
            self.lock_if_idle(ev);
            if self.vault.is_some() {
                // Look again later.
                self.used.set(Instant::now());
            }
        }
        self.schedule();
    }

    #[cfg(test)]
    pub(crate) fn unused_for(&self, time: Duration) {
        self.used.set(Instant::now() - time);
    }

    /// Notes that someone did something, for locking.
    pub(crate) fn drawn(&self) {
        if !self.ticking.replace(false) {
            self.used.set(Instant::now());
        }
    }

    pub fn set_lock_minutes(&mut self, minutes: u32) {
        self.store.lock_minutes = minutes;
        self.store.save();
        self.schedule();
    }

    // Saving.

    /// Saves, if anything changed since the last time.
    pub(crate) fn save(&mut self, ev: &mut Event<'_>) {
        let Some(vault) = self.vault.as_ref().filter(|v| v.revision != self.saved) else {
            return;
        };
        let job = vault.job(false);
        self.saved = vault.revision;
        self.save_job(job, ev);
    }

    /// Whether something is on its way to the disk.
    pub fn saving(&self) -> bool {
        self.done < self.sent.0
    }

    pub(crate) fn save_job(&mut self, mut job: SaveJob, ev: &mut Event<'_>) {
        self.sent = (self.sent.0 + 1, job.path.clone());
        job.turn = self.sent.0;
        match &self.saver {
            Some(saver) => saver.save(job),
            None => {
                let how = job.run();
                self.was_saved(job, how, ev);
            }
        }
    }

    fn was_saved(&mut self, job: SaveJob, how: Result<(), SaveError>, ev: &mut Event<'_>) {
        self.done = job.turn;
        // A newer one for the same file follows, and it has everything this one has.
        let again = self.saving() && self.sent.1 == job.path;
        match how {
            Ok(()) => {}
            Err(_) if again => {}
            Err(SaveError::Changed) => self.ask = Some(Ask::Changed(Box::new(job))),
            Err(SaveError::Failed(why)) => self.ask = Some(Ask::Failed(Box::new(job), why)),
        }
        if self.close_when_saved && !self.saving() {
            self.close_when_saved = false;
            if self.ask.is_none() {
                self.close(ev);
            }
        }
    }

    /// Whether the open database is the one this is about.
    fn is_open(&self, job: &SaveJob) -> bool {
        self.vault.as_ref().is_some_and(|v| v.path == job.path)
    }

    /// Answers the question about a file another program changed.
    pub(crate) fn settle(&mut self, job: SaveJob, answer: &str, ev: &mut Event<'_>) {
        match answer {
            "mine" => self.save_job(SaveJob { force: true, ..job }, ev),
            "copy" => self.save_copy(job, true, ev),
            "theirs" => self.reread(job, ev),
            // Nothing is decided by Escape.
            _ => self.ask = Some(Ask::Changed(Box::new(job))),
        }
    }

    /// Answers the question about a file that couldn't be written.
    pub(crate) fn settle_failed(
        &mut self,
        job: SaveJob,
        why: String,
        answer: &str,
        ev: &mut Event<'_>,
    ) {
        match answer {
            "again" => self.save_job(job, ev),
            "copy" => self.save_copy(job, false, ev),
            "discard" => {}
            _ => self.ask = Some(Ask::Failed(Box::new(job), why)),
        }
    }

    /// Puts what wasn't saved in a file of its own, and asks again if no place is picked.
    fn save_copy(&mut self, job: SaveJob, then_reread: bool, ev: &mut Event<'_>) {
        let name = format!("{} (my changes).kdbx", file::name(&job.path));
        // Until there is an answer the question stays, so that closing the dialog loses nothing.
        self.ask = Some(if then_reread {
            Ask::Changed(Box::new(job.clone()))
        } else {
            Ask::Failed(Box::new(job.clone()), "It isn’t saved yet.".into())
        });
        ev.save_file("Save a Copy", name, move |app: &mut Self, path, ev| {
            app.ask = None;
            if path == job.path {
                return app.save_job(SaveJob { force: true, ..job }, ev);
            }
            let copy = SaveJob {
                path,
                force: true,
                seen: Default::default(),
                ..job.clone()
            };
            app.save_job(copy, ev);
            ev.toast("Your version is in the copy");
            if then_reread {
                app.reread(job, ev);
            }
        });
    }

    fn reread(&mut self, job: SaveJob, ev: &mut Event<'_>) {
        if !self.is_open(&job) {
            return;
        }
        let path = job.path.clone();
        self.background(
            ev,
            move || Vault::reread(&job),
            move |app, read, ev| {
                if !app.vault.as_ref().is_some_and(|v| v.path == path) {
                    return;
                }
                match read {
                    Ok(vault) => app.show(vault, ev),
                    // Its password was changed as well, say.
                    Err(e) => {
                        app.lock(ev);
                        app.unlock.error = Some(e.to_string());
                    }
                }
            },
        );
    }

    /// Changes the open database, and saves.
    pub(crate) fn change<T>(
        &mut self,
        ev: &mut Event<'_>,
        f: impl FnOnce(&mut Vault) -> T,
    ) -> Option<T> {
        let done = f(self.vault.as_mut()?);
        self.save(ev);
        Some(done)
    }

    // Entries.

    pub fn edit(&mut self, id: EntryId, _ev: &mut Event<'_>) {
        let Some(vault) = self.vault.as_ref().filter(|v| !v.read_only()) else {
            return;
        };
        if let Some(draft) = vault.draft(id) {
            self.begin(draft.clone(), draft);
        }
    }

    fn begin(&mut self, before: Draft, draft: Draft) {
        self.revealed.clear();
        self.over = None;
        self.place = Place::Edit(Box::new(Edit { draft, before }));
    }

    pub fn add(&mut self, ev: &mut Event<'_>) {
        let Some(vault) = self.vault.as_ref().filter(|v| !v.read_only()) else {
            return;
        };
        let group = match self.scope {
            Scope::Group(group) if !vault.in_bin(group) => group,
            _ => vault.root(),
        };
        let blank = vault.blank(group);
        let draft = Draft {
            password: self.store.recipe.make(),
            ..blank.clone()
        };
        // A new one that nobody typed in isn't worth a question.
        self.begin(draft.clone(), draft);
        ev.show_content(true);
        ev.focus_field("title");
    }

    /// The entry being edited.
    pub fn draft(&mut self) -> Option<&mut Draft> {
        match &mut self.place {
            Place::Edit(edit) => Some(&mut edit.draft),
            _ => None,
        }
    }

    pub fn apply(&mut self, ev: &mut Event<'_>) {
        let Place::Edit(edit) = &self.place else {
            return;
        };
        if let Some(problem) = problem(&edit.draft) {
            if edit.draft.title.trim().is_empty() {
                ev.focus_field("title");
            }
            return ev.toast(problem);
        }
        let draft = edit.draft.clone();
        self.forget_edit(ev);
        match self.change(ev, |vault| vault.apply(draft)).flatten() {
            Some(id) => self.show_entry(id),
            None => {
                self.place = Place::List;
                ev.toast("The entry is gone");
            }
        }
    }

    pub fn restore_version(&mut self, id: EntryId, index: usize) {
        let Some(vault) = self.vault.as_ref().filter(|v| !v.read_only()) else {
            return;
        };
        if let (Some(before), Some(draft)) = (vault.draft(id), vault.version(id, index)) {
            self.begin(before, draft);
        }
    }

    pub fn attach(&mut self, ev: &mut Event<'_>) {
        ev.open_file("Attach File", &[], |app: &mut Self, path, ev| {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            match file::read_small(&path) {
                Ok(bytes) => {
                    if let Some(draft) = app.draft() {
                        draft.new_files.push((name.into_owned(), bytes));
                    }
                }
                Err(why) => ev.toast(format!("{name} can’t be attached: {why}")),
            }
        });
    }

    pub fn save_attachment(&mut self, id: EntryId, name: String, ev: &mut Event<'_>) {
        ev.save_file(
            "Save File",
            name.clone(),
            move |app: &mut Self, path, ev| {
                let data = app.vault.as_ref().and_then(|v| v.attachment(id, &name));
                let Some(data) = data else {
                    return;
                };
                match file::replace(&path, &data) {
                    Ok(()) => ev.toast("Saved, and no longer encrypted there"),
                    Err(e) => ev.toast(format!("It wasn’t saved: {e}")),
                }
            },
        );
    }

    // The clipboard.

    /// Copies text that is kept out of clipboard histories and taken back after a while.
    pub fn copy(&mut self, text: String, what: &str, ev: &mut Event<'_>) {
        if text.is_empty() {
            return ev.toast(format!("There is no {} to copy", what.to_lowercase()));
        }
        let seconds = self.store.clear_seconds;
        ev.tx
            .copy_secret(text, Duration::from_secs(u64::from(seconds)));
        ev.toast(format!("{what} copied, for {seconds} seconds"));
    }

    pub fn copy_field(&mut self, id: EntryId, what: &str, ev: &mut Event<'_>) {
        let Some(vault) = &self.vault else {
            return;
        };
        let text = if what == "Code" {
            vault
                .otp(id)
                .and_then(Result::ok)
                .and_then(|otp| otp.value_now().ok())
                .map(|code| code.code)
        } else {
            vault.shown(id).map(|draft| match what {
                "Username" => draft.username,
                "Password" => draft.password,
                _ => draft.url,
            })
        };
        self.copy(text.unwrap_or_default(), what, ev);
    }

    // Keys.

    pub fn new_database(&mut self, ev: &mut Event<'_>) {
        ev.save_file(
            "New Database",
            "Passwords.kdbx",
            |app: &mut Self, mut path, _| {
                if path.extension().is_none() {
                    path.set_extension("kdbx");
                }
                app.over = Some(Over::NewKey(NewKey {
                    name: file::name(&path),
                    path: Some(path),
                    ..NewKey::default()
                }));
            },
        );
    }

    /// Makes the database, or changes the key of the open one.
    pub fn set_key(&mut self, ev: &mut Event<'_>) {
        let Some(Over::NewKey(asked)) = &mut self.over else {
            return;
        };
        if asked.busy {
            return;
        }
        asked.error = None;
        if asked.password != asked.again {
            asked.error = Some("The two passwords are not the same".into());
            return;
        }
        if asked.password.is_empty() && asked.key_file.is_none() {
            asked.error = Some("Choose a password or a key file".into());
            return;
        }
        let (password, key_file) = (asked.password.clone(), asked.key_file.clone());
        let Some(path) = asked.path.clone() else {
            let Some(vault) = &mut self.vault else {
                return;
            };
            if !vault.is_key(&asked.current, self.unlock.key_file.as_deref()) {
                asked.error = Some("The current password is wrong".into());
                return;
            }
            if let Err(e) = vault.set_key(&password, key_file.as_deref()) {
                asked.error = Some(e.to_string());
                return;
            }
            self.store.opened(&vault.path, key_file.as_deref());
            self.unlock.key_file = key_file;
            self.close_key(ev);
            self.save(ev);
            ev.toast("The database has a new password");
            return;
        };
        asked.busy = true;
        let name = asked.name.clone();
        let (to, key) = (path.clone(), key_file.clone());
        self.background(
            ev,
            move || Vault::create(&to, &name, &password, key.as_deref()),
            move |app, made, ev| match made {
                Ok(vault) => {
                    app.close_key(ev);
                    app.store.opened(&path, key_file.as_deref());
                    app.unlock.key_file = key_file;
                    app.show(vault, ev);
                }
                Err(why) => {
                    if let Some(Over::NewKey(asked)) = &mut app.over {
                        asked.busy = false;
                        asked.error = Some(why);
                    }
                }
            },
        );
    }

    pub(crate) fn close_key(&mut self, ev: &mut Event<'_>) {
        for key in crate::pages::KEY_FIELDS {
            ev.forget_typed(key);
        }
        self.over = None;
    }
}

/// Why an edit can't be saved as it is.
pub fn problem(draft: &Draft) -> Option<&'static str> {
    if draft.title.trim().is_empty() {
        return Some("The entry needs a title");
    }
    if !crate::vault::otp_works(&draft.otp) {
        return Some("The one-time code secret isn’t right");
    }
    None
}

impl App for Passwords {
    fn view(&self, _: &ViewCx) -> Window<Self> {
        self.drawn();
        crate::pages::window(self)
    }

    fn key(&mut self, key: &KeyEvent, ev: &mut Event<'_>) -> bool {
        if self.ask.is_some() || self.over.is_some() {
            return false;
        }
        if key.is_command('o') {
            self.open_dialog(ev);
            return true;
        }
        if self.vault.is_none() {
            return false;
        }
        if key.is_command('l') {
            self.leave(After::Lock, ev);
            return true;
        }
        if let Place::Edit(_) = self.place {
            if key.is_command('s') {
                self.apply(ev);
                return true;
            }
            if key.key == adw::rune::Key::Escape {
                self.leave(After::Back, ev);
                return true;
            }
            return false;
        }
        if let Place::Entry(id) = self.place {
            for (letter, what) in [('b', "Username"), ('c', "Password"), ('t', "Code")] {
                if key.is_command(letter) {
                    self.copy_field(id, what, ev);
                    return true;
                }
            }
            if key.is_command('e') {
                self.edit(id, ev);
                return true;
            }
            if key.key == adw::rune::Key::Escape {
                self.place = Place::List;
                return true;
            }
        }
        if key.is_command('n') {
            self.add(ev);
            return true;
        }
        if key.is_command('f') {
            self.place = Place::List;
            ev.show_content(true);
            ev.focus_field("search");
            return true;
        }
        false
    }

    fn may_close(&mut self, ev: &mut Event<'_>) -> bool {
        let editing = matches!(&self.place, Place::Edit(edit) if edit.changed());
        if !editing
            && !self.saving()
            && !matches!(self.ask, Some(Ask::Changed(_) | Ask::Failed(..)))
        {
            ev.tx.clear_secret_clipboard();
            return true;
        }
        if !matches!(self.ask, Some(Ask::Changed(_) | Ask::Failed(..))) {
            self.leave(After::Close, ev);
        }
        false
    }

    fn started_again(&mut self, args: &[String], ev: &mut Event<'_>) {
        if let Some(path) = file_in(args) {
            let open = self.vault.as_ref().is_some_and(|v| v.path == path);
            if !open {
                self.leave(After::Open(path), ev);
            }
        }
    }
}

/// The database that the app was started with.
pub fn file_in(args: &[String]) -> Option<PathBuf> {
    let file = args.iter().skip(1).find(|a| !a.starts_with('-'))?;
    gio::File::for_commandline_arg(file).path()
}
