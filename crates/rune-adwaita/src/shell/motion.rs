//! How long motions take: every one of the shell's goes through [`tween`] or [`time`].

use std::sync::OnceLock;

use rune::{Anim, AnimExt, Curve, Easing, El, Transition};

use super::look;

/// Clutter's ease-out-quad.
pub const EASE_OUT_QUAD: Easing = Easing::cubic(0.5, 1.0, 0.89, 1.0);
/// Clutter's ease-out-cubic.
pub const EASE_OUT_CUBIC: Easing = Easing::cubic(0.215, 0.61, 0.355, 1.0);
/// Clutter's ease-in-quad and ease-out-expo.
const EASE_IN_QUAD: Easing = Easing::cubic(0.11, 0.0, 0.5, 0.0);
const EASE_OUT_EXPO: Easing = Easing::cubic(0.16, 1.0, 0.3, 1.0);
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

/// How long the app grid takes to fade, and how long it waits before it comes.
pub const GRID_FADE: f32 = 0.4;
const GRID_WAIT: f32 = 0.1;

/// The app grid comes while the windows make room for it.
pub fn grid_fading(e: El) -> El {
    match look().still {
        true => e,
        false => fades(e, GRID_FADE, GRID_FADE).enter_delay(time(GRID_WAIT)),
    }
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

/// How long an app that is started takes to grow and fade.
pub const LAUNCH: f32 = 0.25;
/// How big it gets.
pub const LAUNCH_SCALE: f32 = 3.0;

/// The picture of an app that is started: it goes `by` that far while it grows and fades, once it
/// is `gone`.
pub fn launching(e: El, by: [f32; 2], gone: bool) -> El {
    let quad = tween(LAUNCH, EASE_OUT_QUAD);
    let ([x, y], scale, opacity) = match gone {
        true => (by, LAUNCH_SCALE, 0.0),
        false => ([0.0; 2], 1.0, 1.0),
    };
    e.offset(x, y)
        .offset_motion(quad)
        .scale(scale)
        .scale_motion(quad)
        .opacity(opacity)
        .opacity_motion(quad)
}

/// How long a folder takes to open and to close.
pub const FOLDER: f32 = 0.2;

/// A folder's dialog, which grows out of its icon and goes back into it: `from` is how far the
/// icon is from it and how big compared to it.
pub fn folder_zoom(e: El, open: bool, from: ([f32; 2], f32)) -> El {
    let fade = tween(FOLDER, if open { EASE_OUT_EXPO } else { EASE_OUT_QUAD });
    let still = look().still;
    let ([x, y], scale) = if open || still { ([0.0; 2], 1.0) } else { from };
    let zoom = tween(FOLDER, EASE_OUT_EXPO);
    let motion = |curve| if still { Curve::Instant } else { curve };
    e.origin(0.0, 0.0)
        .offset(x, y)
        .offset_motion(motion(zoom))
        .scale(scale)
        .scale_motion(motion(zoom))
        .opacity(if open { 1.0 } else { 0.0 })
        .opacity_motion(motion(fade))
}

/// What darkens the overview behind a folder.
pub fn folder_shade(e: El) -> El {
    fades(e, FOLDER, FOLDER)
}

/// A folder's icon in the app grid: away while the folder is open, and back at the end of its
/// motion.
pub fn folder_icon(e: El, open: bool) -> El {
    const HALF: f32 = FOLDER / 2.0;
    let motion: Anim = match (look().still, open) {
        (true, _) => Curve::Instant.into(),
        (_, true) => tween(HALF, EASE_OUT_QUAD).into(),
        (_, false) => Anim::from(tween(HALF, EASE_IN_QUAD)).delay(time(HALF)),
    };
    e.opacity(if open { 0.0 } else { 1.0 })
        .opacity_motion(motion)
}

/// The arrows beside pages come and go with this.
pub fn arrow_fading(e: El) -> El {
    if look().still {
        return e;
    }
    let cubic = tween(0.2, EASE_OUT_CUBIC);
    e.transition(Transition::opacity())
        .transition_motion(cubic, cubic)
}
