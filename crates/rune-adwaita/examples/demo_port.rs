//! libadwaita's own demo app, with its C code replaced by this file. The interface is read from
//! the demo's unchanged `.ui` files, which aren't part of this project:
//!
//! ```sh
//! git clone --depth 1 https://gitlab.gnome.org/GNOME/libadwaita.git
//! cargo run -p rune-adwaita --example demo_port -- libadwaita/demo
//! ```

use std::path::{Path, PathBuf};

use adw::prelude::*;
use adw::ui::{Signal, Ui, UiApp};

struct Demo {
    ui: Ui,
}

impl Demo {
    fn show(&mut self, page: &str) {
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
    let mut files = Vec::new();
    read(&dir, &mut files)?;
    adw::icon::add_search_path(dir.join("icons"));
    let ui = Ui::parse(files.iter().map(String::as_str))?;
    Application::new("io.github.hanthor.AdwaitaDemoPort", "Adwaita Demo")
        .size(800.0, 600.0)
        .run(move |_| {
            let mut demo = Demo { ui };
            demo.show(page.as_deref().unwrap_or("AdwDemoPageWelcome"));
            demo
        });
    Ok(())
}
