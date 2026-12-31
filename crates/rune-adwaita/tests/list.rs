//! `ListView`: a long list from a model, used as a chat uses one.

use adw::prelude::*;
use adw::rune::{self, El, Mods, el};
use adw::testing::Tester;
use rune::edit::{Key, KeyEvent};

const SIZE: (f32, f32) = (300.0, 400.0);

#[derive(Default)]
struct Chat {
    /// The id and the height of each row.
    rows: Vec<(String, f32)>,
    revision: Option<u64>,
    headers: Vec<usize>,
    bottom: bool,
    multiple: bool,
    selected: Option<String>,
    many: Vec<String>,
    older: usize,
    at_bottom: Option<bool>,
    said: Vec<String>,
}

fn chat(rows: usize) -> Chat {
    // Heights that vary, as messages do.
    let rows = (0..rows).map(|i| (format!("m{i}"), 30.0 + (i % 4) as f32 * 14.0));
    Chat {
        rows: rows.collect(),
        ..Chat::default()
    }
}

impl App for Chat {
    fn view(&self, _: &ViewCx) -> Window<Self> {
        let mut list = ListView::new(
            "timeline",
            self.rows.len(),
            |c: &Chat, i| c.rows[i].0.as_str().into(),
            |c: &Chat, row| adw::Raw(el().w_full().h(c.rows[row.index].1)),
        )
        .label("Messages")
        .headers(self.headers.iter().copied())
        .selected(self.selected.clone())
        .context_menu(|_, id| {
            let id = id.to_owned();
            Menu::new().item("Reply", move |c: &mut Chat, _| c.said.push(id.clone()))
        })
        .on_reach_start(|c: &mut Chat| c.older += 1)
        .on_at_bottom(|c: &mut Chat, at| c.at_bottom = Some(at))
        .placeholder(Label::new("Nothing yet"));
        list = if self.multiple {
            list.selected_many(self.many.iter().cloned())
                .on_selection(|c: &mut Chat, ids, _| c.many = ids)
        } else {
            list.on_select(|c: &mut Chat, id, _| c.selected = Some(id))
        };
        if let Some(revision) = self.revision {
            list = list.revision(revision);
        }
        if self.bottom {
            list = list.stick_to_bottom();
        }
        Window::custom(Fill(list))
    }
}

/// The list and nothing else, without a header bar.
struct Fill(ListView<Chat>);

impl adw::Widget<Chat> for Fill {
    fn build(self: Box<Self>, b: &mut adw::Build<'_, Chat>) -> El {
        Box::new(self.0).build(b)
    }
}

fn open(app: Chat) -> Tester<Chat> {
    let mut t = Tester::new(app, SIZE);
    rest(&mut t);
    t
}

/// Draws until nothing moves: rows off screen are built over several frames.
fn rest(t: &mut Tester<Chat>) {
    t.settle();
    t.settle();
}

fn rect(t: &mut Tester<Chat>, key: &str) -> Option<[f32; 4]> {
    let all = t.runtime().elements().into_iter();
    all.filter(|e| !e.exiting)
        .find(|e| e.key.as_deref() == Some(key))
        .map(|e| e.rect)
}

fn top(t: &mut Tester<Chat>, key: &str) -> f32 {
    rect(t, key).unwrap_or_else(|| panic!("{key} is built"))[1]
}

fn in_sight(t: &mut Tester<Chat>, key: &str) -> bool {
    rect(t, key).is_some_and(|[_, y, _, h]| y + h > 0.0 && y < SIZE.1)
}

fn built(t: &mut Tester<Chat>) -> usize {
    let all = t.runtime().elements().into_iter();
    all.filter(|e| e.role == "option").count()
}

fn scroll_to(t: &mut Tester<Chat>, y: f32) {
    t.act(|_, ev| ev.tx.scroll_to_y("timeline", y));
    rest(t);
}

fn focused(t: &mut Tester<Chat>) -> Option<String> {
    let mut all = t.runtime().elements().into_iter();
    all.find(|e| e.focused).and_then(|e| e.key)
}

fn key(t: &mut Tester<Chat>, key: Key) {
    t.press(key);
    rest(t);
}

fn right_click(t: &mut Tester<Chat>, key: &str) {
    let [x, y, w, h] = rect(t, key).expect("a row");
    t.runtime().secondary_down(x + w / 2.0, y + h / 2.0);
    t.runtime().secondary_up(x + w / 2.0, y + h / 2.0);
    rest(t);
}

fn click_with(t: &mut Tester<Chat>, key: &str, mods: Mods) {
    t.runtime()
        .physical_input(rune::PhysicalInput::Modifiers(mods));
    t.click(key);
    t.runtime()
        .physical_input(rune::PhysicalInput::Modifiers(Mods::NONE));
    rest(t);
}

#[test]
fn only_the_rows_near_the_viewport_are_built() {
    let mut t = open(chat(50_000));
    let n = built(&mut t);
    assert!((7..150).contains(&n), "{n} rows of 50000");
    assert!(in_sight(&mut t, "m0"));
    assert_eq!(t.app().at_bottom, Some(false));
}

#[test]
fn a_press_selects_a_row() {
    let mut t = open(chat(100));
    t.click("m2");
    assert_eq!(t.app().selected.as_deref(), Some("m2"));
    assert!(t.reads("Messages"));
    let selected = |t: &mut Tester<Chat>, key: &str| {
        let all = t.runtime().elements().into_iter();
        let mut row = all.filter(|e| e.key.as_deref() == Some(key));
        row.next().expect("the row").fill.a
    };
    assert!(selected(&mut t, "m2") > selected(&mut t, "m3"));
}

#[test]
fn the_keyboard_moves_through_every_row() {
    let mut t = open(chat(2400));
    t.click("m0");
    key(&mut t, Key::Down);
    key(&mut t, Key::Down);
    assert_eq!(focused(&mut t).as_deref(), Some("m2"));
    key(&mut t, Key::Enter);
    assert_eq!(t.app().selected.as_deref(), Some("m2"));
    // The last row isn't built until the keyboard goes there.
    assert!(rect(&mut t, "m2399").is_none());
    key(&mut t, Key::End);
    assert_eq!(focused(&mut t).as_deref(), Some("m2399"));
    assert!(in_sight(&mut t, "m2399"));
    key(&mut t, Key::Home);
    assert_eq!(focused(&mut t).as_deref(), Some("m0"));
    assert!(in_sight(&mut t, "m0"));
}

#[test]
fn it_scrolls_to_a_row_that_was_never_built() {
    let mut t = open(chat(50_000));
    t.act(|_, ev| ev.scroll_to_item("timeline", "m31234"));
    rest(&mut t);
    let [_, y, _, h] = rect(&mut t, "m31234").expect("the row");
    let middle = y + h / 2.0;
    assert!((middle - SIZE.1 / 2.0).abs() < 40.0, "{middle}");
}

#[test]
fn a_selection_from_elsewhere_is_scrolled_to() {
    let mut t = open(chat(2400));
    t.act(|c, _| c.selected = Some("m1500".into()));
    rest(&mut t);
    assert!(in_sight(&mut t, "m1500"));
}

#[test]
fn older_rows_arrive_above_without_the_view_moving() {
    for revision in [None, Some(0)] {
        let mut app = chat(200);
        app.bottom = true;
        app.revision = revision;
        let mut t = open(app);
        t.act(|_, ev| ev.scroll_to_item("timeline", "m100"));
        rest(&mut t);
        let before = top(&mut t, "m100");
        t.act(|c, _| {
            let older = (0..50).map(|i| (format!("old{i}"), 70.0));
            c.rows.splice(0..0, older);
            c.revision = c.revision.map(|r| r + 1);
        });
        rest(&mut t);
        let after = top(&mut t, "m100");
        assert!((after - before).abs() < 1.0, "{before} {after}");
    }
}

#[test]
fn the_top_holds_too_when_history_is_loaded_there() {
    let mut app = chat(200);
    app.bottom = true;
    let mut t = open(app);
    scroll_to(&mut t, 0.0);
    assert!(t.app().older > 0, "the start was reached");
    let before = top(&mut t, "m0");
    t.act(|c, _| {
        c.rows
            .splice(0..0, (0..20).map(|i| (format!("old{i}"), 50.0)));
    });
    rest(&mut t);
    let after = top(&mut t, "m0");
    assert!((after - before).abs() < 1.0, "{before} {after}");
}

#[test]
fn it_sticks_to_the_bottom_until_scrolled_away() {
    let mut app = chat(100);
    app.bottom = true;
    let mut t = open(app);
    let ends_at = |t: &mut Tester<Chat>, key: &str| {
        let [_, y, _, h] = rect(t, key).expect("the last row");
        y + h
    };
    assert!((ends_at(&mut t, "m99") - SIZE.1).abs() < 1.0);
    assert_eq!(t.app().at_bottom, Some(true));
    t.act(|c, _| c.rows.push(("new".into(), 60.0)));
    rest(&mut t);
    assert!((ends_at(&mut t, "new") - SIZE.1).abs() < 1.0);

    scroll_to(&mut t, 1000.0);
    assert_eq!(t.app().at_bottom, Some(false));
    let reading = (0..100)
        .map(|i| format!("m{i}"))
        .find(|key| in_sight(&mut t, key))
        .expect("a row in sight");
    let before = top(&mut t, &reading);
    t.act(|c, _| c.rows.push(("newer".into(), 60.0)));
    rest(&mut t);
    assert_eq!(top(&mut t, &reading), before);

    t.act(|_, ev| ev.scroll_to_bottom("timeline"));
    rest(&mut t);
    assert!((ends_at(&mut t, "newer") - SIZE.1).abs() < 1.0);
}

#[test]
fn a_few_rows_sit_at_the_end_of_a_list_that_sticks_there() {
    let mut app = chat(2);
    app.bottom = true;
    let mut t = open(app);
    let [_, y, _, h] = rect(&mut t, "m1").expect("a row");
    assert!((y + h - SIZE.1).abs() < 1.0, "{y} {h}");
}

#[test]
fn a_row_that_moves_to_the_top_leaves_the_reader_in_place() {
    for revision in [None, Some(0)] {
        let mut app = chat(2400);
        app.revision = revision;
        let mut t = open(app);
        t.act(|_, ev| ev.scroll_to_item("timeline", "m300"));
        rest(&mut t);
        let before = top(&mut t, "m300");
        // A room far below has a new message.
        t.act(|c, _| {
            let room = c.rows.remove(2000);
            c.rows.insert(0, room);
            c.revision = c.revision.map(|r| r + 1);
        });
        rest(&mut t);
        let after = top(&mut t, "m300");
        assert!((after - before).abs() < 1.0, "{before} {after}");
        scroll_to(&mut t, 0.0);
        assert!(top(&mut t, "m2000") < top(&mut t, "m0"));
    }
}

#[test]
fn headers_stay_at_the_top_and_are_passed_over() {
    let mut app = chat(200);
    app.headers = vec![0, 100];
    let mut t = open(app);
    scroll_to(&mut t, 1000.0);
    assert!(top(&mut t, "m0").abs() < 1.0, "{}", top(&mut t, "m0"));
    scroll_to(&mut t, 0.0);
    t.click("m1");
    key(&mut t, Key::Up);
    assert_eq!(focused(&mut t).as_deref(), Some("m1"));
}

#[test]
fn a_row_has_a_menu() {
    let mut t = open(chat(100));
    right_click(&mut t, "m3");
    assert!(t.has("timeline-context-Reply"));
    t.click("timeline-context-Reply");
    assert_eq!(t.app().said, ["m3"]);
    assert!(!t.has("timeline-context-Reply"));
    // It opens where the pointer was.
    right_click(&mut t, "m4");
    let [_, y, _, h] = rect(&mut t, "m4").expect("a row");
    let menu = top(&mut t, "timeline-context-popover");
    assert!((menu - (y + h / 2.0)).abs() < 3.0, "{menu} {y} {h}");
    key(&mut t, Key::Escape);
    assert!(!t.has("timeline-context-Reply"));
}

#[test]
fn the_menu_key_opens_it_too() {
    let mut t = open(chat(100));
    t.click("m5");
    t.runtime().key(KeyEvent {
        key: Key::ContextMenu,
        mods: Mods::NONE,
    });
    rest(&mut t);
    assert!(t.has("timeline-context-Reply"));
}

#[test]
fn ctrl_and_shift_select_several() {
    let mut app = chat(100);
    app.multiple = true;
    let mut t = open(app);
    t.click("m1");
    assert_eq!(t.app().many, ["m1"]);
    click_with(&mut t, "m4", Mods::CMD);
    assert_eq!(t.app().many, ["m1", "m4"]);
    click_with(&mut t, "m6", Mods::SHIFT);
    assert_eq!(t.app().many, ["m4", "m5", "m6"]);
    click_with(&mut t, "m5", Mods::CMD);
    assert_eq!(t.app().many, ["m4", "m6"]);
    t.click("m2");
    assert_eq!(t.app().many, ["m2"]);
}

#[test]
fn an_empty_list_shows_its_placeholder() {
    let mut t = open(chat(0));
    assert!(t.reads("Nothing yet"));
    t.act(|c, _| c.rows.push(("m0".into(), 30.0)));
    rest(&mut t);
    assert!(!t.reads("Nothing yet"));
    assert!(in_sight(&mut t, "m0"));
}

#[test]
fn at_the_top_a_row_that_moves_there_is_seen() {
    for revision in [None, Some(0)] {
        let mut app = chat(2400);
        app.revision = revision;
        let mut t = open(app);
        t.act(|c, _| {
            let room = c.rows.remove(2000);
            c.rows.insert(0, room);
            c.revision = c.revision.map(|r| r + 1);
        });
        rest(&mut t);
        assert!(top(&mut t, "m2000").abs() < 1.0);
    }
}

#[test]
fn a_sidebars_rows_are_inset_on_both_sides() {
    struct Rooms;
    impl App for Rooms {
        fn view(&self, _: &ViewCx) -> Window<Self> {
            let list = ListView::new(
                "rooms",
                3,
                |_: &Rooms, i| format!("r{i}").into(),
                |_, _| Label::new("Reef"),
            );
            Window::new(Page::fill("Rooms", list.navigation_sidebar()))
        }
    }
    let mut t = Tester::new(Rooms, SIZE);
    t.settle();
    let all = t.runtime().elements().into_iter();
    let mut row = all.filter(|e| e.role == "listitem");
    let [x, _, w, _] = row.next().expect("a row").rect;
    assert_eq!((x, w), (6.0, SIZE.0 - 12.0));
}
