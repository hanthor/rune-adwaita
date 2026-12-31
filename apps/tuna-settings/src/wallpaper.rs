//! The wallpapers that come with the system, and pictures people add.

use std::path::{Path, PathBuf};

use adw::Build;
use adw::prelude::*;
use gio::glib;
use gio::prelude::*;
use rune::{El, Pixels, SurfaceFit, col, el, row};

use crate::Tuna;
use crate::appearance::Desk;
use crate::keys::{background as keys, screensaver};

/// What the panel remembers between frames.
#[derive(Default)]
pub struct State {
    items: Vec<Wallpaper>,
    loaded: bool,
    /// Pictures that are set but not among the items, by address.
    others: Vec<(String, Pixels)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Wallpaper {
    name: String,
    light: String,
    /// The same as `light` when it has only one.
    dark: String,
    style: String,
    shading: String,
    colors: (String, String),
    /// Added by the person, who can remove it.
    own: bool,
    pictures: Pictures,
}

/// Small pictures, once they have been made.
#[derive(Clone, Default)]
struct Pictures {
    light: Option<Pixels>,
    dark: Option<Pixels>,
}

impl PartialEq for Pictures {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl std::fmt::Debug for Pictures {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Pictures")
    }
}

/// Where added pictures are kept.
fn own_dir() -> PathBuf {
    glib::user_data_dir().join("backgrounds")
}

fn uri(path: &Path) -> String {
    gio::File::for_path(path).uri().into()
}

/// Looks for wallpapers, and makes their small pictures one by one.
pub fn enter(t: &mut Tuna) {
    let Some(handle) = t.bus.handle().filter(|_| !t.wallpaper.loaded) else {
        return;
    };
    t.wallpaper.loaded = true;
    let set = [keys::LIGHT, keys::DARK].map(|key| t.settings.string(key));
    std::thread::spawn(move || {
        let mut all = own(&own_dir());
        let mut dirs = vec![glib::user_data_dir()];
        dirs.extend(glib::system_data_dirs());
        all.extend(installed(&dirs));
        for uri in set {
            let listed = |i: &Wallpaper| i.light == uri || i.dark == uri;
            if let Some(pixels) = (!all.iter().any(listed)).then(|| picture(&uri)).flatten() {
                handle.update(move |t, _| t.wallpaper.others.push((uri, pixels)));
            }
        }
        let shown = all.clone();
        handle.update(move |t, _| t.wallpaper.items = shown);
        // They take long to decode, so every processor helps.
        let waiting = std::sync::Mutex::new(all.into_iter());
        let next = || waiting.lock().ok()?.next();
        let work = || {
            while let Some(item) = next() {
                let light = picture(&item.light);
                let dark = (item.dark != item.light).then(|| picture(&item.dark));
                let dark = dark.flatten();
                handle.update(move |t, _| {
                    let mut items = t.wallpaper.items.iter_mut();
                    if let Some(shown) = items.find(|i| i.light == item.light) {
                        shown.pictures = Pictures { light, dark };
                    }
                });
            }
        };
        let many = std::thread::available_parallelism().map_or(2, |n| n.get());
        std::thread::scope(|s| {
            for _ in 0..many {
                s.spawn(work);
            }
        });
    });
}

fn picture(uri: &str) -> Option<Pixels> {
    let path = gio::File::for_uri(uri).path()?;
    let bytes = std::fs::read(path).ok()?;
    // Twice the size it is shown at, for sharp screens.
    let (w, h, rgba) = rune::raster_rgba_contain(&bytes, 400, 400, Default::default())
        .or_else(|_| rune::image::svg_rgba(&bytes, 400))
        .ok()?;
    Some(Pixels::from_rgba(w, h, rgba))
}

fn installed(dirs: &[PathBuf]) -> Vec<Wallpaper> {
    let mut all: Vec<Wallpaper> = Vec::new();
    for dir in dirs {
        let files = std::fs::read_dir(dir.join("gnome-background-properties"));
        let mut files: Vec<_> = files
            .into_iter()
            .flatten()
            .flatten()
            .map(|f| f.path())
            .collect();
        files.sort();
        for file in files {
            for item in listed(&std::fs::read_to_string(file).unwrap_or_default()) {
                let exists = gio::File::for_uri(&item.light)
                    .path()
                    .is_some_and(|p| p.exists());
                if exists && !all.iter().any(|a| a.light == item.light) {
                    all.push(item);
                }
            }
        }
    }
    // In the order GNOME shows them.
    all.sort_by_key(|i| (i.name != "Default Background", i.name.clone()));
    all
}

fn listed(xml: &str) -> Vec<Wallpaper> {
    let options = roxmltree::ParsingOptions {
        allow_dtd: true,
        ..Default::default()
    };
    let Ok(doc) = roxmltree::Document::parse_with_options(xml, options) else {
        return Vec::new();
    };
    let one = |node: roxmltree::Node<'_, '_>| {
        let get = |name: &str| {
            let child = node.children().find(|c| c.has_tag_name(name))?;
            child
                .text()
                .map(|t| t.trim().to_owned())
                .filter(|t| !t.is_empty())
        };
        let light = uri(Path::new(&get("filename")?));
        Some(Wallpaper {
            name: get("name").unwrap_or_else(|| "Wallpaper".into()),
            dark: get("filename-dark").map_or_else(|| light.clone(), |f| uri(Path::new(&f))),
            light,
            style: get("options").unwrap_or_else(|| "zoom".into()),
            shading: get("shade_type").unwrap_or_else(|| "solid".into()),
            colors: (
                get("pcolor").unwrap_or_else(|| "#000000".into()),
                get("scolor").unwrap_or_else(|| "#000000".into()),
            ),
            ..Default::default()
        })
    };
    let all = doc.descendants().filter(|n| n.has_tag_name("wallpaper"));
    all.filter(|n| n.attribute("deleted") != Some("true"))
        .filter_map(one)
        .collect()
}

fn own(dir: &Path) -> Vec<Wallpaper> {
    let files = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|f| f.path());
    let mut files: Vec<_> = files.filter(|p| p.is_file()).collect();
    files.sort();
    files.iter().map(|p| added(p)).collect()
}

fn added(path: &Path) -> Wallpaper {
    let uri = uri(path);
    let name = path
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    Wallpaper {
        name,
        light: uri.clone(),
        dark: uri,
        style: "zoom".into(),
        shading: "solid".into(),
        colors: ("#000000".into(), "#000000".into()),
        own: true,
        ..Default::default()
    }
}

fn choose(t: &mut Tuna, item: &Wallpaper, ev: &mut Event<'_>) {
    t.set(ev, |s| {
        s.set_string(keys::LIGHT, &item.light)
            && s.set_string(keys::STYLE, &item.style)
            && s.set_string(keys::SHADING, &item.shading)
            && s.set_string(keys::COLOR, &item.colors.0)
            && s.set_string(keys::COLOR_2, &item.colors.1)
            // Older schemas lack these.
            && (!s.has(keys::DARK) || s.set_string(keys::DARK, &item.dark))
            && (!s.has(screensaver::PICTURE) || s.set_string(screensaver::PICTURE, &item.light))
    });
}

/// Copies a picture to where they are kept, so that it stays when the original goes.
pub fn keep(from: &Path, dir: &Path) -> std::io::Result<PathBuf> {
    if from.parent() == Some(dir) {
        return Ok(from.to_owned());
    }
    std::fs::create_dir_all(dir)?;
    let stem = from.file_stem().unwrap_or_default().to_string_lossy();
    let end = from
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    for n in 1.. {
        let name = if n == 1 {
            format!("{stem}{end}")
        } else {
            format!("{stem} {n}{end}")
        };
        let to = dir.join(name);
        // Never over another picture.
        match std::fs::File::create_new(&to) {
            Ok(mut file) => {
                std::io::copy(&mut std::fs::File::open(from)?, &mut file)?;
                return Ok(to);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    unreachable!("some number is free")
}

fn add(t: &mut Tuna, path: PathBuf) {
    t.bus.background(
        move || {
            let kept = keep(&path, &own_dir()).ok()?;
            let mut item = added(&kept);
            item.pictures.light = Some(picture(&item.light)?);
            Some(item)
        },
        |t, item, ev| match item {
            Some(item) => {
                choose(t, &item, ev);
                t.wallpaper.items.retain(|i| i.light != item.light);
                t.wallpaper.items.insert(0, item);
            }
            None => ev.toast("This picture can’t be used"),
        },
    );
}

/// The wallpaper that is set.
pub fn now(t: &Tuna) -> Desk {
    let find = |key| {
        let uri = t.settings.string(key);
        let other = || {
            let mut others = t.wallpaper.others.iter();
            others.find(|o| o.0 == uri).map(|o| o.1.clone())
        };
        let found = t.wallpaper.items.iter().find_map(|i| {
            if i.light == uri {
                i.pictures.light.clone()
            } else if i.dark == uri {
                i.pictures.dark.clone()
            } else {
                None
            }
        });
        found.or_else(other)
    };
    let color = t.settings.string(keys::COLOR);
    let color = u32::from_str_radix(color.trim_start_matches('#'), 16);
    Desk {
        color: rune::Color::srgb(color.unwrap_or(0x023c88)),
        light: find(keys::LIGHT),
        dark: find(keys::DARK),
    }
}

/// Deletes a picture the person added.
fn remove(t: &mut Tuna, item: &Wallpaper, ev: &mut Event<'_>) {
    let path = gio::File::for_uri(&item.light).path();
    // Only from the folder of added pictures.
    let removed = path
        .filter(|p| p.parent() == Some(&own_dir()))
        .is_some_and(|p| std::fs::remove_file(p).is_ok());
    if !removed {
        return ev.toast("Couldn’t remove the picture");
    }
    t.wallpaper.items.retain(|i| i.light != item.light);
    if t.settings.string(keys::LIGHT) != item.light {
        return;
    }
    for key in [
        keys::LIGHT,
        keys::DARK,
        keys::STYLE,
        keys::SHADING,
        keys::COLOR,
        keys::COLOR_2,
        screensaver::PICTURE,
    ] {
        t.settings.reset(key);
    }
}

pub fn group(t: &Tuna) -> PreferencesGroup<Tuna> {
    let add = Button::new("wallpaper-add", "Add Picture…")
        .with_icon("list-add-symbolic")
        .style(ButtonStyle::Flat)
        .on_press(|_: &mut Tuna, ev| {
            ev.open_file(
                "Add Picture",
                &[("Pictures", &["png", "jpg", "jpeg", "svg", "webp", "jxl"])],
                |t: &mut Tuna, path, _| {
                    add(t, path);
                },
            );
        });
    PreferencesGroup::new()
        .title("Background")
        .suffix(add)
        .row(Gallery {
            items: t.wallpaper.items.clone(),
            now: t.settings.string(keys::LIGHT),
        })
}

/// The wallpapers to choose from, those people added first.
struct Gallery {
    items: Vec<Wallpaper>,
    now: String,
}

const SIZE: (f32, f32) = (144.0, 108.0);

fn thumbnail(pictures: &Pictures) -> El {
    let (w, h) = SIZE;
    let half = |x: f32, w: f32, picture: &Pixels| {
        // Each shows its own side of the whole picture.
        let whole = el().absolute(-x, 0.0).size(SIZE.0, h);
        let whole = whole.pixels_fit(picture, SurfaceFit::Fill);
        el().absolute(x, 0.0)
            .size(w, h)
            .clip_rounded(0.0)
            .child(whole)
    };
    let e = el().size(w, h).clip_rounded(6.0);
    match (&pictures.light, &pictures.dark) {
        (Some(light), Some(dark)) => {
            e.child(half(0.0, w / 2.0, light))
                .child(half(w / 2.0, w / 2.0, dark))
        }
        (Some(light), None) => e.child(half(0.0, w, light)),
        _ => e,
    }
}

impl Row<Tuna> for Gallery {
    fn info(&self) -> adw::RowInfo {
        adw::RowInfo {
            key: "wallpaper".into(),
            title: "Background".into(),
            subtitle: None,
            visible: true,
        }
    }

    fn build(self: Box<Self>, b: &mut Build<'_, Tuna>) -> El {
        const GAP: f32 = 12.0;
        const CELL: f32 = SIZE.0 + 6.0;
        let s = b.style;
        let room = adw::style::clamped(b.pane_width()) - 24.0;
        let fits = ((room - GAP) / (CELL + GAP)).floor().clamp(1.0, 8.0) as usize;
        let (mut own, mut installed) = (Vec::new(), Vec::new());
        for (i, item) in self.items.into_iter().enumerate() {
            let on = item.light == self.now;
            let mut picture = thumbnail(&item.pictures);
            if on {
                let check = adw::icon::symbolic("background-selected-symbolic", 16.0, s.accent_fg);
                picture = picture.child(
                    el().absolute(SIZE.0 - 26.0, SIZE.1 - 26.0)
                        .size(20.0, 20.0)
                        .px(2.0)
                        .py(2.0)
                        .radius(10.0)
                        .fill(s.accent_bg)
                        .child(check),
                );
            }
            if item.own {
                let item = item.clone();
                let cross = adw::icon::symbolic("cross-small-symbolic", 16.0, rune::Color::WHITE);
                let button = el()
                    .key(format!("wallpaper-{i}-remove"))
                    .absolute(SIZE.0 - 26.0, 6.0)
                    .size(20.0, 20.0)
                    .px(2.0)
                    .py(2.0)
                    .radius(10.0)
                    .fill(rune::Color::BLACK.alpha(0.65))
                    .role("button")
                    .label("Remove Background")
                    .help("Remove Background")
                    .focusable(true)
                    .child(cross);
                let press = b.press(move |t: &mut Tuna, ev| remove(t, &item, ev));
                picture = picture.child(button.on_press(press));
            }
            let card = col()
                .key(format!("wallpaper-{i}"))
                .role("radio")
                .checked(on)
                .label(item.name.clone())
                .px(3.0)
                .py(3.0)
                .radius(9.0)
                .hover(s.tint(0.07))
                .press(s.tint(0.16))
                .focusable(true)
                .child(picture);
            let to = if item.own { &mut own } else { &mut installed };
            to.push(card.on_press(b.press(move |t: &mut Tuna, ev| choose(t, &item, ev))));
        }
        let grid = |cards: Vec<El>| {
            let across = cards.len().min(fits).max(1) as f32;
            row()
                .w(across * CELL + (across - 1.0) * GAP)
                .self_center()
                .flex_wrap()
                .gap(GAP)
                .my(12.0)
                .children(cards)
        };
        let mut all = col()
            .role("radiogroup")
            .label("Background")
            .w_full()
            .min_h(24.0);
        if !own.is_empty() {
            all = all
                .child(grid(own))
                .child(el().w_full().h(1.0).my(12.0).fill(s.separator()));
        }
        if !installed.is_empty() {
            all = all.child(grid(installed));
        }
        all
    }
}

#[cfg(test)]
pub fn sample(t: &mut Tuna) {
    let xml = "<wallpapers><wallpaper><name>Sea</name><filename>/w/sea.jpg</filename>\
               <filename-dark>/w/sea-d.jpg</filename-dark><pcolor>#112233</pcolor></wallpaper></wallpapers>";
    t.wallpaper.items = listed(xml);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_are_never_overwritten() {
        let dir = std::env::temp_dir().join(format!("tuna-pictures-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a folder");
        let from = dir.join("sea.png");
        std::fs::write(&from, "new").expect("a file");
        let kept = dir.join("kept");
        let first = keep(&from, &kept).expect("kept");
        let second = keep(&from, &kept).expect("kept again");
        assert_eq!(first, kept.join("sea.png"));
        assert_eq!(second, kept.join("sea 2.png"));
        assert_eq!(keep(&first, &kept).expect("already there"), first);
        assert_eq!(own(&kept).len(), 2);
        std::fs::remove_dir_all(dir).expect("cleaned up");
    }

    /// The sidebar takes its share of the window, so the window has to be wider for a third.
    #[test]
    fn columns_fit_the_content_pane() {
        let columns = |width: f32| {
            let mut tuna = Tuna::new(
                crate::Settings::memory(),
                crate::Bus::fake(),
                Some("appearance"),
            );
            tuna.wallpaper.items = (0..4)
                .map(|i| added(Path::new(&format!("/w/{i}.jpg"))))
                .collect();
            let mut t = adw::testing::Tester::new(tuna, (width, 1400.0));
            let mut across: Vec<_> = (0..4)
                .map(|i| {
                    let card = t.runtime().find(&format!("wallpaper-{i}"));
                    card.expect("a card").0.round() as i32
                })
                .collect();
            across.sort();
            across.dedup();
            across.len()
        };
        for width in [550.0, 600.0, 640.0, 740.0] {
            assert_eq!(columns(width), 2, "at {width}");
        }
        for width in [750.0, 760.0, 980.0] {
            assert_eq!(columns(width), 3, "at {width}");
        }
    }
}
