//! Finding the manifests, as Tuna Desktop's shell does (`crates/extension/src/discovery.rs`).

use std::io::Read;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use gio::glib;
use serde::Deserialize;

use crate::overlay::{Overlay, Rules};
use crate::{Extension, Row, SETTINGS, SETUP};

const MOST: u64 = 64 * 1024;
/// `O_NONBLOCK`: opening a pipe someone put there doesn't wait for its other end.
const NONBLOCK: i32 = 0o4000;

/// A folder of manifests.
#[derive(Clone, Debug, PartialEq)]
pub struct Dir {
    pub path: PathBuf,
    /// The system's, rather than the person's.
    pub system: bool,
}

/// The folders to look in, the system's first. One is the system's when root owns it and nobody
/// else can write to it, and it isn't in the person's home, whatever variable names it.
pub fn dirs() -> Vec<Dir> {
    let own = glib::user_data_dir();
    sorted(&glib::system_data_dirs(), &own, &glib::home_dir(), closed)
}

fn closed(dir: &Path) -> bool {
    std::fs::metadata(dir).is_ok_and(|m| m.uid() == 0 && m.mode() & 0o022 == 0)
}

fn sorted(data: &[PathBuf], own: &Path, home: &Path, closed: impl Fn(&Path) -> bool) -> Vec<Dir> {
    let mut all: Vec<Dir> = Vec::new();
    for data in data.iter().map(PathBuf::as_path).chain([own]) {
        let path = data.join("tuna/extensions");
        // A service's home can be `/`, which would have everything in it.
        let theirs = data.starts_with(own) || (home.parent().is_some() && data.starts_with(home));
        let system = !theirs && closed(&path);
        if data.is_absolute() && !all.iter().any(|d| d.path == path) {
            all.push(Dir { path, system });
        }
    }
    all.sort_by_key(|d| !d.system);
    all
}

/// The parts of a manifest besides its overlay.
#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
struct Manifest {
    id: String,
    name: String,
    #[serde(default)]
    capabilities: Vec<String>,
    settings: Option<Schema>,
    sandbox: Option<toml::Table>,
}

#[derive(Deserialize)]
struct Schema {
    schema: String,
}

/// Every extension in `dirs` with something for Settings or Setup, and what couldn't be read.
pub fn load(dirs: &[Dir]) -> (Vec<Extension>, Vec<(PathBuf, String)>) {
    let (mut all, mut problems) = (Vec::new(), Vec::new());
    let mut ids = Vec::new();
    for dir in dirs {
        let files = std::fs::read_dir(&dir.path).into_iter().flatten().flatten();
        let mut files: Vec<_> = files.map(|f| f.path()).collect();
        files.retain(|p| p.extension().is_some_and(|e| e == "toml"));
        files.sort();
        for file in files {
            // The first of two with one id wins, also over one with nothing for us in it.
            let id = file.file_stem().map(ToOwned::to_owned);
            if ids.contains(&id) {
                continue;
            }
            match read(&file, dir.system) {
                Ok(found) => {
                    ids.push(id);
                    all.extend(found);
                }
                Err(why) => problems.push((file, why)),
            }
        }
    }
    (all, problems)
}

/// Reads one manifest. None when it has nothing for Settings or Setup.
pub fn read(file: &Path, system: bool) -> Result<Option<Extension>, String> {
    let opened = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(NONBLOCK)
        .open(file)
        .map_err(|e| e.to_string())?;
    if !opened.metadata().is_ok_and(|m| m.is_file()) {
        return Err("isn’t a regular file".into());
    }
    let mut text = String::new();
    let read = opened.take(MOST + 1).read_to_string(&mut text);
    read.map_err(|e| e.to_string())?;
    if text.len() as u64 > MOST {
        return Err(format!("is larger than {MOST} bytes"));
    }
    let extension = parse(&text, system)?;
    if file.file_stem().and_then(|s| s.to_str()) != Some(&extension.id) {
        return Err(format!("isn’t named after its id, {}", extension.id));
    }
    let some = extension.overlay.for_settings() || extension.overlay.for_setup();
    Ok(some.then_some(extension))
}

/// Reads the text of a manifest, of the system's or the person's.
pub fn parse(text: &str, system: bool) -> Result<Extension, String> {
    let manifest: Manifest = toml::from_str(text).map_err(|e| e.to_string())?;
    let mut overlay: Overlay = toml::from_str(text).map_err(|e| e.to_string())?;
    let schema = manifest.settings.map(|s| s.schema);
    overlay.validate(Rules {
        system,
        sandboxed: manifest.sandbox.is_some(),
        schema: schema.as_deref(),
    })?;
    for (used, needed) in [
        (overlay.for_settings(), SETTINGS),
        (overlay.for_setup(), SETUP),
    ] {
        if used && !manifest.capabilities.iter().any(|c| c == needed) {
            return Err(format!("its pages and changes need `{needed}`"));
        }
    }
    drop_missing(&mut overlay);
    Ok(Extension {
        id: manifest.id,
        name: manifest.name,
        system,
        tried: false,
        capabilities: manifest.capabilities,
        schema,
        overlay,
    })
}

/// Takes out the rows for programs that aren't installed.
fn drop_missing(o: &mut Overlay) {
    let there = |r: &Row| match r.run.first() {
        Some(program) => glib::find_program_in_path(program).is_some(),
        None => true,
    };
    let groups = (o.settings_pages.iter_mut().flat_map(|p| &mut p.groups))
        .chain(o.settings_changes.iter_mut().flat_map(|c| &mut c.groups))
        .chain(o.setup_pages.iter_mut().flat_map(|p| &mut p.groups))
        .chain(o.setup_changes.iter_mut().flat_map(|c| &mut c.groups));
    for group in groups {
        group.rows.retain(there);
    }
    for change in &mut o.settings_changes {
        change.rows.retain(there);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let path = format!("tuna-overlay-{}-{name}", std::process::id());
            let path = std::env::temp_dir().join(path);
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn write(&self, id: &str, rest: &str) {
            let text = format!("id = \"{id}\"\nname = \"N\"\napi = 1\n{rest}");
            std::fs::write(self.0.join(format!("{id}.toml")), text).unwrap();
        }

        fn dir(&self, system: bool) -> Dir {
            Dir {
                path: self.0.clone(),
                system,
            }
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    const PAGE: &str = "capabilities = [\"extend-settings\"]\n\
                        [[settings-page]]\nid = \"look\"\ntitle = \"Look\"\n";

    #[test]
    fn a_folder_is_the_systems_only_where_root_alone_writes() {
        let data: Vec<PathBuf> = [
            "/home/u/.local/share/flatpak/exports/share",
            "/opt/open",
            "/usr/share",
        ]
        .map(PathBuf::from)
        .to_vec();
        let own = Path::new("/home/u/.local/share");
        let all = sorted(&data, own, Path::new("/home/u"), |d| {
            !d.starts_with("/opt/open")
        });
        let all: Vec<_> = all
            .iter()
            .map(|d| (d.path.to_str().unwrap(), d.system))
            .collect();
        assert_eq!(
            all,
            [
                ("/usr/share/tuna/extensions", true),
                (
                    "/home/u/.local/share/flatpak/exports/share/tuna/extensions",
                    false
                ),
                ("/opt/open/tuna/extensions", false),
                ("/home/u/.local/share/tuna/extensions", false),
            ]
        );
        // Setup's own user can have no home.
        let all = sorted(&data[2..], own, Path::new("/"), |_| true);
        assert!(all[0].system);
    }

    #[test]
    fn the_systems_copy_wins_even_with_nothing_in_it() {
        let (system, own) = (Folder::new("wins-system"), Folder::new("wins-own"));
        system.write("org.example.A", "");
        own.write("org.example.A", PAGE);
        own.write("org.example.B", PAGE);
        let (all, problems) = load(&[system.dir(true), own.dir(false)]);
        let all: Vec<_> = all.iter().map(|e| (e.id.as_str(), e.system)).collect();
        assert_eq!(all, [("org.example.B", false)]);
        assert!(problems.is_empty(), "{problems:?}");
    }

    #[test]
    fn what_cant_be_read_is_reported_and_the_rest_is_there() {
        let folder = Folder::new("bad");
        folder.write("org.example.Good", PAGE);
        folder.write(
            "org.example.NoPermission",
            &PAGE[PAGE.find("[[").unwrap()..],
        );
        folder.write("org.example.Typo", &format!("{PAGE}titel = \"a\"\n"));
        folder.write(
            "org.example.Hides",
            "capabilities = [\"extend-settings\"]\n[[settings-change]]\npage = \"power\"\nhide = true\n",
        );
        std::fs::write(
            folder.0.join("org.example.Other.toml"),
            "id = \"a.b\"\nname = \"N\"",
        )
        .unwrap();
        std::fs::create_dir(folder.0.join("org.example.Folder.toml")).unwrap();
        let (all, problems) = load(&[folder.dir(false)]);
        assert_eq!(all.len(), 1);
        assert_eq!(problems.len(), 5, "{problems:?}");
        // Hiding is for the system's.
        let (all, problems) = load(&[folder.dir(true)]);
        assert_eq!((all.len(), problems.len()), (2, 4));
    }

    #[test]
    fn rows_for_programs_that_arent_there_are_left_out() {
        let rows = "[[settings-page.group]]\n\
                    [[settings-page.group.row]]\ntitle = \"A\"\nrun = [\"sh\"]\n\
                    [[settings-page.group.row]]\ntitle = \"B\"\nrun = [\"no-such-program-here\"]\n";
        let folder = Folder::new("programs");
        folder.write("org.example.A", &format!("{PAGE}{rows}"));
        let (all, _) = load(&[folder.dir(true)]);
        let rows = &all[0].overlay.settings_pages[0].groups[0].rows;
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].title, "A");
    }
}
