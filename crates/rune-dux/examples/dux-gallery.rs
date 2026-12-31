//! Every widget. `--snap out.png --settle` draws it without a window; `--light` picks the
//! light style.

use std::rc::Rc;

use rune_dux::rune::{El, col, row, text};
use rune_dux::rune_desktop::{App, Application, Build, SystemLook};
use rune_dux::*;

struct Gallery {
    light: bool,
    picked: usize,
    name: String,
    secret: String,
    zone: String,
    zones: Rc<[String]>,
    agreed: bool,
    asking: bool,
}

impl App for Gallery {
    fn look(&self, system: SystemLook) -> SystemLook {
        SystemLook {
            dark: !self.light,
            ..system
        }
    }

    fn view(&self, b: &mut Build<'_, Self>) -> El {
        let t = Theme::new(b.look);
        let title = text("Gallery").font(t.title()).role("heading");
        let dots = step_dots(b, 2, 5);
        let bar = row().w_full().justify_between().items_center();
        let bar = bar.child(title).child(dots);

        let buttons = [
            Button::new("open", "Ask").on_press(|s: &mut Self, _| s.asking = true),
            Button::new("tonal", "Tonal").tonal(),
            Button::new("destroy", "Destroy").kind(ButtonKind::Destructive),
            Button::new("off", "Off").enabled(false),
            Button::new("agree", "I agree")
                .toggle(self.agreed)
                .on_press(|s: &mut Self, _| s.agreed = !s.agreed),
        ];
        let buttons = row().gap(SPACE_M).children(buttons.map(|x| x.build(b)));

        let names = ["First", "Second", "Third"];
        let items = names.iter().enumerate().map(|(i, name)| {
            ListItem::new(format!("item-{i}"), *name)
                .detail("What it does")
                .place(Place::of(i, names.len()))
                .selected(self.picked == i)
                .on_press(move |s: &mut Self, _| s.picked = i)
                .build(b)
        });
        let items = group("Items", items.collect::<Vec<_>>());

        let name = TextField::new("name", "Name", &self.name)
            .placeholder("Your name")
            .on_change(|s: &mut Self, text, _| s.name = text)
            .build(b);
        let secret = TextField::new("secret", "Password", &self.secret)
            .secret(true)
            .error(self.secret.len() < 4, "why")
            .on_change(|s: &mut Self, text, _| s.secret = text)
            .build(b);
        let zone = ComboBox::new("zone", "Time zone", &self.zone, self.zones.clone())
            .on_change(|s: &mut Self, text, _| s.zone = text)
            .build(b);
        let why = text("Too short").key("why").font(t.small()).color(t.error);
        let fields = col()
            .w_full()
            .gap(SPACE_S)
            .children([name, secret, why, zone]);
        let fields = card(b, "Fields", [fields]);

        let warn = text("Something to know about")
            .font(t.body())
            .color(t.warning);
        let hints = row()
            .gap(SPACE_L)
            .child(key_hint(b, "Enter", "Continue"))
            .child(key_hint(b, "Tab", "Next field"));
        if self.asking {
            let close = Button::new("close", "Close")
                .on_press(|s: &mut Self, _| s.asking = false)
                .build(b);
            let code = qr_code("A code", 120.0, 5, |x, y| (x + y) % 2 == 0);
            let content = [
                text("Escape closes this.").font(t.body()),
                code,
                close.autofocus(),
            ];
            Overlay::new("ask", "A question")
                .width(420.0)
                .on_close(|s: &mut Self, _| s.asking = false)
                .build(b, [col().gap(SPACE_M).children(content)]);
        }
        let progress = progress_bar(b, "Progress", 0.4);
        page(b).padding(SPACE_XL).gap(SPACE_L).children([
            bar,
            buttons,
            items,
            fields,
            notice(t.warning, warn),
            progress,
            hints,
        ])
    }
}

fn main() {
    let has = |flag: &str| std::env::args().any(|a| a == flag);
    let (light, asking) = (has("--light"), has("--ask"));
    Application::new("org.example.DuxGallery", "Dux Gallery")
        .size(640.0, 660.0)
        .families(FONTS, CODE_FONTS)
        .run(move |_| Gallery {
            light,
            picked: 0,
            name: String::new(),
            secret: "abc".into(),
            zone: "Europe/Berlin".into(),
            zones: ["Europe/Berlin", "Europe/London", "Asia/Tokyo"]
                .map(String::from)
                .into(),
            agreed: true,
            asking,
        });
}
