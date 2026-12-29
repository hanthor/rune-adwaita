# Where parts of Tuna Setup come from

Tuna Setup is a remake of [GNOME Initial Setup](https://gitlab.gnome.org/GNOME/gnome-initial-setup)
51.1 in first-login mode. It loads GNOME Initial Setup's own interface files; the code behind them
was written anew in Rust, following what GNOME Initial Setup's C code does. Its Online Accounts and
AI Assistant pages come from Ohio's patches to GNOME Initial Setup.

| Part | From | Licence there |
| --- | --- | --- |
| `data/ui/*.ui`, `data/icons/ready-to-go.svg`, the timezone map in `data/pictures`, and most of the wording | GNOME Initial Setup | GPL-2.0-or-later |
| `data/ui/gis-online-accounts-page.ui`, `data/ui/gis-ai-assistant-page.ui` | [Ohio](https://github.com/tuna-os/ohio)'s patches to GNOME Initial Setup | GPL-2.0-or-later |

Tuna Setup as a whole is therefore under the [GNU General Public License](LICENSE), version 3 or
any later version. This is not a GNOME project.
