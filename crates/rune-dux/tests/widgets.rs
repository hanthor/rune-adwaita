//! What the widgets do, without a window.

use std::rc::Rc;

use rune_dux::rune::edit::Key;
use rune_dux::rune::{El, col, text};
use rune_dux::rune_desktop::testing::Tester;
use rune_dux::rune_desktop::{App, Build};
use rune_dux::*;

#[derive(Default)]
struct Form {
    presses: u32,
    agreed: bool,
    picked: usize,
    name: String,
    zone: String,
    asking: bool,
    place: String,
    entered: u32,
    shown: bool,
}

impl App for Form {
    fn view(&self, b: &mut Build<'_, Self>) -> El {
        let go = Button::new("go", "Go").on_press(|s: &mut Self, _| s.presses += 1);
        let off = Button::new("off", "Off")
            .enabled(false)
            .on_press(|s: &mut Self, _| s.presses += 100);
        let agree = Button::new("agree", "Agree")
            .toggle(self.agreed)
            .on_press(|s: &mut Self, _| s.agreed = !s.agreed);
        let items = (0..3).map(|i| {
            ListItem::new(format!("item-{i}"), format!("Item {i}"))
                .detail("Detail")
                .place(Place::of(i, 3))
                .selected(self.picked == i)
                .enabled(i != 2)
                .on_press(move |s: &mut Self, _| s.picked = i)
                .build(b)
        });
        let items = group("Items", items.collect::<Vec<_>>());
        let name = TextField::new("name", "Name", &self.name)
            .on_change(|s: &mut Self, text, _| s.name = text)
            .build(b);
        let zones: Rc<[String]> = ["Berlin", "London", "Tokyo"].map(String::from).into();
        let zone = ComboBox::new("zone", "Zone", &self.zone, zones)
            .on_change(|s: &mut Self, text, _| s.zone = text)
            .build(b);
        let places = ["one", "two", "three"].map(|id| ListItem::new(id, id).enabled(id != "two"));
        let places = places
            .into_iter()
            .fold(RadioList::new("place", "Place"), RadioList::item)
            .current(Some(&self.place))
            .on_select(|s: &mut Self, id, _| s.place = id)
            .build(b);
        let secret = TextField::new("secret", "Secret", "")
            .labelled()
            .password(self.shown, "Show", |s: &mut Self, _| s.shown = true)
            .on_enter(|s: &mut Self, _| s.entered += 10)
            .build(b);
        if self.asking {
            let close = Button::new("close", "Close")
                .on_press(|s: &mut Self, _| s.asking = false)
                .build(b);
            Overlay::new("ask", "Really?")
                .on_close(|s: &mut Self, _| s.asking = false)
                .build(b, [close.autofocus()]);
        }
        let parts = [go.build(b), off.build(b), agree.build(b), items, name, zone];
        let more = [places, secret];
        page(b)
            .child(col().children(parts).children(more))
            .child(text("end"))
    }
}

fn form() -> Tester<Form> {
    Tester::new(Form::default(), (600.0, 900.0))
}

#[test]
fn buttons_press_unless_disabled() {
    let mut form = form();
    form.click("go");
    form.click("off");
    assert_eq!(form.app().presses, 1);
    form.click("agree");
    assert!(form.app().agreed);
}

#[test]
fn the_focused_button_presses_with_enter_and_space() {
    let mut form = form();
    form.act(|_, ev| ev.focus("go"));
    form.press(Key::Enter);
    form.type_text(" ");
    assert_eq!(form.app().presses, 2);
}

#[test]
fn items_are_picked_unless_disabled() {
    let mut form = form();
    form.click("item-1");
    assert_eq!(form.app().picked, 1);
    form.click("item-2");
    assert_eq!(form.app().picked, 1);
}

#[test]
fn widgets_say_what_they_are() {
    let mut form = form();
    let tree = form.runtime().accessibility_json().to_string();
    for word in [
        "radio-group",
        "radio-button",
        "check-box",
        "Detail",
        "Zone",
        "Name",
    ] {
        assert!(tree.contains(word), "{word}: {tree}");
    }
}

#[test]
fn fields_take_text() {
    let mut form = form();
    form.act(|_, ev| ev.focus("name"));
    form.type_text("ada");
    assert_eq!(form.app().name, "ada");
}

#[test]
fn a_combo_box_takes_text_and_picks_from_what_matches() {
    let mut form = form();
    form.act(|_, ev| ev.focus("zone"));
    form.type_text("on");
    assert_eq!(form.app().zone, "on");
    form.click("zone-list-trigger");
    assert!(form.reads("London") && !form.reads("Tokyo"));
    form.press(Key::Enter);
    assert_eq!(form.app().zone, "London");
    form.click("zone-list-trigger");
    assert!(form.reads("Tokyo"));
    form.press(Key::Down);
    form.press(Key::Enter);
    assert_eq!(form.app().zone, "Tokyo");
}

#[test]
fn an_overlay_takes_the_window_until_escape() {
    let mut form = form();
    form.act(|app, _| app.asking = true);
    form.runtime().click("go");
    form.settle();
    assert_eq!(form.app().presses, 0);
    form.press(Key::Escape);
    assert!(!form.app().asking);
    form.act(|app, _| app.asking = true);
    form.press(Key::Enter);
    assert!(!form.app().asking, "the safe button has the focus");
}

#[test]
fn arrows_pick_in_a_radio_list() {
    let mut form = form();
    form.click("place-one");
    form.press(Key::Down);
    assert_eq!(form.app().place, "three", "what can't be used is skipped");
    form.press(Key::Home);
    assert_eq!(form.app().place, "one");
}

#[test]
fn a_password_can_be_shown_and_entered() {
    let mut form = form();
    form.click("secret-show");
    assert!(form.app().shown);
    form.click("secret");
    form.press(Key::Enter);
    assert_eq!(form.app().entered, 10);
}
