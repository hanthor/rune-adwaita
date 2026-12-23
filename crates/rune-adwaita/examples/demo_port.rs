//! libadwaita's own demo app, with its C code replaced by this file. The interface is read from
//! the demo's unchanged `.ui` files, which aren't part of this project:
//!
//! ```sh
//! git clone --depth 1 https://gitlab.gnome.org/GNOME/libadwaita.git
//! cargo run -p rune-adwaita --example demo_port -- libadwaita/demo
//! ```

use std::path::{Path, PathBuf};

use adw::Preferences;
use adw::prelude::*;
use adw::ui::{Signal, Ui, UiApp};

struct Demo {
    ui: Ui,
    light: bool,
}

impl Demo {
    /// What the C code of the pages sets up. It makes up a random name; this one is steady.
    fn fill(&mut self) {
        let name = std::env::var("DEMO_NAME").unwrap_or_else(|_| "Justin Lawrence".into());
        self.ui.set("AdwDemoPageAvatar/text", "text", name);
        self.ui
            .set("AdwDemoPageAvatar/file_chooser_label", "label", "(None)");
        self.ui.set(
            "AdwDemoPageBanners/banner",
            "button-label",
            "Network Settings",
        );
        let ways = ["Ease-in", "Ease-out", "Ease-in-out"];
        let easings = ["Quadratic", "Cubic"].map(|c| ways.map(|w| format!("{w} ({c})")));
        let easings = easings.into_iter().flatten();
        let easing = "AdwDemoPageAnimations/timed_animation_easing";
        self.ui.set_strings(easing, easings);
        self.ui.set(easing, "selected", 5.0);
        let unit = "AdwDemoPageClamp/unit_row";
        self.ui.set_strings(unit, ["px", "pt", "sp"]);
        self.ui.set(unit, "selected", 2.0);
    }

    fn show(&mut self, page: &str) {
        // The rows of the sidebar say which page they are for.
        let rows = self.ui.instances("AdwDemoSidebarItem");
        let row = rows
            .iter()
            .position(|r| self.ui.string(r, "page-type") == page);
        self.ui.set("sidebar", "selected", row.unwrap_or(0) as f64);
        self.ui.set_object("split_view", "content", page);
        self.ui.set("split_view", "show-content", true);
    }
}

impl UiApp for Demo {
    fn ui(&mut self) -> &mut Ui {
        &mut self.ui
    }

    fn signal(&mut self, signal: &Signal, ev: &mut Event<'_>) {
        match signal.handler.as_str() {
            "sidebar_activated_cb" => {
                let item = signal.detail.clone().unwrap_or_default();
                let page = self.ui.string(&item, "page-type");
                self.show(&page);
            }
            "toast.add" => ev.toast("Simple Toast"),
            "demo.alert-dialog" => self.ui.present("AdwAlertDialog"),
            "app.about" | "app.preferences" => self.ui.present("AdwDemoPreferencesDialog"),
            other => ev.toast(format!("{other} isn’t ported")),
        }
    }
}

impl App for Demo {
    fn preferences(&self, system: Preferences) -> Preferences {
        Preferences {
            dark: system.dark && !self.light,
            ..system
        }
    }

    fn view(&self, _: &ViewCx) -> Window<Self> {
        self.ui.window("AdwDemoWindow")
    }
}

fn read(dir: &Path, files: &mut Vec<String>) -> std::io::Result<()> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(dir)?
        .map(|e| Ok(e?.path()))
        .collect::<std::io::Result<_>>()?;
    paths.sort();
    for path in paths {
        if path.is_dir() {
            read(&path, files)?;
        } else if path.extension().is_some_and(|e| e == "ui") {
            files.push(std::fs::read_to_string(path)?);
        }
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let dir = PathBuf::from(
        args.next()
            .ok_or("give the path of libadwaita’s demo folder")?,
    );
    let page = args.next().filter(|a| !a.starts_with("--"));
    let light = std::env::args().any(|a| a == "--light");
    let mut files = Vec::new();
    read(&dir, &mut files)?;
    for icons in ["icons", "../icons", "../icons/scalable/actions"] {
        adw::icon::add_search_path(dir.join(icons));
    }
    let ui = Ui::parse(files.iter().map(String::as_str))?
        .closure("get_play_pause_icon_name", |_| {
            "media-playback-start-symbolic".into()
        })
        .closure("timed_animation_can_reset", |_| false.into())
        .closure("timed_animation_can_skip", |_| true.into());
    Application::new("io.github.hanthor.AdwaitaDemoPort", "Adwaita Demo")
        .size(800.0, 600.0)
        .run(move |_| {
            let mut demo = Demo { ui, light };
            demo.fill();
            demo.show(page.as_deref().unwrap_or("AdwDemoPageWelcome"));
            demo
        });
    Ok(())
}
