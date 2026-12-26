//! The parts of the shell on their way: neither where they were nor where they go, and at rest
//! once their time is over.

use adw::shell;
use rune::*;

const STEP: f64 = 1.0 / 60.0;

fn page(on: bool, view: fn(&bool, &mut Cx<bool>) -> El) -> Runtime<bool> {
    let mut rt = Runtime::new(on, view, (400.0, 400.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt
}

fn change(rt: &mut Runtime<bool>, on: bool) {
    rt.update(|now, tx| {
        *now = on;
        tx.animated();
    });
    rt.frame(0.0);
}

/// Goes on for so many seconds, frame by frame. Says whether anything still moves.
fn go(rt: &mut Runtime<bool>, seconds: f64) -> bool {
    let frames = (seconds / STEP).round() as u32;
    (0..frames).fold(true, |_, _| rt.frame(STEP))
}

fn part(rt: &Runtime<bool>, key: &str) -> Option<ElementInfo> {
    let mut all = rt.elements().into_iter();
    all.find(|e| e.key.as_deref() == Some(key))
}

fn block() -> El {
    el().w(100.0).h(80.0).key("block")
}

fn between(value: f32, low: f32, high: f32) -> bool {
    value > low + 0.01 && value < high - 0.01
}

#[test]
fn a_menu_folds_up_as_it_unfolds() {
    let mut rt = page(false, |on, _| {
        el().children(on.then(|| shell::unfolding(block())))
    });
    change(&mut rt, true);
    go(&mut rt, 0.05);
    let coming = part(&rt, "block").expect("it comes");
    assert!(between(coming.opacity, 0.0, 1.0), "{}", coming.opacity);
    assert!(between(coming.scale, 0.96, 1.0) || coming.scale > 0.96);
    assert!(!go(&mut rt, 0.2), "it is there");
    change(&mut rt, false);
    go(&mut rt, 0.05);
    let going = part(&rt, "block").expect("it is still seen");
    assert!(between(going.opacity, 0.0, 1.0), "{}", going.opacity);
    assert!(!go(&mut rt, 0.2));
    assert!(part(&rt, "block").is_none());
}

#[test]
fn a_part_of_quick_settings_takes_room_before_it_is_seen() {
    let mut rt = page(false, |on, _| {
        let place = shell::submenu_place("place", on.then(block), 12.0);
        col().w(200.0).child(place).child(el().h(10.0).key("below"))
    });
    let top = |rt: &Runtime<bool>| part(rt, "below").unwrap().rect[1];
    let shut = top(&rt);
    change(&mut rt, true);
    go(&mut rt, 0.1);
    let half = top(&rt);
    let seen = |rt: &Runtime<bool>| part(rt, "part").map(|e| e.opacity);
    assert!(between(half, shut, shut + 92.0), "{half}");
    assert!(seen(&rt).unwrap() < 0.05, "the height goes first");
    go(&mut rt, 0.2);
    assert_eq!(top(&rt), shut + 92.0);
    assert!(between(seen(&rt).unwrap(), 0.0, 1.0));
    assert!(!go(&mut rt, 0.2), "it still moves");
    change(&mut rt, false);
    go(&mut rt, 0.1);
    assert_eq!(top(&rt), shut + 92.0, "what is in it goes first");
    assert!(between(seen(&rt).unwrap(), 0.0, 1.0));
    go(&mut rt, 0.2);
    assert!(between(top(&rt), shut, shut + 92.0));
    assert!(!go(&mut rt, 0.2));
    assert_eq!(top(&rt), shut);
}

#[test]
fn a_group_of_messages_opens_by_its_height() {
    let mut rt = page(false, |on, _| {
        let messages = on.then(block);
        col()
            .w(200.0)
            .child(shell::group_place(*on, messages))
            .child(el().h(10.0).key("below"))
    });
    let top = |rt: &Runtime<bool>| part(rt, "below").unwrap().rect[1];
    change(&mut rt, true);
    go(&mut rt, 0.05);
    assert!(between(top(&rt), 0.0, 80.0), "{}", top(&rt));
    assert!(!go(&mut rt, 0.3));
    assert_eq!(top(&rt), 80.0);
}

#[test]
fn a_folder_grows_out_of_its_icon() {
    let mut rt = page(false, |on, _| {
        shell::folder_zoom(block(), *on, ([120.0, 60.0], 0.25))
    });
    let shut = part(&rt, "block").unwrap();
    assert_eq!((shut.opacity, shut.scale), (0.0, 0.25));
    change(&mut rt, true);
    go(&mut rt, 0.034);
    let now = part(&rt, "block").unwrap();
    assert!(between(now.scale, 0.25, 1.0), "{}", now.scale);
    assert!(between(now.opacity, 0.0, 1.0), "{}", now.opacity);
    assert!(!go(&mut rt, 0.3));
    assert_eq!(part(&rt, "block").unwrap().scale, 1.0);
}

#[test]
fn a_folders_icon_is_back_when_the_folder_is_shut() {
    let mut rt = page(true, |on, _| shell::folder_icon(block(), *on));
    let seen = |rt: &Runtime<bool>| part(rt, "block").unwrap().opacity;
    change(&mut rt, false);
    go(&mut rt, 0.08);
    assert!(seen(&rt) < 0.01, "the folder is still over it");
    go(&mut rt, 0.08);
    assert!(between(seen(&rt), 0.0, 1.0), "{}", seen(&rt));
    assert!(!go(&mut rt, 0.1));
    assert_eq!(seen(&rt), 1.0);
}

#[test]
fn the_dash_comes_after_the_search_when_the_session_starts() {
    let mut rt = page(false, |on, _| {
        col()
            .child(shell::starting(block().key("search"), *on, -80.0, false))
            .child(shell::starting(block().key("dash"), *on, 80.0, true))
    });
    let top = |rt: &Runtime<bool>, key| part(rt, key).unwrap().rect[1];
    assert_eq!((top(&rt, "search"), top(&rt, "dash")), (-80.0, 160.0));
    change(&mut rt, true);
    go(&mut rt, 0.25);
    assert!(between(top(&rt, "search"), -80.0, 0.0));
    assert_eq!(top(&rt, "dash"), 160.0, "it waits");
    go(&mut rt, 0.5);
    assert_eq!(top(&rt, "search"), 0.0);
    assert!(between(top(&rt, "dash"), 80.0, 160.0));
    assert!(!go(&mut rt, 0.4), "nothing moves any more");
    assert_eq!(top(&rt, "dash"), 80.0);
}

#[test]
fn a_started_app_grows_and_fades() {
    let mut rt = page(false, |on, _| shell::launching(block(), [40.0, 0.0], *on));
    change(&mut rt, true);
    go(&mut rt, 0.1);
    let now = part(&rt, "block").unwrap();
    assert!(between(now.scale, 1.0, shell::LAUNCH_SCALE));
    assert!(between(now.opacity, 0.0, 1.0));
    assert!(!go(&mut rt, 0.3));
    assert_eq!(part(&rt, "block").unwrap().opacity, 0.0);
}

#[test]
fn a_menu_goes_at_once_without_animations() {
    shell::set_look(shell::Look {
        still: true,
        ..shell::Look::default()
    });
    let mut rt = page(true, |on, _| {
        el().children(on.then(|| shell::unfolding(block())))
    });
    change(&mut rt, false);
    assert!(!rt.frame(STEP), "it still fades");
    assert!(part(&rt, "block").is_none());
    shell::set_look(shell::Look::default());
}

#[test]
fn what_opens_or_starts_only_fades_with_reduced_motion() {
    shell::set_look(shell::Look {
        fades_only: true,
        ..shell::Look::default()
    });
    let views: [fn(&bool, &mut Cx<bool>) -> El; 3] = [
        |on, cx| {
            shell::focus_ring(cx);
            shell::launching(block(), [40.0, 0.0], !*on)
        },
        |on, cx| {
            shell::focus_ring(cx);
            shell::folder_zoom(block(), *on, ([120.0, 60.0], 0.25))
        },
        |on, cx| {
            shell::focus_ring(cx);
            shell::starting(block(), *on, 80.0, false)
        },
    ];
    for view in views {
        let mut rt = page(false, view);
        change(&mut rt, true);
        go(&mut rt, 0.034);
        let now = part(&rt, "block").unwrap();
        assert_eq!((now.rect[0], now.rect[1], now.scale), (0.0, 0.0, 1.0));
        assert!(between(now.opacity, 0.0, 1.0), "{}", now.opacity);
        assert!(!go(&mut rt, 0.5));
        assert_eq!(part(&rt, "block").unwrap().opacity, 1.0);
    }
    shell::set_look(shell::Look::default());
}

/// The dots move in one box, whatever is between them.
#[test]
fn the_dots_have_the_same_room_on_the_way() {
    let width = |at: f32| {
        let view =
            |at: &f32, _: &mut Cx<f32>| shell::workspace_dots(3, *at, Curve::Instant).key("dots");
        let mut rt = Runtime::new(at, view, (400.0, 100.0), Env::new(true, 1.0));
        rt.frame(0.0);
        let mut all = rt.elements().into_iter();
        let dots = all.find(|e| e.key.as_deref() == Some("dots"));
        dots.expect("they are there").rect[2]
    };
    assert_eq!(width(0.0), width(0.5));
    assert_eq!(width(0.0), width(2.0));
}

/// GNOME 51 lays the button out in the scaled room and scales it again. The 64 point icon is
/// `(80 * scale - 16) * scale` wide then, as its frames show.
#[test]
fn an_icon_in_the_dash_grows_later_than_its_item_and_shrinks_sooner() {
    let view = |on: &bool, _: &mut Cx<bool>| {
        let look = shell::DashLook::default();
        let icon = shell::dash_place_icon(el().size(64.0, 64.0).key("icon"), look, *on);
        let item = shell::dash_item(look, "item", "An app", icon, (shell::Mark::Dot, 0), false);
        row().child(shell::dash_place(item, look, *on))
    };
    let mut rt = page(false, view);
    for on in [true, false] {
        change(&mut rt, on);
        for frame in 1..=11 {
            go(&mut rt, STEP);
            let gnome = |frame: f64| {
                let left = 1.0 - (frame * STEP / 0.2) as f32;
                let scale = if on { 1.0 - left * left } else { left * left };
                (80.0 * scale - 16.0).max(0.0) * scale
            };
            // With the scale of what it is in.
            let drawn = 64.0 * part(&rt, "icon").map_or(0.0, |p| p.scale);
            // What waits begins with a frame.
            let (now, before) = (gnome(frame.into()), gnome(f64::from(frame) - 1.0));
            let near = before.min(now) - 1.0..before.max(now) + 1.0;
            assert!(near.contains(&drawn), "{on} {frame}: {drawn}, not {now}");
        }
        assert!(!go(&mut rt, 0.1));
    }
}
