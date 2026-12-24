//! How long motions take: every one of the shell's goes through [`tween`] or [`time`].

use std::sync::OnceLock;

use rune::{Curve, Easing};

/// Clutter's ease-out-quad.
pub const EASE_OUT_QUAD: Easing = Easing::cubic(0.5, 1.0, 0.89, 1.0);
/// Clutter's ease-out-cubic.
pub const EASE_OUT_CUBIC: Easing = Easing::cubic(0.215, 0.61, 0.355, 1.0);
/// Clutter's ease-out-back, a bit too far and back.
pub(super) const EASE_OUT_BACK: Easing = Easing::cubic(0.34, 1.56, 0.64, 1.0);

static SLOWDOWN: OnceLock<f32> = OnceLock::new();

/// Makes all motions take `factor` times as long, for as long as the program runs. The first call
/// counts, and one before the first frame.
pub fn set_slowdown(factor: f32) {
    let sound = factor.is_finite() && factor > 0.0;
    let _ = SLOWDOWN.set(if sound { factor } else { 1.0 });
}

/// How long a motion of so many seconds takes.
pub fn time(seconds: f32) -> f32 {
    seconds * SLOWDOWN.get().copied().unwrap_or(1.0)
}

/// A motion of so many seconds.
pub fn tween(seconds: f32, easing: Easing) -> Curve {
    Curve::tween(time(seconds), easing)
}

/// A motion that something else timed, such as the compositor when fingers let go: what it says
/// is final, and 0 seconds are a jump.
pub fn settling(seconds: f32) -> Curve {
    match seconds > 0.0 {
        true => Curve::tween(seconds, EASE_OUT_CUBIC),
        false => Curve::Instant,
    }
}
