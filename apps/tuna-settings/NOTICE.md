# Where parts of Tuna Settings come from

Tuna Settings is a remake of [GNOME Settings](https://gitlab.gnome.org/GNOME/gnome-control-center)
51.1. Its code was written anew in Rust, following how GNOME Settings behaves and is laid out.
These parts are GNOME's:

| Part | From | Licence there |
| --- | --- | --- |
| Icons in `data/icons`, pictures in `data/pictures`, and most of the wording | GNOME Settings | GPL-2.0-or-later; parts of Wellbeing LGPL-2.1-or-later or GPL-3.0-or-later |
| `data/keybindings/0*.xml`, `50-accessibility.xml` | GNOME Settings | GPL-2.0-or-later |
| `data/keybindings/50-mutter-*.xml` | [Mutter](https://gitlab.gnome.org/GNOME/mutter) | GPL-2.0-or-later |
| `data/keybindings/50-gnome-shell-*.xml` | [GNOME Shell](https://gitlab.gnome.org/GNOME/gnome-shell) | GPL-2.0-or-later |

Tuna Settings as a whole is therefore under the [GNU General Public License](LICENSE), version 3 or
any later version. The libraries in `crates/` have none of this and are under the MIT licence.

This is not a GNOME project.
