use std::path::PathBuf;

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

pub fn write_all_in(folder: &std::path::Path) {
    let _ = std::fs::create_dir_all(folder);
    for name in [DONE, AI_DONE, ACCOUNTS_DONE] {
        if let Err(e) = std::fs::write(folder.join(name), "yes") {
            eprintln!("Unable to create {name}: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_stamp_says_yes() {
        let folder = std::env::temp_dir().join(format!("tuna-setup-stamps-{}", std::process::id()));
        write_all_in(&folder);
        for name in [DONE, AI_DONE, ACCOUNTS_DONE] {
            assert_eq!(std::fs::read_to_string(folder.join(name)).unwrap(), "yes");
        }
        let _ = std::fs::remove_dir_all(folder);
    }
}
