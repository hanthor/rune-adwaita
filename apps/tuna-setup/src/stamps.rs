//! The files that say setup has happened, which the systemd units look for.

use std::path::{Path, PathBuf};

use crate::Mode;

pub const DONE: &str = "gnome-initial-setup-done";
pub const AI_DONE: &str = "gnome-initial-setup-ai-assistant-done";
/// Ohio's first-login unit also starts while this one is missing.
pub const ACCOUNTS_DONE: &str = "gnome-initial-setup-online-accounts-done";

pub fn config_home() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_default()
}

pub fn done_in(folder: &Path) -> bool {
    folder.join(DONE).exists()
}

/// Writes what a run in `mode` has done. New-account setup leaves the other two to the first
/// login, which is when Online Accounts and the AI Assistant are offered.
pub fn write_in(folder: &Path, mode: Mode) {
    let _ = std::fs::create_dir_all(folder);
    let names: &[&str] = match mode {
        Mode::NewUser => &[DONE],
        Mode::ExistingUser => &[DONE, AI_DONE, ACCOUNTS_DONE],
    };
    for name in names {
        if let Err(e) = std::fs::write(folder.join(name), "yes") {
            eprintln!("Unable to create {name}: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn written(mode: Mode, name: &str) -> Vec<String> {
        let folder =
            std::env::temp_dir().join(format!("tuna-setup-stamps-{}-{name}", std::process::id()));
        write_in(&folder, mode);
        let mut found: Vec<String> = std::fs::read_dir(&folder)
            .unwrap()
            .map(|f| f.unwrap().file_name().into_string().unwrap())
            .collect();
        found.sort();
        let _ = std::fs::remove_dir_all(folder);
        found
    }

    #[test]
    fn a_first_login_writes_every_stamp() {
        assert_eq!(
            written(Mode::ExistingUser, "existing"),
            [AI_DONE, DONE, ACCOUNTS_DONE]
        );
    }

    #[test]
    fn new_account_setup_leaves_the_first_logins_stamps() {
        assert_eq!(written(Mode::NewUser, "new"), [DONE]);
    }
}
