//! The Displays panel: screens, as the compositor's `DisplayConfig` describes them, and Night Light.

use std::collections::HashMap;

use adw::Build;
use adw::prelude::*;
use gio::glib::{Variant, prelude::*};
use rune::{Align, El, col, el, text};

use crate::Tuna;
use crate::bus::{ANSWER, Bus, Call, DISPLAYS, NIGHT_LIGHT};
use crate::keys::night_light as keys;
use crate::panels::id;

const INTERFACE: &str = "org.gnome.Mutter.DisplayConfig";
const PATH: &str = "/org/gnome/Mutter/DisplayConfig";
const COLOR: &str = "org.gnome.SettingsDaemon.Color";
const COLOR_PATH: &str = "/org/gnome/SettingsDaemon/Color";

type Spec = (String, String, String, String);

/// What the panel remembers between frames.
#[derive(Default)]
pub struct State {
    /// The layout being edited, with the serial of the one it started from.
    draft: Option<Layout>,
}

#[derive(Clone, Debug, PartialEq)]
struct Mode {
    id: String,
    size: (i32, i32),
    refresh: f64,
    preferred_scale: f64,
    scales: Vec<f64>,
    variable: bool,
    interlaced: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Edge {
    Left,
    Right,
    Above,
    Below,
}

impl Edge {
    const ALL: [(Self, &str); 4] = [
        (Self::Left, "Left of"),
        (Self::Right, "Right of"),
        (Self::Above, "Above"),
        (Self::Below, "Below"),
    ];
}

/// One screen and how it is to be used.
#[derive(Clone, Debug, PartialEq)]
struct Screen {
    spec: Spec,
    name: String,
    builtin: bool,
    modes: Vec<Mode>,
    on: bool,
    mode: usize,
    scale: f64,
    transform: u32,
    /// Which screen it is beside, on which edge, and how far along it. None for the first.
    beside: Option<(usize, Edge, i32)>,
    /// `None` when the screen can't.
    underscan: Option<bool>,
    hdr: Option<bool>,
}

impl Screen {
    fn mode(&self) -> Option<&Mode> {
        self.modes.get(self.mode)
    }

    /// The size on the desktop.
    fn size(&self, logical: bool) -> (i32, i32) {
        let (w, h) = self.mode().map_or((0, 0), |m| m.size);
        let (w, h) = if self.transform % 2 == 1 {
            (h, w)
        } else {
            (w, h)
        };
        let scale = |n: i32| {
            if logical {
                (f64::from(n) / self.scale).round() as i32
            } else {
                n
            }
        };
        (scale(w), scale(h))
    }

    /// Changes the mode, keeping the scale if the new one has it.
    fn set_mode(&mut self, mode: usize) {
        self.mode = mode;
        let Some(m) = self.modes.get(mode) else {
            return;
        };
        if !m.scales.iter().any(|s| (s - self.scale).abs() < 0.01) {
            self.scale = m.preferred_scale;
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Layout {
    serial: u32,
    screens: Vec<Screen>,
    primary: usize,
    mirror: bool,
    /// Positions count points rather than pixels.
    logical: bool,
    /// Tell the compositor which of the two it is.
    sends_mode: bool,
}

fn dictionary(v: &Variant) -> HashMap<String, Variant> {
    v.get().unwrap_or_default()
}

impl Layout {
    /// Reads what `GetCurrentState` answers.
    fn read(state: &Variant) -> Option<Self> {
        let serial = state.try_child_value(0)?.get()?;
        let options = dictionary(&state.try_child_value(3)?);
        let layout_mode = options.get("layout-mode").and_then(|v| v.get::<u32>());
        let changes_mode = options
            .get("supports-changing-layout-mode")
            .and_then(|v| v.get());
        let mut screens: Vec<Screen> = state
            .try_child_value(1)?
            .iter()
            .filter_map(|m| screen(&m))
            .collect();
        let mut positions = vec![(0, 0); screens.len()];
        let (mut primary, mut mirror) = (None, false);
        for logical in state.try_child_value(2)?.iter() {
            let at: (i32, i32) = (logical.child_value(0).get()?, logical.child_value(1).get()?);
            let specs: Vec<Spec> = logical.child_value(5).get()?;
            mirror |= specs.len() > 1;
            for (i, screen) in screens.iter_mut().enumerate() {
                if specs.contains(&screen.spec) {
                    screen.on = true;
                    screen.scale = logical.child_value(2).get()?;
                    screen.transform = logical.child_value(3).get()?;
                    positions[i] = at;
                    if logical.child_value(4).get()? {
                        primary.get_or_insert(i);
                    }
                }
            }
        }
        let first_on = screens.iter().position(|s| s.on);
        let mut layout = Self {
            serial,
            primary: primary.or(first_on).unwrap_or(0),
            screens,
            mirror,
            logical: layout_mode != Some(2),
            sends_mode: changes_mode == Some(true),
        };
        layout.relate(&positions);
        Some(layout)
    }

    /// Works out which screen each one is beside.
    fn relate(&mut self, positions: &[(i32, i32)]) {
        let sizes: Vec<_> = self.screens.iter().map(|s| s.size(self.logical)).collect();
        let mut placed = vec![self.primary];
        loop {
            let next = (0..self.screens.len()).find_map(|i| {
                if placed.contains(&i) || !self.screens[i].on {
                    return None;
                }
                placed.iter().find_map(|&a| {
                    let ((ax, ay), (aw, ah)) = (positions[a], sizes[a]);
                    let ((x, y), (w, h)) = (positions[i], sizes[i]);
                    // Touching along an edge, not only at a corner.
                    let beside = y < ay + ah && ay < y + h;
                    let stacked = x < ax + aw && ax < x + w;
                    let edge = match () {
                        () if beside && x == ax + aw => (Edge::Right, y - ay),
                        () if beside && x + w == ax => (Edge::Left, y - ay),
                        () if stacked && y == ay + ah => (Edge::Below, x - ax),
                        () if stacked && y + h == ay => (Edge::Above, x - ax),
                        () => return None,
                    };
                    Some((i, (a, edge.0, edge.1)))
                })
            });
            let Some((i, beside)) = next else { break };
            self.screens[i].beside = Some(beside);
            placed.push(i);
        }
        // Whatever is off, or touches nothing, goes at the right end.
        for i in 0..self.screens.len() {
            if !placed.contains(&i) {
                let last = placed.last().copied().unwrap_or(self.primary);
                self.screens[i].beside = Some((last, Edge::Right, 0));
                placed.push(i);
            }
        }
        if let Some(first) = self.screens.get_mut(self.primary) {
            first.beside = None;
        }
    }

    /// Where each screen that is on goes, from (0, 0).
    fn positions(&self) -> Vec<Option<(i32, i32)>> {
        let sizes: Vec<_> = self.screens.iter().map(|s| s.size(self.logical)).collect();
        let mut all: Vec<Option<(i32, i32)>> = vec![None; self.screens.len()];
        // Every pass places at least one more, unless they go in circles.
        for _ in 0..self.screens.len() {
            for (i, screen) in self.screens.iter().enumerate() {
                if all[i].is_some() {
                    continue;
                }
                all[i] = match screen.beside {
                    None => Some((0, 0)),
                    Some((a, edge, along)) => all.get(a).copied().flatten().map(|(ax, ay)| {
                        // A screen that is off takes no room, but may hold others in place.
                        let (aw, ah) = if self.screens[a].on { sizes[a] } else { (0, 0) };
                        let (w, h) = sizes[i];
                        // Resizing must not pull them apart.
                        let along =
                            |mine: i32, its: i32| along.clamp(1 - mine, (its - 1).max(1 - mine));
                        match edge {
                            Edge::Right => (ax + aw, ay + along(h, ah)),
                            Edge::Left => (ax - w, ay + along(h, ah)),
                            Edge::Below => (ax + along(w, aw), ay + ah),
                            Edge::Above => (ax + along(w, aw), ay - h),
                        }
                    }),
                };
            }
        }
        for (at, screen) in all.iter_mut().zip(&self.screens) {
            if !screen.on {
                *at = None;
            }
        }
        if self.overlaps(&all, &sizes) {
            // Two were put on the same side of one: a plain row always works.
            let mut x = 0;
            for (i, at) in all.iter_mut().enumerate().filter(|(_, at)| at.is_some()) {
                *at = Some((x, 0));
                x += sizes[i].0;
            }
        }
        let left = all.iter().flatten().map(|p| p.0).min().unwrap_or(0);
        let top = all.iter().flatten().map(|p| p.1).min().unwrap_or(0);
        for at in all.iter_mut().flatten() {
            *at = (at.0 - left, at.1 - top);
        }
        all
    }

    fn overlaps(&self, at: &[Option<(i32, i32)>], sizes: &[(i32, i32)]) -> bool {
        let on: Vec<_> = at
            .iter()
            .zip(sizes)
            .filter_map(|(p, s)| Some(((*p)?, *s)))
            .collect();
        on.iter().enumerate().any(|(i, ((x, y), (w, h)))| {
            on[i + 1..].iter().any(|((x2, y2), (w2, h2))| {
                *x < x2 + w2 && *x2 < x + w && *y < y2 + h2 && *y2 < y + h
            })
        })
    }

    /// Makes `i` the screen the others are placed around.
    fn set_primary(&mut self, i: usize) {
        let positions: Vec<_> = self
            .positions()
            .into_iter()
            .map(|p| p.unwrap_or((i32::MIN / 4, 0)))
            .collect();
        self.primary = i;
        self.relate(&positions);
    }

    /// Sizes every screen has, largest first.
    fn shared_sizes(&self) -> Vec<(i32, i32)> {
        let has = |s: &Screen, size| s.modes.iter().any(|m| m.size == size);
        let Some(first) = self.screens.first() else {
            return Vec::new();
        };
        let mut sizes: Vec<_> = first.modes.iter().map(|m| m.size).collect();
        sizes.retain(|size| self.screens.iter().all(|s| has(s, *size)));
        sizes.sort_by_key(|(w, h)| std::cmp::Reverse((w * h, *w)));
        sizes.dedup();
        sizes
    }

    fn set_mirror(&mut self, on: bool) {
        self.mirror = on;
        if !on {
            // They were all at the same place.
            let primary = self.primary;
            for (i, screen) in self.screens.iter_mut().enumerate() {
                screen.beside = (i != primary).then_some((primary, Edge::Right, 0));
            }
            return;
        }
        if let Some(size) = self.shared_sizes().first().copied() {
            self.set_shared(size);
        }
    }

    /// Gives every screen the same size, scale and orientation.
    fn set_shared(&mut self, size: (i32, i32)) {
        let transform = self.screens.get(self.primary).map_or(0, |s| s.transform);
        for screen in &mut self.screens {
            screen.on = true;
            screen.transform = transform;
            if let Some(mode) = best(&screen.modes, size, None) {
                screen.set_mode(mode);
            }
        }
        let scale = self.screens.get(self.primary).map_or(1.0, |s| s.scale);
        for screen in &mut self.screens {
            screen.scale = scale;
        }
    }

    /// The arguments of `ApplyMonitorsConfig`.
    fn args(&self) -> Variant {
        type Monitor = (String, String, HashMap<String, Variant>);
        let monitor = |s: &Screen| -> Option<Monitor> {
            let mut options = HashMap::new();
            if let Some(on) = s.underscan {
                options.insert("underscanning".into(), on.to_variant());
            }
            if let Some(on) = s.hdr {
                options.insert("color-mode".into(), u32::from(on).to_variant());
            }
            Some((s.spec.0.clone(), s.mode()?.id.clone(), options))
        };
        type Logical = (i32, i32, f64, u32, bool, Vec<Monitor>);
        let logicals: Vec<Logical> = if self.mirror {
            let primary = &self.screens[self.primary];
            let all = self.screens.iter().filter_map(monitor).collect();
            vec![(0, 0, primary.scale, primary.transform, true, all)]
        } else {
            let at = self.positions();
            let one = |(i, s): (usize, &Screen)| {
                let (x, y) = at[i]?;
                Some((
                    x,
                    y,
                    s.scale,
                    s.transform,
                    i == self.primary,
                    vec![monitor(s)?],
                ))
            };
            self.screens.iter().enumerate().filter_map(one).collect()
        };
        let mut options = HashMap::new();
        if self.sends_mode {
            let mode: u32 = if self.logical { 1 } else { 2 };
            options.insert("layout-mode".to_owned(), mode.to_variant());
        }
        // Method 2 keeps the layout, once the person confirms that they can see it.
        (self.serial, 2u32, logicals, options).to_variant()
    }
}

/// Whether a screen can hide itself from people beside it, and if so, whether that can be changed.
pub fn privacy_screen(t: &Tuna) -> Option<bool> {
    let config = t.bus.objects(DISPLAYS, DISPLAYS.name).next()?;
    let state: Variant = config.get(crate::bus::ANSWER)?;
    let monitors = state.try_child_value(1)?;
    let locks = monitors.iter().filter_map(|m| {
        let options = dictionary(&m.try_child_value(2)?);
        let (_, locked): (bool, bool) = options.get("privacy-screen-state")?.get()?;
        Some(!locked)
    });
    locks.reduce(|a, b| a || b)
}

fn screen(m: &Variant) -> Option<Screen> {
    let spec: Spec = m.try_child_value(0)?.get()?;
    let options = dictionary(&m.try_child_value(2)?);
    let mut current = None;
    let mut preferred = 0;
    let modes: Vec<Mode> = m
        .try_child_value(1)?
        .iter()
        .enumerate()
        .filter_map(|(i, m)| {
            let flags = dictionary(&m.child_value(6));
            let flag = |name: &str| flags.get(name).and_then(|v| v.get()).unwrap_or(false);
            if flag("is-current") {
                current = Some(i);
            }
            if flag("is-preferred") {
                preferred = i;
            }
            let rate = flags
                .get("refresh-rate-mode")
                .and_then(|v| v.get::<String>());
            Some(Mode {
                id: m.child_value(0).get()?,
                size: (m.child_value(1).get()?, m.child_value(2).get()?),
                refresh: m.child_value(3).get()?,
                preferred_scale: m.child_value(4).get()?,
                scales: m.child_value(5).get()?,
                variable: rate.as_deref() == Some("variable"),
                interlaced: flag("is-interlaced"),
            })
        })
        .collect();
    let mode = current.unwrap_or(preferred);
    let colors: Vec<u32> = options
        .get("supported-color-modes")
        .and_then(|v| v.get())
        .unwrap_or_default();
    let color: u32 = options.get("color-mode").and_then(|v| v.get()).unwrap_or(0);
    let name = options.get("display-name").and_then(|v| v.get::<String>());
    Some(Screen {
        name: name.unwrap_or_else(|| spec.0.clone()),
        builtin: options
            .get("is-builtin")
            .and_then(|v| v.get())
            .unwrap_or(false),
        on: false,
        mode,
        scale: modes.get(mode).map_or(1.0, |m| m.preferred_scale),
        transform: 0,
        beside: None,
        underscan: options.get("is-underscanning").and_then(|v| v.get()),
        hdr: colors.contains(&1).then_some(color == 1),
        spec,
        modes,
    })
}

/// The mode of this size closest to a refresh rate, or the fastest.
fn best(modes: &[Mode], size: (i32, i32), rate: Option<(f64, bool)>) -> Option<usize> {
    let of_size = modes.iter().enumerate().filter(|(_, m)| m.size == size);
    let rank = |m: &Mode| match rate {
        Some((refresh, variable)) => (
            m.variable == variable,
            !m.interlaced,
            -(m.refresh - refresh).abs(),
        ),
        None => (!m.variable, !m.interlaced, m.refresh),
    };
    let better = |a: &(usize, &Mode), b: &(usize, &Mode)| {
        let (a, b) = (rank(a.1), rank(b.1));
        a.0.cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.total_cmp(&b.2))
    };
    of_size.max_by(better).map(|(i, _)| i)
}

fn current(bus: &Bus) -> Option<Layout> {
    Layout::read(bus.object(DISPLAYS, PATH, INTERFACE)?.raw(ANSWER)?)
}

/// Every screen, as settings name it (vendor, product, serial number, connector), and its name.
pub fn screens(bus: &Bus) -> Vec<(Vec<String>, String)> {
    let screens = current(bus).map(|l| l.screens).unwrap_or_default();
    let one = |s: Screen| {
        let (connector, vendor, product, serial) = s.spec;
        let name = format!("{} ({connector})", s.name);
        (vec![vendor, product, serial, connector], name)
    };
    screens.into_iter().map(one).collect()
}

/// The layout to show: the edited one while it is based on what is there.
fn shown(t: &Tuna) -> Option<(Layout, bool)> {
    let now = current(&t.bus)?;
    match &t.displays.draft {
        Some(draft) if draft.serial == now.serial && *draft != now => Some((draft.clone(), true)),
        _ => Some((now, false)),
    }
}

/// Changes the draft, starting it if there is none.
fn edit(t: &mut Tuna, f: impl FnOnce(&mut Layout)) {
    if let Some((mut layout, _)) = shown(t) {
        f(&mut layout);
        t.displays.draft = Some(layout);
    }
}

fn apply(t: &mut Tuna) {
    let Some(draft) = t.displays.draft.clone() else {
        return;
    };
    let call = Call::new(DISPLAYS, PATH, INTERFACE, "ApplyMonitorsConfig");
    let call = Call {
        args: Some(draft.args()),
        ..call
    };
    t.bus.call(call, |t, answer, ev| match answer {
        Ok(_) => t.displays.draft = None,
        Err(why) => {
            eprintln!("tuna-settings: screens: {why}");
            ev.toast("The screens can’t show that layout");
        }
    });
}

fn change(i: usize, f: impl Fn(&mut Screen) + 'static) -> impl Fn(&mut Tuna, &mut Event<'_>) {
    move |t, _| {
        edit(t, |l| {
            if let Some(screen) = l.screens.get_mut(i) {
                f(screen);
            }
        });
    }
}

pub fn panel(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let night = PreferencesGroup::new().row(
        NavigationRow::new("open-night-light", "Night Light")
            .value(if t.settings.bool(keys::ENABLED) {
                "On"
            } else {
                "Off"
            })
            .visible(t.settings.has(keys::ENABLED))
            .on_activated(|t: &mut Tuna, ev| t.open("night-light", ev)),
    );
    let Some((layout, edited)) = shown(t) else {
        return page
            .group(
                PreferencesGroup::new()
                    .description("The compositor doesn’t say which screens there are."),
            )
            .group(night);
    };
    let page = if edited {
        page.header_start(
            Button::new("displays-cancel", "Cancel")
                .on_press(|t: &mut Tuna, _| t.displays.draft = None),
        )
        .header_end(
            Button::new("displays-apply", "Apply")
                .style(ButtonStyle::Suggested)
                .on_press(|t: &mut Tuna, _| apply(t)),
        )
    } else {
        page
    };
    let several = layout.screens.len() > 1;
    let page = if several {
        page.group(together(&layout))
    } else {
        page
    };
    let page = if layout.mirror {
        page.group(mirrored(&layout))
    } else {
        layout
            .screens
            .iter()
            .enumerate()
            .fold(page, |page, (i, screen)| {
                page.group(screen_group(&layout, i, screen, several))
            })
    };
    page.group(night)
}

/// How several screens are used together.
fn together(layout: &Layout) -> PreferencesGroup<Tuna> {
    let on = layout.screens.iter().filter(|s| s.on).count();
    let mode = ToggleGroup::new(
        "displays-mode",
        "Multiple Displays",
        [("join", "Join"), ("mirror", "Mirror")],
    )
    .active(if layout.mirror { "mirror" } else { "join" })
    .enabled(layout.mirror || !layout.shared_sizes().is_empty())
    .on_select(|t: &mut Tuna, id, _| edit(t, |l| l.set_mirror(id == "mirror")));
    let names = layout.screens.iter().enumerate().filter(|(_, s)| s.on);
    let names = names.map(|(i, s)| Choice::new(i.to_string(), numbered(layout, i, s)));
    let group = PreferencesGroup::new()
        .title("Multiple Displays")
        .row(ActionRow::new("displays-together", "Use Them To").toggle_group(mode));
    if layout.mirror {
        return group;
    }
    group.widget(Arrangement(layout.clone())).row(
        ComboRow::new("displays-primary", "Primary Display", names)
            .subtitle("Contains top bar and Activities")
            .selected(layout.primary.to_string())
            .visible(on > 1)
            .on_select(|t: &mut Tuna, id, _| {
                if let Ok(i) = id.parse() {
                    edit(t, |l| l.set_primary(i));
                }
            }),
    )
}

fn numbered(layout: &Layout, i: usize, screen: &Screen) -> String {
    if layout.screens.len() > 1 {
        format!("{} {}", i + 1, screen.name)
    } else {
        screen.name.clone()
    }
}

fn size_name((w, h): (i32, i32)) -> String {
    let divisor = {
        let (mut a, mut b) = (w.max(1), h.max(1));
        while b != 0 {
            (a, b) = (b, a % b);
        }
        a
    };
    let ratio = match (w / divisor, h / divisor) {
        (8, 5) => " (16:10)".into(),
        (a, b) if a <= 64 && b <= 32 => format!(" ({a}:{b})"),
        _ => String::new(),
    };
    format!("{w} × {h}{ratio}")
}

fn sizes(modes: &[Mode]) -> Vec<(i32, i32)> {
    let mut all: Vec<_> = modes.iter().map(|m| m.size).collect();
    all.sort_by_key(|(w, h)| std::cmp::Reverse((w * h, *w)));
    all.dedup();
    all
}

fn size_row(key: String, sizes: &[(i32, i32)], now: (i32, i32)) -> ComboRow<Tuna> {
    let choice = |s: &(i32, i32)| Choice::new(format!("{}x{}", s.0, s.1), size_name(*s));
    ComboRow::new(key, "Resolution", sizes.iter().map(choice))
        .selected(format!("{}x{}", now.0, now.1))
}

fn parse_size(id: &str) -> Option<(i32, i32)> {
    let (w, h) = id.split_once('x')?;
    Some((w.parse().ok()?, h.parse().ok()?))
}

fn mirrored(layout: &Layout) -> PreferencesGroup<Tuna> {
    let now = layout.screens[layout.primary]
        .mode()
        .map_or((0, 0), |m| m.size);
    let row = size_row("mirror-size".into(), &layout.shared_sizes(), now);
    PreferencesGroup::new().row(row.on_select(|t: &mut Tuna, id, _| {
        if let Some(size) = parse_size(&id) {
            edit(t, |l| l.set_shared(size));
        }
    }))
}

fn screen_group(
    layout: &Layout,
    i: usize,
    screen: &Screen,
    several: bool,
) -> PreferencesGroup<Tuna> {
    let key = |name: &str| format!("screen{i}-{name}");
    let last = layout.screens.iter().filter(|s| s.on).count() == 1;
    let on = screen.on;
    let mut group = PreferencesGroup::new().title(numbered(layout, i, screen));
    if several {
        group = group.row(
            SwitchRow::new(key("on"), "Use This Display")
                .active(on)
                // Something has to show this window.
                .enabled(!(on && last))
                .on_toggle(move |t: &mut Tuna, on, _| {
                    edit(t, |l| {
                        l.screens[i].on = on;
                        if !on && l.primary == i {
                            let next = l.screens.iter().position(|s| s.on);
                            l.set_primary(next.unwrap_or(i));
                        }
                    });
                }),
        );
    }
    let Some(mode) = screen.mode() else {
        return group;
    };
    if let Some((beside, edge, _)) = screen.beside.filter(|_| several) {
        let others = layout
            .screens
            .iter()
            .enumerate()
            .filter(|(j, s)| *j != i && s.on && !follows(layout, *j, i));
        let choices: Vec<_> = others
            .flat_map(|(j, s)| {
                Edge::ALL.iter().enumerate().map(move |(e, (_, name))| {
                    Choice::new(
                        format!("{j}-{e}"),
                        format!("{name} {}", numbered(layout, j, s)),
                    )
                })
            })
            .collect();
        let edge = Edge::ALL.iter().position(|(e, _)| *e == edge).unwrap_or(0);
        group = group.row(
            ComboRow::new(key("place"), "Position", choices)
                .selected(format!("{beside}-{edge}"))
                .visible(on)
                .on_select(move |t: &mut Tuna, id, _| {
                    let place = id.split_once('-').and_then(|(j, e)| {
                        Some((
                            j.parse().ok()?,
                            Edge::ALL.get(e.parse::<usize>().ok()?)?.0,
                            0,
                        ))
                    });
                    if let Some(place) = place {
                        edit(t, |l| l.screens[i].beside = Some(place));
                    }
                }),
        );
    }
    let turns = [
        ("0", "Landscape"),
        ("1", "Portrait Right"),
        ("3", "Portrait Left"),
        ("2", "Landscape (Flipped)"),
    ];
    let same_size = || screen.modes.iter().filter(|m| m.size == mode.size);
    let mut rates: Vec<_> = same_size()
        .filter(|m| m.variable == mode.variable)
        .collect();
    rates.sort_by(|a, b| b.refresh.total_cmp(&a.refresh));
    rates.dedup_by(|a, b| (a.refresh - b.refresh).abs() < 0.005 && a.interlaced == b.interlaced);
    let rates: Vec<_> = rates
        .iter()
        .map(|m| {
            let kind = if m.interlaced { "i" } else { "" };
            Choice::new(m.id.clone(), format!("{:.2} Hz{kind}", m.refresh))
        })
        .collect();
    // The same rate can have several modes; the one that stands for it is selected.
    let rate = same_size()
        .filter(|m| m.variable == mode.variable && m.interlaced == mode.interlaced)
        .filter(|m| (m.refresh - mode.refresh).abs() < 0.005)
        .find(|m| {
            rates.iter().any(|c| {
                *c == Choice::new(
                    m.id.clone(),
                    format!("{:.2} Hz{}", m.refresh, if m.interlaced { "i" } else { "" }),
                )
            })
        })
        .map_or_else(|| mode.id.clone(), |m| m.id.clone());
    let variable = same_size().any(|m| m.variable) && same_size().any(|m| !m.variable);
    let percent = |s: &f64| Choice::new(format!("{s:.4}"), format!("{:.0} %", s * 100.0));
    let several_rates = rates.len() > 1;
    group
        .row(
            ComboRow::new(key("turn"), "Orientation", turns)
                .selected(screen.transform.to_string())
                .visible(on)
                .on_select(move |t: &mut Tuna, id, ev| {
                    change(i, move |s| s.transform = id.parse().unwrap_or(0))(t, ev);
                }),
        )
        .row(
            size_row(key("size"), &sizes(&screen.modes), mode.size)
                .visible(on)
                .on_select(move |t: &mut Tuna, id, ev| {
                    change(i, move |s| {
                        let mode = parse_size(&id).and_then(|size| best(&s.modes, size, None));
                        if let Some(mode) = mode {
                            s.set_mode(mode);
                        }
                    })(t, ev);
                }),
        )
        .row(
            SwitchRow::new(key("vrr"), "Variable Refresh Rate")
                .active(mode.variable)
                .visible(on && variable)
                .on_toggle(move |t: &mut Tuna, on, ev| {
                    change(i, move |s| {
                        let now = s.mode().map(|m| (m.size, m.refresh));
                        let mode =
                            now.and_then(|(size, rate)| best(&s.modes, size, Some((rate, on))));
                        if let Some(mode) = mode {
                            s.set_mode(mode);
                        }
                    })(t, ev);
                }),
        )
        .row(
            ComboRow::new(key("rate"), "Refresh Rate", rates)
                .selected(rate)
                .visible(on && several_rates)
                .on_select(move |t: &mut Tuna, id, ev| {
                    change(i, move |s| {
                        if let Some(mode) = s.modes.iter().position(|m| m.id == id) {
                            s.set_mode(mode);
                        }
                    })(t, ev);
                }),
        )
        .row(
            SwitchRow::new(key("hdr"), "HDR (High Dynamic Range)")
                .active(screen.hdr == Some(true))
                .visible(on && screen.hdr.is_some())
                .on_toggle(move |t: &mut Tuna, on, ev| change(i, move |s| s.hdr = Some(on))(t, ev)),
        )
        .row(
            SwitchRow::new(key("tv"), "Adjust for TV")
                .active(screen.underscan == Some(true))
                .visible(on && !screen.builtin && screen.underscan.is_some())
                .on_toggle(move |t: &mut Tuna, on, ev| {
                    change(i, move |s| s.underscan = Some(on))(t, ev)
                }),
        )
        .row(
            ComboRow::new(key("scale"), "Scale", mode.scales.iter().map(percent))
                .selected(
                    mode.scales
                        .iter()
                        .min_by(|a, b| {
                            (*a - screen.scale)
                                .abs()
                                .total_cmp(&(*b - screen.scale).abs())
                        })
                        .map_or_else(String::new, |s| format!("{s:.4}")),
                )
                .visible(on && mode.scales.len() > 1)
                .on_select(move |t: &mut Tuna, id, ev| {
                    change(i, move |s| {
                        // The exact value: the compositor refuses a rounded one.
                        let exact = s.mode().and_then(|m| {
                            m.scales.iter().copied().find(|s| format!("{s:.4}") == id)
                        });
                        s.scale = exact.unwrap_or(s.scale);
                    })(t, ev);
                }),
        )
}

/// Whether screen `j` is placed by way of screen `i`.
fn follows(layout: &Layout, mut j: usize, i: usize) -> bool {
    for _ in 0..layout.screens.len() {
        match layout.screens[j].beside {
            Some((next, ..)) if next == i => return true,
            Some((next, ..)) => j = next,
            None => return false,
        }
    }
    false
}

/// A picture of how the screens lie.
struct Arrangement(Layout);

impl Widget<Tuna> for Arrangement {
    fn build(self: Box<Self>, b: &mut Build<'_, Tuna>) -> El {
        const HEIGHT: f32 = 160.0;
        let s = &b.style;
        let layout = &self.0;
        let at = layout.positions();
        let sizes: Vec<_> = layout
            .screens
            .iter()
            .map(|s| s.size(layout.logical))
            .collect();
        let ends = |f: fn((i32, i32), (i32, i32)) -> i32| {
            let on = at
                .iter()
                .zip(&sizes)
                .filter_map(|(p, s)| Some(f((*p)?, *s)));
            on.max().unwrap_or(1).max(1) as f32
        };
        let (w, h) = (ends(|p, s| p.0 + s.0), ends(|p, s| p.1 + s.1));
        let zoom = (HEIGHT / h).min(420.0 / w);
        let mut board = el().size(w * zoom, h * zoom);
        for (i, (at, size)) in at.iter().zip(&sizes).enumerate() {
            let Some((x, y)) = at else { continue };
            let primary = i == layout.primary;
            let (fill, fg) = if primary {
                (s.accent_bg, s.accent_fg)
            } else {
                (s.tint(0.12), s.fg)
            };
            board = board.child(
                col()
                    .absolute(*x as f32 * zoom + 1.5, *y as f32 * zoom + 1.5)
                    .size(size.0 as f32 * zoom - 3.0, size.1 as f32 * zoom - 3.0)
                    .center()
                    .radius(6.0)
                    .fill(fill)
                    .child(
                        text((i + 1).to_string())
                            .font(s.title_2())
                            .color(fg)
                            .align(Align::Center),
                    ),
            );
        }
        col().w_full().center().py(18.0).a11y_hidden().child(board)
    }
}

/// Hours since midnight as a time of day.
fn clock(hours: f64) -> String {
    let minutes = (hours * 60.0).round() as i64;
    format!(
        "{:02}:{:02}",
        minutes.div_euclid(60) % 24,
        minutes.rem_euclid(60)
    )
}

/// A time of day, such as "20:30", "8:30 pm" or "20", as hours since midnight.
pub fn hours(text: &str) -> Option<f64> {
    let text = text.trim().to_lowercase();
    let (digits, add) = match (text.strip_suffix("pm"), text.strip_suffix("am")) {
        (Some(t), _) => (t, Some(12.0)),
        (_, Some(t)) => (t, Some(0.0)),
        _ => (text.as_str(), None),
    };
    let (h, m) = digits
        .trim()
        .split_once([':', '.'])
        .unwrap_or((digits.trim(), "0"));
    let (h, m): (u8, u8) = (h.parse().ok()?, m.parse().ok()?);
    let limit = if add.is_some() { 12 } else { 23 };
    (h <= limit && m < 60).then_some(())?;
    let h = f64::from(if add.is_some() { h % 12 } else { h });
    Some(h + add.unwrap_or(0.0) + f64::from(m) / 60.0)
}

pub fn night_light(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let s = &t.settings;
    let on = s.bool(keys::ENABLED);
    let color = t.bus.object(NIGHT_LIGHT, COLOR_PATH, COLOR);
    let paused = on && color.is_some_and(|c| c.bool("DisabledUntilTomorrow"));
    let page = if paused {
        let again = Button::new("night-again", "Restart Filter").on_press(|t: &mut Tuna, _| {
            let call = Call::set(
                NIGHT_LIGHT,
                COLOR_PATH,
                COLOR,
                "DisabledUntilTomorrow",
                false,
            );
            t.bus.tell(call, "Couldn’t turn Night Light on again");
        });
        page.banner("Temporarily Disabled Until Tomorrow", Some(again))
    } else {
        page
    };
    let automatic = s.bool(keys::AUTOMATIC);
    // The sun's times are known once the compositor knows where it is.
    let sun = color.and_then(|c| Some((c.get::<f64>("Sunset")?, c.get::<f64>("Sunrise")?)));
    let sun = sun.filter(|(set, rise)| *set >= 0.0 && *rise >= 0.0);
    let time = |key: Key, title: &str| {
        EntryRow::new(id(key), title)
            .text(clock(s.number(key)))
            .visible(on && !automatic && s.has(key))
            .enabled(s.is_writable(key))
            .on_apply(move |t: &mut Tuna, text, ev| match hours(&text) {
                Some(hours) => t.set(ev, |s| s.set_number(key, hours)),
                None => ev.toast("Write a time such as 20:30"),
            })
    };
    let warmth = keys::TEMPERATURE;
    page.group(
        PreferencesGroup::new()
            .description(
                "Night light makes the screen color warmer. This can help to prevent eye strain \
                 and sleeplessness.",
            )
            .row(SwitchRow::new(id(keys::ENABLED), "Night Light").bind(s, keys::ENABLED)),
    )
    .group(
        PreferencesGroup::new()
            .row(
                ComboRow::new(
                    id(keys::AUTOMATIC),
                    "Schedule",
                    [("sun", "Sunset to Sunrise"), ("manual", "Manual Schedule")],
                )
                .subtitle(match sun {
                    Some((set, rise)) if automatic => {
                        format!("From {} to {}", clock(set), clock(rise))
                    }
                    _ => String::new(),
                })
                .selected(if automatic { "sun" } else { "manual" })
                .visible(on && s.has(keys::AUTOMATIC))
                .enabled(s.is_writable(keys::AUTOMATIC))
                .on_select(|t: &mut Tuna, id, ev| {
                    t.set(ev, |s| s.set_bool(keys::AUTOMATIC, id == "sun"))
                }),
            )
            .row(time(keys::FROM, "From"))
            .row(time(keys::TO, "To"))
            .row(
                // Warmer to the right, which is a lower temperature.
                SliderRow::new(id(warmth), "Color Temperature", 1700.0, 4700.0)
                    .value(1700.0 + 4700.0 - s.number(warmth))
                    .ends("Less Warm", "More Warm")
                    .visible(on && s.has(warmth))
                    .enabled(s.is_writable(warmth))
                    .on_change(move |t: &mut Tuna, value, ev| {
                        t.set(ev, |s| s.set_number(warmth, 1700.0 + 4700.0 - value));
                        // Shows it for a few seconds even in daylight.
                        let preview =
                            Call::new(NIGHT_LIGHT, COLOR_PATH, COLOR, "NightLightPreview");
                        t.bus.call(preview.args((5u32,)), |_, _, _| {});
                    }),
            ),
    )
}

/// What `GetCurrentState` answers for a laptop with a monitor on its right.
#[cfg(test)]
pub fn sample() -> Variant {
    type Flags = HashMap<String, Variant>;
    let flags = |all: &[&str]| -> Flags {
        all.iter()
            .map(|f| ((*f).to_owned(), true.to_variant()))
            .collect()
    };
    let mode = |id: &str, w: i32, h: i32, hz: f64, scales: Vec<f64>, f: &[&str]| {
        (id.to_owned(), w, h, hz, 1.0f64, scales, flags(f))
    };
    let spec = |c: &str| (c.to_owned(), "V".to_owned(), "P".to_owned(), "1".to_owned());
    let name = |n: &str, more: &[&str]| {
        let mut f = flags(more);
        f.insert("display-name".into(), n.to_variant());
        f
    };
    let laptop = vec![
        mode(
            "1920x1200@60",
            1920,
            1200,
            60.0,
            vec![1.0, 1.25, 2.0],
            &["is-current", "is-preferred"],
        ),
        mode("1920x1080@60", 1920, 1080, 60.0, vec![1.0], &[]),
    ];
    let monitor = vec![
        mode(
            "2560x1440@144",
            2560,
            1440,
            144.0,
            vec![1.0, 1.25],
            &["is-current"],
        ),
        mode("2560x1440@60", 2560, 1440, 60.0, vec![1.0, 1.25], &[]),
        mode("1920x1080@60", 1920, 1080, 60.0, vec![1.0], &[]),
    ];
    let logical = |x: i32, scale: f64, primary: bool, c: &str| {
        (x, 0i32, scale, 0u32, primary, vec![spec(c)], Flags::new())
    };
    (
        7u32,
        vec![
            (
                spec("eDP-1"),
                laptop,
                name("Built-in display", &["is-builtin"]),
            ),
            (spec("DP-1"), monitor, name("Monitor 27″", &[])),
        ],
        vec![
            logical(0, 1.25, true, "eDP-1"),
            logical(1536, 1.0, false, "DP-1"),
        ],
        HashMap::from([("layout-mode".to_owned(), 1u32.to_variant())]),
    )
        .to_variant()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout() -> Layout {
        Layout::read(&sample()).expect("a valid state")
    }

    #[test]
    fn unchanged_layouts_go_back_as_they_came() {
        let l = layout();
        assert_eq!(l.positions(), [Some((0, 0)), Some((1536, 0))]);
        let args = l.args();
        assert_eq!(args.type_().as_str(), "(uua(iiduba(ssa{sv}))a{sv})");
        let first = args.child_value(2).child_value(0);
        assert_eq!(first.child_value(2).get::<f64>(), Some(1.25));
        assert_eq!(
            first.child_value(5).child_value(0).child_value(1).str(),
            Some("1920x1200@60")
        );
    }

    #[test]
    fn neighbours_stay_together() {
        let mut l = layout();
        l.screens[0].scale = 1.0;
        assert_eq!(l.positions(), [Some((0, 0)), Some((1920, 0))]);
        l.screens[1].beside = Some((0, Edge::Above, 0));
        assert_eq!(l.positions(), [Some((0, 1440)), Some((0, 0))]);
        l.set_primary(1);
        assert_eq!(l.positions(), [Some((0, 1440)), Some((0, 0))]);
        assert!(l.screens[1].beside.is_none());
        l.screens[1].on = false;
        assert_eq!(l.positions(), [Some((0, 0)), None]);
    }

    #[test]
    fn same_side_twice_makes_a_row() {
        let mut l = layout();
        let mut third = l.screens[1].clone();
        third.beside = Some((0, Edge::Right, 0));
        l.screens.push(third);
        assert_eq!(
            l.positions(),
            [Some((0, 0)), Some((1536, 0)), Some((1536 + 2560, 0))]
        );
    }

    #[test]
    fn mirrors_at_a_shared_size() {
        let mut l = layout();
        assert_eq!(l.shared_sizes(), [(1920, 1080)]);
        l.set_mirror(true);
        let args = l.args();
        assert_eq!(args.child_value(2).n_children(), 1);
        assert_eq!(
            args.child_value(2)
                .child_value(0)
                .child_value(5)
                .n_children(),
            2
        );
        l.set_mirror(false);
        assert_eq!(l.positions(), [Some((0, 0)), Some((1920, 0))]);
    }

    #[test]
    fn times() {
        assert_eq!(clock(20.5), "20:30");
        assert_eq!(clock(23.9999), "00:00");
        assert_eq!(hours("20:30"), Some(20.5));
        assert_eq!(hours("8:30 PM"), Some(20.5));
        assert_eq!(hours("12am"), Some(0.0));
        assert_eq!(
            (hours("24:00"), hours("x"), hours("13 pm")),
            (None, None, None)
        );
        assert_eq!(size_name((1920, 1200)), "1920 × 1200 (16:10)");
    }
}
