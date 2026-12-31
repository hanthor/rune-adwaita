use rune::{Color, El, Shape, el};

/// The white around the code, beyond the quiet zone in its modules.
const MARGIN: f32 = 12.0;

/// A QR code `size` points wide, black on white for a camera. `dark` says which of the `modules`
/// in each direction are black.
pub fn qr_code(label: &str, size: f32, modules: usize, dark: impl Fn(usize, usize) -> bool) -> El {
    let cell = (size - 2.0 * MARGIN) / modules.max(1) as f32;
    let mut code = Shape::new();
    for y in 0..modules {
        let mut x = 0;
        while x < modules {
            let run = (x..modules).take_while(|x| dark(*x, y)).count();
            if run > 0 {
                let (left, top) = (MARGIN + x as f32 * cell, MARGIN + y as f32 * cell);
                code = code.rect([left, top, run as f32 * cell, cell], Color::BLACK);
            }
            x += run + 1;
        }
    }
    el().size(size, size)
        .fill(Color::WHITE)
        .shape(code)
        .role("img")
        .label(label.to_owned())
}
