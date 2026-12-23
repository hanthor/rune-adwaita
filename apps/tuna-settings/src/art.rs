//! GNOME Settings' icons and illustrations.

use std::cell::RefCell;
use std::collections::HashMap;

use adw::Build;
use adw::prelude::*;
use rune::{El, Pixels, SurfaceFit, col, row, text};

use crate::Tuna;

include!(concat!(env!("OUT_DIR"), "/icons.rs"));

macro_rules! pictures {
    ($($name:literal)*) => {
        const PICTURES: &[(&str, &[u8])] = &[
            $(($name, include_bytes!(concat!("../data/pictures/", $name, ".png"))),)*
        ];
    };
}
pictures! {
    "active-screen-edges" "edge-scroll" "enter-keyboard-shortcut" "hot-corner" "push-areas" "push-to-click-anywhere"
    "scroll-2finger" "scroll-natural" "scroll-traditional" "tap-to-click" "touch-scroll-natural"
    "touch-scroll-traditional" "workspaces-primary-display" "workspaces-span-displays"
}

/// A picture with its size, which is half of its pixels.
type Loaded = (Pixels, (f32, f32));

fn load(name: &'static str) -> Option<Loaded> {
    thread_local!(static LOADED: RefCell<HashMap<&'static str, Loaded>> = RefCell::default());
    LOADED.with_borrow_mut(|loaded| {
        if let Some(found) = loaded.get(name) {
            return Some(found.clone());
        }
        let (_, png) = PICTURES.iter().find(|(n, _)| *n == name)?;
        let (w, h, rgba) = rune::raster_rgba_contain(png, 1000, 1000, Default::default()).ok()?;
        let picture = (
            Pixels::from_rgba(w, h, rgba),
            (w as f32 / 2.0, h as f32 / 2.0),
        );
        loaded.insert(name, picture.clone());
        Some(picture)
    })
}

/// The picture `name` in the accent color, 128 points tall, in a frame.
fn framed(name: &'static str, margin: f32, b: &Build<'_, Tuna>) -> El {
    let s = b.style;
    let frame = row()
        .w_full()
        .center()
        .h(128.0 + 2.0 * margin + 2.0)
        .px(margin)
        .fill(s.window_bg)
        .border(1.0, s.border())
        .radius(6.0);
    match load(name) {
        Some((pixels, (w, h))) => frame.child(
            rune::el()
                .size(w, h)
                .pixels_fit(&pixels, SurfaceFit::Fit)
                .pixels_tint(s.accent_bg)
                .a11y_hidden(),
        ),
        None => frame,
    }
}

/// A picture as it is.
pub struct Plain(pub &'static str);

impl Widget<Tuna> for Plain {
    fn build(self: Box<Self>, _: &mut Build<'_, Tuna>) -> El {
        let picture = load(self.0).map(|(pixels, (w, h))| {
            let e = rune::el().size(w, h);
            e.pixels_fit(&pixels, SurfaceFit::Fit).a11y_hidden()
        });
        row().w_full().center().children(picture)
    }
}

/// What goes under a row's title to show what it does.
pub struct Illustration(pub &'static str);

impl Widget<Tuna> for Illustration {
    fn build(self: Box<Self>, b: &mut Build<'_, Tuna>) -> El {
        let frame = framed(self.0, 18.0, b);
        col().w_full().px(14.0).mt(-2.0).pb(14.0).child(frame)
    }
}

/// One side of a [`split`] row.
pub struct Side {
    pub key: &'static str,
    pub title: &'static str,
    pub about: &'static str,
    pub picture: &'static str,
}

/// A row to choose between two things, each with a picture.
pub fn split(
    key: &str,
    title: &str,
    sides: [Side; 2],
    second: bool,
    enabled: bool,
    f: fn(&mut Tuna, bool, &mut Event<'_>),
) -> SplitRow {
    SplitRow {
        info: adw::RowInfo {
            key: key.to_owned(),
            title: title.to_owned(),
            subtitle: None,
            visible: true,
        },
        sides,
        second,
        enabled,
        f,
    }
}

pub struct SplitRow {
    info: adw::RowInfo,
    sides: [Side; 2],
    second: bool,
    enabled: bool,
    f: fn(&mut Tuna, bool, &mut Event<'_>),
}

impl SplitRow {
    pub fn visible(mut self, visible: bool) -> Self {
        self.info.visible &= visible;
        self
    }
}

impl Row<Tuna> for SplitRow {
    fn info(&self) -> adw::RowInfo {
        self.info.clone()
    }

    fn build(self: Box<Self>, b: &mut Build<'_, Tuna>) -> El {
        let s = b.style;
        let f = self.f;
        let mut first = true;
        let sides = self.sides.map(|side| {
            let is_second = !std::mem::take(&mut first);
            let on = self.second == is_second;
            let words = col()
                .shrink()
                .min_w(0.0)
                .gap(3.0)
                .child(text(side.title).font(s.body()).wrap().a11y_hidden())
                .child(
                    text(side.about)
                        .font(s.smaller())
                        .color(s.dimmed())
                        .wrap()
                        .a11y_hidden(),
                );
            let choice = row()
                .items_center()
                .gap(9.0)
                .pl(18.0)
                .pr(9.0)
                .pb(9.0)
                .child(mark(on, b))
                .child(words);
            let e = col()
                .key(side.key)
                .w(0.0)
                .grow(1.0)
                .radius(9.0)
                .role("radio")
                .label(side.title)
                .description(side.about)
                .checked(on)
                .child(
                    col()
                        .w_full()
                        .px(9.0)
                        .py(9.0)
                        .child(framed(side.picture, 6.0, b)),
                )
                .child(choice);
            if !self.enabled {
                return e;
            }
            e.hover(s.tint(0.03))
                .press(s.tint(0.08))
                .focusable(true)
                .on_press(b.press(move |t: &mut Tuna, ev| f(t, is_second, ev)))
        });
        let title = text(self.info.title.clone()).font(s.body()).a11y_hidden();
        let e = col()
            .key(self.info.key)
            .role("radiogroup")
            .label(self.info.title)
            .w_full()
            .child(row().px(14.0).pt(11.0).pb(5.0).child(title))
            .child(row().w_full().gap(3.0).px(5.0).pb(5.0).children(sides));
        if self.enabled { e } else { e.opacity(0.5) }
    }
}

/// A radio button to look at.
fn mark(on: bool, b: &Build<'_, Tuna>) -> El {
    let s = b.style;
    let e = row().size(20.0, 20.0).radius(10.0).center().a11y_hidden();
    if on {
        let dot = rune::el().size(8.0, 8.0).radius(4.0).fill(s.accent_fg);
        e.fill(s.accent_bg).child(dot)
    } else {
        e.border(2.0, s.trough())
    }
}

/// Text in lines of about 50 letters.
struct Words(String);

impl Widget<Tuna> for Words {
    fn build(self: Box<Self>, b: &mut Build<'_, Tuna>) -> El {
        let s = b.style;
        let words = text(self.0)
            .font(s.body())
            .wrap()
            .align(rune::Align::Center);
        row().w(s.sp(350.0)).px(6.0).py(6.0).child(words.grow(1.0))
    }
}

/// A button that explains the setting it is beside.
pub fn info(key: &str, about: &str) -> MenuButton<Tuna> {
    let menu = MenuButton::icon(
        format!("{key}-info"),
        "info-outline-symbolic",
        "More Information",
        Menu::new(),
    );
    menu.popover(Words(about.to_owned()))
}

/// Shows that a row can be moved.
pub struct Handle;

impl Widget<Tuna> for Handle {
    fn build(self: Box<Self>, b: &mut Build<'_, Tuna>) -> El {
        let dots = adw::icon::symbolic("list-drag-handle-symbolic", 16.0, b.style.fg);
        dots.opacity(0.4)
    }
}

/// The system's logo.
pub struct Logo(pub Option<Pixels>);

impl Widget<Tuna> for Logo {
    fn build(self: Box<Self>, _: &mut Build<'_, Tuna>) -> El {
        match &self.0 {
            Some(logo) => {
                let logo = rune::el()
                    .size(192.0, 192.0)
                    .pixels_fit(logo, SurfaceFit::Fit);
                row().w_full().center().child(logo.label("System Logo"))
            }
            None => row(),
        }
    }
}

/// An icon in the colours its theme gives it.
pub struct Colorful(pub String, pub f32);

impl Widget<Tuna> for Colorful {
    fn build(self: Box<Self>, _: &mut Build<'_, Tuna>) -> El {
        thread_local!(static FOUND: RefCell<HashMap<(String, u32), Option<Pixels>>> = RefCell::default());
        let Self(name, size) = *self;
        let e = rune::el().size(size, size).a11y_hidden();
        let find = |(name, size): &(String, u32)| {
            let found = rune::image::themed_icon_rgba(&[name.as_str()], None, *size, 2);
            let (w, h, rgba) = found.ok()??;
            Some(Pixels::from_rgba(w, h, rgba))
        };
        let key = (name, size as u32);
        let icon = FOUND.with_borrow_mut(|all| {
            let found = all.entry(key).or_insert_with_key(find);
            found.clone()
        });
        match &icon {
            Some(icon) => e.pixels_fit(icon, SurfaceFit::Fit),
            None => e,
        }
    }
}

/// A status page in a card.
pub struct Tall(pub StatusPage<Tuna>, pub f32);

impl Row<Tuna> for Tall {
    fn info(&self) -> adw::RowInfo {
        adw::RowInfo {
            key: "empty".into(),
            title: "".into(),
            subtitle: None,
            visible: true,
        }
    }

    fn build(self: Box<Self>, b: &mut Build<'_, Tuna>) -> El {
        let page = Box::new(self.0).build(b);
        col().w_full().min_h(self.1).my(2.0).child(page)
    }
}

/// Says that a list is empty.
pub fn placeholder(key: &str, about: &str) -> Placeholder {
    Placeholder(key.to_owned(), about.to_owned())
}

pub struct Placeholder(String, String);

impl Row<Tuna> for Placeholder {
    fn info(&self) -> adw::RowInfo {
        adw::RowInfo {
            key: self.0.clone(),
            title: self.1.clone(),
            subtitle: None,
            visible: true,
        }
    }

    fn build(self: Box<Self>, b: &mut Build<'_, Tuna>) -> El {
        let s = b.style;
        let about = text(self.1).font(s.body()).color(s.dimmed()).wrap();
        row()
            .key(self.0)
            .w_full()
            .center()
            .px(18.0)
            .py(18.0)
            .child(about.align(rune::Align::Center))
    }
}
