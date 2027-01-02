# blood-adwaita

The Adwaita widget set reimplemented in Blood, mirroring the Rust `adw` crate
in `crates/rune-adwaita` — apps that look like GNOME's, on Blood instead of
GTK. No code from GTK or libadwaita; sizes and colours follow libadwaita
1.10's stylesheet, the same ground truth as the Rust side
(`crates/rune-adwaita/src/style.rs`).

MIT, like the other library crates in this repo.

## Layout

One Blood package, `blood_adwaita`, namespace `blood_adwaita`. Submodules
mirror the Rust files:

| Blood file | Rust source | Contents |
|---|---|---|
| `style.blood` | `src/style.rs` | Adwaita palette, accents, type scale, metrics |
| `rows.blood` | `src/rows.rs` | Action/Switch/Combo/Spin/Slider/Entry/Navigation/Button/Radio/Expander rows |
| `widgets.blood` | `src/widgets.rs` | Label, Image, Avatar, Spinner, ProgressBar, Switch, CheckButton, Slider, Entry, Menu, Carousel, … |
| `button.blood` | `src/button.rs` | Button + ButtonStyle (Regular, Flat, Suggested, Destructive) |
| `page.blood` | `src/page.rs` | PreferencesPage, PreferencesGroup, StatusPage |
| `window.blood` | `src/window.rs` | Window, HeaderBar, Sidebar |
| `dialog.blood` | `src/dialog.rs` | Dialog, AlertDialog, AboutDialog, ShortcutsDialog |
| `controls.blood` | `src/controls.rs` | Choice, ToggleGroup |
| `status.blood` | `src/status.rs` | StatusPage |
| `shell.blood` | `src/shell.rs`, `src/shell/` | GNOME Shell 51 look (top bar, quick settings, calendar, notifications, dash, OSDs) |
| `gsettings.blood` | `src/gsettings.rs` | GSettings binding (only what Blood/Switchblade already exposes) |
| `gallery.blood` | `examples/gallery.rs` | Visual acceptance test: every widget in one window |

Components are plain `pub fn`s over `mut v: ui.slab.View<Msg>`, props as
function arguments, state owned by the caller, events as `move msg: Msg` —
the same pattern as `ui_kit.toggle` in Switchblade. See
`~/workspace/rune-adwaita-blood/blood-ui-model.md` for the full model.

## Dependencies

`ui` (the frame engine) and `ui_kit` (toggle/segments/field) from
Switchblade. Those packages live in the compass `switchblade` branch, not in
this repo, so this package does not build standalone here.

## Validation

Validate by vendoring into a checkout of tuna-os/compass, branch
`switchblade`:

```sh
git clone --depth 1 --branch switchblade https://github.com/tuna-os/compass /tmp/sb
cp -r blood /tmp/sb/libs/blood_adwaita
# in libs/blood_adwaita/package.blood change blood/ -> libs/blood_adwaita/ in the globs
WGPU_NATIVE_PREFIX=$HOME/.local/wgpu-native bash /tmp/sb/libs/gui2/linux/build.sh /tmp/sb/libs/ui/.build/linux
cd /tmp/sb && blood --db .blood/store test libs/blood_adwaita/*_tests.blood
```

Blood 0.0.28 (`blood 0.0.28`, same pin as the compass workspace). The
gallery is the visual acceptance test, aiming for the same pixel-compare bar
the Rust side holds (libadwaita 1.10 demo ~1.6% differing pixels, GNOME
Settings 51.1 ~0.7%).

## Vendoring into Compass

Copy `blood/` to `libs/blood_adwaita/` on the compass `switchblade` branch,
adjust the two globs in `package.blood` as above, and add
`Dep { name: "blood_adwaita" }` to `src/package.blood`. Never put it in
`libs/ui` or `libs/ui_kit` — those sync from upstream Blood and edits there
get clobbered.
