use std::path::PathBuf;

fn os_release() -> Option<String> {
    ["/etc/os-release", "/usr/lib/os-release"]
        .iter()
        .find_map(|file| std::fs::read_to_string(file).ok())
}

pub fn name() -> Option<String> {
    name_in(&os_release()?)
}

pub fn logo_name() -> Option<String> {
    field(&os_release()?, "LOGO")
}

pub fn logo() -> Option<PathBuf> {
    let name = field(&os_release()?, "LOGO")?;
    logo_file(&name, &data_dirs())
}

fn field(text: &str, key: &str) -> Option<String> {
    let prefix = format!("{key}=");
    let value = text.lines().find_map(|l| l.strip_prefix(&prefix))?;
    Some(value.trim().trim_matches(['"', '\'']).to_owned()).filter(|n| !n.is_empty())
}

fn name_in(text: &str) -> Option<String> {
    field(text, "NAME")
}

fn data_dirs() -> Vec<PathBuf> {
    let dirs = std::env::var("XDG_DATA_DIRS").unwrap_or_default();
    let dirs = if dirs.is_empty() {
        "/usr/local/share:/usr/share".into()
    } else {
        dirs
    };
    std::env::split_paths(&dirs).collect()
}

fn logo_file(name: &str, dirs: &[PathBuf]) -> Option<PathBuf> {
    if name.contains('/') {
        return None;
    }
    let file = format!("{name}.svg");
    dirs.iter()
        .flat_map(|d| [d.join("icons/hicolor/scalable/apps"), d.join("pixmaps")])
        .map(|d| d.join(&file))
        .find(|p| p.is_file())
}

#[cfg(test)]
mod tests {
    #[test]
    fn name_is_unquoted() {
        assert_eq!(
            super::name_in("ID=tuna\nNAME=\"Tuna OS\"\n").as_deref(),
            Some("Tuna OS")
        );
        assert_eq!(super::name_in("ID=x\n"), None);
    }

    #[test]
    fn logo_is_found_by_its_os_release_name() {
        let dir = std::env::temp_dir().join(format!("setup-logo-{}", std::process::id()));
        let apps = dir.join("icons/hicolor/scalable/apps");
        std::fs::create_dir_all(&apps).unwrap();
        std::fs::write(apps.join("tuna.svg"), "<svg/>").unwrap();
        let dirs = [dir.clone()];
        assert_eq!(super::field("LOGO=tuna\n", "LOGO").as_deref(), Some("tuna"));
        assert!(super::logo_file("tuna", &dirs).is_some());
        assert!(super::logo_file("../tuna", &dirs).is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
