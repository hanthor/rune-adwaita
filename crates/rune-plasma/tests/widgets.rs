//! What the widgets do for the mouse, the keyboard and a screen reader.

use rune_plasma::rune::edit::{Key, KeyEvent};
use rune_plasma::rune::{El, Mods, col};
use rune_plasma::testing::Tester;
use rune_plasma::*;

#[derive(Default)]
struct Page {
    log: Vec<String>,
    disk: String,
    fs: String,
    name: String,
    shown: bool,
    agreed: bool,
    zone: String,
    dialog: bool,
}

impl App for Page {
    fn key(&mut self, key: &KeyEvent, ev: &mut Event<'_>) -> bool {
        mnemonic(self, key, ev)
    }

    fn view(&self, b: &mut Build<'_, Self>) -> El {
        let root = window(b);
        let next =
            Button::new("next", "&Next").on_press(|p: &mut Self, _| p.log.push("next".into()));
        let off = Button::new("off", "&Off")
            .enabled(false)
            .on_press(|p: &mut Self, _| p.log.push("off".into()));
        let disks = ["sda", "sdb", "sdc", "sdd"].map(|d| {
            RadioRow::new(d, d.to_uppercase())
                .description("Disk")
                .enabled(d != "sdd")
        });
        let disks = radio_group(
            b,
            "disk",
            "Disk",
            disks,
            &self.disk,
            |p: &mut Self, v, _| p.disk = v,
        );
        let kinds = ["xfs", "btrfs"].map(|f| (f.to_string(), f.to_string()));
        let combo = ComboBox::new("fs", "Filesystem", kinds, self.fs.clone())
            .on_choose(|p: &mut Self, v, _| p.fs = v)
            .build(b, 200.0);
        let name = TextField::new("name", "Name", self.name.clone())
            .secret(self.shown, "Show", |p: &mut Self, _| p.shown = !p.shown)
            .on_change(|p: &mut Self, v, _| p.name = v)
            .build(b);
        let agree = check_row(
            b,
            "agree",
            ("Agree", "To all."),
            self.agreed,
            |p: &mut Self, v, _| p.agreed = v,
        );
        let card = FormCard::new(400.0).row(disks).row(agree).build(b);
        let zones: Vec<_> = (0..500)
            .map(|i| (format!("z{i}"), format!("Zone {i}")))
            .collect();
        let list = PickerList::new("zones", "Zones", zones, self.zone.clone())
            .on_choose(|p: &mut Self, v, _| p.zone = v)
            .build(b);
        if self.dialog {
            Dialog::new("ask", "Stop?")
                .text("Really?")
                .button(Button::new("yes", "&Yes").on_press(|p: &mut Self, _| {
                    p.dialog = false;
                    p.log.push("yes".into());
                }))
                .on_close(|p: &mut Self, _| p.dialog = false)
                .build(b);
        }
        root.child(next.build(b))
            .child(off.build(b))
            .child(card)
            .child(combo)
            .child(name)
            .child(col().w_full().h(200.0).child(list))
    }
}

fn tester(page: Page) -> Tester<Page> {
    Tester::new(page, (500.0, 700.0))
}

fn alt(t: &mut Tester<Page>, c: &str) {
    let mods = Mods {
        alt: true,
        ..Default::default()
    };
    let key = KeyEvent {
        key: Key::Text(c.into()),
        mods,
    };
    // Without a window nothing hands the app the keys that no widget took.
    t.act(|page, ev| {
        page.key(&key, ev);
    });
}

#[test]
fn a_button_is_pressed_by_mouse_keys_and_letter() {
    let mut t = tester(Page::default());
    t.click("next");
    t.press(Key::Enter);
    alt(&mut t, "n");
    assert_eq!(t.app().log, ["next"; 3]);
    alt(&mut t, "o");
    t.runtime().click("off");
    assert_eq!(t.app().log.len(), 3, "a disabled button does nothing");
}

#[test]
fn arrows_choose_a_radio_button() {
    let mut t = tester(Page {
        disk: "sda".into(),
        ..Default::default()
    });
    t.click("disk-sdb");
    assert_eq!(t.app().disk, "sdb");
    t.press(Key::Down);
    assert_eq!(t.app().disk, "sdc");
    t.runtime().click("disk-sdd");
    t.press(Key::Down);
    assert_ne!(t.app().disk, "sdd", "it can't be chosen");
}

#[test]
fn rows_say_what_they_are() {
    let mut t = tester(Page {
        disk: "sda".into(),
        ..Default::default()
    });
    let tree = t.runtime().accessibility_json().to_string();
    for word in [
        "radio-group",
        "\"SDA\"",
        "check-box",
        "\"Agree\"",
        "To all.",
        "\"Filesystem\"",
        "\"Zones\"",
    ] {
        assert!(
            tree.to_lowercase().contains(&word.to_lowercase()),
            "no {word}"
        );
    }
}

#[test]
fn a_check_row_toggles() {
    let mut t = tester(Page::default());
    t.click("agree");
    assert!(t.app().agreed);
    t.press(Key::Text(" ".into()));
    assert!(!t.app().agreed);
}

#[test]
fn a_combo_box_opens_and_closes() {
    let mut t = tester(Page {
        fs: "xfs".into(),
        ..Default::default()
    });
    t.click("fs-trigger");
    assert!(t.has("fs-option-btrfs"));
    t.press(Key::Escape);
    assert!(!t.has("fs-option-btrfs"));
    t.click("fs-trigger");
    t.click("fs-option-btrfs");
    assert_eq!(t.app().fs, "btrfs");
    assert!(!t.has("fs-option-xfs"));
}

#[test]
fn a_secret_is_not_read_out() {
    let mut t = tester(Page::default());
    t.click("name");
    t.type_text("hunter2");
    assert_eq!(t.app().name, "hunter2");
    assert!(!t.reads("hunter2"));
    t.click("name-reveal");
    assert!(t.app().shown);
}

#[test]
fn a_long_list_is_walked_with_the_keys() {
    let mut t = tester(Page {
        zone: "z1".into(),
        ..Default::default()
    });
    assert!(!t.has("zones-z400"), "only rows on screen are built");
    t.click("zones-z2");
    assert_eq!(t.app().zone, "z2");
    t.runtime().update(|_, tx| tx.focus("zones", true));
    t.settle();
    t.press(Key::Down);
    assert_eq!(t.app().zone, "z3");
    t.press(Key::End);
    assert_eq!(t.app().zone, "z499");
    assert!(t.has("zones-z499"));
    t.act(|_, ev| center_row(ev, "zones", "z250"));
    assert!(t.has("zones-z250"));
}

#[test]
fn a_dialog_takes_the_keys_and_closes() {
    let mut t = tester(Page {
        dialog: true,
        ..Default::default()
    });
    alt(&mut t, "y");
    assert_eq!(t.app().log, ["yes"]);
    t.act(|p, _| p.dialog = true);
    t.press(Key::Escape);
    assert!(!t.app().dialog);
}
