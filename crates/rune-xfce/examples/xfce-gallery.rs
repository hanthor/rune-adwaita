//! Every widget. `--dark` draws the dark style.

use rune_xfce::*;

struct Gallery {
    dark: bool,
    query: String,
    language: String,
    secret: String,
    shown: bool,
    choice: String,
    ticked: bool,
    filesystem: String,
    asking: bool,
}

impl App for Gallery {
    fn look(&self, system: SystemLook) -> SystemLook {
        SystemLook {
            dark: self.dark || system.dark,
            ..system
        }
    }

    fn view(&self, b: &mut Build<'_, Self>) -> El {
        let col = || rune::col().w_full();
        let languages = [
            "Deutsch",
            "English",
            "Español",
            "Français",
            "Italiano",
            "Polski",
        ];
        let languages = languages.map(|l| (l.to_owned(), l.to_owned()));
        let search = Entry::new("search", "Search", &self.query)
            .search()
            .placeholder("Search languages")
            .on_change(|app: &mut Self, text, _| app.query = text)
            .build(b);
        let list = ListBox::new("language", "Language", languages)
            .current(&self.language)
            .on_select(|app: &mut Self, id, _| app.language = id)
            .build(b);
        let radios = RadioGroup::new(
            "choice",
            "Disk",
            [
                Radio::new("a", "Use the entire disk").below(small(b, "Everything goes.").ml(26.0)),
                Radio::new("b", "Install to free space"),
            ],
        )
        .current(Some(&self.choice))
        .on_select(|app: &mut Self, id, _| app.choice = id)
        .build(b);
        let secret = Entry::new("secret", "Passphrase", &self.secret)
            .password(self.shown, "Show", |app: &mut Self, _| {
                app.shown = !app.shown
            })
            .on_change(|app: &mut Self, text, _| app.secret = text)
            .build(b);
        let off = Entry::new("off", "Hostname", "xfce")
            .enabled(false)
            .build(b);
        let fields = grid(
            12.0,
            6.0,
            vec![
                (label(b, "Passphrase").my(8.5), secret),
                (label(b, "Hostname").my(8.5), off),
            ],
        );
        let more = Expander::new("more", "Advanced").build(b, |b| {
            ComboBox::new(
                "filesystem",
                "Filesystem",
                ["btrfs", "ext4", "xfs"].map(|f| (f.into(), f.into())),
            )
            .current(&self.filesystem)
            .on_select(|app: &mut Self, id, _| app.filesystem = id)
            .build(b)
            .mx(6.0)
            .my(6.0)
        });
        let check = CheckButton::new("tick", "Allow apps to see where I am", self.ticked)
            .on_toggle(|app: &mut Self, on, _| app.ticked = on)
            .build(b);
        let buttons = actions([
            Button::new("plain", "Back").build(b),
            Button::new("icon", "Next slide")
                .icon("go-next-symbolic")
                .build(b),
            Button::new("disabled", "Next").enabled(false).build(b),
            Button::new("next", "Next").suggested().build(b),
            Button::new("erase", "Erase")
                .destructive()
                .on_press(|app: &mut Self, _| app.asking = true)
                .build(b),
        ]);
        let log = LogView::new("log", "Log", "[1/8] Partitioning disk\n[2/8] Formatting")
            .mono()
            .follow()
            .build(b);
        let left = col()
            .gap(12.0)
            .child(title(b, "Language"))
            .child(search)
            .child(col().h(150.0).child(list))
            .child(ProgressBar::new("Progress", 0.36).build(b))
            .child(dim(b, "Do not power off the computer."))
            .child(col().h(80.0).child(log))
            .child(LinkButton::new("Store", "https://example.com").build(b));
        let right = col()
            .gap(12.0)
            .child(warning(b, "Everything on this disk will be erased."))
            .child(radios)
            .child(frame(
                b,
                "Your account",
                col().px(12.0).py(12.0).child(fields),
            ))
            .child(error(b, "The passwords do not match."))
            .child(check)
            .child(more)
            .child(mono(b, "mkta-rdcw-nnhu"));
        if self.asking {
            let content = col()
                .gap(8.0)
                .child(label(
                    b,
                    "The installation stops and the disk is left incomplete.",
                ))
                .child(actions([
                    Button::new("keep", "Continue installing")
                        .autofocus()
                        .on_press(|app: &mut Self, _| app.asking = false)
                        .build(b),
                    Button::new("stop", "Cancel installation")
                        .destructive()
                        .build(b),
                ]));
            Dialog::new("Cancel the installation?", 400.0)
                .urgent()
                .on_close(|app: &mut Self, _| app.asking = false)
                .build(b, content);
        }
        let columns = rune::row().w_full().gap(24.0).grow(1.0);
        let columns = columns.child(left.w(360.0)).child(right.w(0.0).grow(1.0));
        window(
            b,
            col()
                .px(18.0)
                .py(18.0)
                .gap(12.0)
                .h_full()
                .child(columns)
                .child(buttons),
        )
    }
}

fn main() {
    let dark = std::env::args().any(|arg| arg == "--dark");
    let asking = std::env::args().any(|arg| arg == "--dialog");
    Application::new("org.example.XfceGallery", "Xfce gallery").run(move |_| Gallery {
        dark,
        asking,
        query: String::new(),
        language: "English".into(),
        secret: "correct horse".into(),
        shown: dark,
        choice: "a".into(),
        ticked: true,
        filesystem: "btrfs".into(),
    });
}
