//! A QR code, for what a person opens on their phone.

use adw::rune::{Color, El, Pixels, SurfaceFit, col, el};
use adw::ui::Painted;

const SIZE: f32 = 180.0;

/// Draws the `data` of a `$QrCode` object, dark on white in any color scheme so that cameras
/// read it.
pub fn paint(code: &Painted<'_>) -> El {
    let data = code.string("data");
    let Some(pixels) = pixels(&data) else {
        return el();
    };
    let picture = el().size(SIZE, SIZE).pixels_fit(&pixels, SurfaceFit::Fit);
    let card = el().px(12.0).py(12.0).child(picture);
    let card = code.style.card(card).fill(Color::WHITE);
    col()
        .w_full()
        .items_center()
        .child(card.role("image").label("QR Code"))
}

fn pixels(data: &str) -> Option<Pixels> {
    if data.is_empty() {
        return None;
    }
    let code = qrcode::QrCode::new(data.as_bytes()).ok()?;
    // Whole pixels for each square, at twice the size for sharp screens.
    let (across, dots) = (code.width(), code.to_colors());
    let each = (SIZE as usize * 2).div_ceil(across).max(1);
    let side = across * each;
    let mut rgba = Vec::with_capacity(side * side * 4);
    for y in 0..side {
        for x in 0..side {
            let dark = dots[y / each * across + x / each] == qrcode::Color::Dark;
            let c = if dark { 0 } else { 255 };
            rgba.extend([c, c, c, 255]);
        }
    }
    Some(Pixels::from_rgba(side as u32, side as u32, rgba))
}
