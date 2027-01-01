//! A KeePass database that is open: what is in it, and changing it.
//!
//! Nothing here knows of windows. What KeePassXC keeps in a database that this app has no use for
//! stays in it as it was, because the whole database is kept and only what someone edits changes.

use std::collections::HashSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use keepass::config::{DatabaseConfig, DatabaseVersion, KdfConfig};
use keepass::db::{Entry, EntryId, EntryRef, GroupId, GroupRef, TOTP, Times, Value};
use keepass::{Database, DatabaseKey};
use uuid::Uuid;

use crate::file::{self, Digest, SaveJob};

pub const TITLE: &str = "Title";
pub const USERNAME: &str = "UserName";
pub const PASSWORD: &str = "Password";
pub const URL: &str = "URL";
pub const NOTES: &str = "Notes";
pub const OTP: &str = "otp";
/// The fields every entry has.
const STANDARD: [&str; 5] = [TITLE, USERNAME, PASSWORD, URL, NOTES];
/// What KeePassXC keeps a passkey in.
const PASSKEY: &str = "KPEX_PASSKEY_";
/// Where KeePassXC kept one-time codes before it used `otp`.
const OLD_OTP: [&str; 2] = ["TOTP Seed", "TOTP Settings"];
/// KeePass's own icon for a recycle bin.
const BIN_ICON: usize = 43;

/// Why a database didn't open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpenError {
    /// The password or the key file isn't the right one.
    WrongKey,
    /// The file can't be read.
    Unreadable(String),
    /// The key file can't be read.
    KeyFile(String),
    /// The file is no KeePass database, or is damaged.
    NotADatabase(String),
}

impl std::fmt::Display for OpenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::WrongKey => f.write_str("The password or key file is wrong"),
            Self::Unreadable(why) => write!(f, "The file can’t be read: {why}"),
            Self::KeyFile(why) => write!(f, "The key file can’t be read: {why}"),
            Self::NotADatabase(why) => {
                write!(f, "This isn’t a KeePass database, or it is damaged: {why}")
            }
        }
    }
}

/// An open database.
pub struct Vault {
    pub path: PathBuf,
    db: Database,
    key: DatabaseKey,
    /// What the file held when this app last read or wrote it. The thread that saves shares it.
    seen: Arc<Mutex<Digest>>,
    /// Counts the changes.
    pub revision: u64,
}

/// An entry in a list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Summary {
    pub id: EntryId,
    pub title: String,
    pub username: String,
    pub expired: bool,
    pub has_password: bool,
}

/// A group in the sidebar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folder {
    pub id: GroupId,
    pub name: String,
    pub level: usize,
    pub bin: bool,
}

/// A field someone added to an entry.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Field {
    pub name: String,
    pub value: String,
    pub protected: bool,
}

/// An entry as it is shown and edited.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Draft {
    /// None for a new one.
    pub id: Option<EntryId>,
    pub group: GroupId,
    pub title: String,
    pub username: String,
    pub password: String,
    pub url: String,
    pub notes: String,
    /// A link that starts with `otpauth://`, or only the secret.
    pub otp: String,
    pub tags: String,
    pub fields: Vec<Field>,
    /// Names of the files that stay.
    pub files: Vec<String>,
    pub new_files: Vec<(String, Vec<u8>)>,
}

/// Which entries to list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    /// Everything that isn't in the recycle bin.
    All,
    /// What is right in this group.
    Group(GroupId),
}

/// An older version of an entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Version {
    pub index: usize,
    pub when: String,
    pub title: String,
}

impl Vault {
    /// Reads the file. Slow on purpose: databases are made to take about a second to unlock.
    pub fn open(path: &Path, password: &str, key_file: Option<&Path>) -> Result<Self, OpenError> {
        let bytes = std::fs::read(path).map_err(|e| OpenError::Unreadable(e.to_string()))?;
        let key = key(password, key_file)?;
        let db = parse(&bytes, key.clone())?;
        Ok(Self {
            path: path.to_owned(),
            db,
            key,
            seen: Arc::new(Mutex::new(file::digest(&bytes))),
            revision: 0,
        })
    }

    /// Reads the file again, with the same key.
    pub fn reread(job: &SaveJob) -> Result<Self, OpenError> {
        let bytes = std::fs::read(&job.path).map_err(|e| OpenError::Unreadable(e.to_string()))?;
        let db = parse(&bytes, job.key.clone())?;
        Ok(Self {
            path: job.path.clone(),
            db,
            key: job.key.clone(),
            seen: Arc::new(Mutex::new(file::digest(&bytes))),
            revision: 0,
        })
    }

    /// Makes an empty database in a new file, or in place of what is there.
    pub fn create(
        path: &Path,
        name: &str,
        password: &str,
        key_file: Option<&Path>,
    ) -> Result<Self, String> {
        let key = key(password, key_file).map_err(|e| e.to_string())?;
        let vault = Self {
            key,
            ..Self::unsaved(path, name)
        };
        vault.job(true).run().map_err(|e| e.to_string())?;
        Ok(vault)
    }

    /// An empty database that isn't in the file yet, with no password.
    pub(crate) fn unsaved(path: &Path, name: &str) -> Self {
        let mut db = Database::with_config(config());
        db.meta.generator = Some("Tuna Passwords".into());
        db.meta.database_name = Some(name.to_owned());
        db.meta.recyclebin_enabled = Some(true);
        db.meta.history_max_items = Some(10);
        db.meta.history_max_size = Some(6 * 1024 * 1024);
        db.root_mut().name = name.to_owned();
        Self {
            path: path.to_owned(),
            db,
            key: DatabaseKey::new(),
            seen: Arc::default(),
            revision: 0,
        }
    }

    /// All it takes to save the database as it is now. `force` replaces the file even when another
    /// program has changed it.
    pub fn job(&self, force: bool) -> SaveJob {
        SaveJob {
            path: self.path.clone(),
            db: self.db.clone(),
            key: self.key.clone(),
            seen: self.seen.clone(),
            turn: 0,
            force,
        }
    }

    /// Whether the file is in a format that can only be read here.
    pub fn read_only(&self) -> bool {
        !matches!(self.db.config.version, DatabaseVersion::KDB4(_))
    }

    /// Changes the format to one that can be written: KDBX 4, which KeePassXC has read since 2017.
    pub fn convert(&mut self) {
        let compression = self.db.config.compression_config.clone();
        self.db.config = config();
        self.db.config.compression_config = compression;
        self.revision += 1;
    }

    /// Changes what the database is locked with. Without a new key file the old one is no longer
    /// needed.
    pub fn set_key(&mut self, password: &str, key_file: Option<&Path>) -> Result<(), OpenError> {
        self.key = key(password, key_file)?;
        self.db.meta.master_key_changed = Some(Times::now());
        self.revision += 1;
        Ok(())
    }

    /// Whether this is what the database is locked with.
    pub fn is_key(&self, password: &str, key_file: Option<&Path>) -> bool {
        key(password, key_file).is_ok_and(|key| key == self.key)
    }

    pub fn name(&self) -> String {
        let name = self.db.meta.database_name.clone().unwrap_or_default();
        if name.is_empty() {
            file::name(&self.path)
        } else {
            name
        }
    }

    pub fn root(&self) -> GroupId {
        self.db.root().id()
    }

    fn bin(&self) -> Option<GroupId> {
        self.db.recycle_bin().map(|g| g.id())
    }

    pub fn in_bin(&self, group: GroupId) -> bool {
        let Some(bin) = self.bin() else {
            return false;
        };
        self.ancestry(group).contains(&bin)
    }

    /// The group and everything it is in.
    fn ancestry(&self, group: GroupId) -> Vec<GroupId> {
        let mut all = Vec::new();
        let mut at = Some(group);
        while let Some(id) = at.filter(|id| !all.contains(id)) {
            all.push(id);
            at = self
                .db
                .group(id)
                .and_then(|g| g.parent().map(|parent| parent.id()));
        }
        all
    }

    /// Every group but the outermost, each after the one it is in; the recycle bin is last.
    pub fn folders(&self) -> Vec<Folder> {
        fn add(group: &GroupRef<'_>, level: usize, bin: Option<GroupId>, all: &mut Vec<Folder>) {
            for child in group.groups().filter(|g| Some(g.id()) != bin) {
                all.push(Folder {
                    id: child.id(),
                    name: child.name.clone(),
                    level,
                    bin: false,
                });
                add(&child, level + 1, bin, all);
            }
        }
        let bin = self.bin();
        let mut all = Vec::new();
        add(&self.db.root(), 0, bin, &mut all);
        if let Some(group) = self.db.recycle_bin() {
            all.push(Folder {
                id: group.id(),
                name: group.name.clone(),
                level: 0,
                bin: true,
            });
            let inside = all.len();
            add(&group, 1, None, &mut all);
            all[inside..].iter_mut().for_each(|f| f.bin = true);
        }
        all
    }

    pub fn group_name(&self, id: GroupId) -> Option<String> {
        self.db.group(id).map(|g| g.name.clone())
    }

    /// The names of the groups that lead to this one, without the outermost.
    pub fn group_path(&self, id: GroupId) -> String {
        let mut names: Vec<_> = self.ancestry(id);
        names.pop();
        let names = names.iter().rev().filter_map(|id| self.group_name(*id));
        names.collect::<Vec<_>>().join(" › ")
    }

    /// The entries in `scope` that have every word of `search` in them, by title.
    pub fn list(&self, scope: Scope, search: &str) -> Vec<Summary> {
        let words: Vec<_> = search.split_whitespace().map(str::to_lowercase).collect();
        let hidden: HashSet<_> = match scope {
            Scope::All => self.hidden_groups(!words.is_empty()),
            Scope::Group(_) => HashSet::new(),
        };
        let now = Times::now();
        let mut found: Vec<_> = self
            .db
            .iter_all_entries()
            .filter(|e| match scope {
                Scope::All => !hidden.contains(&e.parent().id()),
                Scope::Group(group) => e.parent().id() == group,
            })
            .filter(|e| self.matches(e, &words))
            .map(|e| Summary {
                id: e.id(),
                title: self.field(&e, TITLE),
                username: self.field(&e, USERNAME),
                expired: e.times.expires == Some(true) && e.times.expiry < now,
                has_password: e.get_password().is_some_and(|p| !p.is_empty()),
            })
            .map(|s| (s.title.to_lowercase(), s))
            .collect();
        found.sort_by(|(a, x), (b, y)| {
            (a, &x.username, x.id.uuid()).cmp(&(b, &y.username, y.id.uuid()))
        });
        found.into_iter().map(|(_, summary)| summary).collect()
    }

    /// Groups whose entries aren't among all: the recycle bin, and for a search those that
    /// KeePassXC was told not to search.
    fn hidden_groups(&self, searching: bool) -> HashSet<GroupId> {
        let bin = self.bin();
        let hidden = |id: GroupId| {
            let above = self.ancestry(id);
            let searched = above
                .iter()
                .find_map(|id| self.db.group(*id)?.enable_searching);
            bin.is_some_and(|bin| above.contains(&bin)) || (searching && searched == Some(false))
        };
        self.db
            .iter_all_groups()
            .map(|g| g.id())
            .filter(|id| hidden(*id))
            .collect()
    }

    fn matches(&self, entry: &EntryRef<'_>, words: &[String]) -> bool {
        if words.is_empty() {
            return true;
        }
        let shown = entry.fields.iter().filter(|(_, v)| !v.is_protected());
        let text = shown
            .map(|(_, v)| v.get().as_str())
            .chain(entry.tags.iter().map(String::as_str))
            .collect::<Vec<_>>()
            .join("\n")
            .to_lowercase();
        words.iter().all(|word| text.contains(word))
    }

    /// The text of a field, with what it refers to in other entries filled in.
    fn field(&self, entry: &Entry, name: &str) -> String {
        let text = entry.get(name).unwrap_or_default();
        self.resolve(text, 0)
    }

    /// Fills in references such as `{REF:P@I:0123…}`: the password of the entry with that id.
    fn resolve(&self, text: &str, depth: usize) -> String {
        const START: &str = "{REF:";
        let mut out = String::new();
        let mut rest = text;
        while let Some(at) = rest.to_ascii_uppercase().find(START) {
            let Some(length) = rest[at..].find('}') else {
                break;
            };
            out.push_str(&rest[..at]);
            let whole = &rest[at..=at + length];
            match self.referred(&whole[START.len()..length]) {
                Some(found) if depth < 10 => out.push_str(&self.resolve(&found, depth + 1)),
                _ => out.push_str(whole),
            }
            rest = &rest[at + length + 1..];
        }
        out + rest
    }

    /// What `P@I:0123…` stands for.
    fn referred(&self, reference: &str) -> Option<String> {
        let (wanted, rest) = reference.split_once('@')?;
        let (by, text) = rest.split_once(':')?;
        let name = |letter: &str| match letter.to_ascii_uppercase().as_str() {
            "T" => Some(TITLE),
            "U" => Some(USERNAME),
            "P" => Some(PASSWORD),
            "A" => Some(URL),
            "N" => Some(NOTES),
            _ => None,
        };
        let entry = if by.eq_ignore_ascii_case("I") {
            self.db.entry(EntryId::from(Uuid::try_parse(text).ok()?))?
        } else {
            let (by, text) = (name(by)?, text.to_lowercase());
            self.db
                .iter_all_entries()
                .find(|e| e.get(by).unwrap_or_default().to_lowercase() == text)?
        };
        if wanted.eq_ignore_ascii_case("I") {
            return Some(entry.id().uuid().simple().to_string().to_uppercase());
        }
        Some(entry.get(name(wanted)?).unwrap_or_default().to_owned())
    }

    /// An entry as it is shown, with references filled in.
    pub fn shown(&self, id: EntryId) -> Option<Draft> {
        let mut draft = self.draft(id)?;
        for text in [
            &mut draft.title,
            &mut draft.username,
            &mut draft.password,
            &mut draft.url,
            &mut draft.notes,
        ] {
            *text = self.resolve(text, 0);
        }
        for field in &mut draft.fields {
            field.value = self.resolve(&field.value, 0);
        }
        Some(draft)
    }

    /// An entry to edit.
    pub fn draft(&self, id: EntryId) -> Option<Draft> {
        let entry = self.db.entry(id)?;
        Some(draft_of(&entry, Some(id), entry.parent().id()))
    }

    /// A new entry to edit.
    pub fn blank(&self, group: GroupId) -> Draft {
        Draft {
            id: None,
            group,
            title: String::new(),
            username: self.db.meta.default_username.clone().unwrap_or_default(),
            password: String::new(),
            url: String::new(),
            notes: String::new(),
            otp: String::new(),
            tags: String::new(),
            fields: Vec::new(),
            files: Vec::new(),
            new_files: Vec::new(),
        }
    }

    /// Saves what was edited into the database: an entry that was there keeps how it was as an
    /// older version. Gives the entry, or nothing when it or its group is gone.
    pub fn apply(&mut self, draft: Draft) -> Option<EntryId> {
        let id = match draft.id {
            Some(id) => {
                if self.draft(id)? == draft {
                    return Some(id);
                }
                id
            }
            None => self.db.group_mut(draft.group)?.add_entry().id(),
        };
        let before = self.draft(id)?;
        let protect = self.db.meta.memory_protection.clone().unwrap_or_default();
        let mut entry = self.db.entry_mut(id)?;
        let write = |entry: &mut Entry| {
            let mut set = |name: &str, value: &str, protected: bool| {
                let protected = entry
                    .fields
                    .get(name)
                    .map_or(protected, Value::is_protected);
                entry.set(name, text(value, protected));
            };
            set(TITLE, &draft.title, protect.protect_title);
            set(USERNAME, &draft.username, protect.protect_username);
            set(PASSWORD, &draft.password, protect.protect_password);
            set(URL, &draft.url, protect.protect_url);
            set(NOTES, &draft.notes, protect.protect_notes);
            if draft.otp != before.otp {
                OLD_OTP.iter().for_each(|name| {
                    entry.fields.remove(*name);
                });
                entry.fields.remove(OTP);
                let link = otp_link(&draft.otp, &draft.title, &draft.username);
                if !link.is_empty() {
                    entry.set_protected(OTP, link);
                }
            }
            for field in &before.fields {
                entry.fields.remove(&field.name);
            }
            for field in draft.fields.iter().filter(|f| !f.name.trim().is_empty()) {
                let name = free_name(field.name.trim(), |name| {
                    entry.fields.contains_key(name) || is_own(name)
                });
                entry.set(name, text(&field.value, field.protected));
            }
            if draft.tags != before.tags {
                entry.tags = tags(&draft.tags);
            }
        };
        match draft.id {
            // So that the version kept is of before anything changed.
            Some(_) => entry.edit_tracking(|entry| write(entry)),
            None => entry.edit(|entry| write(entry)),
        };
        for name in before.files.iter().filter(|n| !draft.files.contains(n)) {
            entry.remove_attachment_by_name(name);
        }
        for (name, data) in draft.new_files {
            let taken: Vec<_> = entry
                .as_ref()
                .attachments_named()
                .map(|(name, _)| name.to_owned())
                .collect();
            let name = free_name(&name, |name| taken.iter().any(|t| t == name));
            entry.add_attachment(name, Value::unprotected(data));
        }
        entry.times.last_modification = Some(Times::now());
        self.trim_history(id);
        if draft.id.is_some() && draft.group != before.group {
            self.move_entry(id, draft.group);
        }
        self.revision += 1;
        Some(id)
    }

    /// Drops the oldest versions beyond as many as the database is set to keep.
    fn trim_history(&mut self, id: EntryId) {
        let Some(most) = self.db.meta.history_max_items else {
            return;
        };
        let Ok(most) = usize::try_from(most) else {
            return;
        };
        let Some(mut entry) = self.db.entry_mut(id) else {
            return;
        };
        let count = entry.history.as_ref().map_or(0, |h| h.get_entries().len());
        if count <= most {
            return;
        }
        let kept: Vec<_> = entry
            .history
            .take()
            .map(|h| h.get_entries()[..most].to_vec())
            .unwrap_or_default();
        let mut history = keepass::db::History::default();
        // The newest is first, and each one added goes before the others.
        kept.into_iter().rev().for_each(|e| history.add_entry(e));
        entry.history = Some(history);
    }

    fn move_entry(&mut self, id: EntryId, group: GroupId) {
        if let Some(mut entry) = self.db.entry_mut(id)
            && entry.move_to(group).is_ok()
        {
            entry.times.location_changed = Some(Times::now());
            self.revision += 1;
        }
    }

    /// The recycle bin, made now if the database should have one and doesn't. None if it shouldn't.
    fn need_bin(&mut self) -> Option<GroupId> {
        if self.db.meta.recyclebin_enabled == Some(false) {
            return None;
        }
        if let Some(bin) = self.bin() {
            return Some(bin);
        }
        let mut root = self.db.root_mut();
        let mut group = root.add_group();
        group.name = "Recycle Bin".into();
        group.set_icon_builtin(BIN_ICON);
        group.enable_searching = Some(false);
        group.enable_autotype = Some(false);
        let id = group.id();
        self.db.meta.recyclebin_enabled = Some(true);
        self.db.meta.recyclebin_uuid = Some(id.uuid());
        self.db.meta.recyclebin_changed = Some(Times::now());
        Some(id)
    }

    /// Whether deleting something in this group is for good.
    pub fn deletes_for_good(&self, group: GroupId) -> bool {
        self.db.meta.recyclebin_enabled == Some(false) || self.in_bin(group)
    }

    /// Moves an entry to the recycle bin, or deletes it if it is there already.
    pub fn delete(&mut self, id: EntryId) {
        let Some(group) = self.db.entry(id).map(|e| e.parent().id()) else {
            return;
        };
        let good = self.deletes_for_good(group);
        match self.need_bin().filter(|_| !good) {
            Some(bin) => self.move_entry(id, bin),
            None => {
                if let Some(mut entry) = self.db.entry_mut(id) {
                    entry.track_changes().remove();
                }
                self.revision += 1;
            }
        }
    }

    /// Takes an entry out of the recycle bin, to where it was if that is still there.
    pub fn restore(&mut self, id: EntryId) {
        let Some(entry) = self.db.entry(id) else {
            return;
        };
        let before = entry.previous_parent().map(|g| g.id());
        let group = before.filter(|g| !self.in_bin(*g));
        self.move_entry(id, group.unwrap_or(self.root()));
    }

    /// Deletes everything in the recycle bin for good.
    pub fn empty_bin(&mut self) {
        let Some(bin) = self.db.recycle_bin() else {
            return;
        };
        let entries: Vec<_> = bin.entry_ids().collect();
        let groups: Vec<_> = bin.group_ids().collect();
        for id in entries {
            if let Some(mut entry) = self.db.entry_mut(id) {
                entry.track_changes().remove();
            }
        }
        for id in groups {
            if let Some(mut group) = self.db.group_mut(id) {
                let _ = group.track_changes().remove();
            }
        }
        self.revision += 1;
    }

    /// Makes a group inside another.
    pub fn add_group(&mut self, parent: GroupId, name: &str) -> Option<GroupId> {
        let mut parent = self.db.group_mut(parent)?;
        let mut group = parent.add_group();
        group.name = name.to_owned();
        let id = group.id();
        self.revision += 1;
        Some(id)
    }

    pub fn rename_group(&mut self, id: GroupId, name: &str) {
        if let Some(mut group) = self.db.group_mut(id) {
            group.name = name.to_owned();
            group.times.last_modification = Some(Times::now());
            self.revision += 1;
        }
    }

    /// Moves a group with all that is in it to the recycle bin, or deletes it if it is there
    /// already.
    pub fn delete_group(&mut self, id: GroupId) {
        let good = self.deletes_for_good(id);
        let bin = self.need_bin().filter(|_| !good);
        let Some(mut group) = self.db.group_mut(id) else {
            return;
        };
        match bin {
            Some(bin) => {
                if group.move_to(bin).is_ok() {
                    group.times.location_changed = Some(Times::now());
                }
            }
            None => {
                let _ = group.track_changes().remove();
            }
        }
        self.revision += 1;
    }

    /// The data of a file that is attached to an entry.
    pub fn attachment(&self, id: EntryId, name: &str) -> Option<Vec<u8>> {
        let entry = self.db.entry(id)?;
        Some(entry.attachment_by_name(name)?.data.get().clone())
    }

    /// What makes the one-time codes of an entry, if it can be read.
    pub fn otp(&self, id: EntryId) -> Option<Result<TOTP, String>> {
        let link = otp_of(&*self.db.entry(id)?)?;
        Some(read_otp(&link))
    }

    /// The site and the account of the passkey in an entry.
    pub fn passkey(&self, id: EntryId) -> Option<(String, String)> {
        let entry = self.db.entry(id)?;
        entry.get(&format!("{PASSKEY}CREDENTIAL_ID"))?;
        let get = |name: &str| {
            let text = entry.get(&format!("{PASSKEY}{name}"));
            text.unwrap_or_default().to_owned()
        };
        Some((get("RELYING_PARTY"), get("USERNAME")))
    }

    /// When an entry was last changed and when it expires, as text in UTC.
    pub fn times(&self, id: EntryId) -> Option<(String, Option<String>)> {
        let entry = self.db.entry(id)?;
        let expires = (entry.times.expires == Some(true)).then(|| date(entry.times.expiry));
        let changed = entry.times.last_modification.map(date);
        Some((changed.unwrap_or_default(), expires))
    }

    /// The older versions of an entry, the newest first.
    pub fn versions(&self, id: EntryId) -> Vec<Version> {
        let Some(entry) = self.db.entry(id) else {
            return Vec::new();
        };
        let Some(history) = &entry.history else {
            return Vec::new();
        };
        let versions = history.get_entries().iter().enumerate();
        versions
            .map(|(index, e)| Version {
                index,
                when: e.times.last_modification.map(date).unwrap_or_default(),
                title: self.field(e, TITLE),
            })
            .collect()
    }

    /// An older version of an entry, as an edit of what it is now.
    pub fn version(&self, id: EntryId, index: usize) -> Option<Draft> {
        let entry = self.db.entry(id)?;
        let old = entry.historical(index)?;
        let mut draft = draft_of(&old, Some(id), entry.parent().id());
        // The files of now stay: an older version's would have to be added again.
        draft.files = self.draft(id)?.files;
        Some(draft)
    }
}

/// Reads the database in `bytes`.
pub fn parse(bytes: &[u8], key: DatabaseKey) -> Result<Database, OpenError> {
    use keepass::error::{DatabaseKeyError, DatabaseOpenError};
    Database::parse(bytes, key).map_err(|e| match e {
        DatabaseOpenError::Key(DatabaseKeyError::IncorrectKey) => OpenError::WrongKey,
        DatabaseOpenError::Key(e) => OpenError::KeyFile(e.to_string()),
        e => OpenError::NotADatabase(e.to_string()),
    })
}

/// A password counts even when it is empty, unless there is a key file, as in KeePassXC.
fn key(password: &str, key_file: Option<&Path>) -> Result<DatabaseKey, OpenError> {
    let mut key = DatabaseKey::new();
    if !password.is_empty() || key_file.is_none() {
        key = key.with_password(password);
    }
    if let Some(path) = key_file {
        let file = std::fs::File::open(path);
        key = file
            .and_then(|mut file| key.with_keyfile(&mut file))
            .map_err(|e| OpenError::KeyFile(e.to_string()))?;
    }
    Ok(key)
}

/// How a new database is encrypted: what KeePassXC uses for its own.
fn config() -> DatabaseConfig {
    let mut config = DatabaseConfig::default();
    if let KdfConfig::Argon2 {
        iterations,
        memory,
        parallelism,
        ..
    } = &mut config.kdf_config
    {
        (*iterations, *memory, *parallelism) = (10, 64 * 1024 * 1024, 2);
    }
    config
}

fn text(value: &str, protected: bool) -> Value<String> {
    if protected {
        Value::protected(value)
    } else {
        Value::unprotected(value)
    }
}

/// Whether the app shows a field in a way of its own, so that it isn't among those someone added.
fn is_own(name: &str) -> bool {
    STANDARD.contains(&name) || name == OTP || OLD_OTP.contains(&name) || name.starts_with(PASSKEY)
}

fn free_name(name: &str, taken: impl Fn(&str) -> bool) -> String {
    let mut free = name.to_owned();
    for n in 2.. {
        if !taken(&free) {
            break;
        }
        free = format!("{name} ({n})");
    }
    free
}

fn draft_of(entry: &EntryRef<'_>, id: Option<EntryId>, group: GroupId) -> Draft {
    let get = |name: &str| entry.get(name).unwrap_or_default().to_owned();
    let mut fields: Vec<_> = entry
        .fields
        .iter()
        .filter(|(name, _)| !is_own(name))
        .map(|(name, value)| Field {
            name: name.clone(),
            value: value.get().clone(),
            protected: value.is_protected(),
        })
        .collect();
    fields.sort_by(|a, b| a.name.cmp(&b.name));
    let mut files: Vec<_> = entry
        .attachments_named()
        .map(|(name, _)| name.to_owned())
        .collect();
    files.sort();
    Draft {
        id,
        group,
        title: get(TITLE),
        username: get(USERNAME),
        password: get(PASSWORD),
        url: get(URL),
        notes: get(NOTES),
        otp: otp_of(entry).unwrap_or_default(),
        tags: entry.tags.join(", "),
        fields,
        files,
        new_files: Vec::new(),
    }
}

fn tags(text: &str) -> Vec<String> {
    let mut tags: Vec<String> = Vec::new();
    for tag in text.split([',', ';']).map(str::trim) {
        if !tag.is_empty() && !tags.iter().any(|t| t == tag) {
            tags.push(tag.to_owned());
        }
    }
    tags
}

/// The link that makes an entry's one-time codes, also from what older programs wrote.
fn otp_of(entry: &Entry) -> Option<String> {
    let found = |name: &str| entry.get(name).filter(|t| !t.trim().is_empty());
    if let Some(text) = found(OTP) {
        if !text.starts_with("key=") {
            return Some(text.to_owned());
        }
        // `key=SECRET&step=30&size=6`, from KeeOtp.
        let all: Vec<_> = url::form_urlencoded::parse(text.as_bytes()).collect();
        let get = |name: &str| all.iter().find(|(k, _)| k == name).map(|(_, v)| &**v);
        let (step, size) = (get("step"), get("size"));
        return Some(link(
            get("key")?,
            step.unwrap_or("30"),
            size.unwrap_or("6"),
            "",
            "",
        ));
    }
    let secret = found(OLD_OTP[0])?;
    // `30;6`, or `30;S` for Steam, whose codes aren't digits.
    let settings = entry.get(OLD_OTP[1]).unwrap_or("30;6");
    let (step, size) = settings.split_once(';').unwrap_or((settings, "6"));
    Some(link(secret, step.trim(), size.trim(), "", ""))
}

/// What to keep for what someone typed or pasted: a link as it is, or one made from a secret.
fn otp_link(typed: &str, title: &str, username: &str) -> String {
    let typed = typed.trim();
    if typed.is_empty() || typed.contains("://") {
        return typed.to_owned();
    }
    let secret: String = typed
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .collect();
    link(&secret.to_uppercase(), "30", "6", title, username)
}

fn link(secret: &str, period: &str, digits: &str, issuer: &str, account: &str) -> String {
    let part = |text: &str| {
        let text = url::form_urlencoded::byte_serialize(text.as_bytes()).collect::<String>();
        text.replace('+', "%20")
    };
    let mut link = String::from("otpauth://totp/");
    let (issuer, account) = (part(issuer), part(account));
    let _ = write!(
        link,
        "{}:{}",
        issuer,
        if account.is_empty() { "none" } else { &account }
    );
    let _ = write!(
        link,
        "?secret={}&period={}&digits={}",
        part(secret),
        part(period),
        part(digits)
    );
    if !issuer.is_empty() {
        let _ = write!(link, "&issuer={issuer}");
    }
    link
}

/// Whether codes can be made from what is typed.
pub fn otp_works(typed: &str) -> bool {
    let link = otp_link(typed, "", "");
    link.is_empty() || read_otp(&link).is_ok()
}

fn read_otp(link: &str) -> Result<TOTP, String> {
    let mut otp = link.parse::<TOTP>().map_err(|e| e.to_string())?;
    let says = |name: &str| {
        let url = url::Url::parse(link).ok();
        url.is_some_and(|url| url.query_pairs().any(|(key, _)| key == name))
    };
    // Six is what a link without it means; the library takes eight.
    if !says("digits") {
        otp.digits = 6;
    }
    // Steam's codes are letters. And making a code divides by the period.
    if says("encoder") || otp.period == 0 || !(1..=10).contains(&otp.digits) {
        return Err("These codes aren’t supported".into());
    }
    Ok(otp)
}

/// The address to open for what is in an entry's URL field, if it is one of the web.
pub fn web_address(url: &str) -> Option<String> {
    let url = url.trim();
    let whole = if url.contains("://") {
        url.to_owned()
    } else {
        format!("https://{url}")
    };
    let parsed = url::Url::parse(&whole).ok()?;
    let web = matches!(parsed.scheme(), "http" | "https");
    let host = parsed.host_str()?;
    (web && (host.contains('.') || host == "localhost") && !url.contains(char::is_whitespace))
        .then(|| parsed.to_string())
}

fn date(when: impl std::fmt::Display) -> String {
    // `2024-03-01 10:00:00`, without the seconds.
    when.to_string().chars().take(16).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_of_older_programs_become_links() {
        let mut db = Database::new();
        let mut root = db.root_mut();
        let mut entry = root.add_entry();
        entry.set_protected(OLD_OTP[0], "JBSW Y3DP");
        entry.set_unprotected(OLD_OTP[1], "60;8");
        let otp = read_otp(&otp_of(&entry).unwrap()).unwrap();
        assert_eq!((otp.period, otp.digits), (60, 8));
        entry.set_unprotected(OLD_OTP[1], "30;S");
        assert!(read_otp(&otp_of(&entry).unwrap()).is_err());
        entry.set_protected(OTP, "key=JBSWY3DP&step=45&size=7");
        let otp = read_otp(&otp_of(&entry).unwrap()).unwrap();
        assert_eq!((otp.period, otp.digits), (45, 7));
        entry.set_protected(OTP, "otpauth://totp/a?secret=JBSWY3DP&encoder=steam");
        assert!(read_otp(&otp_of(&entry).unwrap()).is_err());
    }
}
