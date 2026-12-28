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

## Link Studio

The Insta360 Link extension unit's selectors and values (`src/insta360.rs`) are those of
[Link Studio](https://github.com/jweaver60/link-studio).

MIT License

Copyright (c) 2026 Link Studio contributors

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
