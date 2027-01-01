//! What the app remembers between runs. Never anything that is in a database.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::generator::Recipe;

/// A database that was open before.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recent {
    pub path: PathBuf,
    #[serde(default)]
    pub key_file: Option<PathBuf>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Store {
    /// The last one first.
    pub recent: Vec<Recent>,
    /// Locks after as many minutes without use; 0 is never.
    pub lock_minutes: u32,
    pub lock_with_screen: bool,
    /// Empties the clipboard after as many seconds.
    pub clear_seconds: u32,
    pub recipe: Recipe,
    /// Where this is kept. None keeps it nowhere, for tests.
    #[serde(skip)]
    pub(crate) file: Option<PathBuf>,
}

impl Default for Store {
    fn default() -> Self {
        Self {
            recent: Vec::new(),
            lock_minutes: 10,
            lock_with_screen: true,
            clear_seconds: 30,
            recipe: Recipe::default(),
            file: None,
        }
    }
}

const MOST: usize = 8;

impl Store {
    /// Reads what was kept in the user's configuration folder.
    pub fn load() -> Self {
        Self::from(gio::glib::user_config_dir().join("tuna-passwords/settings.json"))
    }

    fn from(file: PathBuf) -> Self {
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        let store: Self = serde_json::from_str(&text).unwrap_or_default();
        Self {
            file: Some(file),
            ..store
        }
    }

    pub fn save(&self) {
        let Some(file) = &self.file else {
            return;
        };
        if let Some(folder) = file.parent() {
            let _ = std::fs::create_dir_all(folder);
        }
        if let Ok(text) = serde_json::to_vec_pretty(self)
            && let Err(e) = crate::file::replace(file, &text)
        {
            eprintln!("tuna-passwords: the settings weren’t saved: {e}");
        }
    }

    /// Puts a database first among the recent ones.
    pub fn opened(&mut self, path: &Path, key_file: Option<&Path>) {
        self.recent.retain(|r| r.path != path);
        let recent = Recent {
            path: path.to_owned(),
            key_file: key_file.map(Path::to_owned),
        };
        self.recent.insert(0, recent);
        self.recent.truncate(MOST);
        self.save();
    }

    pub fn forget(&mut self, path: &Path) {
        self.recent.retain(|r| r.path != path);
        self.save();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_databases_come_back_with_the_last_one_first() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a/settings.json");
        let mut store = Store::from(file.clone());
        store.opened(Path::new("/a.kdbx"), None);
        store.opened(Path::new("/b.kdbx"), Some(Path::new("/b.key")));
        store.opened(Path::new("/a.kdbx"), None);
        let again = Store::from(file.clone());
        let paths: Vec<_> = again.recent.iter().map(|r| r.path.clone()).collect();
        assert_eq!(paths, [Path::new("/a.kdbx"), Path::new("/b.kdbx")]);
        assert_eq!(
            again.recent[1].key_file.as_deref(),
            Some(Path::new("/b.key"))
        );
        std::fs::write(&file, "nonsense").unwrap();
        assert_eq!(Store::from(file).lock_minutes, 10);
    }
}
