//! What the About panel says about this computer.

use std::fs;

/// Facts about the system, as title and value.
pub fn facts() -> Vec<(&'static str, String)> {
    let release = read("/etc/os-release");
    let sys = |name: &str| read(&format!("/sys/class/dmi/id/{name}")).trim().to_owned();
    let model = [sys("sys_vendor"), sys("product_name")]
        .join(" ")
        .trim()
        .to_owned();
    let facts = [
        (
            "Device Name",
            read("/proc/sys/kernel/hostname").trim().to_owned(),
        ),
        (
            "Operating System",
            field(&release, "PRETTY_NAME", '=').unwrap_or_default(),
        ),
        (
            "OS Build",
            field(&release, "IMAGE_VERSION", '=')
                .or_else(|| field(&release, "BUILD_ID", '='))
                .unwrap_or_default(),
        ),
        ("Hardware Model", model),
        ("Processor", processor(&read("/proc/cpuinfo"))),
        ("Memory", memory(&read("/proc/meminfo"))),
        (
            "Windowing System",
            match std::env::var("XDG_SESSION_TYPE").as_deref() {
                Ok("wayland") => "Wayland".into(),
                Ok("x11") => "X11".into(),
                _ => String::new(),
            },
        ),
        (
            "Kernel Version",
            read("/proc/sys/kernel/osrelease").trim().to_owned(),
        ),
    ];
    facts.into_iter().filter(|(_, v)| !v.is_empty()).collect()
}

fn read(path: &str) -> String {
    fs::read_to_string(path).unwrap_or_default()
}

fn field(text: &str, name: &str, separator: char) -> Option<String> {
    let value = text.lines().find_map(|l| {
        let (key, value) = l.split_once(separator)?;
        (key.trim() == name).then_some(value)
    })?;
    Some(value.trim().trim_matches('"').to_owned())
}

fn processor(cpuinfo: &str) -> String {
    let threads = cpuinfo
        .lines()
        .filter(|l| l.starts_with("processor"))
        .count();
    match field(cpuinfo, "model name", ':') {
        Some(model) if threads > 1 => format!("{model} × {threads}"),
        Some(model) => model,
        None => String::new(),
    }
}

fn memory(meminfo: &str) -> String {
    let kib = field(meminfo, "MemTotal", ':');
    let kib: Option<f64> = kib.and_then(|v| v.trim_end_matches("kB").trim().parse().ok());
    kib.map_or_else(String::new, |k| format!("{:.1} GiB", k / 1024.0 / 1024.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses() {
        let cpu = "processor\t: 0\nmodel name\t: Some CPU\nprocessor\t: 1\nmodel name\t: Some CPU";
        assert_eq!(processor(cpu), "Some CPU × 2");
        assert_eq!(processor(""), "");
        assert_eq!(
            memory("MemTotal:       16384000 kB\nMemFree: 1 kB"),
            "15.6 GiB"
        );
        assert_eq!(
            field("NAME=\"Tuna OS\"\n", "NAME", '=').as_deref(),
            Some("Tuna OS")
        );
    }
}
