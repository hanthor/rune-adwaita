//! How long motions take: every one of the shell's goes through [`tween`] or [`time`].

use std::sync::OnceLock;

use rune::{Anim, AnimExt, Curve, Easing, El, Transition, Vec2, col, row};

use super::{DashLook, look};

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

/// A motion of so many seconds, or a jump with [`Look::still`](super::Look::still).
pub fn tween(seconds: f32, easing: Easing) -> Curve {
    match look().still {
        true => Curve::Instant,
        false => Curve::tween(time(seconds), easing),
    }
}

/// How long something waits for the motion of something else.
fn wait(seconds: f32) -> f32 {
    if look().still { 0.0 } else { time(seconds) }
}

/// Whether things may move and grow, and not only fade.
pub(super) fn moves() -> bool {
    !look().still && !look().fades_only
}

/// How something comes and goes, for who wants to see it move; for others it is a fade. What has
/// no transition at all Rune would fade by itself, also with `still`: its [`tween`] ends that.
pub(super) fn moving(way: Transition) -> Transition {
    match moves() {
        true => way,
        false => Transition::opacity(),
    }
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
    let quad = |seconds| tween(seconds, EASE_OUT_QUAD);
    e.transition(Transition::opacity())
        .transition_motion(quad(enter), quad(exit))
}

/// How long the app grid takes to fade, and how long it waits before it comes.
pub const GRID_FADE: f32 = 0.4;
const GRID_WAIT: f32 = 0.1;

/// The app grid comes while the windows make room for it.
pub fn grid_fading(e: El) -> El {
    fades(e, GRID_FADE, GRID_FADE).enter_delay(wait(GRID_WAIT))
}

/// How long a [`dash_label`](super::dash_label) takes to go.
pub const LABEL_LEAVES: f32 = 0.1;

/// The name over an item of the dash.
pub fn label_fading(e: El) -> El {
    fades(e, 0.15, LABEL_LEAVES)
}

/// How long an app takes to come into the dash and to leave it.
pub const DASH_ITEM_MOVES: f32 = 0.2;

/// The place of a [`dash_item`](super::dash_item), which grows and shrinks with what is in it as
/// that comes and goes: it has to be there before the item is `there`, and until it is gone.
pub fn dash_place(item: El, look: DashLook, there: bool) -> El {
    let quad = tween(DASH_ITEM_MOVES, EASE_OUT_QUAD);
    let whole = there || !moves();
    let item = item
        .scale(if whole { 1.0 } else { 0.0 })
        .scale_motion(quad)
        .opacity(if there { 1.0 } else { 0.0 })
        .opacity_motion(quad);
    let room = if whole { look.item() } else { 0.0 };
    let place = match look.vertical() {
        true => col().animated_height(room, quad),
        false => row().animated_width(room, quad),
    };
    place
        .items_center()
        .justify_center()
        .transition(Transition::none())
        .child(item)
}

/// The dash steps back while a window is dragged in the overview.
pub fn dash_dimmed(e: El, dim: bool) -> El {
    e.opacity(if dim { 128.0 / 255.0 } else { 1.0 })
        .opacity_motion(tween(0.125, EASE_OUT_QUAD))
}

/// How long an app that is started takes to grow and fade.
pub const LAUNCH: f32 = 0.25;
/// How big it gets.
pub const LAUNCH_SCALE: f32 = 3.0;

/// The picture of an app that is started: it goes `by` that far while it grows and fades, once it
/// is `gone`.
pub fn launching(e: El, by: [f32; 2], gone: bool) -> El {
    let quad = tween(LAUNCH, EASE_OUT_QUAD);
    let ([x, y], scale) = match gone && moves() {
        true => (by, LAUNCH_SCALE),
        false => ([0.0; 2], 1.0),
    };
    e.offset(x, y)
        .offset_motion(quad)
        .scale(scale)
        .scale_motion(quad)
        .opacity(if gone { 0.0 } else { 1.0 })
        .opacity_motion(quad)
}

/// How long a folder takes to open and to close.
pub const FOLDER: f32 = 0.2;

/// A folder's dialog, which grows out of its icon and goes back into it: `from` is how far the
/// icon is from it and how big compared to it.
pub fn folder_zoom(e: El, open: bool, from: ([f32; 2], f32)) -> El {
    let fade = tween(FOLDER, if open { EASE_OUT_EXPO } else { EASE_OUT_QUAD });
    let ([x, y], scale) = if open || !moves() {
        ([0.0; 2], 1.0)
    } else {
        from
    };
    let zoom = tween(FOLDER, EASE_OUT_EXPO);
    e.origin(0.0, 0.0)
        .offset(x, y)
        .offset_motion(zoom)
        .scale(scale)
        .scale_motion(zoom)
        .opacity(if open { 1.0 } else { 0.0 })
        .opacity_motion(fade)
}

/// What darkens the overview behind a folder.
pub fn folder_shade(e: El) -> El {
    fades(e, FOLDER, FOLDER)
}

/// A folder's icon in the app grid: away while the folder is open, and back at the end of its
/// motion.
pub fn folder_icon(e: El, open: bool) -> El {
    const HALF: f32 = FOLDER / 2.0;
    let motion: Anim = match open {
        true => tween(HALF, EASE_OUT_QUAD).into(),
        false => Anim::from(tween(HALF, EASE_IN_QUAD)).delay(wait(HALF)),
    };
    // Not seen, but not zero: that would take the keyboard from it, which comes back from the folder.
    e.opacity(if open { 0.001 } else { 1.0 })
        .opacity_motion(motion)
}

/// The arrows beside pages come and go with this.
pub fn arrow_fading(e: El) -> El {
    let cubic = tween(0.2, EASE_OUT_CUBIC);
    e.transition(Transition::opacity())
        .transition_motion(cubic, cubic)
}

/// How long a part of quick settings takes to open and to close. Half of that is for its height
/// and that of the whole menu, and half for what is in it.
pub const SUBMENU: f32 = 0.4;

/// How the height of quick settings, and of what opens in it, changes.
pub fn submenu_height(open: bool) -> Anim {
    let half = SUBMENU / 2.0;
    let grow = tween(half, EASE_OUT_QUAD);
    match open {
        true => grow.into(),
        false => Anim::from(grow).delay(wait(half)),
    }
}

/// The place in quick settings where `part` opens, `gap` below what is above it. It has to be there
/// before and after that, and is nothing then.
pub fn submenu_place(key: &str, part: Option<El>, gap: f32) -> El {
    let open = part.is_some();
    let half = SUBMENU / 2.0;
    let part = part.map(|e| {
        let e = col().w_full().pt(gap).key("part").child(e);
        fades(e, half, half).enter_delay(wait(half))
    });
    col()
        .key(key.to_owned())
        .w_full()
        .mt(-gap)
        .animated_height_auto(open, submenu_height(open))
        .children(part)
}

/// How long a submenu within a menu takes to open and to close.
pub const FOLD: f32 = 0.25;

/// The rows of a submenu below the one that opens it, which has to be there before and after that.
/// They are uncovered from above, and covered again.
pub fn fold_place(key: &str, rows: Option<El>) -> El {
    let expo = tween(FOLD, EASE_OUT_EXPO);
    let open = rows.is_some();
    let rows = rows.map(|e| {
        let e = col().w_full().key("rows").child(e);
        e.transition(Transition::opacity())
            .transition_motion(tween(0.0, EASE_OUT_EXPO), expo)
    });
    col()
        .key(key.to_owned())
        .w_full()
        .animated_height_auto(open, expo)
        .children(rows)
}

/// How the height of a menu with a [`fold_place`] changes.
pub fn fold_height() -> Anim {
    tween(FOLD, EASE_OUT_EXPO).into()
}

/// How long a message takes to come into the list, and its [`group_place`] to open.
const MESSAGE: f32 = 0.1;
const GROUP: f32 = 0.2;

/// A message of the list, which comes and goes.
pub fn message_coming(e: El) -> El {
    let quad = tween(MESSAGE, EASE_OUT_QUAD);
    let small = Transition::scale(0.0).allow_small_scale();
    e.transition(moving(small).hold_layout())
        .transition_motion(quad, quad)
}

/// The messages of a group, which has to be there before it is `open`. Only its height moves.
pub fn group_place(open: bool, messages: impl IntoIterator<Item = El>) -> El {
    let motion = tween(GROUP, EASE_OUT_QUAD);
    col()
        .key("messages")
        .w_full()
        .gap(12.0)
        .animated_height_auto(open, motion)
        .children(
            messages
                .into_iter()
                .map(|e| e.transition(Transition::none())),
        )
}

/// The menu of a window: it fades in where it is, and goes as an [`unfolding`](super::unfolding)
/// one does.
pub fn appearing(e: El) -> El {
    let quad = tween(super::UNFOLD, EASE_OUT_QUAD);
    e.transition(Transition::asymmetric(
        Transition::opacity(),
        super::folded(),
    ))
    .transition_motion(quad, quad)
}

/// A popup over a key of the on-screen keyboard: from 96% and `rise` points lower, which is where
/// the key is.
pub fn rising(e: El, rise: f32) -> El {
    let quad = tween(super::UNFOLD, EASE_OUT_QUAD);
    let small = Transition::scale_anchor(0.96, Vec2::new(0.5, 1.0));
    let from = small.combined(Transition::offset(0.0, rise));
    e.transition(moving(from.combined(Transition::opacity())))
        .transition_motion(quad, quad)
}

/// How long the parts of the overview take to come when the session starts in it.
const STARTUP: f32 = 0.5;

/// A part of the overview when the session starts: from `away` points below its place, or above
/// it, `after` another part when that has come. It is on its way once it is `here`.
pub fn starting(e: El, here: bool, away: f32, after: bool) -> El {
    let quad = tween(STARTUP, EASE_OUT_QUAD);
    let later = if after { wait(STARTUP) } else { 0.0 };
    e.offset(0.0, if here || !moves() { 0.0 } else { away })
        .offset_motion(Anim::from(quad).delay(later))
        .opacity(if here { 1.0 } else { 0.0 })
        .opacity_motion(quad)
}
