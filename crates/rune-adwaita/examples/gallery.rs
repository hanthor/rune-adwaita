//! Every widget in one window: `cargo run -p rune-adwaita --example gallery`.

use adw::prelude::*;
use adw::{Accent, Preferences};

struct Gallery {
    page: String,
    hot_corner: bool,
    edges: bool,
    layout: String,
    count: f64,
    name: String,
    speed: f64,
    button: String,
    animations: bool,
    mode: String,
    asking: bool,
    dark: bool,
    station: Option<String>,
}

impl Default for Gallery {
    fn default() -> Self {
        Self {
            page: "rows".into(),
            hot_corner: true,
            edges: false,
            layout: "windowed".into(),
            count: 0.0,
            name: "tuna".into(),
            speed: 0.5,
            button: "left".into(),
            animations: true,
            mode: "dynamic".into(),
            asking: false,
            dark: false,
            station: None,
        }
    }
}

impl Gallery {
    fn rows(&self) -> Page<Self> {
        let press = |key: &str, style| {
            Button::new(key, "Button")
                .style(style)
                .on_press(|_: &mut Self, ev| ev.toast("Button pressed"))
        };
        Page::new("Rows")
            .group(
                PreferencesGroup::new()
                    .title("General")
                    .description("Group description text")
                    .row(
                        SwitchRow::new("hot-corner", "Hot Corner")
                            .subtitle("Touch the top-left corner to open the Activities Overview")
                            .active(self.hot_corner)
                            .on_toggle(|a: &mut Self, on, _| a.hot_corner = on),
                    )
                    .row(
                        SwitchRow::new("edges", "Active Screen Edges")
                            .active(self.edges)
                            .on_toggle(|a: &mut Self, on, _| a.edges = on),
                    )
                    .row(
                        ComboRow::new(
                            "layout",
                            "Layout",
                            [("windowed", "Windowed"), ("scrolling", "Scrolling")],
                        )
                        .selected(&self.layout)
                        .on_select(|a: &mut Self, id, _| a.layout = id),
                    )
                    .row(
                        SpinRow::new("count", "Count", 0.0, 100.0)
                            .value(self.count)
                            .on_change(|a: &mut Self, v, _| a.count = v),
                    )
                    .row(
                        EntryRow::new("name", "Device Name")
                            .text(&self.name)
                            .on_apply(|a: &mut Self, text, _| a.name = text),
                    ),
            )
            .group(
                PreferencesGroup::new()
                    .title("Speed")
                    .row(
                        SliderRow::new("speed", "Pointer Speed", 0.0, 1.0)
                            .value(self.speed)
                            .ends("Slow", "Fast")
                            .on_change(|a: &mut Self, v, _| a.speed = v),
                    )
                    .row(
                        NavigationRow::new("navigates", "Navigates")
                            .value("Off")
                            .on_activated(|a: &mut Self, _| a.page = "status".into()),
                    )
                    .row(
                        ActionRow::new("buttons", "Buttons")
                            .button(press("regular", ButtonStyle::Regular))
                            .button(press("suggested", ButtonStyle::Suggested))
                            .button(press("destructive", ButtonStyle::Destructive))
                            .button(press("flat", ButtonStyle::Flat)),
                    ),
            )
            .group(
                PreferencesGroup::new()
                    .title("More")
                    .row(
                        ActionRow::new("primary", "Primary Button").toggle_group(
                            ToggleGroup::new(
                                "primary-toggle",
                                "Primary Button",
                                [("left", "Left"), ("right", "Right")],
                            )
                            .active(&self.button)
                            .on_select(|a: &mut Self, id, _| a.button = id),
                        ),
                    )
                    .row(
                        ExpanderRow::new("animations", "Animations")
                            .enable_switch(self.animations, |a: &mut Self, on, _| {
                                a.animations = on;
                            })
                            .row(SwitchRow::new("bounce", "Bounce").enabled(self.animations)),
                    )
                    .rows(
                        [("dynamic", "Dynamic"), ("fixed", "Fixed")].map(|(id, title)| {
                            RadioRow::new(id, title)
                                .active(self.mode == id)
                                .on_activated(move |a: &mut Self, _| a.mode = id.into())
                        }),
                    ),
            )
            .group(
                PreferencesGroup::new().row(
                    ButtonRow::new("reset", "Reset Everything")
                        .destructive()
                        .on_activated(|a: &mut Self, _| a.asking = true),
                ),
            )
    }
}

/// A header before every hundred of the made-up tide stations.
const SECTION: usize = 101;

impl Gallery {
    fn lists(&self) -> Page<Self> {
        let count = 24 * SECTION;
        let id = |i: usize| match i % SECTION {
            0 => format!("section-{}", i / SECTION),
            _ => format!("station-{}", i - i / SECTION - 1),
        };
        let list = ListView::new(
            "stations",
            count,
            move |_: &Self, i| id(i).into(),
            |_, row| -> Box<dyn Widget<Self>> {
                let (section, n) = (row.index / SECTION, row.index % SECTION);
                if row.header {
                    return Box::new(ListHeader::new(format!("Coast {}", section + 1)));
                }
                let name = format!("Station {}", section * (SECTION - 1) + n);
                let depth = format!("{} m deep", 2 + (row.index * 7) % 31);
                let mut words = vbox(2.0).child(Label::new(name));
                // Rows needn't be one height.
                if row.index % 3 == 0 {
                    words = words.child(Label::new(depth).dimmed());
                }
                Box::new(words)
            },
        )
        .label("Tide stations")
        .revision(0)
        .headers((0..count).step_by(SECTION))
        .separators()
        .selected(self.station.clone())
        .on_select(|a: &mut Self, id, _| a.station = Some(id));
        Page::fill("Long Lists", list)
    }
}

impl App for Gallery {
    fn preferences(&self, system: Preferences) -> Preferences {
        let accent = if self.dark {
            Accent::Teal.color()
        } else {
            system.accent
        };
        Preferences {
            dark: system.dark || self.dark,
            accent,
            ..system
        }
    }

    fn view(&self, _: &ViewCx) -> Window<Self> {
        let page = match self.page.as_str() {
            "status" => Page::status(
                "Status Page",
                StatusPage::new("face-smile-big-symbolic", "All Done")
                    .description("A status page fills the space of an empty view")
                    .button(
                        Button::new("back-to-rows", "Show Rows")
                            .style(ButtonStyle::Suggested)
                            .pill()
                            .on_press(|a: &mut Self, _| a.page = "rows".into()),
                    ),
            ),
            "lists" => self.lists(),
            _ => self.rows(),
        };
        let dialog = self.asking.then(|| {
            AlertDialog::new("Reset Everything?", "All values go back to their defaults.")
                .response("close", "Cancel", ResponseStyle::Default)
                .response("reset", "Reset", ResponseStyle::Destructive)
                .on_response(|a: &mut Self, id, ev| {
                    a.asking = false;
                    if id == "reset" {
                        *a = Self::default();
                        ev.toast("Everything was reset");
                    }
                })
        });
        let sidebar = Sidebar::new("Gallery")
            .section([
                SidebarItem::new("rows", "Rows").icon("view-list-symbolic"),
                SidebarItem::new("status", "Status Page").icon("face-smile-big-symbolic"),
                SidebarItem::new("lists", "Long Lists").icon("view-continuous-symbolic"),
            ])
            .selected(&self.page)
            .on_select(|a: &mut Self, id, _| a.page = id);
        Window::new(page).sidebar(sidebar).alert(dialog)
    }
}

fn main() {
    Application::<Gallery>::new("io.github.hanthor.RuneAdwaitaGallery", "Gallery")
        .size(980.0, 640.0)
        .scenes(&[
            ("dark", |s| s.app.dark = true),
            ("status", |s| s.app.page = "status".into()),
            ("lists", |s| s.app.page = "lists".into()),
            ("dialog", |s| s.app.asking = true),
        ])
        .run(|_| Gallery::default());
}
