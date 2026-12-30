//! Icons of the installed elementary theme.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Once;

use rune::{Color, El, Pixels, SurfaceFit, SvgRasterOptions, el, svg_rgba_with_options};

pub use rune_desktop::icon::{add, add_search_path, symbolic};

use crate::Style;

/// Makes [`symbolic`] look in elementary's theme first.
pub(crate) fn use_theme() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let folders = &["actions/symbolic", "status/symbolic"];
        rune_desktop::icon::add_theme("elementary", folders);
    });
}

/// The sizes elementary draws status icons in.
const SIZES: [u32; 5] = [16, 24, 32, 48, 64];

thread_local! {
    static STATUS: RefCell<HashMap<(String, u32), Option<Pixels>>> = RefCell::default();
}

/// A status icon such as `dialog-warning` in its own colours, from the drawing made for `size`.
/// Without elementary's icons it is the symbolic one, in a colour that fits.
pub fn status(name: &str, size: f32, style: &Style) -> El {
    let drawn = SIZES.into_iter().find(|s| *s as f32 >= size).unwrap_or(64);
    let pixels = STATUS.with_borrow_mut(|cache| {
        let entry = cache.entry((name.to_owned(), drawn));
        entry.or_insert_with(|| load(name, drawn)).clone()
    });
    match pixels {
        Some(pixels) => {
            let e = el().size(size, size);
            e.pixels_fit(&pixels, SurfaceFit::Fit).a11y_hidden()
        }
        None => symbolic(&format!("{name}-symbolic"), size, tone(name, style)),
    }
}

fn tone(name: &str, style: &Style) -> Color {
    match name {
        "dialog-warning" => style.warning,
        "dialog-error" => style.error,
        _ => style.accent,
    }
}

fn load(name: &str, size: u32) -> Option<Pixels> {
    let dirs = std::env::var("XDG_DATA_DIRS").unwrap_or_default();
    let dirs = match dirs.is_empty() {
        true => "/usr/local/share:/usr/share",
        false => dirs.as_str(),
    };
    let path = format!("icons/elementary/status/{size}/{name}.svg");
    let svg = dirs
        .split(':')
        .map(|dir| PathBuf::from(dir).join(&path))
        .find_map(|path| std::fs::read(path).ok())?;
    let (w, h, rgba) = svg_rgba_with_options(&svg, &SvgRasterOptions::new(4 * size)).ok()?;
    Some(Pixels::from_rgba(w, h, rgba))
}
