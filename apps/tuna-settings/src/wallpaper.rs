//! The wallpapers that come with the system, and pictures people add.

use std::path::{Path, PathBuf};

use adw::Build;
use adw::prelude::*;
use gio::glib;
use gio::prelude::*;
use rune::{El, Pixels, SurfaceFit, col, el, row};

use crate::Tuna;
use crate::keys::{background as keys, screensaver};

/// What the panel remembers between frames.
#[derive(Default)]
pub struct State {
    items: Vec<Wallpaper>,
    loaded: bool,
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
    std::thread::spawn(move || {
        let mut all = own(&own_dir());
        let mut dirs = vec![glib::user_data_dir()];
        dirs.extend(glib::system_data_dirs());
        all.extend(installed(&dirs));
        let shown = all.clone();
        handle.update(move |t, _| t.wallpaper.items = shown);
        for item in all {
            let light = picture(&item.light);
            let dark = if item.dark == item.light {
                None
            } else {
                picture(&item.dark)
            };
            handle.update(move |t, _| {
                if let Some(shown) = t.wallpaper.items.iter_mut().find(|i| i.light == item.light) {
                    shown.pictures = Pictures { light, dark };
                }
            });
        }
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

pub fn panel(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let now = t.settings.string(keys::LIGHT);
    let own = t
        .wallpaper
        .items
        .iter()
        .find(|i| i.own && i.light == now)
        .cloned();
    let add = ButtonRow::new("wallpaper-add", "Add Picture…").on_activated(|_: &mut Tuna, ev| {
        ev.open_file(
            "Add Picture",
            &[("Pictures", &["png", "jpg", "jpeg", "svg", "webp", "jxl"])],
            |t: &mut Tuna, path, _| {
                add(t, path);
            },
        );
    });
    let mut group = PreferencesGroup::new().row(add);
    if let Some(item) = own {
        group = group.row(
            ButtonRow::new("wallpaper-remove", "Remove This Picture")
                .destructive()
                .on_activated(move |t: &mut Tuna, ev| {
                    let path = gio::File::for_uri(&item.light).path();
                    // Only from the folder of added pictures.
                    let removed = path
                        .filter(|p| p.parent() == Some(&own_dir()))
                        .is_some_and(|p| std::fs::remove_file(p).is_ok());
                    if !removed {
                        return ev.toast("Couldn’t remove the picture");
                    }
                    t.wallpaper.items.retain(|i| i.light != item.light);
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
                }),
        );
    }
    page.group(group)
        .group(PreferencesGroup::new().widget(Gallery {
            items: t.wallpaper.items.clone(),
            now,
        }))
}

/// The wallpapers to choose from.
struct Gallery {
    items: Vec<Wallpaper>,
    now: String,
}

impl Widget<Tuna> for Gallery {
    fn build(self: Box<Self>, b: &mut Build<'_, Tuna>) -> El {
        const SIZE: (f32, f32) = (168.0, 100.0);
        let s = b.style;
        let mut cards = Vec::new();
        for (i, item) in self.items.into_iter().enumerate() {
            let on = item.light == self.now;
            let (w, h) = SIZE;
            let Pictures { light, dark } = item.pictures.clone();
            let half = |x: f32, w: f32, picture: &Pixels| {
                // Each shows its own side of the whole picture.
                let whole = el()
                    .absolute(-x, 0.0)
                    .size(SIZE.0, h)
                    .pixels_fit(picture, SurfaceFit::Fill);
                el().absolute(x, 0.0)
                    .size(w, h)
                    .clip_rounded(0.0)
                    .child(whole)
            };
            let mut picture = el()
                .size(w, h)
                .radius(9.0)
                .clip_rounded(9.0)
                .fill(s.tint(0.1));
            picture =
                match (&light, &dark) {
                    (Some(light), Some(dark)) => picture
                        .child(half(0.0, w / 2.0, light))
                        .child(half(w / 2.0, w / 2.0, dark)),
                    (Some(light), None) => picture.child(half(0.0, w, light)),
                    _ => picture,
                };
            let ring = if on { s.accent_bg } else { s.tint(0.0) };
            let frame = el()
                .px(3.0)
                .py(3.0)
                .radius(12.0)
                .border(3.0, ring)
                .child(picture);
            let card = col()
                .key(format!("wallpaper-{i}"))
                .role("radio")
                .checked(on)
                .label(item.name.clone());
            let press = b.press(move |t: &mut Tuna, ev| choose(t, &item, ev));
            cards.push(card.focusable(true).child(frame).on_press(press));
        }
        row()
            .role("radiogroup")
            .label("Wallpaper")
            .w_full()
            .justify_center()
            .flex_wrap()
            .gap(6.0)
            .py(6.0)
            .children(cards)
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
}
