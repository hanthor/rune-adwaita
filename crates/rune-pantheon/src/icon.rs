//! Icons of the installed elementary theme.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Once;

use rune::{Color, El, Pixels, SurfaceFit, SvgRasterOptions, el, svg_rgba_with_options};

pub use rune_desktop::icon::{add, add_search_path, lookup, symbolic};

use crate::Style;

/// Makes [`symbolic`] look in elementary's theme first.
pub(crate) fn use_theme() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let folders = &["actions/symbolic", "status/symbolic"];
        rune_desktop::icon::add_theme("elementary", folders);
    });
}

/// The sizes elementary draws icons in. The bigger ones have more in them.
const SIZES: [u32; 6] = [16, 24, 32, 48, 64, 128];
const CONTEXTS: [&str; 7] = [
    "status",
    "devices",
    "places",
    "mimes",
    "categories",
    "apps",
    "actions",
];

thread_local! {
    static DRAWN: RefCell<HashMap<(String, u32), Option<Pixels>>> = RefCell::default();
}

/// Whether there is an icon `name` in colour: in elementary's theme, among the icons of all apps,
/// or as an SVG file with this path.
pub fn is_colorful(name: &str) -> bool {
    find(name, 48).is_some() || rune_desktop::icon::is_colorful(name)
}

/// An icon such as `dialog-warning` or `drive-harddisk` in its own colours, from the drawing made
/// for `size`. `name` can also be the path of an SVG file. Without either it is the symbolic one,
/// in a colour that fits.
pub fn colorful(name: &str, size: f32, style: &Style) -> El {
    let drawn = SIZES.into_iter().find(|s| *s as f32 >= size);
    let drawn = drawn.unwrap_or(SIZES[SIZES.len() - 1]);
    let pixels = DRAWN.with_borrow_mut(|cache| {
        let entry = cache.entry((name.to_owned(), drawn));
        entry.or_insert_with(|| load(name, drawn)).clone()
    });
    if let Some(pixels) = pixels {
        let e = el().size(size, size);
        return e.pixels_fit(&pixels, SurfaceFit::Fit).a11y_hidden();
    }
    if name.ends_with("-symbolic") || rune_desktop::icon::is_colorful(name) {
        return rune_desktop::icon::any(name, size, style.accent);
    }
    symbolic(&format!("{name}-symbolic"), size, tone(name, style))
}

fn tone(name: &str, style: &Style) -> Color {
    match name {
        "dialog-warning" => style.warning,
        "dialog-error" => style.error,
        _ => style.accent,
    }
}

/// The file of `name` for `size`, or of the nearest size there is, a bigger one first.
fn find(name: &str, size: u32) -> Option<PathBuf> {
    if name.contains('/') {
        let path = PathBuf::from(name);
        let svg = path.extension().is_some_and(|e| e == "svg");
        return (svg && path.is_file()).then_some(path);
    }
    let dirs = std::env::var("XDG_DATA_DIRS").unwrap_or_default();
    let dirs = match dirs.is_empty() {
        true => "/usr/local/share:/usr/share",
        false => dirs.as_str(),
    };
    let bigger = SIZES.into_iter().filter(|s| *s >= size);
    let smaller = SIZES.into_iter().rev().filter(|s| *s < size);
    let sizes: Vec<_> = bigger.chain(smaller).collect();
    dirs.split(':')
        .map(|dir| PathBuf::from(dir).join("icons/elementary"))
        .filter(|theme| theme.is_dir())
        .find_map(|theme| {
            sizes.iter().find_map(|size| {
                let files = CONTEXTS.map(|c| theme.join(format!("{c}/{size}/{name}.svg")));
                files.into_iter().find(|file| file.is_file())
            })
        })
}

fn load(name: &str, size: u32) -> Option<Pixels> {
    let svg = std::fs::read(find(name, size)?).ok()?;
    let (w, h, rgba) = svg_rgba_with_options(&svg, &SvgRasterOptions::new(4 * size)).ok()?;
    Some(Pixels::from_rgba(w, h, rgba))
}
