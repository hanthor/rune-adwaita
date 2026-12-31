//! The bar that stays beside a list, which GNOME's "Always Show Scrollbars" asks for.

use adw::shell::{self, Look, SCROLL_BAR};
use rune::*;

const SIZE: (f32, f32) = (200.0, 200.0);

struct Page {
    rows: usize,
    pressed: Option<usize>,
}

fn list(p: &Page, _: &mut Cx<Page>) -> El {
    let rows = (0..p.rows).map(|i| {
        let row = el().key(format!("row-{i}")).w_full().h(40.0).shrink_by(0.0);
        row.on_press(move |p: &mut Page| p.pressed = Some(i))
    });
    let list = col().w_full().h_full().pr(4.0).children(rows);
    shell::scrolling(list, "list", 4.0)
}

fn page(rows: usize, bars: bool, high_contrast: bool) -> Runtime<Page> {
    shell::set_look(Look {
        scroll_bars: bars,
        high_contrast,
        ..Look::default()
    });
    let page = Page {
        rows,
        pressed: None,
    };
    let mut rt = Runtime::new(page, list, SIZE, Env::new(true, 1.0));
    rest(&mut rt);
    rt
}

/// Draws until nothing changes any more, which has to be soon.
fn rest(rt: &mut Runtime<Page>) {
    rt.frame(0.0);
    assert!((0..120).any(|_| !rt.frame(1.0 / 60.0)), "it comes to rest");
}

fn part(rt: &Runtime<Page>, key: &str) -> Option<[f32; 4]> {
    let mut all = rt.elements().into_iter();
    all.find(|e| e.key.as_deref() == Some(key)).map(|e| e.rect)
}

fn click(rt: &mut Runtime<Page>, x: f32, y: f32) {
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.0);
}

fn thumb(rt: &Runtime<Page>) -> [f32; 4] {
    part(rt, "thumb").expect("there is a bar")
}

#[test]
fn a_list_has_a_bar_beside_it_only_while_it_is_too_long() {
    let mut rt = page(10, true, false);
    let [x, y, width, height] = thumb(&rt);
    assert_eq!((x, y, width), (186.0, 6.0, 8.0), "in its place at the end");
    // Half of the list is in sight.
    assert!((height - (SIZE.1 / 2.0 - 12.0)).abs() < 0.5, "{height}");
    assert_eq!(part(&rt, "row-0").unwrap()[2], SIZE.0 - 4.0 - SCROLL_BAR);
    rt.update(|p, _| p.rows = 3);
    rest(&mut rt);
    assert_eq!(part(&rt, "row-0").unwrap()[2], SIZE.0 - 4.0);
    assert_eq!(part(&rt, "thumb").map_or(0.0, |r| r[3]), 0.0);
    rt.update(|p, _| p.rows = 6);
    rest(&mut rt);
    assert_eq!(part(&rt, "row-0").unwrap()[2], SIZE.0 - 4.0 - SCROLL_BAR);
}

#[test]
fn without_the_setting_there_is_none_and_it_comes_and_goes_at_once() {
    let mut rt = page(10, false, false);
    assert!(part(&rt, "thumb").is_none());
    assert_eq!(part(&rt, "row-0").unwrap()[2], SIZE.0 - 4.0);
    for bars in [true, false] {
        shell::set_look(Look {
            scroll_bars: bars,
            ..Look::default()
        });
        rt.update(|_, _| {});
        rest(&mut rt);
        assert_eq!(part(&rt, "thumb").is_some(), bars);
    }
}

#[test]
fn its_bar_can_be_dragged_and_pressed() {
    let mut rt = page(10, true, false);
    rt.pointer_down(190.0, 20.0);
    rt.pointer_move(190.0, 70.0);
    rt.frame(1.0 / 60.0);
    rt.pointer_up(190.0, 70.0);
    rest(&mut rt);
    assert!((thumb(&rt)[1] - 56.0).abs() < 1.0, "{:?}", thumb(&rt));
    assert!((part(&rt, "row-0").unwrap()[1] + 100.0).abs() < 2.0);
    // Below the thumb is a page further, and that is the end here.
    click(&mut rt, 190.0, 190.0);
    rest(&mut rt);
    assert!((part(&rt, "row-0").unwrap()[1] + 200.0).abs() < 0.5);
    assert_eq!(rt.state.pressed, None);
    // The rows beside it work as ever.
    click(&mut rt, 100.0, 190.0);
    assert_eq!(rt.state.pressed, Some(9));
}

#[test]
fn assistive_technology_hears_of_it_as_of_gtks() {
    let bars = |rt: &Runtime<Page>| {
        let all = rt.elements().into_iter();
        all.filter(|e| e.role == "scrollbar").count()
    };
    assert_eq!(bars(&page(10, true, false)), 1);
    assert_eq!(bars(&page(3, true, false)), 0);
    assert_eq!(bars(&page(10, false, false)), 0);
}

#[test]
fn it_is_brighter_with_high_contrast() {
    let drawn = |high| {
        let rt = page(10, true, high);
        let all = rt.elements().into_iter();
        let mut thumb = all.filter(|e| e.key.as_deref() == Some("thumb"));
        thumb.next().expect("there is a bar").fill
    };
    let (usual, high) = (drawn(false), drawn(true));
    assert!((usual.a - 0.2).abs() < 0.01, "{usual:?}");
    assert!((high.a - 0.4).abs() < 0.01, "{high:?}");
}
