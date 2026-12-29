use std::cell::RefCell;

use adw::prelude::*;
use adw::rune::{El, Pixels, SurfaceFit, SvgRasterOptions, el, svg_rgba_with_options};

use crate::{Setup, osinfo};

const LOGO_SIZE: f32 = 128.0;

pub fn page_header(icon: &str, title: &str, subtitle: &str) -> Container<Setup> {
    let words = vbox::<Setup>(6.0)
        .child(Label::new(title).style(LabelStyle::Title1).centered())
        .child(Label::new(subtitle).centered());
    vbox::<Setup>(18.0)
        .centered()
        .child(Image::new(icon).size(96.0).dimmed())
        .child(words)
}

pub fn welcome_header(greeting: &str) -> Container<Setup> {
    let heading =
        vbox::<Setup>(6.0).child(Label::new(greeting).style(LabelStyle::Title1).centered());
    let header = vbox::<Setup>(18.0).centered();
    match osinfo::logo() {
        Some(_) => header.child(Logo),
        None => header.child(Image::new("start-here-symbolic").size(96.0).dimmed()),
    }
    .child(heading)
}

struct Logo;

fn raster_logo() -> Option<Pixels> {
    thread_local!(static LOADED: RefCell<Option<Option<Pixels>>> = const { RefCell::new(None) });
    LOADED.with_borrow_mut(|loaded| {
        loaded
            .get_or_insert_with(|| {
                let bytes = std::fs::read(osinfo::logo()?).ok()?;
                let (w, h, rgba) =
                    svg_rgba_with_options(&bytes, &SvgRasterOptions::new(256)).ok()?;
                Some(Pixels::from_rgba(w, h, rgba))
            })
            .clone()
    })
}

impl Widget<Setup> for Logo {
    fn build(self: Box<Self>, _: &mut adw::Build<'_, Setup>) -> El {
        let logo = el().size(LOGO_SIZE, LOGO_SIZE).a11y_hidden();
        match raster_logo() {
            Some(pixels) => logo.pixels_fit(&pixels, SurfaceFit::Fit),
            None => logo,
        }
    }
}
