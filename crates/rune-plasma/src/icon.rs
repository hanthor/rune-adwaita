//! Breeze's icons. [`icon`] draws the ones of buttons and rows: they keep their own colours, and
//! the parts that follow the text take the colour asked for. [`colourful`] draws the large ones, which are
//! pictures in many colours. An icon Breeze doesn't have comes from [`rune_desktop::icon`].

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;

use rune::image::{SvgRasterOptions, raster_rgba_contain, svg_rgba_with_options};
use rune::{Color, El, Pixels, SurfaceFit, el};
pub use rune_desktop::icon::{add, add_search_path, any, is_colorful, lookup};

/// The folders of the theme, by what an icon is for.
const GROUPS: [&str; 8] = [
    "actions",
    "status",
    "devices",
    "apps",
    "places",
    "preferences",
    "categories",
    "emblems",
];

/// The sizes Breeze draws icons in, and `symbolic`, which fits any.
const SIZES: [&str; 6] = ["16", "22", "24", "32", "48", "64"];

/// Where Breeze has its pictures in colour, the most detailed ones first. Everything smaller, and
/// all of `actions`, is lines.
const COLOURFUL: [&str; 7] = [
    "devices/64",
    "status/64",
    "places/64",
    "mimetypes/64",
    "apps/48",
    "categories/32",
    "preferences/32",
];

thread_local! {
    static CACHE: RefCell<HashMap<(String, u32, String), Option<Pixels>>> = RefCell::default();
}

/// The file of the icon `name` that was drawn for `size`, or the closest one.
fn drawn_for(name: &str, size: f32) -> Option<PathBuf> {
    if name.is_empty() || name.contains('/') {
        return None;
    }
    let mut sizes: Vec<_> = SIZES.to_vec();
    let far = |s: &&str| {
        let drawn: f32 = s.parse().unwrap_or(0.0);
        // A smaller drawing scales up better than a detailed one scales down.
        (drawn - size).abs() as i32 * if drawn > size { 2 } else { 1 }
    };
    sizes.sort_by_key(far);
    for root in &roots() {
        for size in sizes.iter().chain(&["symbolic"]) {
            for group in GROUPS {
                let path = root.join(group).join(size).join(format!("{name}.svg"));
                if path.is_file() {
                    return Some(path);
                }
            }
        }
    }
    None
}

/// Where Breeze is installed.
fn roots() -> Vec<PathBuf> {
    let dirs = std::env::var("XDG_DATA_DIRS").unwrap_or_default();
    let dirs = dirs.split(':').filter(|d| !d.is_empty());
    dirs.chain(["/usr/local/share", "/usr/share"])
        .map(|d| PathBuf::from(d).join("icons/breeze"))
        .filter(|d| d.is_dir())
        .collect()
}

fn colourful_file(name: &str) -> Option<PathBuf> {
    if name.is_empty() || name.contains('/') {
        return None;
    }
    let file = format!("{name}.svg");
    let roots = roots().into_iter();
    let mut found = roots.flat_map(|root| COLOURFUL.map(|dir| root.join(dir).join(&file)));
    found.find(|path| path.is_file())
}

/// Whether Breeze has a picture in colour called `name`.
pub fn is_colourful(name: &str) -> bool {
    colourful_file(name).is_some()
}

/// Breeze's picture `name` in its own colours, `size` points square. An icon Breeze doesn't have
/// comes from [`any`], in `color` when it has none of its own.
pub fn colourful(name: &str, size: f32, color: Color) -> El {
    let key = (
        format!("/colourful/{name}"),
        size.round() as u32,
        String::new(),
    );
    let pixels = cached(key, || {
        let svg = std::fs::read_to_string(colourful_file(name)?).ok()?;
        raster(&svg, size)
    });
    match pixels {
        Some(pixels) => shown(&pixels, size),
        None => any(name, size, color),
    }
}

/// The file of `name`, or of the icon it is a kind of: `arrow-left` for `arrow-left-symbolic`.
fn closest(name: &str, size: f32) -> Option<PathBuf> {
    let plain = name.strip_suffix("-symbolic");
    drawn_for(name, size).or_else(|| drawn_for(plain?, size))
}

/// `svg` with the text colour of Breeze's style sheet replaced.
fn recolour(svg: &str, hex: &str) -> String {
    let class = ".ColorScheme-Text";
    let Some(at) = svg.find(class) else {
        return svg.to_owned();
    };
    let Some(end) = svg[at..].find('}') else {
        return svg.to_owned();
    };
    let rule = format!("{class} {{ color:{hex}; ");
    format!("{}{rule}{}", &svg[..at], &svg[at + end..])
}

/// The icons that the widgets can't do without, for a computer without Breeze.
fn line_drawing(name: &str, hex: &str) -> Option<String> {
    const RING: &str = "M14.5 8A6.5 6.5 0 1 1 1.5 8A6.5 6.5 0 1 1 14.5 8";
    let name = name.strip_suffix("-symbolic").unwrap_or(name);
    let (ring, lines) = match name {
        "arrow-down" => ("", "M3 6L8 11L13 6"),
        "arrow-right" => ("", "M6 3L11 8L6 13"),
        "checkmark" => ("", "M3 8.5L6.5 12L13 4.5"),
        "search" => (
            "",
            "M10.5 6.5A4 4 0 1 1 2.5 6.5A4 4 0 1 1 10.5 6.5M9.5 9.5L13.5 13.5",
        ),
        "password-show-on" => (
            "",
            "M1.5 8C4 4 12 4 14.5 8C12 12 4 12 1.5 8M9.5 8A1.5 1.5 0 1 1 6.5 8A1.5 1.5 0 1 1 9.5 8",
        ),
        "password-show-off" => ("", "M1.5 8C4 4 12 4 14.5 8C12 12 4 12 1.5 8M3 13L13 3"),
        "process-working" => ("", "M8 1.5A6.5 6.5 0 1 1 1.5 8"),
        "emblem-information" => (RING, "M8 7.5V11.5M8 4.5V4.6"),
        "emblem-success" => (RING, "M5 8.2L7.2 10.4L11 6"),
        "emblem-error" => (RING, "M5.5 5.5L10.5 10.5M10.5 5.5L5.5 10.5"),
        "emblem-warning" => ("M8 2L14.5 13.5H1.5Z", "M8 6.5V9.5M8 11.5V11.6"),
        _ => return None,
    };
    Some(format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" width="16" height="16"><path fill="none" stroke="{hex}" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round" d="{ring}{lines}"/></svg>"#
    ))
}

fn raster(svg: &str, size: f32) -> Option<Pixels> {
    // Twice the size, for screens with more pixels.
    let across = (size * 2.0).round() as u32;
    let (w, h, rgba) =
        svg_rgba_with_options(svg.as_bytes(), &SvgRasterOptions::new(across)).ok()?;
    Some(Pixels::from_rgba(w, h, rgba))
}

fn cached(key: (String, u32, String), draw: impl FnOnce() -> Option<Pixels>) -> Option<Pixels> {
    if let Some(hit) = CACHE.with_borrow(|c| c.get(&key).cloned()) {
        return hit;
    }
    let drawn = draw();
    CACHE.with_borrow_mut(|c| c.insert(key, drawn.clone()));
    drawn
}

fn shown(pixels: &Pixels, size: f32) -> El {
    let e = el().size(size, size).pixels_fit(pixels, SurfaceFit::Fit);
    e.a11y_hidden()
}

/// The icon `name`, `size` points square.
pub fn icon(name: &str, size: f32, color: Color) -> El {
    let hex = color.hex()[..7].to_owned();
    let key = (name.to_owned(), size.round() as u32, hex.clone());
    let pixels = cached(key, || {
        let svg = closest(name, size).and_then(|path| std::fs::read_to_string(path).ok());
        match svg {
            Some(svg) => raster(&recolour(&svg, &hex), size),
            None => raster(&line_drawing(name, &hex)?, size),
        }
    });
    match pixels {
        Some(pixels) => shown(&pixels, size),
        None => rune_desktop::icon::any(name, size, color),
    }
}

/// The picture in the file `path`, `size` points square: an SVG, PNG or the like.
pub fn file(path: &str, size: f32) -> Option<El> {
    let key = (path.to_owned(), size.round() as u32, String::new());
    let pixels = cached(key, || {
        let bytes = std::fs::read(path).ok()?;
        let most = (size * 2.0) as u32;
        let (w, h, rgba) = raster_rgba_contain(&bytes, most, most, Default::default()).ok()?;
        Some(Pixels::from_rgba(w, h, rgba))
    });
    Some(shown(&pixels?, size))
}

/// Whether Breeze has an icon called `name`.
pub fn exists(name: &str) -> bool {
    closest(name, 22.0).is_some()
}

/// The triangle of combo boxes and scroll bars, 9 points wide.
pub(crate) fn arrow(up: bool, color: Color) -> El {
    let hex = color.hex()[..7].to_owned();
    let key = (format!("/arrow-{up}"), 9, hex.clone());
    let path = if up {
        "M0.5 6.5h8L4.5 2.7z"
    } else {
        "M0.5 3h8L4.5 6.8z"
    };
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 9 9" width="9" height="9"><path fill="{hex}" d="{path}"/></svg>"#
    );
    match cached(key, || raster(&svg, 9.0)) {
        Some(pixels) => shown(&pixels, 9.0),
        None => el().size(9.0, 9.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_text_colour_is_replaced() {
        let svg = "<style>.ColorScheme-Text { color:#232629; } .ColorScheme-NegativeText { color:#da4453; }</style>";
        let new = recolour(svg, "#ffffff");
        assert!(new.contains(".ColorScheme-Text { color:#ffffff; }"));
        assert!(new.contains("#da4453"));
        assert!(!new.contains("#232629"));
    }

    #[test]
    fn the_widgets_have_their_icons_without_breeze() {
        for name in [
            "arrow-down",
            "arrow-right",
            "checkmark",
            "search",
            "password-show-on",
            "password-show-off",
            "process-working-symbolic",
            "emblem-information",
            "emblem-success",
            "emblem-warning",
            "emblem-error",
        ] {
            let svg = line_drawing(name, "#232629").unwrap();
            assert!(raster(&svg, 16.0).is_some(), "{name}");
        }
    }

    #[test]
    fn a_path_is_no_icon_name() {
        assert_eq!(drawn_for("../../../etc/passwd", 16.0), None);
        assert!(!exists("") && !is_colourful("") && !is_colourful("/etc/passwd"));
    }
}
