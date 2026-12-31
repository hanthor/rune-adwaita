//! How long motions take: every one of the shell's goes through [`tween`] or [`time`].

use std::sync::OnceLock;

use rune::{Anim, AnimExt, Curve, Easing, El, Transition, Vec2, col, row};

use super::{DashLook, look};

/// Clutter's ease-out-quad.
pub const EASE_OUT_QUAD: Easing = Easing::cubic(0.5, 1.0, 0.89, 1.0);
/// Clutter's ease-out-cubic.
pub const EASE_OUT_CUBIC: Easing = Easing::cubic(1.0 / 3.0, 1.0, 2.0 / 3.0, 1.0);
/// Clutter's ease-out-sine.
const EASE_OUT_SINE: Easing = Easing::cubic(0.61, 1.0, 0.88, 1.0);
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

/// How long the app grid takes to come up from below the screen.
const GRID_SLIDE: f32 = 0.25;
/// And to fade instead where nothing is to move, and how long it waits before it does.
const GRID_FADE: f32 = 0.4;
const GRID_WAIT: f32 = 0.1;
/// How long the app grid and what a search found take to change places.
pub const SEARCH_FADE: f32 = 0.25;

/// Why the app grid comes or goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GridWay {
    /// Show Apps: it slides.
    #[default]
    Apps,
    /// A search has begun or ended: it fades.
    Search,
}

/// How long the app grid takes for that, as [`time`] says.
pub fn grid_time(way: GridWay) -> f32 {
    time(match way {
        GridWay::Search => SEARCH_FADE,
        GridWay::Apps if moves() => GRID_SLIDE,
        GridWay::Apps => GRID_FADE,
    })
}

/// The app grid on its way in or out: it has to be there before it is `shown` and after. `away` is
/// how far below its place it starts. One that is `faint` goes on to fade as it slides away.
pub fn grid_moving(e: El, shown: bool, way: GridWay, away: f32, faint: bool) -> El {
    let slides = way == GridWay::Apps && moves();
    let easing = if slides { EASE_OUT_SINE } else { EASE_OUT_QUAD };
    let waits = shown && way == GridWay::Apps && !moves();
    // Its own time is stretched already.
    let motion = match look().still {
        true => Curve::Instant,
        false => Curve::tween(grid_time(way), easing),
    };
    let motion = Anim::from(motion).delay(if waits { wait(GRID_WAIT) } else { 0.0 });
    let seen = shown || (slides && !faint);
    e.offset(0.0, if shown || !slides { 0.0 } else { away })
        .offset_motion(motion)
        .opacity(if seen { 1.0 } else { 0.0 })
        .opacity_motion(motion)
}

/// The app grid with fingers on it, `part` of the way in: `motion` takes it there.
pub fn grid_pulled(e: El, part: f32, motion: Curve, away: f32) -> El {
    let (offset, opacity) = match moves() {
        true => ((1.0 - part) * away, 1.0),
        false => (0.0, part),
    };
    e.offset(0.0, offset)
        .offset_motion(motion)
        .opacity(opacity)
        .opacity_motion(motion)
}

/// What a search found, which takes the place of the app grid.
pub fn results_fading(e: El) -> El {
    fades(e, SEARCH_FADE, SEARCH_FADE)
}

/// How long the title and the close button of a window in the overview take to come and to go.
const PREVIEW: f32 = 0.2;

/// A part of a window in the overview that goes `by` with it while the window is `grown`.
pub fn preview_growing(e: El, by: [f32; 2], grown: bool) -> El {
    let quad = tween(PREVIEW, EASE_OUT_QUAD);
    let [x, y] = if grown { by } else { [0.0; 2] };
    // With fades alone it is in its new place at once.
    let motion = if moves() { quad } else { Curve::Instant };
    e.frame_motion(Anim::INSTANT)
        .offset(x, y)
        .offset_motion(motion)
}

/// The title and the close button of a window in the overview, which are only seen when they are
/// `on`. They have to be there before.
pub fn preview_overlay(e: El, by: [f32; 2], grown: bool, on: bool) -> El {
    let e = preview_growing(e, by, grown || (on && !moves()))
        .opacity(if on { 1.0 } else { 0.0 })
        .opacity_motion(tween(PREVIEW, EASE_OUT_QUAD));
    if on { e } else { e.a11y_hidden() }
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

/// The icon of an item in a [`dash_place`]. GNOME scales the item's button in the room it has then,
/// which has less for the icon beside its 16 points of padding, so the icon grows later than the
/// item and shrinks sooner.
pub fn dash_place_icon(icon: El, look: DashLook, there: bool) -> El {
    let whole = there || !moves();
    // The icon has this part of the item's own scale: 0 until the item is as big as its padding.
    let padding = 16.0 / look.icon;
    let small = (padding / (1.0 + padding)).sqrt();
    let motion = if there {
        let begins = 1.0 - (1.0 - small * small).sqrt();
        let grow = tween(DASH_ITEM_MOVES * (1.0 - begins), EASE_OUT_QUAD);
        Anim::from(grow).delay(wait(DASH_ITEM_MOVES * begins))
    } else {
        // The first part of the item's curve, which is a parabola.
        let ends = 1.0 - small;
        let up = (1.0 + padding) * ends * 2.0 / 3.0;
        let part = Easing::cubic(1.0 / 3.0, up, 2.0 / 3.0, up + 1.0 / 3.0);
        Anim::from(tween(DASH_ITEM_MOVES * ends, part))
    };
    icon.scale(if whole { 1.0 } else { 0.0 })
        .scale_motion(motion)
}

/// The dash steps back while a window is dragged in the overview, and comes back slowly at first.
pub fn dash_dimmed(e: El, dim: bool) -> El {
    e.opacity(if dim { 128.0 / 255.0 } else { 1.0 })
        .opacity_motion(tween(0.125, if dim { EASE_OUT_QUAD } else { EASE_IN_QUAD }))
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
    let grow = tween(half, EASE_OUT_CUBIC);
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
        let cubic = tween(half, EASE_OUT_CUBIC);
        e.transition(Transition::opacity())
            .transition_motion(cubic, cubic)
            .enter_delay(wait(half))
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

/// How long a message takes to show all of itself, and to go back to one line.
const EXPAND: f32 = 0.2;

/// How the height of a message changes: at once where only fades are wanted.
fn expanding() -> Curve {
    match moves() {
        true => tween(EXPAND, EASE_OUT_QUAD),
        false => Curve::Instant,
    }
}

/// The text of a message: `line` is what fits in one, and `all` of it is `high`, if that is known
/// yet. A text that shrinks is whole until it has.
pub fn expanding_text(line: El, all: El, open: bool, high: f32) -> El {
    let seen = |e: El, on: bool, late: bool| {
        let late = if late && moves() { wait(EXPAND) } else { 0.0 };
        let e = e
            .opacity(if on { 1.0 } else { 0.0 })
            .opacity_motion(Anim::from(Curve::Instant).delay(late));
        if on { e } else { e.inert().a11y_hidden() }
    };
    let text = col()
        .key("text")
        .w_full()
        .clip_x()
        .clip_y()
        .child(seen(all, open, !open).w_full().shrink_by(0.0))
        .child(seen(line, !open, !open).w_full().absolute(0.0, 0.0));
    match (open, high > 0.0) {
        (true, false) => text,
        (true, true) => text.animated_height(high, expanding()),
        (false, _) => text.animated_height(super::body().line_height, expanding()),
    }
}

/// What a message shows below its text once it is `open`. It has to be there before.
pub fn expanding_rows(rows: El, open: bool) -> El {
    let rows = if open {
        rows
    } else {
        rows.inert().a11y_hidden()
    };
    col()
        .key("more")
        .w_full()
        .animated_height_auto(open, expanding())
        .child(rows)
}

/// The button that opens a message, which turns over with it.
pub fn expanding_arrow(e: El, open: bool) -> El {
    let turn = match moves() {
        true => tween(EXPAND, EASE_OUT_CUBIC),
        false => Curve::Instant,
    };
    e.rotate(if open { std::f32::consts::PI } else { 0.0 })
        .rotate_motion(turn)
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
