//! Symbolic icons by name, from the installed icon themes.
//!
//! Like GTK, this looks an icon up at run time, so an app shows the desktop's own icons and
//! ships none. The few glyphs that widgets cannot do without have a built-in fallback.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use rune::{Color, El, Icon, IconSource, OwnedIcon, el, icon};

const CONTEXTS: [&str; 9] = [
    "actions",
    "apps",
    "categories",
    "devices",
    "emotes",
    "legacy",
    "places",
    "status",
    "ui",
];

/// Drawn for this library, for systems without an icon theme.
static FALLBACKS: [Icon; 10] = [
    glyph(
        "window-close-symbolic",
        r#"<path d="M4 4l8 8M12 4l-8 8" stroke="currentColor" stroke-width="2" stroke-linecap="round"/>"#,
    ),
    glyph(
        "window-maximize-symbolic",
        r#"<path d="M4 4h8v8H4z" fill="none" stroke="currentColor" stroke-width="2"/>"#,
    ),
    glyph(
        "window-restore-symbolic",
        r#"<path d="M4 6h6v6H4zM6 4h6v6" fill="none" stroke="currentColor" stroke-width="1.5"/>"#,
    ),
    glyph(
        "window-minimize-symbolic",
        r#"<path d="M4 11h8" stroke="currentColor" stroke-width="2"/>"#,
    ),
    glyph(
        "go-next-symbolic",
        r#"<path d="M6 3l5 5-5 5" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"/>"#,
    ),
    glyph(
        "go-previous-symbolic",
        r#"<path d="M10 3L5 8l5 5" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"/>"#,
    ),
    glyph(
        "pan-down-symbolic",
        r#"<path d="M3 6h10l-5 5z" fill="currentColor"/>"#,
    ),
    glyph(
        "list-add-symbolic",
        r#"<path d="M8 3v10M3 8h10" stroke="currentColor" stroke-width="2"/>"#,
    ),
    glyph(
        "list-remove-symbolic",
        r#"<path d="M3 8h10" stroke="currentColor" stroke-width="2"/>"#,
    ),
    glyph(
        "object-select-symbolic",
        r#"<path d="M3 8l4 4 6-8" fill="none" stroke="currentColor" stroke-width="2"/>"#,
    ),
];

const fn glyph(name: &'static str, body: &'static str) -> Icon {
    Icon {
        name,
        view: 16.0,
        body,
    }
}

thread_local! {
    static EXTRA: RefCell<Vec<PathBuf>> = RefCell::default();
    static CACHE: RefCell<HashMap<String, Option<IconSource>>> = RefCell::default();
}

/// Also looks for `name.svg` files in `dir`, before the themes. For an app's own icons.
pub fn add_search_path(dir: impl Into<PathBuf>) {
    EXTRA.with_borrow_mut(|e| e.push(dir.into()));
    CACHE.with_borrow_mut(HashMap::clear);
}

/// The icon called `name`, or `None` when no theme has it.
pub fn lookup(name: &str) -> Option<IconSource> {
    if let Some(hit) = CACHE.with_borrow(|c| c.get(name).cloned()) {
        return hit;
    }
    let own = EXTRA.with_borrow(|dirs| {
        // Source trees often leave `-symbolic` to the resource file that installs the icon.
        let names = [name, name.trim_end_matches("-symbolic")];
        let mut files = dirs
            .iter()
            .flat_map(|d| names.map(|name| d.join(format!("{name}.svg"))));
        files.find(|p| !name.contains('/') && p.is_file())
    });
    let found = own
        .or_else(|| find(name, &data_dirs()))
        .and_then(|path| std::fs::read_to_string(path).ok())
        .and_then(|svg| OwnedIcon::from_restricted_svg(name, &svg).ok())
        .map(IconSource::from)
        .or_else(|| {
            FALLBACKS
                .iter()
                .find(|i| i.name == name)
                .map(IconSource::from)
        });
    CACHE.with_borrow_mut(|c| c.insert(name.to_owned(), found.clone()));
    found
}

/// `name` drawn `size` points square in `color`; an empty box of that size when it is missing.
pub fn symbolic(name: &str, size: f32, color: Color) -> El {
    match lookup(name) {
        Some(source) => icon(source, size)
            .icon_one_color()
            .color(color)
            .a11y_hidden(),
        None => el().size(size, size).a11y_hidden(),
    }
}

fn data_dirs() -> Vec<PathBuf> {
    let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
    let mut dirs = Vec::new();
    match var("XDG_DATA_HOME") {
        Some(dir) => dirs.push(PathBuf::from(dir)),
        None => dirs.extend(var("HOME").map(|h| PathBuf::from(h).join(".local/share"))),
    }
    let system = var("XDG_DATA_DIRS").unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    dirs.extend(std::env::split_paths(&system));
    dirs
}

fn find(name: &str, dirs: &[PathBuf]) -> Option<PathBuf> {
    if name.contains('/') {
        return None;
    }
    let file = format!("{name}.svg");
    let exists = |p: PathBuf| p.is_file().then_some(p);
    let icons: Vec<PathBuf> = dirs.iter().map(|d| d.join("icons")).collect();
    let in_theme = |theme: &Path, size: &str| {
        CONTEXTS
            .iter()
            .find_map(|c| exists(theme.join(size).join(c).join(&file)))
    };
    icons
        .iter()
        .find_map(|i| in_theme(&i.join("Adwaita"), "symbolic"))
        .or_else(|| {
            icons.iter().find_map(|i| {
                let hicolor = i.join("hicolor");
                in_theme(&hicolor, "symbolic").or_else(|| in_theme(&hicolor, "scalable"))
            })
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_icons_and_refuses_paths() {
        let dir = std::env::temp_dir().join(format!("adw-icons-{}", std::process::id()));
        let actions = dir.join("icons/Adwaita/symbolic/actions");
        std::fs::create_dir_all(&actions).unwrap();
        std::fs::write(actions.join("x-symbolic.svg"), "<svg/>").unwrap();
        let dirs = [dir.clone()];
        assert!(find("x-symbolic", &dirs).is_some());
        assert!(find("y-symbolic", &dirs).is_none());
        assert!(find("../actions/x-symbolic", &dirs).is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn widget_glyphs_always_exist() {
        for i in &FALLBACKS {
            assert!(lookup(i.name).is_some(), "{}", i.name);
        }
    }
}
