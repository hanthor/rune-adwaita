//! The widgets by mouse and by keyboard, and what assistive technology gets.

use rune_xfce::rune::edit::Key;
use rune_xfce::testing::Tester;
use rune_xfce::*;

#[derive(Default)]
struct Form {
    name: String,
    secret: String,
    shown: bool,
    submitted: usize,
    disk: Option<String>,
    language: String,
    ticked: bool,
    filesystem: String,
    pressed: Vec<&'static str>,
    asking: bool,
    locked: bool,
}

impl App for Form {
    fn view(&self, b: &mut Build<'_, Self>) -> El {
        b.enabled = !self.locked;
        let mut page = rune::col().w_full().gap(6.0);
        page = page
            .child(
                Entry::new("name", "Name", &self.name)
                    .search()
                    .on_change(|app: &mut Self, text, _| app.name = text)
                    .on_enter(|app: &mut Self, _| app.submitted += 1)
                    .build(b),
            )
            .child(
                Entry::new("secret", "Passphrase", &self.secret)
                    .password(self.shown, "Show", |app: &mut Self, _| {
                        app.shown = !app.shown
                    })
                    .on_change(|app: &mut Self, text, _| app.secret = text)
                    .build(b),
            )
            .child(
                RadioGroup::new("disk", "Disk", ["a", "b", "c"].map(|d| Radio::new(d, d)))
                    .current(self.disk.as_deref())
                    .on_select(|app: &mut Self, id, _| app.disk = Some(id))
                    .build(b),
            )
            .child(
                rune::col().w_full().h(100.0).child(
                    ListBox::new(
                        "language",
                        "Language",
                        (0..40).map(|n| (format!("l{n}"), format!("Language {n}"))),
                    )
                    .current(&self.language)
                    .on_select(|app: &mut Self, id, _| app.language = id)
                    .build(b),
                ),
            )
            .child(
                CheckButton::new("tick", "Accept", self.ticked)
                    .on_toggle(|app: &mut Self, on, _| app.ticked = on)
                    .build(b),
            )
            .child(
                ComboBox::new(
                    "filesystem",
                    "Filesystem",
                    ["btrfs", "xfs"].map(|f| (f.into(), f.into())),
                )
                .current(&self.filesystem)
                .on_select(|app: &mut Self, id, _| app.filesystem = id)
                .build(b),
            )
            .child(Expander::new("more", "Advanced").build(b, |b| label(b, "Folded away")))
            .child(
                Button::new("go", "Next")
                    .on_press(|app: &mut Self, _| app.pressed.push("go"))
                    .build(b),
            )
            .child(
                Button::new("no", "Never")
                    .enabled(false)
                    .on_press(|app: &mut Self, _| app.pressed.push("no"))
                    .build(b),
            )
            .child(ProgressBar::new("Progress", 0.5).build(b))
            .child(error(b, "Wrong"));
        if self.asking {
            let keep = Button::new("keep", "Keep")
                .autofocus()
                .on_press(|app: &mut Self, _| app.pressed.push("keep"))
                .build(b);
            Dialog::new("Really?", 300.0)
                .urgent()
                .on_close(|app: &mut Self, _| app.asking = false)
                .build(b, keep);
        }
        window(b, page)
    }
}

fn form(app: Form) -> Tester<Form> {
    Tester::new(app, (400.0, 600.0))
}

#[test]
fn text_is_typed_cleared_and_sent() {
    let mut t = form(Form::default());
    t.click("name");
    t.type_text("jo");
    assert_eq!(t.app().name, "jo");
    t.press(Key::Enter);
    assert_eq!(t.app().submitted, 1);
    t.click("name-clear");
    assert_eq!(t.app().name, "");
}

#[test]
fn a_password_can_be_shown_and_is_read_to_nobody() {
    let mut t = form(Form::default());
    t.click("secret");
    t.type_text("horse");
    assert_eq!(t.app().secret, "horse");
    assert!(!t.reads("horse"));
    t.click("secret-show");
    assert!(t.app().shown);
}

#[test]
fn arrows_go_through_the_choices_and_around() {
    let mut t = form(Form::default());
    t.click("disk-b");
    assert_eq!(t.app().disk.as_deref(), Some("b"));
    t.press(Key::Down);
    t.press(Key::Down);
    assert_eq!(t.app().disk.as_deref(), Some("a"));
    t.press(Key::Up);
    assert_eq!(t.app().disk.as_deref(), Some("c"));
}

#[test]
fn a_list_is_used_with_the_keyboard() {
    let mut t = form(Form::default());
    t.click("language-l1");
    assert_eq!(t.app().language, "l1");
    t.press(Key::Down);
    assert_eq!(t.app().language, "l2");
    t.press(Key::End);
    t.press(Key::Down);
    assert_eq!(t.app().language, "l39");
    t.press(Key::Home);
    assert_eq!(t.app().language, "l0");
}

#[test]
fn a_menu_opens_and_gives_what_is_picked() {
    let mut t = form(Form {
        filesystem: "btrfs".into(),
        ..Form::default()
    });
    t.click("filesystem-trigger");
    t.click("filesystem-option-xfs");
    assert_eq!(t.app().filesystem, "xfs");
    assert!(!t.has("filesystem-option-xfs"));
}

#[test]
fn buttons_boxes_and_expanders_do_what_they_say() {
    let mut t = form(Form::default());
    t.click("tick");
    assert!(t.app().ticked);
    assert!(!t.reads("Folded away"));
    t.click("more");
    assert!(t.reads("Folded away"));
    t.click("go");
    t.press(Key::Enter);
    t.click("no");
    assert_eq!(t.app().pressed, ["go", "go"]);
}

#[test]
fn nothing_works_where_it_is_not_enabled() {
    let mut t = form(Form {
        locked: true,
        ..Form::default()
    });
    for key in ["go", "tick", "disk-a", "name"] {
        t.click(key);
    }
    t.type_text("x");
    let app = t.app();
    assert!(app.pressed.is_empty() && !app.ticked && app.disk.is_none() && app.name.is_empty());
}

#[test]
fn a_question_takes_the_keyboard_and_escape_leaves_it() {
    let mut t = form(Form::default());
    t.act(|app, _| app.asking = true);
    assert!(t.reads("Really?"));
    t.press(Key::Enter);
    assert_eq!(t.app().pressed, ["keep"]);
    t.press(Key::Escape);
    assert!(!t.app().asking);
}

#[test]
fn roles_and_states_are_read() {
    let mut t = form(Form {
        disk: Some("a".into()),
        ..Form::default()
    });
    let tree = t.runtime().accessibility_json().to_string();
    for role in [
        "radio-button",
        "check-box",
        "search-input",
        "list-box",
        "progress-indicator",
        "alert",
        "button",
    ] {
        assert!(tree.to_lowercase().contains(role), "no {role} in {tree}");
    }
    assert!(t.reads("50%"));
}

struct Disks(String);

impl App for Disks {
    fn view(&self, b: &mut Build<'_, Self>) -> El {
        let rows = ["sda", "sdb", "sdc", "sdd"].map(|disk| {
            ListRow::new(disk, disk)
                .prefix(rune_xfce::icon::any(
                    "drive-harddisk",
                    32.0,
                    Style::of(b).fg,
                ))
                .detail("1 TB")
                .badge(if disk == "sdc" { "Too small" } else { "" })
                .enabled(disk != "sdc")
        });
        let list = ListBox::new("disk", "Disk", rows)
            .current(&self.0)
            .fits()
            .on_select(|app: &mut Self, id, _| app.0 = id)
            .build(b);
        window(b, list)
    }
}

#[test]
fn a_row_that_can_not_be_picked_is_passed_over() {
    let mut t = Tester::new(Disks(String::new()), (300.0, 300.0));
    t.click("disk-sdc");
    assert_eq!(t.app().0, "");
    t.click("disk-sdb");
    t.press(Key::Down);
    assert_eq!(t.app().0, "sdd");
    t.press(Key::Up);
    assert_eq!(t.app().0, "sdb");
    assert!(t.reads("sdc, 1 TB, Too small"));
}
