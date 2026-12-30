//! Every widget in one window: `cargo run -p rune-pantheon --example pantheon-gallery`.

use rune_pantheon::rune::{El, col, row};
use rune_pantheon::{
    App, Build, Button, ButtonStyle, CheckButton, DropDown, Entry, Expander, HeaderLabel, Label,
    ListBox, ListRow, LogView, MessageDialog, Placeholder, ProgressBar, RadioButton, SystemLook,
    window,
};

#[derive(Default)]
struct Gallery {
    name: String,
    password: String,
    shown: bool,
    row: String,
    size: usize,
    asking: bool,
    dark: bool,
}

impl App for Gallery {
    fn look(&self, system: SystemLook) -> SystemLook {
        SystemLook {
            dark: system.dark || self.dark,
            ..system
        }
    }

    fn view(&self, b: &mut Build<'_, Self>) -> El {
        let press = |key: &str, style| Button::new(key, "Button").style(style).build(b);
        let buttons = row()
            .gap(6.0)
            .items_center()
            .child(press("regular", ButtonStyle::Regular))
            .child(press("suggested", ButtonStyle::Suggested))
            .child(
                Button::new("ask", "Ask…")
                    .style(ButtonStyle::Destructive)
                    .on_press(|g: &mut Self, _| g.asking = true)
                    .build(b),
            )
            .child(Button::new("off", "Disabled").enabled(false).build(b))
            .child(Button::icon("next", "go-next-symbolic", "Next").build(b));
        let name = Entry::new("name", "Name", self.name.clone())
            .placeholder("Search")
            .search()
            .on_change(|g: &mut Self, text, _| g.name = text);
        let password = Entry::new("password", "Password", self.password.clone())
            .secret(!self.shown)
            .on_change(|g: &mut Self, text, _| g.password = text)
            .end_icon("show", "eye-not-looking-symbolic", "Show", |g, _| {
                g.shown = !g.shown
            });
        let sizes = ["Small", "Medium"].into_iter().enumerate();
        let sizes = sizes.map(|(i, size)| {
            RadioButton::new(format!("size-{i}"), size, self.size == i)
                .on_select(move |g: &mut Self, _| g.size = i)
                .build(b)
        });
        let sizes = RadioButton::<Self>::group("size", "Size")
            .gap(6.0)
            .children(sizes);
        let sure = CheckButton::new("sure", "Dark style", self.dark)
            .on_toggle(|g: &mut Self, on, _| g.dark = on);
        let choices = [("btrfs", "btrfs"), ("xfs", "xfs")].map(|(i, l)| (i.into(), l.into()));
        let pick = DropDown::new("pick", "Filesystem", choices).current("xfs");
        let disk = |id: &str, name: &str| ListRow::new(id, name).icon("drive-harddisk");
        let rows = [
            disk("sda", "Fast disk").detail("1 TB, NVMe"),
            disk("sdb", "Slow disk")
                .detail("4 TB, SATA")
                .badge("In use"),
            disk("sdc", "Old disk").detail("8 GB").enabled(false),
        ];
        let list = ListBox::new("rows", "Disks", rows)
            .current(&self.row)
            .fits()
            .on_select(|g: &mut Self, row, _| g.row = row);
        let more = Label::new("What was hidden.").dim().build(b);
        let left = col()
            .grow(1.0)
            .flex_basis(0.0)
            .min_w(0.0)
            .gap(12.0)
            .child(HeaderLabel::title("Controls").build(b))
            .child(buttons)
            .child(name.build(b))
            .child(password.build(b))
            .child(sizes)
            .child(sure.build(b))
            .child(pick.build(b))
            .child(Expander::new("more", "More", more).build(b));
        let warning = "Everything on the disk will be erased.";
        let right = col()
            .grow(1.0)
            .flex_basis(0.0)
            .min_w(0.0)
            .h_full()
            .gap(12.0)
            .child(HeaderLabel::new("Texts").build(b))
            .child(Label::new(warning).status_icon("dialog-warning").build(b))
            .child(
                Placeholder::new("Finished")
                    .description("Restart to use it.")
                    .icon("process-completed")
                    .build(b),
            )
            .child(
                ProgressBar::new("bar", "Installing", 0.36)
                    .text("36 %")
                    .build(b),
            )
            .child(LogView::new("log", "Log", "one\ntwo\nthree").build(b))
            .child(rune_pantheon::Style::new(b.look).card(list.build(b)));
        if self.asking {
            let close = |g: &mut Self, _: &mut rune_pantheon::Event<'_>| g.asking = false;
            MessageDialog::new("sure", "dialog-warning", "Erase the disk?", warning)
                .button(Button::new("no", "Cancel").first().on_press(close))
                .button(
                    Button::new("yes", "Erase")
                        .style(ButtonStyle::Destructive)
                        .on_press(close),
                )
                .on_close(close)
                .show(b);
        }
        let page = row().w_full().h_full().px(12.0).py(12.0).gap(24.0);
        window(b, "Gallery", page.child(left).child(right))
    }
}

fn main() {
    let gallery = Gallery {
        dark: std::env::args().any(|a| a == "--dark"),
        ..Gallery::default()
    };
    rune_pantheon::application("io.example.PantheonGallery", "Gallery")
        .size(760.0, 560.0)
        .run(|_| gallery);
}
