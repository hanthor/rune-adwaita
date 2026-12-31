# rune-adwaita

Apps that look like GNOME's, on the [Rune](https://github.com/anomalyco/rune) UI framework
instead of GTK. Write the interface in Rust, or bring the `.blp` or `.ui` files of a GTK app.

| | |
|---|---|
| `crates/rune-adwaita` | The library (`use adw::prelude::*`) |
| `crates/rune-desktop` | What the toolkits of other desktops share: the app shell, icons, tests |
| `crates/rune-dux`, `-plasma`, `-libcosmic`, `-xfce`, `-pantheon` | Those toolkits, at work |
| `crates/rune-blueprint` | Reads Blueprint and GtkBuilder files; no Rune or GTK in it |
| `crates/adw-preview` | Shows such files in a window, and says what in them isn't covered |
| `apps/tuna-settings` | The pilot: a settings app for Tuna Desktop |
| `apps/tuna-setup` | Setup for Tuna Desktop, after GNOME Initial Setup |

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

`cargo run -p tuna-settings -- dock` opens a panel. The panels are in GNOME Settings' order, with
Tuna Desktop's own settings inside the ones they belong to: the dock, top bar and blur in
Appearance, window layouts in Multitasking, Caffeine in Power, and so on.

Privacy & Security also has Disk Encryption, which GNOME Settings doesn't: how the disk unlocks,
the TPM with or without a PIN, the recovery key, the passphrase and Secure Boot. What needs an
administrator runs as `pkexec tuna-settings --disk-helper`; install
`apps/tuna-settings/data/org.tunaos.settings.disk.policy` to give the question its own words. It was
tried in a virtual machine with a software TPM (systemd 255), not on real hardware.

Every panel of GNOME Settings is made here. They follow changes other programs make, and settings
that aren't installed are hidden.

Not yet: connecting an online account opens GNOME Settings, whose library is registered with the
providers; VPNs can be imported from a file but not typed in; Remote Desktop shares a session but
can't offer a login screen; and screens and tablets can't be calibrated. A tablet's pens with a
serial number appear once GNOME Settings has noted them.

Sound was tried with a real PipeWire and made-up sound cards, and Printers with a real CUPS and
printers that aren't there. VPN import was tried with a real NetworkManager (WireGuard only), and
Remote Desktop's login with a real keyring, but not the sharing itself. The others were tried with imitations of the system's services, and none
on real hardware yet:
`apps/tuna-settings/dev/mock-services.py cargo run -p tuna-settings -- display`.

### Compared with GNOME Settings

`scripts/compare-settings.sh` opens GNOME Settings 51.1 and Tuna Settings in the same made-up
computer, without Tuna Desktop's own settings, and compares 39 pages at 980×1300, 2x. On average
0.7% of pixels differ visibly, and at most 1.8%. Most of that is the edges of letters. The rest:

- Thunderbolt: GNOME Settings 51.1 always says it isn't supported; here it works.
- About: the names of the disk and of the logo's file aren't found the same way.
- Sharing: GNOME Settings opens with the device's name selected.
- Titles are paler here, as for a window in the background: the script's screen has no keyboard.
- Users: GNOME Settings dims what needs an administrator, which the made-up computer can't ask for.

With Tuna Desktop's settings installed, the only other differences are those settings. It covers how
the pages look when opened, in the light style; dialogs and the pages inside them were compared by
hand, and Mobile Network only with GNOME Settings' source, as it needs a real modem.

## Tuna Setup

Tuna Setup is GNOME Initial Setup 51.1 remade, with what Tuna Desktop adds to it.

- `tuna-setup` sets up a new computer: language, keyboard, Wi-Fi, privacy, time zone,
  third-party repositories, the first account (local or enterprise), its password and parental
  controls. It makes the account and logs it in through GDM.
- `tuna-setup --existing-user` is a first login, and asks nothing twice: Online Accounts and AI
  Assistant. An account that didn't go through new-account setup (the installer made it) is
  asked about privacy first and gets Done at the end; language, keyboard and time zone were
  asked already.

`vendor.conf` leaves pages out as it does for GNOME Initial Setup, `UNDER_JHBUILD=1` saves
nothing, and `--page ID` opens a page. The text is translated with GNOME Initial Setup's own
catalog, so its package is needed for other languages.

The pages are GNOME Initial Setup's own `.ui` files in `apps/tuna-setup/data/ui`, read with
`Ui::parse`. What its C code draws is a `Ui::painter`, what it connects is `Ui::connect`, and
the rows and dialogs it builds are templates in the `.blp` files. The parental controls page is
written here, since GNOME's is a widget of libmalcontent-ui.

What is Tuna's own: the AI Assistant and Online Accounts pages, a notice when the computer is
offline, a Time Zone page that lets you go on without a location, and pages that scroll under a
fixed header on small screens.

It hasn't been run against a real AccountsService, realmd, NetworkManager, GDM, goa-daemon or
geoclue; their D-Bus calls are checked with imitations. `libpwquality` judges passwords when it
is installed.

`scripts/compare-setup.sh` opens GNOME Initial Setup 51 and Tuna Setup in the same headless
sway on Fedora 45, one page at a time through `vendor.conf`. CI keeps the pictures of both and
of where they differ, and fails when more than 15% of a page differs.

## Menus from a panel

Rune can't yet open real popups (`xdg_popup`) from a layer-shell surface, such as a desktop's top
bar; a menu there has to be a second layer surface with another behind it that catches clicks.
`patches/rune-layer-popups.patch` adds real ones, with tests and an example. Nothing here needs it. To
use it, apply it to a checkout of Rune:

```sh
git apply path/to/rune-layer-popups.patch
cargo run -p rune --example panel_menu
```

## Tests

`cargo test --workspace`. More is checked with:

- `ICONS=DIR`: every icon in a folder can be drawn.
- `BLUEPRINT_CORPUS=DIR BLUEPRINT_COMPILED=DIR`: `.blp` files against the official compiler's
  output.
- `GSETTINGS_SCHEMA_DIR=DIR`: the keys Tuna Settings uses exist in those schemas.

## Licence

The libraries in `crates/` are under the [MIT licence](LICENSE). They have no code from GTK or
libadwaita; sizes and colours follow libadwaita's stylesheet.

Tuna Settings, in `apps/tuna-settings`, has icons, pictures and wording from GNOME Settings, so it is
under the [GNU GPL](apps/tuna-settings/LICENSE), version 3 or later.
[What comes from where](apps/tuna-settings/NOTICE.md).
