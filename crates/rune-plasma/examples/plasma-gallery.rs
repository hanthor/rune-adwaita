//! Every widget of the toolkit. `--snap out.png --settle --size 900x900` draws a picture; add
//! `--scene dark` or `--scene dialog`.

use rune_plasma::rune::{El, ScrollSpec, col, row};
use rune_plasma::{
    App, Application, Build, Button, ComboBox, Dialog, Event, FormCard, InlineMessage, MessageKind,
    PickerList, RadioRow, Scene, Style, SystemLook, TextField, busy_indicator, check_row,
    combo_row, heading, label, mnemonic, page_header, progress_bar, radio_group, search_field,
    switch_row, text_row, wide_row, window,
};

#[derive(Default)]
struct Gallery {
    dark: bool,
    dialog: bool,
    check: bool,
    shown: bool,
    radio: String,
    combo: String,
    name: String,
    search: String,
    fruit: String,
}

const SCENES: &[Scene<Gallery>] = &[
    ("dark", |s| s.app.dark = true),
    ("dialog", |s| s.app.dialog = true),
];

const FRUITS: [&str; 12] = [
    "Apple",
    "Banana",
    "Cherry",
    "Date",
    "Elderberry",
    "Fig",
    "Grape",
    "Hazelnut",
    "Jujube",
    "Kiwi",
    "Lemon",
    "Mango",
];

impl App for Gallery {
    fn look(&self, system: SystemLook) -> SystemLook {
        SystemLook {
            dark: self.dark,
            ..system
        }
    }

    fn key(&mut self, key: &rune_plasma::rune::edit::KeyEvent, ev: &mut Event<'_>) -> bool {
        mnemonic(self, key, ev)
    }

    fn view(&self, b: &mut Build<'_, Self>) -> El {
        let root = window(b);
        let s = Style::of(&b.look);
        let buttons = row()
            .gap(8.0)
            .child(
                Button::new("open", "&Open Dialog")
                    .icon("dialog-information")
                    .on_press(|app: &mut Self, _| app.dialog = true)
                    .build(b),
            )
            .child(Button::new("next", "&Next").icon_after("go-next").build(b))
            .child(
                Button::new("off", "Disabled")
                    .icon("go-next")
                    .enabled(false)
                    .build(b),
            )
            .child(
                Button::new("erase", "&Erase")
                    .icon("edit-delete")
                    .text_color(s.negative)
                    .build(b),
            )
            .child(busy_indicator(b, "Working", 22.0));
        let choices =
            ["One", "Two"].map(|t| RadioRow::new(t, t).description(format!("Number {t}.")));
        let radios = radio_group(
            b,
            "radio",
            "Number",
            choices,
            &self.radio,
            |a: &mut Self, v, _| a.radio = v,
        );
        let combos = ["xfs", "btrfs"].map(|t| (t.to_string(), t.to_string()));
        let combo = ComboBox::new("combo", "Filesystem", combos, self.combo.clone())
            .on_choose(|a: &mut Self, v, _| a.combo = v);
        let combo = combo_row(b, "Filesystem", combo, 400.0);
        let name = TextField::new("name", "Name", self.name.clone())
            .secret(self.shown, "Show the text", |a: &mut Self, _| {
                a.shown = !a.shown
            })
            .on_change(|a: &mut Self, v, _| a.name = v)
            .build(b);
        let card = FormCard::new(400.0)
            .row(radios)
            .row(combo)
            .row(wide_row(b, "Name", name))
            .row(check_row(
                b,
                "check",
                ("Check", ""),
                self.check,
                |a: &mut Self, v, _| a.check = v,
            ))
            .row(switch_row(
                b,
                "switch",
                ("Switch", "The same."),
                self.check,
                |a: &mut Self, v, _| a.check = v,
            ))
            .row(text_row(b, "Title", "What it is"))
            .build(b);
        let found: Vec<_> = FRUITS
            .iter()
            .filter(|f| f.to_lowercase().contains(&self.search.to_lowercase()))
            .map(|f| (f.to_string(), f.to_string()))
            .collect();
        let list = PickerList::new("fruits", "Fruits", found, self.fruit.clone())
            .empty("No fruit matches.")
            .on_choose(|a: &mut Self, v, _| a.fruit = v)
            .build(b);
        let search = search_field("search", "Search fruits", self.search.clone())
            .on_change(|a: &mut Self, v, _| a.search = v)
            .build(b);
        let mut left = col().w(400.0).gap(8.0).child(heading(b, 2, "Messages"));
        for kind in [
            MessageKind::Information,
            MessageKind::Positive,
            MessageKind::Warning,
            MessageKind::Error,
        ] {
            left = left.child(InlineMessage::new(kind, format!("{kind:?}")).build(b));
        }
        let left = left
            .child(progress_bar(b, "Progress", 0.4))
            .child(search)
            .child(col().w_full().h(240.0).child(list));
        if self.dialog {
            Dialog::new("dialog", "Stop?")
                .text("Nothing is lost.")
                .button(Button::new("stop", "&Stop").on_press(|a: &mut Self, _| a.dialog = false))
                .on_close(|a: &mut Self, _| a.dialog = false)
                .build(b);
        }
        let right = col()
            .w(400.0)
            .gap(8.0)
            .child(label(b, "A card"))
            .child(card);
        let columns = row().gap(18.0).child(left).child(right);
        root.child(page_header(b, "Step 1 of 1", Some("Gallery")))
            .child(
                col()
                    .grow(1.0)
                    .min_h(0.0)
                    .scroll(ScrollSpec::default())
                    .padding(18.0)
                    .gap(18.0)
                    .child(buttons)
                    .child(columns),
            )
    }
}

fn main() {
    let start = Gallery {
        radio: "One".into(),
        combo: "xfs".into(),
        fruit: "Cherry".into(),
        ..Default::default()
    };
    Application::new("org.example.PlasmaGallery", "Gallery")
        .families(rune_plasma::FONTS.0, rune_plasma::FONTS.1)
        .size(900.0, 760.0)
        .scenes(SCENES)
        .run(|_| start);
}
