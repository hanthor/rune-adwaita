//! Icons by name, from the installed icon themes: symbolic ones in one colour, others in their own.
//!
//! Like GTK, this looks an icon up at run time, so an app shows the desktop's own icons and
//! ships none. The few glyphs that widgets cannot do without have a built-in fallback.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::RwLock;
use std::sync::atomic::{AtomicU64, Ordering};

use rune::image::{ImageLimits, raster_rgba_contain, svg_rgba, themed_icon_rgba};
use rune::{
    Color, El, Icon, IconSource, OwnedIcon, Pixels, SurfaceFit, SvgRasterOptions, el, icon,
    svg_rgba_with_options,
};

const CONTEXTS: [&str; 11] = [
    "actions",
    "apps",
    "categories",
    "devices",
    "emblems",
    "emotes",
    "legacy",
    "mimetypes",
    "places",
    "status",
    "ui",
];

/// Drawn for this library, for systems without an icon theme.
static FALLBACKS: [Icon; 15] = [
    glyph(
        "adw-expander-arrow-symbolic",
        r#"<path d="M3 5.5l5 5 5-5" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>"#,
    ),
    // GNOME draws this one itself (altTab.js `drawArrow`).
    glyph(
        "switcher-arrow-symbolic",
        r#"<path d="M0 0h16L8 8z" fill="currentColor" stroke="currentColor" stroke-width="2"/>"#,
    ),
    // GTK apps get this one from inside libadwaita, so no theme has it.
    glyph(
        "adw-external-link-symbolic",
        r#"<path d="M7 3H3v10h10V9M9.5 2.5h4v4M13 3L7.5 8.5" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>"#,
    ),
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
        "value-increase-symbolic",
        r#"<path d="M8 4v8M4 8h8" stroke="currentColor" stroke-width="2"/>"#,
    ),
    glyph(
        "value-decrease-symbolic",
        r#"<path d="M4 8h8" stroke="currentColor" stroke-width="2"/>"#,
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
    static CACHE: RefCell<HashMap<(String, u32), Option<IconSource>>> = RefCell::default();
    /// The [`generation`] of what is in there.
    static CACHED: Cell<u64> = const { Cell::new(0) };
}

/// The user's theme and the folders of it and of those it builds on. Empty for Adwaita, which is
/// where icons come from anyway.
static THEME: RwLock<(String, Vec<PathBuf>)> = RwLock::new((String::new(), Vec::new()));

static GENERATION: AtomicU64 = AtomicU64::new(0);

/// The theme all icons come from.
const ADWAITA: &str = "Adwaita";
/// No theme builds on more than this.
const MOST_THEMES: usize = 16;

/// Icons come from the theme of this name from now on, and from Adwaita where it has none. Draw
/// again after it, and load pictures again: [`generation`] says when. For a shell or an app that
/// follows `org.gnome.desktop.interface icon-theme`.
pub fn set_theme(name: &str) {
    let name = if name == ADWAITA || !is_theme(name) {
        ""
    } else {
        name
    };
    let mut theme = THEME.write().unwrap_or_else(|e| e.into_inner());
    if theme.0 != name {
        *theme = (name.to_owned(), folders(name, &data_dirs()));
        GENERATION.fetch_add(1, Ordering::Release);
    }
}

/// Another number after each change of the theme.
pub fn generation() -> u64 {
    GENERATION.load(Ordering::Acquire)
}

/// Whether this may be the name of a folder with a theme in it.
fn is_theme(name: &str) -> bool {
    !name.is_empty() && !name.starts_with('.') && !name.contains('/')
}

/// The folders with the icons of the theme called `name` and of those it inherits, except for the
/// ones every search ends with. Those drawn for one colour or for any size come first.
fn folders(name: &str, dirs: &[PathBuf]) -> Vec<PathBuf> {
    let mut themes: Vec<String> = [name]
        .into_iter()
        .filter(|n| is_theme(n))
        .map(String::from)
        .collect();
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(theme) = themes.get(at).cloned() {
        at += 1;
        let homes: Vec<PathBuf> = dirs.iter().map(|d| d.join("icons").join(&theme)).collect();
        let index = homes
            .iter()
            .find_map(|h| std::fs::read_to_string(h.join("index.theme")).ok());
        let Some(index) = index else { continue };
        let list = |key: &str| {
            let mut lines = index.lines().filter_map(|l| l.split_once('='));
            let value = lines.find(|(k, _)| k.trim() == key).map(|(_, v)| v);
            let parts = value.unwrap_or_default().split(',').map(str::trim);
            parts
                .filter(|p| !p.is_empty())
                .map(String::from)
                .collect::<Vec<_>>()
        };
        for parent in list("Inherits") {
            let ends = [ADWAITA, "hicolor"].contains(&parent.as_str());
            if !ends && is_theme(&parent) && !themes.contains(&parent) && themes.len() < MOST_THEMES
            {
                themes.push(parent);
            }
        }
        let mut inside = list("Directories");
        inside.retain(|d| !d.starts_with('/') && !d.split('/').any(|part| part == ".."));
        inside.sort_by_key(|d| match d {
            d if d.contains("symbolic") => 0,
            d if d.contains("scalable") => 1,
            d if d.contains("16") => 2,
            _ => 3,
        });
        let inside = inside
            .iter()
            .flat_map(|d| homes.iter().map(move |h| h.join(d)));
        found.extend(inside.filter(|d| d.is_dir()));
    }
    found
}

/// Folders added by [`add_search_path`]. Shared, as Rune may draw on another thread.
static EXTRA: RwLock<Vec<PathBuf>> = RwLock::new(Vec::new());

/// Folders added by [`add_data_dir`].
static LAST: RwLock<Vec<PathBuf>> = RwLock::new(Vec::new());

/// Icons added by [`add`].
static OWN: RwLock<Vec<(&'static str, &'static str)>> = RwLock::new(Vec::new());

/// Themes added by [`add_theme`], in order: the name, and the folders in it.
static THEMES: RwLock<Vec<(&'static str, &'static [&'static str])>> = RwLock::new(Vec::new());

/// Themes added by [`add_colorful_theme`], in order.
static COLORFUL_THEMES: RwLock<Vec<(&'static str, &'static [&'static str])>> =
    RwLock::new(Vec::new());

/// Looks for full-colour icons in these `folders` of the icon theme `name`, in order, for
/// [`any`] and [`picture`]. Name the folder of the size that is drawn first: an icon of 16
/// points has less in it than one of 48.
///
/// ```
/// rune_desktop::icon::add_colorful_theme("elementary", &["devices/48", "status/48"]);
/// ```
pub fn add_colorful_theme(name: &'static str, folders: &'static [&'static str]) {
    COLORFUL_THEMES
        .write()
        .unwrap_or_else(|e| e.into_inner())
        .push((name, folders));
    COLORFUL.with_borrow_mut(HashMap::clear);
}

/// Whether there is a full-colour icon `name`, or a picture in the file `name` when that is a
/// whole path. [`any`] draws a symbolic one without.
pub fn is_colorful(name: &str) -> bool {
    if name.starts_with('/') {
        return colorful_pixels(name, COLORFUL_PIXELS).is_some();
    }
    colorful_svg(name, &data_dirs()).is_some()
}

/// Looks in the icon theme `name` before Adwaita and hicolor, in these `folders` of it, in order.
/// Themes don't agree on their layout: `actions/22` in Breeze, `actions/symbolic` in elementary.
///
/// ```
/// rune_desktop::icon::add_theme("breeze", &["actions/22", "devices/22", "status/22"]);
/// ```
pub fn add_theme(name: &'static str, folders: &'static [&'static str]) {
    THEMES
        .write()
        .unwrap_or_else(|e| e.into_inner())
        .push((name, folders));
    CACHE.with_borrow_mut(HashMap::clear);
}

/// Adds icons that are part of the app itself, as names with their SVG. They come before the
/// themes, so that an app looks the same everywhere.
///
/// ```
/// rune_desktop::icon::add([("my-app-symbolic", r#"<svg viewBox="0 0 16 16"><path d="M3 3h10v10H3z"/></svg>"#)]);
/// ```
pub fn add(icons: impl IntoIterator<Item = (&'static str, &'static str)>) {
    OWN.write().unwrap_or_else(|e| e.into_inner()).extend(icons);
    CACHE.with_borrow_mut(HashMap::clear);
}

/// Also looks for `name.svg` files in `dir`, before the themes. For an app's own icons.
pub fn add_search_path(dir: impl Into<PathBuf>) {
    EXTRA
        .write()
        .unwrap_or_else(|e| e.into_inner())
        .push(dir.into());
    CACHE.with_borrow_mut(HashMap::clear);
}

/// Also looks in the themes in `dir/icons`, after all others: they add names, and never replace the
/// desktop's own icons.
pub fn add_data_dir(dir: impl Into<PathBuf>) {
    LAST.write()
        .unwrap_or_else(|e| e.into_inner())
        .push(dir.into());
    CACHE.with_borrow_mut(HashMap::clear);
}

/// The icon called `name`, or `None` when no theme has it.
pub fn lookup(name: &str) -> Option<IconSource> {
    load(name, REGULAR)
}

/// The weight icons are drawn for, like that of a font.
const REGULAR: u32 = 400;

fn load(name: &str, weight: u32) -> Option<IconSource> {
    let now = generation();
    if CACHED.replace(now) != now {
        CACHE.with_borrow_mut(HashMap::clear);
    }
    let key = (name.to_owned(), weight);
    if let Some(hit) = CACHE.with_borrow(|c| c.get(&key).cloned()) {
        return hit;
    }
    let own = {
        let dirs = EXTRA.read().unwrap_or_else(|e| e.into_inner());
        // Source trees often leave `-symbolic` to the resource file that installs the icon.
        let names = [name, name.trim_end_matches("-symbolic")];
        let mut files = dirs
            .iter()
            .flat_map(|d| names.map(|name| d.join(format!("{name}.svg"))));
        files.find(|p| !name.contains('/') && p.is_file())
    };
    let built_in = OWN.read().unwrap_or_else(|e| e.into_inner());
    let built_in = built_in
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, svg)| *svg);
    let read = |path: PathBuf| std::fs::read_to_string(path).ok();
    let themed = {
        let theme = THEME.read().unwrap_or_else(|e| e.into_inner());
        let mut files = theme.1.iter().map(|d| d.join(format!("{name}.svg")));
        files.find(|p| !name.contains('/') && p.is_file())
    };
    let found = (themed
        .and_then(read)
        .and_then(|svg| parse(name, &svg, weight)))
    .or_else(|| parse(name, built_in?, weight))
    .map(IconSource::from);
    let found = found.or_else(|| {
        let last = || find(name, &LAST.read().unwrap_or_else(|e| e.into_inner()));
        own.or_else(|| find(name, &data_dirs()))
            .or_else(last)
            .and_then(read)
            .and_then(|svg| parse(name, &svg, weight))
            .map(IconSource::from)
    });
    let found = found.or_else(|| {
        FALLBACKS
            .iter()
            .find(|i| i.name == name)
            .map(IconSource::from)
    });
    CACHE.with_borrow_mut(|c| c.insert(key, found.clone()));
    found
}

/// Pixels across a full-colour icon is drawn at, enough for 128 points at 2x.
const COLORFUL_PIXELS: u32 = 256;

thread_local! {
    static COLORFUL: RefCell<HashMap<(String, u32), Option<Pixels>>> = RefCell::default();
}

/// The SVG of a full-colour icon: one the app added, or one in its folders, its colourful themes,
/// the hicolor theme or `pixmaps`. GTK draws an icon in its own colours when its name doesn't end in `-symbolic`.
fn colorful_svg(name: &str, dirs: &[PathBuf]) -> Option<Vec<u8>> {
    if name.ends_with("-symbolic") || name.contains('/') {
        return None;
    }
    let own = OWN.read().unwrap_or_else(|e| e.into_inner());
    if let Some((_, svg)) = own.iter().find(|(n, _)| *n == name) {
        return Some(svg.as_bytes().to_vec());
    }
    let file = format!("{name}.svg");
    let extra = EXTRA.read().unwrap_or_else(|e| e.into_inner()).clone();
    let themes = COLORFUL_THEMES
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let themes = themes.into_iter().flat_map(|(theme, folders)| {
        let places = dirs.iter().map(move |d| d.join("icons").join(theme));
        places.flat_map(|place| folders.iter().map(move |folder| place.join(folder)))
    });
    let hicolor = dirs.iter().flat_map(|d| {
        let theme = d.join("icons/hicolor/scalable");
        CONTEXTS
            .map(|c| theme.join(c))
            .into_iter()
            .chain([d.join("pixmaps")])
    });
    let found = extra
        .into_iter()
        .chain(themes)
        .chain(hicolor)
        .map(|d| d.join(&file));
    found
        .into_iter()
        .find(|p| p.is_file())
        .and_then(|p| std::fs::read(p).ok())
}

/// Pixels across a picture is drawn at, enough for one as wide as a window at 2x.
const PICTURE_PIXELS: u32 = 2048;

fn colorful_pixels(name: &str, across: u32) -> Option<Pixels> {
    let key = (name.to_owned(), across);
    if let Some(hit) = COLORFUL.with_borrow(|c| c.get(&key).cloned()) {
        return hit;
    }
    let pixels = if name.starts_with('/') {
        // A product's logo, which can also be a PNG.
        std::fs::read(name).ok().and_then(|bytes| {
            let (w, h, rgba) = match svg_rgba_with_options(&bytes, &SvgRasterOptions::new(across)) {
                Ok(drawn) => drawn,
                Err(_) => raster_rgba_contain(&bytes, across, across, Default::default()).ok()?,
            };
            Some(Pixels::from_rgba(w, h, rgba))
        })
    } else {
        named_pixels(name, across)
    };
    COLORFUL.with_borrow_mut(|c| c.insert(key, pixels.clone()));
    pixels
}

fn named_pixels(name: &str, across: u32) -> Option<Pixels> {
    colorful_svg(name, &data_dirs()).and_then(|svg| {
        let (w, h, rgba) = svg_rgba_with_options(&svg, &SvgRasterOptions::new(across)).ok()?;
        Some(Pixels::from_rgba(w, h, rgba))
    })
}

/// `name` as GTK draws it: in its own colours when it is a full-colour icon, else like
/// [`symbolic`] in `color`.
pub fn any(name: &str, size: f32, color: Color) -> El {
    fitted(colorful_pixels(name, COLORFUL_PIXELS), name, size, color)
}

/// Like [`any`] for a `GtkPicture`, which is often far wider than an icon.
pub fn wide(name: &str, size: f32, color: Color) -> El {
    fitted(colorful_pixels(name, PICTURE_PIXELS), name, size, color)
}

/// The picture called `name` in the size its SVG asks for, no wider than `most`. `None` when
/// the app has no such picture or it says no size.
pub fn natural_picture(name: &str, most: f32) -> Option<El> {
    let svg = colorful_svg(name, &data_dirs())?;
    let (width, height) = svg_size(&String::from_utf8_lossy(&svg))?;
    let scale = (most / width).min(1.0);
    let pixels = colorful_pixels(name, PICTURE_PIXELS)?;
    let picture = el().size(width * scale, height * scale);
    Some(picture.pixels_fit(&pixels, SurfaceFit::Fit).a11y_hidden())
}

/// The `width` and `height` of an SVG, when both are in pixels.
fn svg_size(svg: &str) -> Option<(f32, f32)> {
    let root = svg.split_once("<svg")?.1.split('>').next()?;
    let number = |name: &str| {
        let value = root
            .split_once(&format!(" {name}=\""))?
            .1
            .split('"')
            .next()?;
        let value: f32 = value.trim_end_matches("px").parse().ok()?;
        (value > 0.0).then_some(value)
    };
    Some((number("width")?, number("height")?))
}

fn fitted(pixels: Option<Pixels>, name: &str, size: f32, color: Color) -> El {
    match pixels {
        Some(pixels) => el()
            .size(size, size)
            .pixels_fit(&pixels, SurfaceFit::Fit)
            .a11y_hidden(),
        None => symbolic(name, size, color),
    }
}

/// `name` drawn `size` points square in `color`; an empty box of that size when it is missing.
/// Where the layout runs from right to left, an icon that points along the line is turned around.
pub fn symbolic(name: &str, size: f32, color: Color) -> El {
    let icon = draw(lookup(name), size, color);
    if points(name) {
        icon.mirror_in_rtl()
    } else {
        icon
    }
}

/// Whether the themes have another drawing of `name` for languages that are read from right to
/// left, which is the usual one mirrored. The icons that are built in have none.
fn points(name: &str) -> bool {
    matches!(name, "go-next-symbolic" | "go-previous-symbolic")
        || lookup(&format!("{name}-rtl")).is_some()
}

/// A full-colour icon at `points` square and `scale` pixels per point: an app's `Icon` key, which
/// is a name in the icon themes or a path to a file. Drawn with [`El::pixels`]. Some apps name a
/// symbolic icon, which is drawn in `color`.
///
/// This reads and rasterizes a file each time, so load icons once, off the thread that draws.
pub fn picture(name: &str, points: u32, scale: u32, color: Color) -> Option<Pixels> {
    // `foo` finds `foo-symbolic` too, but not as well as it finds a picture.
    let symbolic = name.trim_end_matches(".svg").ends_with("-symbolic");
    let made = if name.starts_with('/') {
        let bytes = std::fs::read(name).ok()?;
        let pixels = points.checked_mul(scale)?;
        match Path::new(name).extension().is_some_and(|e| e == "svg") {
            true => svg_rgba(&bytes, pixels).ok()?,
            false => raster_rgba_contain(&bytes, pixels, pixels, ImageLimits::default()).ok()?,
        }
    } else {
        // Some desktop files name the file rather than the icon.
        let plain = [".png", ".svg", ".xpm"]
            .iter()
            .find_map(|e| name.strip_suffix(e));
        let names = [plain.unwrap_or(name)];
        let theme = THEME.read().unwrap_or_else(|e| e.into_inner()).0.clone();
        let of = |theme: &str| themed_icon_rgba(&names, Some(theme), points, scale).ok()?;
        let own = Some(theme).filter(|t| !t.is_empty());
        own.and_then(|theme| of(&theme)).or_else(|| of(ADWAITA))?
    };
    let (width, height, mut rgba) = made;
    // Rune leaves out text, and XTerm's icon is nothing else. The caller has a better one.
    if rgba.as_chunks::<4>().0.iter().all(|pixel| pixel[3] == 0) {
        return None;
    }
    if symbolic {
        let hex = color.hex();
        let rgb = u32::from_str_radix(hex.get(1..7).unwrap_or_default(), 16).unwrap_or(0);
        for pixel in rgba.as_chunks_mut::<4>().0 {
            pixel[..3].copy_from_slice(&rgb.to_be_bytes()[1..]);
        }
    }
    Some(Pixels::from_rgba(width, height, rgba))
}

/// Like [`symbolic`] with thinner lines, for big pictures (`-gtk-icon-weight`); a full-colour
/// icon in its own colours.
pub fn thin(name: &str, size: f32, color: Color) -> El {
    match colorful_pixels(name, COLORFUL_PIXELS) {
        Some(_) => any(name, size, color),
        None => draw(load(name, 134), size, color),
    }
}

/// The icon in `svg`, without what Rune doesn't take: leftovers of drawing programs, and the
/// states that new symbolic icons have for GTK to animate between.
fn parse(name: &str, svg: &str, weight: u32) -> Option<OwnedIcon> {
    // Rune tells drawings apart by name, so each weight has its own.
    let name = match weight {
        REGULAR => name.to_owned(),
        _ => format!("{name}@{weight}"),
    };
    // Symbolic files name some grey. As `currentColor` it is one Rune can tint and dim.
    plain_svg(svg, weight)
        .and_then(|plain| OwnedIcon::from_restricted_svg(name.clone(), &plain).ok())
        .or_else(|| OwnedIcon::from_restricted_svg(name, svg).ok())
}

/// What shapes keep, beside their colours.
const KEPT: [&str; 23] = [
    "d",
    "cx",
    "cy",
    "r",
    "rx",
    "ry",
    "x",
    "y",
    "width",
    "height",
    "x1",
    "y1",
    "x2",
    "y2",
    "points",
    "stroke-width",
    "stroke-linecap",
    "stroke-linejoin",
    "fill-rule",
    "opacity",
    "fill-opacity",
    "stroke-opacity",
    "transform",
];

/// Only the shapes of a symbolic icon, in their first state.
fn plain_svg(svg: &str, weight: u32) -> Option<String> {
    use roxmltree::Node;
    const SHAPES: [&str; 7] = [
        "path", "circle", "ellipse", "rect", "line", "polygon", "polyline",
    ];
    let options = roxmltree::ParsingOptions {
        // Old icons have a document type.
        allow_dtd: true,
        ..Default::default()
    };
    let doc = roxmltree::Document::parse_with_options(svg, options).ok()?;
    let root = doc.root_element();
    // Attributes that GTK added to SVG.
    let gtk = |n: Node<'_, '_>, name: &str| {
        let mut all = n.attributes();
        let found = all.find(|a| a.name() == name && a.namespace() == Some(GTK))?;
        Some(found.value().to_owned())
    };
    // CSS in `style` wins over attributes.
    let value = |n: Node<'_, '_>, name: &str| {
        let css = n.attribute("style").unwrap_or_default().split(';');
        let css = css.filter_map(|d| d.split_once(':'));
        let mut css = css.filter(|(k, _)| k.trim() == name);
        let own = css.next().map(|(_, v)| v.trim().to_owned());
        own.or_else(|| n.attribute(name).map(str::to_owned))
    };
    let state = gtk(root, "state").and_then(|s| s.parse().ok()).unwrap_or(0);
    let names = gtk(root, "state-names").unwrap_or_default();
    let state = names.split_whitespace().nth(state).unwrap_or_default();
    let view = root.attribute("viewBox").map(str::to_owned);
    let view = view.unwrap_or_else(|| {
        let side = |n| root.attribute(n).unwrap_or("16").trim_end_matches("px");
        format!("0 0 {} {}", side("width"), side("height"))
    });
    let mut out = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"{view}\">");
    for n in root.descendants() {
        let shape = n.tag_name().name();
        if !SHAPES.contains(&shape) {
            continue;
        }
        let groups: Vec<_> = n.ancestors().skip(1).filter(|g| g.is_element()).collect();
        let hidden = |n: &Node<'_, '_>| {
            let off = value(*n, "display").is_some_and(|d| d == "none");
            off || ["defs", "clipPath", "mask", "symbol", "pattern"].contains(&n.tag_name().name())
        };
        let states = gtk(n, "states").filter(|_| !state.is_empty());
        let other = states.is_some_and(|s| s != "all" && !s.split_whitespace().any(|s| s == state));
        if other || hidden(&n) || groups.iter().any(hidden) {
            continue;
        }
        let transforms = groups.iter().rev().filter_map(|g| g.attribute("transform"));
        let transforms: Vec<_> = transforms.filter(|t| *t != "none").collect();
        for t in &transforms {
            out.push_str(&format!("<g transform=\"{t}\">"));
        }
        out.push_str(&format!("<{shape}"));
        for (name, usual) in [("fill", "black"), ("stroke", "none")] {
            let inherited = || groups.iter().find_map(|g| value(*g, name));
            let color = gtk(n, name).or_else(|| value(n, name)).or_else(inherited);
            let color = match color.as_deref().unwrap_or(usual) {
                "none" => "none",
                _ => "currentColor",
            };
            out.push_str(&format!(" {name}=\"{color}\""));
        }
        for name in KEPT {
            let Some(mut value) = value(n, name).filter(|v| v != "none") else {
                continue;
            };
            if name == "stroke-width" && weight < REGULAR {
                let width = value.parse::<f32>().unwrap_or(1.0);
                let least = gtk(n, "stroke-minwidth").unwrap_or_else(|| "100%".into());
                let least = match least.strip_suffix('%') {
                    Some(share) => width * share.parse::<f32>().unwrap_or(100.0) / 100.0,
                    None => least.parse().unwrap_or(width),
                };
                value = (least + (width - least) * weight as f32 / REGULAR as f32).to_string();
            }
            out.push_str(&format!(" {name}=\"{value}\""));
        }
        out.push_str("/>");
        out.push_str(&"</g>".repeat(transforms.len()));
    }
    out.push_str("</svg>");
    Some(out)
}

/// The namespace of GTK's additions to SVG.
const GTK: &str = "https://www.gtk.org/grappa";

fn draw(source: Option<IconSource>, size: f32, color: Color) -> El {
    match source {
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
    let themes = THEMES.read().unwrap_or_else(|e| e.into_inner());
    let added = themes.iter().find_map(|(theme, folders)| {
        let mut places = folders.iter().flat_map(|f| {
            icons
                .iter()
                .map(|i| i.join(theme).join(f).join(&file))
                .collect::<Vec<_>>()
        });
        places.find_map(exists)
    });
    added
        .or_else(|| {
            icons
                .iter()
                .find_map(|i| in_theme(&i.join("Adwaita"), "symbolic"))
        })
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
    fn a_picture_says_its_size() {
        let svg = r#"<?xml version="1.0"?><svg xmlns="x" width="450" height="260px" fill="none">"#;
        assert_eq!(svg_size(svg), Some((450.0, 260.0)));
        assert_eq!(svg_size(r#"<svg width="100%" height="2">"#), None);
        assert_eq!(
            svg_size(r#"<svg viewBox="0 0 1 1" stroke-width="3">"#),
            None
        );
    }

    #[test]
    fn full_colour_icons_are_found_where_gtk_looks() {
        let dir = std::env::temp_dir().join(format!("adw-colour-{}", std::process::id()));
        let apps = dir.join("icons/hicolor/scalable/apps");
        std::fs::create_dir_all(&apps).unwrap();
        std::fs::create_dir_all(dir.join("pixmaps")).unwrap();
        std::fs::write(apps.join("org.example.App.svg"), "<svg/>").unwrap();
        std::fs::write(dir.join("pixmaps/distro-logo.svg"), "<svg/>").unwrap();
        let dirs = [dir.clone()];
        assert!(colorful_svg("org.example.App", &dirs).is_some());
        assert!(colorful_svg("distro-logo", &dirs).is_some());
        assert!(colorful_svg("org.example.App-symbolic", &dirs).is_none());
        assert!(colorful_svg("../apps/org.example.App", &dirs).is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_colourful_theme_comes_before_hicolor() {
        let dir = std::env::temp_dir().join(format!("adw-themes-{}", std::process::id()));
        let write = |folder: &str, name: &str, svg: &str| {
            let folder = dir.join("icons").join(folder);
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join(name), svg).unwrap();
        };
        write(
            "test-colours/devices/48",
            "test-drive.svg",
            "<svg id='48'/>",
        );
        write(
            "test-colours/devices/16",
            "test-drive.svg",
            "<svg id='16'/>",
        );
        write("hicolor/scalable/devices", "test-drive.svg", "<svg/>");
        let dirs = [dir.clone()];
        let found = || String::from_utf8(colorful_svg("test-drive", &dirs).unwrap()).unwrap();
        assert_eq!(found(), "<svg/>");
        add_colorful_theme("test-colours", &["devices/48", "devices/16"]);
        assert_eq!(found(), "<svg id='48'/>");
        assert!(!is_colorful("test-drive"), "it isn't installed");
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// One red pixel.
    const PNG: &[u8] = b"\x89\x50\x4e\x47\x0d\x0a\x1a\x0a\x00\x00\x00\x0d\x49\x48\x44\x52\x00\x00\x00\x01\x00\x00\x00\x01\x08\x06\x00\x00\x00\x1f\x15\xc4\x89\x00\x00\x00\x0d\x49\x44\x41\x54\x78\x9c\x63\xf8\xcf\xc0\xf0\x1f\x00\x05\x00\x01\xff\x89\x99\x3d\x1d\x00\x00\x00\x00\x49\x45\x4e\x44\xae\x42\x60\x82";

    #[test]
    fn draws_the_picture_in_a_file() {
        let path = std::env::temp_dir().join(format!("adw-logo-{}.svg", std::process::id()));
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 8 8" width="8" height="8"><path fill="red" d="M0 0h8v8H0z"/></svg>"#;
        std::fs::write(&path, svg).unwrap();
        assert!(is_colorful(path.to_str().unwrap()));
        let png = path.with_extension("png");
        std::fs::write(&png, PNG).unwrap();
        assert!(is_colorful(png.to_str().unwrap()));
        std::fs::remove_file(png).unwrap();
        assert!(!is_colorful("/no/such/logo.svg"));
        assert!(!is_colorful("../logo"));
        std::fs::remove_file(path).unwrap();
    }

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
    fn a_theme_says_where_its_icons_are() {
        let dir = std::env::temp_dir().join(format!("adw-theme-{}", std::process::id()));
        let theme = |name: &str, index: &str, inside: &[&str]| {
            let home = dir.join("icons").join(name);
            for folder in inside {
                std::fs::create_dir_all(home.join(folder)).unwrap();
            }
            std::fs::write(home.join("index.theme"), index).unwrap();
        };
        let index = "[Icon Theme]\nInherits=Under,Adwaita,hicolor,../x\nDirectories=16/apps,\
                     scalable/apps,actions/symbolic,missing,../../secret,/etc\n[16/apps]\nSize=16\n";
        let inside = [
            "16/apps",
            "scalable/apps",
            "actions/symbolic",
            "../../secret",
        ];
        theme("Over", index, &inside);
        let index = "[Icon Theme]\nInherits=Over\nDirectories=scalable/apps\n";
        theme("Under", index, &["scalable/apps"]);
        let found = folders("Over", std::slice::from_ref(&dir));
        let found: Vec<_> = found
            .iter()
            .map(|f| f.strip_prefix(dir.join("icons")).unwrap())
            .collect();
        let wanted = [
            "Over/actions/symbolic",
            "Over/scalable/apps",
            "Over/16/apps",
            "Under/scalable/apps",
        ];
        assert_eq!(found, wanted.map(Path::new));
        for name in ["", "..", "../Over", "/etc", "None"] {
            assert!(
                folders(name, std::slice::from_ref(&dir)).is_empty(),
                "{name}"
            );
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_folder_that_was_added_comes_last() {
        let dir = std::env::temp_dir().join(format!("adw-added-{}", std::process::id()));
        let status = dir.join("icons/hicolor/scalable/status");
        std::fs::create_dir_all(&status).unwrap();
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M0 0h16v16z"/></svg>"#;
        std::fs::write(status.join("adw-test-added-symbolic.svg"), svg).unwrap();
        // It can't take the place of an icon that is there already.
        std::fs::write(status.join("adw-test-kept-symbolic.svg"), "<svg/>").unwrap();
        add([("adw-test-kept-symbolic", svg)]);
        assert!(lookup("adw-test-added-symbolic").is_none());
        add_data_dir(&dir);
        assert!(lookup("adw-test-added-symbolic").is_some());
        assert!(lookup("adw-test-kept-symbolic").is_some());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn bundled_icons_are_found() {
        const SVG: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M0 0h16v16z"/></svg>"#;
        assert!(lookup("adw-test-bundled-symbolic").is_none());
        add([("adw-test-bundled-symbolic", SVG)]);
        assert!(lookup("adw-test-bundled-symbolic").is_some());
    }

    #[test]
    fn pictures_from_files() {
        let file = std::env::temp_dir().join(format!("adw-picture-{}.svg", std::process::id()));
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><rect width="8" height="8" fill="#f00"/></svg>"##;
        std::fs::write(&file, svg).unwrap();
        let found = picture(file.to_str().unwrap(), 16, 2, Color::BLACK);
        std::fs::remove_file(&file).unwrap();
        assert_eq!(found.map(|p| p.size()), Some((32, 32)));
        let red = rune::hex("#ff0000").unwrap();
        assert_eq!(
            red.hex(),
            "#ff0000ff",
            "picture() reads the colour from this"
        );
        assert!(picture("/no/such/file.png", 16, 1, Color::BLACK).is_none());
        let words = r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><text y="9">X</text></svg>"#;
        std::fs::write(&file, words).unwrap();
        let blank = picture(file.to_str().unwrap(), 16, 1, Color::BLACK);
        std::fs::remove_file(&file).unwrap();
        assert!(blank.is_none(), "nothing is to be seen in it");
        assert!(picture("no-such-icon-anywhere", 16, 1, Color::BLACK).is_none());
    }

    #[test]
    fn newer_icons_are_cleaned() {
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:gpa="https://www.gtk.org/grappa"
            width="16" height="16" gpa:state="0" gpa:state-names="outline empty">
            <metadata><x/></metadata>
            <path d="M1 1L9 9" fill="none" stroke="rgb(0,0,0)" gpa:stroke="foreground"
              stroke-width="2" gpa:stroke-minwidth="25%" gpa:states="outline"/>
            <path d="M2 2L9 9" gpa:states="none"/></svg>"#;
        let clean = plain_svg(svg, REGULAR).unwrap();
        assert!(
            clean.contains(r#"stroke="currentColor""#) && clean.contains(r#"stroke-width="2""#)
        );
        assert!(!clean.contains("M2 2") && !clean.contains("metadata"));
        assert!(OwnedIcon::from_restricted_svg("x", &clean).is_ok());
        assert!(
            plain_svg(svg, 134)
                .unwrap()
                .contains(r#"stroke-width="1.0"#)
        );
    }

    /// Every icon in the folder `ICONS`, if that is set.
    #[test]
    fn all_of_a_folder() {
        let Some(dir) = std::env::var_os("ICONS") else {
            return;
        };
        let mut bad = Vec::new();
        for file in std::fs::read_dir(dir).unwrap() {
            let path = file.unwrap().path();
            let svg = std::fs::read_to_string(&path).unwrap_or_default();
            if parse("x", &svg, REGULAR).is_none() {
                bad.push(path.display().to_string());
            }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }

    #[test]
    fn what_points_along_the_line_is_known() {
        const SVG: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M0 0h16v16z"/></svg>"#;
        add([("adw-test-points-symbolic-rtl", SVG)]);
        assert!(points("adw-test-points-symbolic") && points("go-next-symbolic"));
        assert!(!points("window-close-symbolic"));
    }

    #[test]
    fn widget_glyphs_always_exist() {
        for i in &FALLBACKS {
            assert!(lookup(i.name).is_some(), "{}", i.name);
        }
    }
}
