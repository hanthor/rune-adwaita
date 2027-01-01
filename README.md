# rune-adwaita

Apps that look like GNOME's, on the [Rune](https://github.com/anomalyco/rune) UI framework
instead of GTK. Write the interface in Rust, or bring the `.blp` or `.ui` files of a GTK app.

| | |
|---|---|
| `crates/rune-adwaita` | The library (`use adw::prelude::*`) |
| `crates/rune-blueprint` | Reads Blueprint and GtkBuilder files; no Rune or GTK in it |
| `crates/adw-preview` | Shows such files in a window, and says what in them isn't covered |
| `apps/tuna-settings` | The pilot: a settings app for Tuna Desktop |
| `apps/tuna-setup` | Setup for Tuna Desktop, after GNOME Initial Setup |
| `apps/tuna-passwords` | [Passwords](apps/tuna-passwords): opens and edits KeePassXC's databases |
| `apps/tuna-overlay` | What extensions add to and change in those two |

Other desktops have toolkits of their own, on the same base:
[KDE Plasma](https://github.com/hanthor/rune-plasma), [COSMIC](https://github.com/hanthor/rune-libcosmic),
[Niri](https://github.com/hanthor/rune-dux), [Xfce](https://github.com/hanthor/rune-xfce) and
[Pantheon](https://github.com/hanthor/rune-pantheon). The base, with the app shell, icons and tests, is
[rune-desktop](https://github.com/hanthor/rune-desktop).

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

### Coming back after a logout

On a desktop that restores apps, an app can come back after a logout as it was. It opts in with
`saves_state()`, says what it needs as text, and takes that text back when it starts:

```rust
impl App for Notes {
    // Asked at the start of every frame, so keep it cheap.
    fn save(&self) -> String {
        self.open.clone()
    }

    // Before the window opens. The text can be from another version of the app.
    fn restore(&mut self, state: &str, why: Restored) {
        // Not when someone starts the app after closing it.
        if why.was_open() {
            self.open = state.to_owned();
        }
    }
}

Application::new("org.example.Notes", "Notes").saves_state().run(|_| Notes::default());
```

It also needs a desktop file named after its id, `org.example.Notes.desktop`, because that is what
the desktop starts at login, without arguments. `why` is `LoggedIn` after a logout, `Crashed` after a
crash and `Launched` otherwise. Text that was given back after a crash isn't given a second time, in
case it is what crashes the app.

The text is kept in `$XDG_STATE_HOME/<id>@<instance>.state`, which only the user can read, and can be
up to 1 MiB. **Don't put passwords, codes or answers to questions in it.** `rune_desktop::App` has the
same methods.

The app registers through `org.freedesktop.portal.SaveRestore`, or GNOME's session manager where the
portal doesn't have that. Where neither does, the app runs as ever and nothing is written. Tuna
Desktop's switch for it is `org.tuna.desktop.session app-restore`.

The window comes back in its place, too, with the `window-session` feature. That needs
`patches/rune-window-session.patch` in [Rune](#menus-from-a-panel), and a compositor with
`xdg_session_manager_v1`.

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

After a logout it comes back on the page that was open, where the desktop
[restores apps](#coming-back-after-a-logout). A page about something without a lasting name, such as a
printer, gives the panel it is in. Dialogs, and anything typed, aren't kept.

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

### In a desktop

Tuna Settings runs once: `tuna-settings PANEL` turns the window that is open to that panel and brings
it to the front. Runa Tuna, Tuna Desktop's shell on Rune, opens it that way from quick settings, and
its `runa/settings` checks the two together.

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


## Extensions in Settings and Setup

A Tuna Desktop extension can add pages and options to Tuna Settings and Tuna Setup, and rename, hide
or add to the pages they have. It says so in its manifest, in the tables that tuna-desktop's
`docs/extensions.md` describes, and the apps draw them with their own widgets. Nothing of the
extension runs in the apps. Only an extension of the system can hide or rename something, or change
Setup.

- `tuna-settings --try FILE` and `tuna-setup --try FILE` show what a manifest does before it is
  installed. Both take the page to open as well: `tuna-settings PANEL --try FILE` and
  `tuna-setup --existing-user --page ID --try FILE`.
- `tuna-settings --ids` lists the pages, and `tuna-settings --ids PANEL` the rows of one, by the names
  a manifest uses. Rows for hardware and services aren't in the list.
- Setup writes the settings on an extension's page at Next, as it does its own.
- Groups can't be added to Setup's `intro`, `timezone` and `done` pages.

`apps/tuna-overlay/src/overlay.rs` is the same file as tuna-desktop's
`crates/extension/src/overlay.rs`. Change both.

## Desktop shells

`adw::shell` has the look of GNOME Shell 51: the top bar and its buttons, quick settings, the
calendar, notifications, the overview's search, app tiles and dash, what goes over windows there,
the window switcher and on-screen displays. Its functions give plain elements with sizes, colours
and accessible names; the shell brings the state and the layer-shell surfaces.
`adw::icon::picture` loads apps' icons, and `adw::icon::add` adds icons of your own.

Runa Tuna, a proof of concept of Tuna Desktop's shell, is made with it, and is compared there with
the GTK shell pixel by pixel. Sizes and colours come from that comparison.

## Menus from a panel

Rune can't yet open popup menus from a layer-shell surface, such as a desktop's top bar.
`patches/rune-layer-popups.patch` adds that, with tests and an example. Such menus are also
on the accessibility bus, and can be used without a pointer. `adw::shell` works without it, but the
menus of a real panel need it. To use it, apply it to a checkout of Rune:

```sh
git apply path/to/rune-clipboard-serial.patch
git apply path/to/rune-layer-popups.patch
git apply path/to/rune-overlay-a11y.patch
git apply path/to/rune-popup-blur.patch
git apply path/to/rune-popup-scroll.patch
git apply path/to/rune-svg-round.patch
git apply path/to/rune-touch.patch
git apply path/to/rune-window-session.patch
cargo run -p rune --example panel_menu
```

The third patch tells assistive technology which layer-shell surface has the keyboard. Without
it, a screen reader says nothing of what is on one. The fourth one has the compositor blur what is
behind a menu with a `system_material`, as Rune asks for on layer-shell surfaces already. The fifth
one lets a menu's lists scroll as a window's do: a notch of the wheel glides, a touchpad's fling
coasts on after the fingers lift, and a menu that moves draws at the display's rate, without the
bar under it drawing too. The sixth one keeps circles and rounded corners round when
a small SVG, such as a logo, is drawn big. The seventh one gives a layer-shell surface a finger's
touches as touches, where Rune makes a mouse of them: then it can swipe, and rest for a menu. With
it a press of the mouse no longer lets go of the modifiers that are held. The eighth one has the
compositor put an app's window back where it was, through `xdg_session_manager_v1`. The
`window-session` feature of the crates here needs it, and also needs Cargo to take `rune-dbus` from
the same checkout as Rune.

The first patch lets a surface copy as soon as it has the keyboard. Without it, one that got no key
press or click of its own has no Wayland serial to copy with, and what it copies is lost.

`adw::shell::Glass` says which parts of the shell are translucent, and in which colour. Without one
nothing is.

GNOME's high contrast, bigger text and no animations are an `adw::shell::Look`, which the shell
gives to `adw::shell::set_look` whenever the settings change.

`patches/optional/rune-wayland-surface-facts.patch` is optional. With it a surface that opens during an
animation no longer stops that animation while Mesa asks the compositor the same questions again.
Tuna Desktop doesn't use it: frames that were lost are then drawn, which takes CPU time.

## Tests

`cargo test --workspace`, which needs `dbus-daemon`. More is checked with:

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
