//! Every widget of the crate in one window. `--light` shows the light theme; Rune's own options,
//! such as `--snap out.png --settle`, work too.

use rune_desktop::Application;
use rune_libcosmic::prelude::*;

#[derive(Default)]
struct Gallery {
    light: bool,
    name: String,
    secret: String,
    checked: bool,
    on: bool,
    color: usize,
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
        let s = Style::of(b.look);
        let ask = |app: &mut Self, _: &mut Event<'_>| app.asking = true;
        let quit = Button::standard("quit", "Quit").on_press(ask);
        let title = row().px(space::XS).child(s.header_text(b, "Gallery"));
        let header = header_bar(b, vec![title], vec![quit.build_in_header(b)]);
        if self.asking {
            let stay = |app: &mut Self, _: &mut Event<'_>| app.asking = false;
            let answers = vec![
                Button::standard("stay", "Stay").on_press(stay).build(b),
                Button::destructive("leave", "Quit")
                    .on_press(|_: &mut Self, ev| ev.close())
                    .build(b),
            ];
            let body = s.text("Nothing is saved.", s.body());
            let page = question(b, "Quit?", body, answers, stay);
            return window(b, header, page);
        }
        let press = |_: &mut Self, _: &mut Event<'_>| {};
        let buttons = row().gap(space::S).children([
            Button::standard("standard", "Standard")
                .on_press(press)
                .build(b),
            Button::suggested("suggested", "Suggested")
                .on_press(press)
                .build(b),
            Button::destructive("destructive", "Destructive")
                .on_press(press)
                .build(b),
            Button::text("text", "Text").on_press(press).build(b),
            Button::link("link", "Link").on_press(press).build(b),
            Button::suggested("dead", "Disabled").build(b),
        ]);
        let colors = ["Red", "Green", "Blue"].iter().enumerate();
        let colors = colors.map(|(i, name)| {
            let row = PickRow::new(format!("color-{i}"), *name, self.color == i, {
                move |app: &mut Self, _: &mut Event<'_>| app.color = i
            });
            row.detail("A primary color of light")
        });
        let name = TextField::new("name", "Name", &self.name)
            .placeholder("Your name")
            .width(260.0)
            .on_input(|app: &mut Self, text, _| app.name = text)
            .build(b);
        let secret = TextField::new("secret", "Secret", &self.secret)
            .placeholder("At least 8 characters")
            .secret(!self.checked)
            .width(260.0)
            .on_input(|app: &mut Self, text, _| app.secret = text)
            .build(b);
        let show = |app: &mut Self, on, _: &mut Event<'_>| app.checked = on;
        let switch = |app: &mut Self, on, _: &mut Event<'_>| app.on = on;
        let rows = vec![
            settings_item(b, "Name", None, name),
            settings_item(b, "Secret", Some("Nobody sees it".into()), secret),
            row_item(checkbox(b, "show", "Show the secret", self.checked, show)),
            settings_item(
                b,
                "Switch",
                None,
                toggler(b, "switch", "Switch", self.on, switch),
            ),
        ];
        let content = col().w_full().gap(space::S).children([
            s.text("Title 2", s.title2()).role("heading"),
            buttons,
            progress(b, "progress", "Halfway", Some(0.5)),
            pick_list(b, "Color", colors.collect()),
            section(b, "Settings", rows),
            card(b, s.text("mkta-rdcw-nnhu", s.monotext())),
        ]);
        let page = col().w_full().h_full().padding(space::L);
        let page = page.child(scrollable(b, "page", content));
        window(b, header, page)
    }
}

fn main() {
    init();
    let mut light = false;
    for arg in std::env::args() {
        light |= arg == "--light";
    }
    Application::new("org.example.LibcosmicGallery", "Gallery")
        .size(1000.0, 760.0)
        .families(FAMILIES.0, FAMILIES.1)
        .titlebar(HEADER_HEIGHT)
        .run(move |_| Gallery {
            light,
            color: 1,
            ..Gallery::default()
        });
}
