use rune::{El, col, el};
use rune_desktop::testing::Tester;
use rune_desktop::{App, Build, Event};

#[derive(Default)]
struct Form {
    name: String,
    pressed: u32,
    asked: bool,
}

impl App for Form {
    fn view(&self, b: &mut Build<'_, Self>) -> El {
        let style = rune::TextStyle::new(14.0, 400.0);
        let field = b
            .field("name", &self.name, style, |app, text, _| {
                app.name = text.to_uppercase();
            })
            .label("Name")
            .size(200.0, 30.0);
        let button = el()
            .key("button")
            .role("button")
            .size(80.0, 30.0)
            .on_press(b.press(|app: &mut Self, ev: &mut Event<'_>| {
                app.pressed += 1;
                ev.set_popup(Some("menu"));
            }));
        if b.is_popup("menu") {
            b.overlays
                .push(el().key("menu").absolute(0.0, 0.0).size(10.0, 10.0));
        }
        col()
            .child(field)
            .child(button)
            .child(el().key("close").size(9.0, 9.0).on_press(b.close()))
    }

    fn may_close(&mut self, _: &mut Event<'_>) -> bool {
        self.asked = true;
        false
    }
}

#[test]
fn an_app_gets_what_its_widgets_do() {
    let mut form = Tester::new(Form::default(), (400.0, 300.0));
    assert!(!form.has("menu"));
    form.click("button");
    assert_eq!(form.app().pressed, 1);
    assert!(form.has("menu"));
    form.click("name");
    form.type_text("Ada");
    assert_eq!(form.app().name, "ADA");
    // What the app sets stands over what was typed.
    form.act(|app, _| app.name = "Bo".into());
    form.type_text("b");
    assert_eq!(form.app().name.len(), 3);
    assert!(form.app().name.contains("BO"));
    form.click("close");
    assert!(form.app().asked);
}
