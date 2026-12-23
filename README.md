# rune-adwaita

Apps that look like GNOME's, on the [Rune](https://github.com/anomalyco/rune) UI framework
instead of GTK. Write the interface in Rust, or bring the `.blp` or `.ui` files of a GTK app.

| | |
|---|---|
| `crates/rune-adwaita` | The library (`use adw::prelude::*`) |
| `crates/rune-blueprint` | Reads Blueprint and GtkBuilder files; no Rune or GTK in it |
| `crates/adw-preview` | Shows such files in a window, and says what in them isn't covered |
| `apps/tuna-settings` | The pilot: a settings app for Tuna Desktop |

## An app

```rust
use adw::prelude::*;

#[derive(Default)]
struct Hello { on: bool }

impl App for Hello {
    fn view(&self, _: &ViewCx) -> Window<Self> {
        Window::new(Page::new("Hello").group(
            PreferencesGroup::new().title("General").row(
                SwitchRow::new("lights", "Lights")
                    .active(self.on)
                    .on_toggle(|app: &mut Hello, on, _| app.on = on),
            ),
        ))
    }
}

fn main() {
    Application::new("org.example.Hello", "Hello").run(|_| Hello::default());
}
```

`cargo run -p rune-adwaita --example gallery` shows the widgets. Any app draws itself to a file
without a display: `--snap out.png --settle --size 800x600 --scale 2`.

Rune has no releases yet, so this isn't on crates.io. Depend on it by git revision.

It needs Rust 1.99, GLib's headers (without the `gsettings` feature, not even those), and at
run time the Adwaita icon theme and the Adwaita Sans font.

## Bringing a GTK app

1. `cargo run -p adw-preview -- check path/to/ui` lists the widgets that aren't covered.
2. `cargo run -p adw-preview -- --light window.blp` shows a file.
3. Load the files with `adw::ui::Ui::parse`, and replace the app's C, Vala, Python or Rust code
   with `UiApp::signal`, which gets the handlers the files name. Bindings, templates,
   breakpoints and navigation work without code. `Ui::closure` computes values in bindings;
   `Ui::painter` draws a class of your own.

An app's own CSS isn't read. Lists made from models (`GtkListView` and its factories), drawing
areas and tab overviews aren't covered.

What it can read today:

- Every Blueprint file of GNOME Settings that the official compiler accepts (160) gives the same
  tree as that compiler does.
- 24 of the 32 `.ui` files of libadwaita's demo need nothing more than what is here.

## Compared with libadwaita

`scripts/compare-demo.sh` opens libadwaita 1.10's own demo and the same `.ui` files drawn by
this library, and compares 21 pages at 800×600, 2x. On average 1.6% of pixels differ visibly,
light or dark; most of that is the edges of letters, which are placed up to half a point apart.
Four pages differ by more: Avatar and Animations are laid out by the demo's CSS, the tags of
Wrap Box are made by its C code, and the dots of Carousel are placed a little differently.

It covers the first screen of each page, not hovering, animations or dialogs.

## Tuna Settings

`cargo run -p tuna-settings -- dock` opens a panel. Dock, windows, scrolling layout, blur,
appearance, power, notifications, search, mouse, keyboard, accessibility, privacy, date and
about are made here, on GSettings, and follow changes that other programs make. Wi-Fi, network,
Bluetooth, displays, sound, apps, online accounts, sharing, color, printers and users say so and
open GNOME Settings. Settings that aren't installed are hidden.

## Tests

`cargo test --workspace`. More is checked with:

- `ICONS=DIR`: every icon in a folder can be drawn.
- `BLUEPRINT_CORPUS=DIR BLUEPRINT_COMPILED=DIR`: `.blp` files against the official compiler's
  output.
- `GSETTINGS_SCHEMA_DIR=DIR`: the keys Tuna Settings uses exist in those schemas.

## Licence

MIT. It has no code from GTK or libadwaita; sizes and colours follow libadwaita's stylesheet.
