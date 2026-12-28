pub fn name() -> Option<String> {
    ["/etc/os-release", "/usr/lib/os-release"]
        .iter()
        .filter_map(|file| std::fs::read_to_string(file).ok())
        .find_map(|text| name_in(&text))
}

fn name_in(text: &str) -> Option<String> {
    let value = text.lines().find_map(|l| l.strip_prefix("NAME="))?;
    Some(value.trim().trim_matches(['"', '\'']).to_owned()).filter(|n| !n.is_empty())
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
}
