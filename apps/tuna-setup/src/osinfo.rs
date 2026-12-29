fn os_release() -> Option<String> {
    ["/etc/os-release", "/usr/lib/os-release"]
        .iter()
        .find_map(|file| std::fs::read_to_string(file).ok())
}

pub fn name() -> Option<String> {
    field(&os_release()?, "NAME")
}

pub fn pretty_name() -> Option<String> {
    field(&os_release()?, "PRETTY_NAME")
}

pub fn logo_name() -> Option<String> {
    field(&os_release()?, "LOGO")
}

fn field(text: &str, key: &str) -> Option<String> {
    let prefix = format!("{key}=");
    let value = text.lines().find_map(|l| l.strip_prefix(&prefix))?;
    Some(value.trim().trim_matches(['"', '\'']).to_owned()).filter(|n| !n.is_empty())
}

#[cfg(test)]
mod tests {
    #[test]
    fn fields_are_unquoted() {
        let text = "ID=tuna\nNAME=\"Tuna OS\"\nLOGO=tuna\n";
        assert_eq!(super::field(text, "NAME").as_deref(), Some("Tuna OS"));
        assert_eq!(super::field(text, "LOGO").as_deref(), Some("tuna"));
        assert_eq!(super::field(text, "VERSION"), None);
    }
}
