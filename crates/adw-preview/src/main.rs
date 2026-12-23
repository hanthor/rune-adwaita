//! `adw-preview FILE…` opens Blueprint or `.ui` files in a window; `adw-preview check PATH…`
//! says which widgets in them rune-adwaita can't show yet.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::ExitCode;

use adw::Preferences;
use adw::prelude::*;
use adw::ui::{Signal, Ui, UiApp, Value};

const USAGE: &str = "\
Usage:
  adw-preview [--object NAME] [--icons DIR] [--light|--dark] FILE…
                                      show an interface, by default its first object
  adw-preview check PATH…           list the widgets that can't be shown yet

A PATH may be a folder. Give every FILE whose templates the interface uses.";

struct Preview {
    ui: Ui,
    object: String,
    dark: Option<bool>,
}

impl UiApp for Preview {
    fn ui(&mut self) -> &mut Ui {
        &mut self.ui
    }

    fn signal(&mut self, signal: &Signal, ev: &mut Event<'_>) {
        // There is no app behind the interface, so say what it would have been told.
        ev.toast(format!("{} → {}", signal.object, signal.handler));
    }
}

impl App for Preview {
    fn preferences(&self, system: Preferences) -> Preferences {
        Preferences {
            dark: self.dark.unwrap_or(system.dark),
            ..system
        }
    }

    fn view(&self, _: &ViewCx) -> Window<Self> {
        self.ui.window(&self.object)
    }
}

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1).peekable();
    if args.next_if(|a| a == "check").is_some() {
        return check(args.map(PathBuf::from).collect());
    }
    let (mut files, mut object, mut dark, mut stopped) = (Vec::new(), None, None, false);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--object" => object = args.next(),
            "--icons" => {
                if let Some(dir) = args.next() {
                    adw::icon::add_search_path(dir);
                }
            }
            "--light" => dark = Some(false),
            "--dark" => dark = Some(true),
            "-h" | "--help" => {
                println!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            // From here on they are Rune's own, such as `--snap out.png`.
            a if a.starts_with("--") => stopped = true,
            _ if !stopped => files.push(arg),
            _ => {}
        }
    }
    if files.is_empty() {
        eprintln!("{USAGE}");
        return ExitCode::FAILURE;
    }
    let mut docs = Vec::new();
    for file in &files {
        match read(&PathBuf::from(file)) {
            Ok(ui) => docs.push(ui),
            Err(e) => {
                eprintln!("{e}");
                return ExitCode::FAILURE;
            }
        }
    }
    let ui = Ui::parse(docs.iter().map(String::as_str)).expect("already parsed");
    // What GNOME's own apps commonly bind visibility to.
    let ui = ui.closure("string_is_not_empty", |a| {
        Value::Bool(matches!(a.first(), Some(Value::String(s)) if !s.is_empty()))
    });
    for class in ui.unsupported() {
        eprintln!("not shown: {class}");
    }
    let Some(object) = object.or_else(|| ui.main_object()) else {
        eprintln!("nothing to show in {}", files.join(", "));
        return ExitCode::FAILURE;
    };
    if !ui.has(&object) {
        eprintln!("there is no {object} in {}", files.join(", "));
        return ExitCode::FAILURE;
    }
    Application::new("io.github.hanthor.AdwPreview", object.clone())
        .size(980.0, 640.0)
        .run(move |_| Preview { ui, object, dark });
    ExitCode::SUCCESS
}

/// The text of a file that parses.
fn read(path: &PathBuf) -> Result<String, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ui::parse([text.as_str()]).map_err(|e| format!("{}:{e}", path.display()))?;
    Ok(text)
}

fn check(mut paths: Vec<PathBuf>) -> ExitCode {
    let mut texts = Vec::new();
    let mut failed = false;
    while let Some(path) = paths.pop() {
        if path.is_dir() {
            let entries = std::fs::read_dir(&path).into_iter().flatten().flatten();
            paths.extend(
                entries.map(|e| e.path()).filter(|p| {
                    p.is_dir() || p.extension().is_some_and(|e| e == "blp" || e == "ui")
                }),
            );
            continue;
        }
        match read(&path) {
            Ok(text) => texts.push((path, text)),
            Err(e) => {
                eprintln!("{e}");
                failed = true;
            }
        }
    }
    // Together, so that templates are found across files.
    let all = Ui::parse(texts.iter().map(|(_, t)| t.as_str())).expect("already parsed");
    let missing = all.unsupported();
    let mut uses: BTreeMap<usize, Vec<&String>> = BTreeMap::new();
    let mut whole = 0;
    let alone: Vec<_> = texts
        .iter()
        .map(|(_, t)| {
            Ui::parse([t.as_str()])
                .expect("already parsed")
                .unsupported()
        })
        .collect();
    for file in &alone {
        whole += usize::from(file.is_disjoint(&missing));
    }
    for class in &missing {
        let count = alone.iter().filter(|f| f.contains(class)).count();
        uses.entry(count).or_default().push(class);
    }
    println!("{whole} of {} files need nothing more", texts.len());
    for (count, classes) in uses.iter().rev() {
        for class in classes {
            println!("{count:5}  {class}");
        }
    }
    if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
