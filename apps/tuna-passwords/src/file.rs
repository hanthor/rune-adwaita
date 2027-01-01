//! Writing a database without ever leaving half of one, or losing what another program wrote.

use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use keepass::{Database, DatabaseKey};
use sha2::{Digest as _, Sha256};

/// A hash of a file, to see whether it changed. All zeros for a file that isn't there.
pub type Digest = [u8; 32];

pub fn digest(bytes: &[u8]) -> Digest {
    Sha256::digest(bytes).into()
}

/// The name to show for a file.
pub fn name(path: &Path) -> String {
    path.file_stem()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Why a database wasn't saved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SaveError {
    /// Another program changed the file since it was read.
    Changed,
    /// Anything else. The file is as it was.
    Failed(String),
}

impl std::fmt::Display for SaveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Changed => f.write_str("Another program changed the file"),
            Self::Failed(why) => f.write_str(why),
        }
    }
}

/// A database as it has to be written.
#[derive(Clone)]
pub struct SaveJob {
    pub path: PathBuf,
    pub(crate) db: Database,
    pub(crate) key: DatabaseKey,
    pub(crate) seen: Arc<Mutex<Digest>>,
    /// Counts what was given to be saved.
    pub turn: u64,
    pub force: bool,
}

impl SaveJob {
    /// Encrypts the database, checks that it can be read again, and replaces the file.
    pub fn run(&self) -> Result<(), SaveError> {
        let failed = |why: &dyn std::fmt::Display| SaveError::Failed(why.to_string());
        self.unchanged()?;
        let mut bytes = Vec::new();
        self.db
            .save(&mut bytes, self.key.clone())
            .map_err(|e| failed(&e))?;
        // Before the old file goes: what was written has to open, with everything in it.
        let again = crate::vault::parse(&bytes, self.key.clone()).map_err(|e| failed(&e))?;
        if again.num_entries() != self.db.num_entries()
            || again.num_groups() != self.db.num_groups()
            || again.num_attachments() != self.db.num_attachments()
        {
            return Err(SaveError::Failed("It didn’t read back the same".into()));
        }
        // Encrypting takes a while, so look again.
        self.unchanged()?;
        replace(&self.path, &bytes).map_err(|e| failed(&e))?;
        *self.seen.lock().unwrap_or_else(|e| e.into_inner()) = digest(&bytes);
        Ok(())
    }

    fn unchanged(&self) -> Result<(), SaveError> {
        if self.force {
            return Ok(());
        }
        let now = match std::fs::read(&self.path) {
            Ok(bytes) => digest(&bytes),
            // Someone moved or deleted it. Writing it again loses nothing.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(SaveError::Failed(e.to_string())),
        };
        let seen = *self.seen.lock().unwrap_or_else(|e| e.into_inner());
        if now == seen {
            Ok(())
        } else {
            Err(SaveError::Changed)
        }
    }
}

/// Puts `bytes` in the place of a file in one step, so that there is always a whole one.
pub fn replace(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    // Of a link, the file it leads to.
    let path = path.canonicalize().unwrap_or_else(|_| path.to_owned());
    let mode = std::fs::metadata(&path).map_or(0o600, |m| m.permissions().mode() & 0o777);
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(format!(".{}.tmp", std::process::id()));
    let temporary = path.with_file_name(name);
    let written = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(mode)
        .open(&temporary)
        .and_then(|mut file| {
            file.write_all(bytes)?;
            file.sync_all()
        })
        .and_then(|()| std::fs::rename(&temporary, &path));
    if let Err(e) = written {
        let _ = std::fs::remove_file(&temporary);
        return Err(e);
    }
    // So that the new name is on the disk as well.
    if let Some(folder) = path.parent().and_then(|dir| File::open(dir).ok()) {
        let _ = folder.sync_all();
    }
    Ok(())
}

/// The most a file to attach may have.
pub const MOST: u64 = 32 * 1024 * 1024;

/// Reads a file to attach.
pub fn read_small(path: &Path) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|file| file.take(MOST + 1).read_to_end(&mut bytes))
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MOST {
        return Err("It is bigger than 32 MB".into());
    }
    Ok(bytes)
}

/// A thread that saves, one database after another.
pub struct Saver {
    jobs: Option<Sender<SaveJob>>,
    thread: Option<JoinHandle<()>>,
}

impl Saver {
    /// `done` hears how each went. Of several waiting for the same file only the last is saved.
    pub fn new(done: impl Fn(SaveJob, Result<(), SaveError>) + Send + 'static) -> Self {
        let (jobs, waiting) = channel();
        let thread = std::thread::spawn(move || {
            work(&waiting, |job| {
                let how = job.run();
                done(job, how);
            });
        });
        Self {
            jobs: Some(jobs),
            thread: Some(thread),
        }
    }

    pub fn save(&self, job: SaveJob) {
        if let Some(jobs) = &self.jobs {
            let _ = jobs.send(job);
        }
    }
}

impl Drop for Saver {
    /// Waits until everything is saved.
    fn drop(&mut self) {
        self.jobs = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn work(waiting: &Receiver<SaveJob>, save: impl Fn(SaveJob)) {
    let mut next = waiting.recv().ok();
    while let Some(mut job) = next.take() {
        while let Ok(newer) = waiting.try_recv() {
            if newer.path == job.path {
                let force = job.force || newer.force;
                job = newer;
                job.force = force;
            } else {
                next = Some(newer);
                break;
            }
        }
        save(job);
        next = next.or_else(|| waiting.recv().ok());
    }
}
