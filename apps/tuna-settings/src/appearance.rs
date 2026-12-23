//! The Appearance panel: light or dark, the accent color and the wallpaper.

use adw::prelude::*;
use adw::{Accent, Build};
use rune::{Color, El, Pixels, SurfaceFit, col, el, row, text};

use crate::keys::{blur, dock, interface, tray};
use crate::panels::open;
use crate::{Tuna, wallpaper};

pub fn panel(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let s = &t.settings;
    let own = PreferencesGroup::new()
        .row(
            open("dock")
                .subtitle("Keep apps at the edge of the screen")
                .visible(s.has(dock::ENABLED)),
        )
        .row(
            open("top-bar")
                .subtitle("Tray icons, battery and quick settings")
                .visible(s.has(tray::ENABLED)),
        )
        .row(
            open("blur")
                .subtitle("Blur what is behind the shell")
                .visible(s.has(blur::ENABLED)),
        );
    page.group(PreferencesGroup::new().title("Style").row(StylePicker {
        dark: s.string(interface::COLOR_SCHEME) == "prefer-dark",
        enabled: s.is_writable(interface::COLOR_SCHEME),
        shown: s.has(interface::COLOR_SCHEME),
        desk: wallpaper::now(t),
    }))
    .group(
        PreferencesGroup::new()
            .title("Accent Color")
            .row(AccentPicker {
                accent: s.string(interface::ACCENT),
                enabled: s.is_writable(interface::ACCENT),
                shown: s.has(interface::ACCENT),
            }),
    )
    .group(own)
    .group(wallpaper::group(t))
}

/// The wallpaper that is set: its color, and its pictures for light and dark.
pub struct Desk {
    pub color: Color,
    pub light: Option<Pixels>,
    pub dark: Option<Pixels>,
}

/// Pictures of light and dark windows on the wallpaper.
struct StylePicker {
    dark: bool,
    enabled: bool,
    shown: bool,
    desk: Desk,
}

fn shadow(y: f32, blur: f32, spread: f32, ink: f32) -> rune::Shadow {
    rune::Shadow {
        x: 0.0,
        y,
        blur,
        spread,
        color: Color::BLACK.alpha(ink),
        inset: false,
    }
}

/// A small window at a place on the desk, with what is in it.
fn window(at: (f32, f32), size: (f32, f32), dark: bool, inside: El) -> El {
    el().absolute(at.0, at.1)
        .size(size.0, size.1)
        .radius(6.0)
        .fill(Color::srgb(if dark { 0x242424 } else { 0xfafafa }))
        .box_shadow(shadow(0.0, 0.0, 1.0, 0.05))
        .box_shadow(shadow(1.0, 4.0, 1.0, 0.13))
        .box_shadow(shadow(1.0, 10.0, 5.0, 0.09))
        .box_shadow(shadow(3.0, 16.0, 8.0, 0.04))
        .child(el().size(size.0, size.1).clip_rounded(6.0).child(inside))
}

/// A desk of this size with two windows, the front one light or dark.
fn preview(desk: &Desk, dark: bool, w: f32, h: f32) -> El {
    let size = ((w * 0.5).ceil(), (h * 0.5).ceil());
    let margin = ((w * 0.15).floor(), (h * 0.15).floor());
    let far = (w - size.0 - margin.0, h - size.1 - margin.1);
    let shade = Color::BLACK.alpha(if dark { 0.18 } else { 0.06 });
    let bar = el()
        .w_full()
        .h(15.0)
        .fill(Color::srgb(if dark { 0x303030 } else { 0xffffff }))
        .box_shadow(shadow(1.0, 0.0, 0.0, shade.a))
        .box_shadow(shadow(2.0, 4.0, 0.0, shade.a));
    let side = row()
        .w(30.0)
        .h_full()
        .justify_end()
        .fill(Color::srgb(0x2a2a2a))
        .child(el().w(1.0).h_full().fill(Color::BLACK.alpha(0.36)));
    let picture = if dark { &desk.dark } else { &desk.light };
    let mut e = el().size(w, h).clip_rounded(6.0).fill(desk.color);
    if let Some(picture) = picture {
        let whole = el().absolute(0.0, 0.0).size(w, h);
        e = e.child(whole.pixels_fit(picture, SurfaceFit::Fill));
    }
    e.child(window((far.0, margin.1), size, true, side))
        .child(window((margin.0, far.1), size, dark, bar))
        .a11y_hidden()
}

/// Something to choose with a ring of `color` around it, 3 points away.
fn ringed(e: El, on: bool, color: Color, radius: f32) -> El {
    let e = e.px(3.0).py(3.0).radius(radius);
    if on {
        e.box_shadow(rune::Shadow {
            color,
            ..shadow(0.0, 0.0, 3.0, 1.0)
        })
        .shadow_outside()
    } else {
        e
    }
}

impl Row<Tuna> for StylePicker {
    fn info(&self) -> adw::RowInfo {
        adw::RowInfo {
            key: "style".into(),
            title: "Style".into(),
            subtitle: None,
            visible: self.shown,
        }
    }

    fn build(self: Box<Self>, b: &mut Build<'_, Tuna>) -> El {
        const GAP: f32 = 24.0;
        let s = b.style;
        let room = adw::style::clamped(b.width()) - 24.0;
        let wide = ((room.min(400.0) - 24.0 - GAP) / 2.0 - 6.0).floor();
        let high = (wide * 0.75).round();
        let choice = |dark: bool, title: &str| {
            let on = self.dark == dark;
            let key = if dark { "style-dark" } else { "style-light" };
            let picture = preview(&self.desk, dark, wide, high);
            let label = text(title.to_owned()).font(s.body()).color(s.fg);
            let card = col()
                .key(key)
                .items_center()
                .gap(12.0)
                .role("radio")
                .checked(on)
                .label(title.to_owned())
                .focusable(self.enabled)
                .child(ringed(el().child(picture), on, s.accent_bg, 9.0))
                .child(label.a11y_hidden());
            if !self.enabled {
                return card.opacity(0.5);
            }
            card.on_press(b.press(move |t: &mut Tuna, ev| {
                let value = if dark { "prefer-dark" } else { "default" };
                t.set(ev, |s| s.set_string(interface::COLOR_SCHEME, value));
            }))
        };
        let cards = [choice(false, "Default"), choice(true, "Dark")];
        row()
            .role("radiogroup")
            .label("Style")
            .w_full()
            .justify_center()
            .gap(GAP)
            .pt(20.0)
            .pb(14.0)
            .children(cards)
    }
}

/// A dot for each accent color.
struct AccentPicker {
    accent: String,
    enabled: bool,
    shown: bool,
}

impl Row<Tuna> for AccentPicker {
    fn info(&self) -> adw::RowInfo {
        adw::RowInfo {
            key: "accent".into(),
            title: "Accent Color".into(),
            subtitle: None,
            visible: self.shown,
        }
    }

    fn build(self: Box<Self>, b: &mut Build<'_, Tuna>) -> El {
        let narrow = b.width() <= 420.0;
        let dots = Accent::ALL.map(|a| {
            let on = a.nick() == self.accent;
            let dot = el().size(24.0, 24.0).radius(12.0).fill(a.color());
            let dot = ringed(row().child(dot), on, a.color(), 15.0)
                .key(format!("accent-{}", a.nick()))
                .role("radio")
                .checked(on)
                .label(a.name())
                .help(a.name())
                .focusable(self.enabled);
            if !self.enabled {
                return dot.opacity(0.5);
            }
            dot.on_press(b.press(move |t: &mut Tuna, ev| {
                t.set(ev, |s| s.set_string(interface::ACCENT, a.nick()));
            }))
        });
        row()
            .role("radiogroup")
            .label("Accent color")
            .w_full()
            .justify_center()
            .gap(if narrow { 6.0 } else { 12.0 })
            .py(if narrow { 8.0 } else { 14.0 })
            .children(dots)
    }
}
