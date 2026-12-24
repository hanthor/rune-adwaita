//! How long motions take: every one of the shell's goes through [`tween`] or [`time`].

use std::sync::OnceLock;

use rune::{Curve, Easing, El, Transition};

use super::look;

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

/// `e` fades in within `enter` seconds and out within `exit`.
fn fades(e: El, enter: f32, exit: f32) -> El {
    if look().still {
        return e;
    }
    let quad = |seconds| tween(seconds, EASE_OUT_QUAD);
    e.transition(Transition::opacity())
        .transition_motion(quad(enter), quad(exit))
}

/// How long a [`dash_label`](super::dash_label) takes to go.
pub const LABEL_LEAVES: f32 = 0.1;

/// The name over an item of the dash.
pub fn label_fading(e: El) -> El {
    fades(e, 0.15, LABEL_LEAVES)
}

/// An app that comes into the dash. One that goes is gone at once, as is its room.
pub fn dash_item_coming(e: El) -> El {
    if look().still {
        return e;
    }
    let quad = tween(0.2, EASE_OUT_QUAD);
    e.transition(Transition::asymmetric(
        Transition::scale(0.0).allow_small_scale(),
        Transition::none(),
    ))
    .transition_motion(quad, quad)
}

/// The dash steps back while a window is dragged in the overview.
pub fn dash_dimmed(e: El, dim: bool) -> El {
    let motion = match look().still {
        true => Curve::Instant,
        false => tween(0.125, EASE_OUT_QUAD),
    };
    e.opacity(if dim { 128.0 / 255.0 } else { 1.0 })
        .opacity_motion(motion)
}
