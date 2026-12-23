//! What the About panel says about this computer.

use std::fs;

use rune::Pixels;

/// What is known without a service, as titles and values.
#[derive(Default)]
pub struct Facts {
    pub software: Vec<(String, String)>,
    pub hardware: Vec<(String, String)>,
    /// The system's logo.
    pub logo: Option<Pixels>,
}

pub fn facts() -> Facts {
    let release = read("/etc/os-release");
    let of = |name: &str| field(&release, name, '=').unwrap_or_default();
    let sys = |name: &str| read(&format!("/sys/class/dmi/id/{name}")).trim().to_owned();
    let some = |facts: Vec<(&str, String)>| {
        let facts = facts.into_iter().filter(|(_, v)| !v.is_empty());
        facts.map(|(t, v)| (t.to_owned(), v)).collect()
    };
    let unknown = |value: String| match value.is_empty() {
        true => "Unknown".into(),
        false => value,
    };
    let mut hardware = vec![
        (
            "Model",
            [sys("sys_vendor"), sys("product_name")]
                .join(" ")
                .trim()
                .to_owned(),
        ),
        ("Memory", memory(&read("/proc/meminfo"))),
        ("Processor", processor(&read("/proc/cpuinfo"))),
        ("Disk Capacity", unknown(capacity(disks()))),
    ];
    let cards = graphics();
    if cards.is_empty() {
        hardware.push(("Graphics", "Unknown".into()));
    }
    let mut hardware: Vec<_> = some(hardware);
    let many = cards.len() > 1;
    for (i, card) in cards.into_iter().enumerate() {
        let title = match many {
            true => format!("Graphics {}", i + 1),
            false => "Graphics".into(),
        };
        hardware.push((title, card));
    }
    Facts {
        software: some(vec![
            ("Operating System Name", unknown(of("PRETTY_NAME"))),
            ("Operating System Build", of("IMAGE_VERSION")),
            ("Operating System Type", format!("{}-bit", usize::BITS)),
        ]),
        hardware,
        logo: logo(&of("LOGO")),
    }
}

fn logo(name: &str) -> Option<Pixels> {
    let name = if name.is_empty() { "gnome-logo" } else { name };
    [format!("{name}-text"), name.to_owned()]
        .iter()
        .find_map(|n| rune::image::themed_icon_rgba(&[n.as_str()], None, 192, 2).ok()?)
        .map(|(w, h, rgba)| Pixels::from_rgba(w, h, rgba))
}

/// The bytes on the disks that stay in the computer.
fn disks() -> u64 {
    let of = |entry: fs::DirEntry| {
        let at = entry.path();
        let read = |name: &str| read(&at.join(name).to_string_lossy()).trim().to_owned();
        // Others are only parts or pictures of disks.
        let fixed = at.join("device").exists() && read("removable") == "0";
        fixed.then(|| read("size").parse::<u64>().unwrap_or(0) * 512)
    };
    let all = fs::read_dir("/sys/block").into_iter().flatten().flatten();
    all.filter_map(of).sum()
}

fn capacity(bytes: u64) -> String {
    match bytes {
        0 => String::new(),
        n => gio::glib::format_size(n).replace('\u{a0}', " "),
    }
}

/// The names of the graphics cards, from the list of PCI devices.
fn graphics() -> Vec<String> {
    let name = |entry: fs::DirEntry| {
        let id = |name: &str| {
            let id = read(&entry.path().join("device").join(name).to_string_lossy());
            id.trim().trim_start_matches("0x").to_owned()
        };
        let card = entry.file_name().to_string_lossy().starts_with("render");
        card.then(|| (id("vendor"), id("device")))
    };
    let all = fs::read_dir("/sys/class/drm")
        .into_iter()
        .flatten()
        .flatten();
    let ids: Vec<_> = all.filter_map(name).filter(|i| !i.0.is_empty()).collect();
    if ids.is_empty() {
        return Vec::new();
    }
    let known = ["/usr/share/hwdata/pci.ids", "/usr/share/misc/pci.ids"];
    let table = known.iter().map(|p| read(p)).find(|t| !t.is_empty());
    let table = table.unwrap_or_default();
    ids.iter()
        .filter_map(|(v, d)| pci_name(&table, v, d))
        .collect()
}

fn pci_name(table: &str, vendor: &str, device: &str) -> Option<String> {
    let mut lines = table.lines();
    let maker = lines.find_map(|l| l.strip_prefix(vendor)?.strip_prefix("  "))?;
    let model = lines
        .take_while(|l| l.starts_with(['\t', '#']))
        .find_map(|l| {
            l.strip_prefix('\t')?
                .strip_prefix(device)?
                .strip_prefix("  ")
        })?;
    // The name people know is in brackets.
    let short = |name: &str| match name.split_once('[') {
        Some((_, rest)) => rest.trim_end_matches(']').to_owned(),
        None => name.to_owned(),
    };
    let maker = short(maker);
    let maker = maker.split([' ', '/']).next().unwrap_or("");
    Some(format!("{maker} {}", short(model)))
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
        Some(model) if threads > 1 => format!("{} × {threads}", clean(&model)),
        Some(model) => clean(&model),
        None => String::new(),
    }
}

/// A processor's name without what everyone leaves out.
fn clean(name: &str) -> String {
    let name = name
        .replace("(R)", "®")
        .replace("(TM)", "™")
        .replace("(tm)", "™")
        .replace(" CPU", "")
        .replace(" Processor", "");
    let word = |w: &&str| !w.ends_with("-Core") && *w != "@" && !w.ends_with("GHz");
    let words = name.split_whitespace().filter(word).map(|w| match w {
        "EPYC" | "Radeon" | "Ryzen" | "Threadripper" => format!("{w}™"),
        _ => w.to_owned(),
    });
    words.collect::<Vec<_>>().join(" ")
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
        let cpu =
            "processor\t: 0\nmodel name\t: Some Chip\nprocessor\t: 1\nmodel name\t: Some Chip";
        assert_eq!(processor(cpu), "Some Chip × 2");
        assert_eq!(processor(""), "");
        assert_eq!(clean("Intel(R) Xeon(R) CPU @ 2.80GHz"), "Intel® Xeon®");
        assert_eq!(
            clean("AMD Ryzen 7 5800X 8-Core Processor"),
            "AMD Ryzen™ 7 5800X"
        );
        let pci = "8086  Intel Corporation\n\t0046  Core Graphics\n10de  NVIDIA Corporation\n\t2684  AD102 [GeForce RTX 4090]";
        assert_eq!(
            pci_name(pci, "10de", "2684").as_deref(),
            Some("NVIDIA GeForce RTX 4090")
        );
        assert_eq!(pci_name(pci, "8086", "2684"), None);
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
