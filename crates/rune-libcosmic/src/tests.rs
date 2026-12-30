use rune::edit::Key;
use rune_desktop::testing::Tester;

use crate::prelude::*;

#[derive(Default)]
struct Form {
    name: String,
    secret: String,
    agreed: bool,
    choice: usize,
    asking: bool,
    done: u32,
    card: bool,
}

impl App for Form {
    fn view(&self, b: &mut Build<'_, Self>) -> El {
        let header = header_bar(b, vec![], vec![]);
        if self.asking {
            let dismiss = |app: &mut Self, _: &mut Event<'_>| app.asking = false;
            let leave = Button::destructive("leave", "Leave").on_press(dismiss);
            let page = question(b, "Leave?", el(), vec![leave.build(b)], dismiss);
            return window(b, header, page);
        }
        if self.card {
            let dismiss = |app: &mut Self, _: &mut Event<'_>| app.card = false;
            let stay = Button::standard("stay", "Stay").on_press(dismiss);
            let erase = Button::destructive("erase", "Erase").icon("user-trash-symbolic");
            let erase = erase.on_press(|app: &mut Self, _| app.done += 1);
            Dialog::new("Erase?", "It is gone then.")
                .urgent()
                .icon(el().size(40.0, 40.0))
                .answers([stay.autofocus().build(b), erase.build(b)])
                .on_close(dismiss)
                .build(b);
        }
        let rows = (0..20).map(|i| {
            let row = PickRow::new(format!("row-{i}"), format!("Row {i}"), self.choice == i, {
                move |app: &mut Self, _: &mut Event<'_>| app.choice = i
            });
            let row = row.detail("More about it");
            match i {
                1 => row
                    .prefix(icon(b, "user-trash-symbolic", 24.0))
                    .badge("Full")
                    .enabled(false),
                _ => row,
            }
        });
        let list = pick_list(b, "Rows", rows.collect());
        let page = col().w_full().h_full().children([
            TextField::new("name", "Name", &self.name)
                .search()
                .invalid(self.name == "x")
                .on_input(|app: &mut Self, text, _| app.name = text)
                .on_enter(|app: &mut Self, _| app.done += 1)
                .build(b),
            TextField::new("secret", "Secret", &self.secret)
                .secret(true)
                .on_input(|app: &mut Self, text, _| app.secret = text)
                .build(b),
            checkbox(
                b,
                "agree",
                "I agree",
                self.agreed,
                |app: &mut Self, on, _| app.agreed = on,
            ),
            scrollable(b, "rows", list),
            progress(b, "bar", "Installing", Some(0.5)),
            Button::suggested("done", "Done")
                .on_press(|app: &mut Self, _| app.done += 1)
                .live(self.agreed)
                .build(b),
            Button::text("ask", "Ask")
                .on_press(|app: &mut Self, _| app.asking = true)
                .build(b),
        ]);
        window(b, header, page)
    }
}

fn form() -> Tester<Form> {
    Tester::new(Form::default(), (600.0, 400.0))
}

#[test]
fn a_dead_button_does_nothing() {
    let mut t = form();
    t.click("done");
    assert_eq!(t.app().done, 0);
    t.click("agree");
    assert!(t.app().agreed);
    t.click("done");
    assert_eq!(t.app().done, 1);
}

#[test]
fn what_is_typed_reaches_the_app_and_a_secret_is_not_read() {
    let mut t = form();
    t.click("name");
    t.type_text("alex");
    t.press(Key::Tab);
    t.type_text("hunter2");
    assert_eq!(t.app().name, "alex");
    assert_eq!(t.app().secret, "hunter2");
    assert!(t.reads("alex"));
    assert!(!t.reads("hunter2"));
}

#[test]
fn the_keyboard_chooses_a_row() {
    let mut t = form();
    t.act(|_, ev| ev.focus("row-0"));
    // The second can't be chosen.
    t.press(Key::Down);
    t.press(Key::Enter);
    assert_eq!(t.app().choice, 2);
    t.click("row-1");
    assert_eq!(t.app().choice, 2);
    assert!(t.reads("Full"));
    // The last one is out of view until it is scrolled to.
    t.act(|_, ev| ev.focus("row-19"));
    t.press(Key::Enter);
    assert_eq!(t.app().choice, 19);
}

#[test]
fn a_screen_reader_hears_what_things_are() {
    let mut t = form();
    let tree = t.runtime().accessibility_json().to_string().to_lowercase();
    for role in [
        "list-box",
        "list-box-option",
        "check-box",
        "progress",
        "button",
    ] {
        assert!(tree.contains(role), "no {role} in {tree}");
    }
    assert!(t.reads("Row 3") && t.reads("More about it") && t.reads("Installing"));
}

#[test]
fn escape_answers_a_question_with_no() {
    let mut t = form();
    t.click("ask");
    assert!(t.app().asking && t.reads("Leave?"));
    t.press(Key::Escape);
    assert!(!t.app().asking);
}

#[test]
fn a_dialog_has_the_focus_on_its_first_answer() {
    let mut t = form();
    t.act(|app, _| app.card = true);
    assert!(t.reads("Erase?") && t.reads("It is gone then."));
    t.press(Key::Enter);
    assert_eq!((t.app().card, t.app().done), (false, 0));
    t.act(|app, _| app.card = true);
    t.press(Key::Escape);
    assert!(!t.app().card);
    t.act(|app, _| app.card = true);
    t.click("erase");
    assert_eq!(t.app().done, 1);
}

#[test]
fn enter_in_a_field_goes_on() {
    let mut t = form();
    t.click("name");
    t.type_text("x");
    t.press(Key::Enter);
    assert_eq!(t.app().done, 1);
}
