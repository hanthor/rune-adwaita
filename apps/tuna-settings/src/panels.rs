//! Every panel of the app.

use adw::prelude::*;
use adw::{Accent, Build};
use rune::{El, col, el, row};

use crate::keys::*;
use crate::{Tuna, about, bluetooth, network, proxy};

/// One panel, or a page inside one.
pub struct Panel {
    pub id: &'static str,
    pub title: &'static str,
    pub icon: &'static str,
    /// The panel a page is inside.
    pub parent: Option<&'static str>,
    pub kind: Kind,
}

pub enum Kind {
    /// Built here.
    Page(fn(&Tuna, Page<Tuna>) -> Page<Tuna>),
    /// Not remade yet: says what it is for, and opens GNOME Settings.
    Gnome(&'static str),
}

const fn page(
    id: &'static str,
    title: &'static str,
    icon: &'static str,
    f: fn(&Tuna, Page<Tuna>) -> Page<Tuna>,
) -> Panel {
    Panel {
        id,
        title,
        icon,
        parent: None,
        kind: Kind::Page(f),
    }
}

const fn sub(
    parent: &'static str,
    id: &'static str,
    title: &'static str,
    f: fn(&Tuna, Page<Tuna>) -> Page<Tuna>,
) -> Panel {
    Panel {
        id,
        title,
        icon: "",
        parent: Some(parent),
        kind: Kind::Page(f),
    }
}

const fn gnome(
    id: &'static str,
    title: &'static str,
    icon: &'static str,
    about: &'static str,
) -> Panel {
    Panel {
        id,
        title,
        icon,
        parent: None,
        kind: Kind::Gnome(about),
    }
}

/// The panels, in the sidebar's sections.
pub const SECTIONS: &[&[Panel]] = &[
    &[
        page("wifi", "Wi-Fi", "network-wireless-symbolic", network::wifi),
        sub("wifi", "wifi-saved", "Saved Networks", network::wifi_saved),
        page(
            "network",
            "Network",
            "network-wired-symbolic",
            network::network,
        ),
        sub("network", "proxy", "Proxy", proxy::page),
        page(
            "bluetooth",
            "Bluetooth",
            "bluetooth-active-symbolic",
            bluetooth::panel,
        ),
    ],
    &[
        page("tuna", "Tuna Desktop", "applications-system-symbolic", tuna),
        page(
            "windows",
            "Windows & Workspaces",
            "focus-windows-symbolic",
            windows,
        ),
        sub("windows", "scrolling", "Scrolling Layout", scrolling),
        page("dock", "Dock", "view-app-grid-symbolic", dock),
        sub("dock", "dock-behavior", "Dock Behavior", dock_behavior),
        page(
            "appearance",
            "Appearance",
            "preferences-desktop-appearance-symbolic",
            appearance,
        ),
        sub("appearance", "blur", "Blur", blur_page),
    ],
    &[
        gnome(
            "display",
            "Displays",
            "video-display-symbolic",
            "screens, resolution and night light",
        ),
        gnome(
            "sound",
            "Sound",
            "audio-speakers-symbolic",
            "speakers, microphones and volume",
        ),
        page("power", "Power", "battery-good-symbolic", power_page),
    ],
    &[
        gnome(
            "applications",
            "Apps",
            "preferences-desktop-apps-symbolic",
            "app permissions and default apps",
        ),
        page(
            "notifications",
            "Notifications",
            "preferences-system-notifications-symbolic",
            notifications_page,
        ),
        page("search", "Search", "edit-find-symbolic", search),
        gnome(
            "online-accounts",
            "Online Accounts",
            "goa-panel-symbolic",
            "cloud accounts",
        ),
        gnome(
            "sharing",
            "Sharing",
            "folder-publicshare-symbolic",
            "file and media sharing",
        ),
    ],
    &[
        page(
            "mouse",
            "Mouse & Touchpad",
            "input-mouse-symbolic",
            mouse_page,
        ),
        page(
            "keyboard",
            "Keyboard",
            "input-keyboard-symbolic",
            keyboard_page,
        ),
        sub("keyboard", "shortcuts", "Keyboard Shortcuts", shortcuts),
        gnome(
            "color",
            "Color Management",
            "preferences-color-symbolic",
            "color profiles",
        ),
        gnome(
            "printers",
            "Printers",
            "printer-symbolic",
            "printers and print jobs",
        ),
    ],
    &[
        page(
            "accessibility",
            "Accessibility",
            "preferences-desktop-accessibility-symbolic",
            accessibility,
        ),
        page(
            "privacy",
            "Privacy & Security",
            "preferences-system-privacy-symbolic",
            privacy_page,
        ),
        page(
            "datetime",
            "Date & Time",
            "preferences-system-time-symbolic",
            date_time,
        ),
        gnome(
            "users",
            "Users",
            "system-users-symbolic",
            "accounts and passwords",
        ),
        page("about", "About", "help-about-symbolic", about_page),
    ],
];

/// The panel or inner page called `id`.
pub fn find(id: &str) -> Option<&'static Panel> {
    SECTIONS.iter().copied().flatten().find(|p| p.id == id)
}

/// What `gnome-control-center` calls a panel, where it differs.
pub fn gnome_name(id: &str) -> &str {
    if id == "users" { "system" } else { id }
}

fn group(title: &str) -> PreferencesGroup<Tuna> {
    PreferencesGroup::new().title(title)
}

fn switch(t: &Tuna, key: Key, title: &str) -> SwitchRow<Tuna> {
    SwitchRow::new(id(key), title).bind(&t.settings, key)
}

fn combo(t: &Tuna, key: Key, title: &str, choices: &[(&str, &str)]) -> ComboRow<Tuna> {
    ComboRow::new(id(key), title, choices.iter().copied()).bind(&t.settings, key)
}

fn spin(t: &Tuna, key: Key, title: &str, range: (f64, f64)) -> SpinRow<Tuna> {
    SpinRow::new(id(key), title, range.0, range.1).bind(&t.settings, key)
}

fn slider(
    t: &Tuna,
    key: Key,
    title: &str,
    range: (f64, f64),
    ends: (&str, &str),
) -> SliderRow<Tuna> {
    SliderRow::new(id(key), title, range.0, range.1)
        .bind(&t.settings, key)
        .ends(ends.0, ends.1)
}

fn open(id: &'static str) -> NavigationRow<Tuna> {
    let title = find(id).map_or(id, |p| p.title);
    NavigationRow::new(format!("open-{id}"), title)
        .on_activated(move |t: &mut Tuna, ev| t.open(id, ev))
}

/// A widget key unique among all settings.
pub fn id(key: Key) -> String {
    format!("{}.{}", key.schema, key.name)
}

/// A choice of times, in seconds. A value set elsewhere is offered as well.
fn time(t: &Tuna, key: Key, title: &str, times: &[f64], zero: &str) -> ComboRow<Tuna> {
    let now = t.settings.number(key);
    let mut times = times.to_vec();
    if t.settings.has(key) && !times.contains(&now) {
        times.push(now);
        times.sort_by(f64::total_cmp);
    }
    let choice = |s: &f64| {
        (
            s.to_string(),
            if *s == 0.0 { zero.into() } else { duration(*s) },
        )
    };
    ComboRow::new(
        id(key),
        title,
        times.iter().map(choice).map(|(i, l)| Choice::new(i, l)),
    )
    .bind_number(&t.settings, key)
}

fn duration(seconds: f64) -> String {
    let (n, unit) = match seconds {
        s if s >= 86400.0 && s % 86400.0 == 0.0 => (s / 86400.0, "day"),
        s if s >= 3600.0 && s % 3600.0 == 0.0 => (s / 3600.0, "hour"),
        s if s >= 60.0 && s % 60.0 == 0.0 => (s / 60.0, "minute"),
        s => (s, "second"),
    };
    format!("{n} {unit}{}", if n == 1.0 { "" } else { "s" })
}

fn tuna(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    if !t.settings.has(tuna_wm::LAYOUT) {
        return Page::status(
            "Tuna Desktop",
            StatusPage::new(
                "applications-system-symbolic",
                "Tuna Desktop Isn’t Installed",
            )
            .description("Its settings appear here and in the other panels once it is."),
        );
    }
    page.group(
        PreferencesGroup::new()
            .row(open("windows").subtitle("Tiling, scrolling and workspaces"))
            .row(open("dock").subtitle("Keep apps at the edge of the screen"))
            .row(open("blur").subtitle("Blur what is behind the shell")),
    )
    .group(
        group("Top Bar and Quick Settings")
            .row(
                switch(t, tray::ENABLED, "Tray Icons")
                    .subtitle("Show the icons of apps running in the background"),
            )
            .row(switch(t, top_bar::BATTERY_GAUGE, "Battery Gauge"))
            .row(
                switch(t, quick_settings::EDITABLE, "Editable Quick Settings")
                    .subtitle("Reorder and hide toggles"),
            )
            .row(switch(
                t,
                quick_settings::AUTO_BRIGHTNESS,
                "Automatic Brightness Toggle",
            ))
            .row(
                switch(t, caffeine::TOGGLE, "Caffeine Toggle")
                    .subtitle("Keep the screen on for a while"),
            )
            .row(combo(
                t,
                caffeine::INDICATOR,
                "Caffeine Icon",
                &[
                    ("only-active", "While Active"),
                    ("always", "Always"),
                    ("never", "Never"),
                ],
            ))
            .row(switch(t, caffeine::TIMER, "Caffeine Countdown"))
            .row(switch(t, caffeine::NOTIFY, "Caffeine Notifications"))
            .row(switch(t, caffeine::RESTORE, "Keep Caffeine On After Login")),
    )
    .group(
        PreferencesGroup::new().row(
            ExpanderRow::new("clipboard", "Clipboard History")
                .subtitle("Press Super+Shift+V to pick something you copied")
                .bind_enable(&t.settings, clipboard::ENABLED)
                .row(spin(t, clipboard::MAX_ITEMS, "Items to Keep", (1.0, 100.0)))
                .row(
                    spin(t, clipboard::MAX_AGE, "Forget After", (0.0, 1440.0))
                        .subtitle("Minutes; 0 keeps items until logout"),
                )
                .row(
                    spin(
                        t,
                        clipboard::SENSITIVE_AGE,
                        "Forget Passwords After",
                        (1.0, 60.0),
                    )
                    .subtitle("Minutes"),
                ),
        ),
    )
    .group(
        group("Apps and Session")
            .row(switch(t, restore::APPS, "Reopen Apps After Login"))
            .row(
                switch(t, app_menu::STORE_PAGES, "Open Store Pages")
                    .subtitle("App Details shows a Flatpak app’s own store page"),
            )
            .row(switch(t, screenshot::GRADIA, "Edit Screenshots in Gradia"))
            .row(
                SwitchRow::new(id(extensions::DISABLE_USER), "User Extensions")
                    .bind_inverted(&t.settings, extensions::DISABLE_USER),
            ),
    )
    .group(
        PreferencesGroup::new().row(
            ExpanderRow::new("updates", "Show Waiting Updates")
                .bind_enable(&t.settings, updates::ENABLED)
                .row(
                    ComboRow::new(
                        id(updates::INTERVAL),
                        "Check",
                        [
                            ("60", "Every Hour"),
                            ("360", "Every 6 Hours"),
                            ("1440", "Every Day"),
                            ("10080", "Every Week"),
                        ],
                    )
                    .bind_number(&t.settings, updates::INTERVAL),
                ),
        ),
    )
}

fn windows(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let s = &t.settings;
    let layout = s.string(tuna_wm::LAYOUT);
    let mode = |on: bool, title: &str, about: &str| {
        RadioRow::new(if on { "dynamic" } else { "fixed" }, title)
            .subtitle(about)
            .active(s.bool(mutter::DYNAMIC_WORKSPACES) == on)
            .visible(s.has(mutter::DYNAMIC_WORKSPACES))
            .enabled(s.is_writable(mutter::DYNAMIC_WORKSPACES))
            .on_activated(move |t: &mut Tuna, ev| {
                t.set(ev, |s| s.set_bool(mutter::DYNAMIC_WORKSPACES, on))
            })
    };
    let monitors = |on: bool, title: &str| {
        RadioRow::new(if on { "primary-only" } else { "all-displays" }, title)
            .active(s.bool(mutter::PRIMARY_ONLY) == on)
            .visible(s.has(mutter::PRIMARY_ONLY))
            .enabled(s.is_writable(mutter::PRIMARY_ONLY))
            .on_activated(move |t: &mut Tuna, ev| {
                t.set(ev, |s| s.set_bool(mutter::PRIMARY_ONLY, on))
            })
    };
    let switcher = |on: bool, title: &str| {
        RadioRow::new(
            if on {
                "current-workspace"
            } else {
                "all-workspaces"
            },
            title,
        )
        .active(s.bool(app_switcher::CURRENT_WORKSPACE) == on)
        .visible(s.has(app_switcher::CURRENT_WORKSPACE))
        .enabled(s.is_writable(app_switcher::CURRENT_WORKSPACE))
        .on_activated(move |t: &mut Tuna, ev| {
            t.set(ev, |s| s.set_bool(app_switcher::CURRENT_WORKSPACE, on))
        })
    };
    page.group(
        group("Window Layout")
            .row(
                combo(
                    t,
                    tuna_wm::LAYOUT,
                    "Layout",
                    &[
                        ("windowed", "Windowed"),
                        ("mosaic", "Mosaic"),
                        ("scrolling", "Scrolling"),
                    ],
                )
                .subtitle(match layout.as_str() {
                    "mosaic" => "Windows arrange themselves side by side",
                    "scrolling" => "Windows sit in columns on a strip that scrolls sideways",
                    _ => "Windows overlap and go where you put them",
                }),
            )
            .row(
                combo(
                    t,
                    mosaic::OVERFLOW,
                    "When a Window Doesn’t Fit",
                    &[
                        ("transient", "Float Over the Others"),
                        ("new-workspace", "Open a New Workspace"),
                    ],
                )
                .visible(layout == "mosaic"),
            )
            .row(
                open("scrolling")
                    .subtitle("Columns, focus, gaps and gestures")
                    .visible(s.has(strip::GAPS)),
            ),
    )
    .group(
        group("Screen Edges")
            .row(
                switch(t, interface::HOT_CORNERS, "Hot Corner")
                    .subtitle("Touch the top-left corner to open the Activities Overview"),
            )
            .row(
                switch(t, mutter::EDGE_TILING, "Active Screen Edges")
                    .subtitle("Drag windows against the top, left and right edges to resize them"),
            )
            .row(
                switch(t, tuna_wm::CORNERS, "Quarter Tiling")
                    .subtitle("Drag windows into the corners too"),
            ),
    )
    .group(
        group("Workspaces")
            .row(mode(
                true,
                "Dynamic Workspaces",
                "Automatically removes empty workspaces",
            ))
            .row(mode(
                false,
                "Fixed Number of Workspaces",
                "Specify a number of permanent workspaces",
            ))
            .row(
                spin(
                    t,
                    wm_preferences::WORKSPACES,
                    "Number of Workspaces",
                    (1.0, 36.0),
                )
                .visible(!s.bool(mutter::DYNAMIC_WORKSPACES)),
            )
            .row(switch(
                t,
                workspaces::EDGE_FEEDBACK,
                "Bump at the First and Last Workspace",
            )),
    )
    .group(
        group("Multi-Monitor")
            .row(monitors(true, "Workspaces on Primary Display Only"))
            .row(monitors(false, "Workspaces on All Displays")),
    )
    .group(
        group("App Switching")
            .row(switcher(false, "Include Apps From All Workspaces"))
            .row(switcher(
                true,
                "Include Apps From the Current Workspace Only",
            )),
    )
}

fn scrolling(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let s = &t.settings;
    let ring = s.string(strip::INDICATOR) == "ring";
    let fingers = &[
        ("three", "Three Fingers"),
        ("four", "Four Fingers"),
        ("disabled", "Off"),
    ];
    page.group(
        group("Columns")
            .row(slider(
                t,
                strip::DEFAULT_WIDTH,
                "Width of New Columns",
                (0.1, 1.0),
                ("Narrow", "Full Width"),
            ))
            .row(spin(t, strip::GAPS, "Gaps", (0.0, 200.0)))
            .row(combo(
                t,
                strip::OPEN_POSITION,
                "New Windows Open",
                &[
                    ("right", "To the Right"),
                    ("left", "To the Left"),
                    ("start", "At the Start"),
                    ("end", "At the End"),
                    ("below", "Below"),
                    ("above", "Above"),
                ],
            ))
            .row(combo(
                t,
                strip::CENTER,
                "Center the Focused Column",
                &[
                    ("never", "Never"),
                    ("always", "Always"),
                    ("on-overflow", "When It Doesn’t Fit"),
                    ("edge", "At the Edges"),
                ],
            ))
            .row(switch(
                t,
                strip::INSERT_HINT,
                "Show Where a Window Will Land",
            ))
            .row(switch(t, strip::KEEP_NAMED, "Keep Named Workspaces")),
    )
    .group(
        group("Focus")
            .row(combo(
                t,
                strip::INDICATOR,
                "Focus Indicator",
                &[("paperwm", "Selection"), ("ring", "Ring"), ("none", "None")],
            ))
            .row(
                spin(t, strip::SELECTION_SIZE, "Selection Size", (0.0, 64.0))
                    .visible(s.string(strip::INDICATOR) == "paperwm"),
            )
            .row(spin(t, strip::RING_WIDTH, "Ring Width", (0.0, 64.0)).visible(ring))
            .row(color(t, strip::RING_ACTIVE, "Ring Color").visible(ring))
            .row(color(t, strip::RING_INACTIVE, "Ring Color When Inactive").visible(ring))
            .row(color(t, strip::RING_URGENT, "Ring Color When Urgent").visible(ring))
            .row(slider(
                t,
                strip::HOVER_SCROLL,
                "Scroll When Focus Follows the Pointer",
                (0.0, 1.0),
                ("Never", "Any Distance"),
            )),
    )
    .group(
        PreferencesGroup::new().row(
            ExpanderRow::new("edge-previews", "Preview Columns at the Screen Edges")
                .bind_enable(s, strip::PREVIEW)
                .row(slider(
                    t,
                    strip::PREVIEW_SCALE,
                    "Size",
                    (0.05, 0.5),
                    ("Small", "Large"),
                ))
                .row(switch(t, strip::PREVIEW_CLICK, "Click to Go There"))
                .row(switch(
                    t,
                    strip::PREVIEW_WAIT,
                    "Wait at the Edge to Go There",
                ))
                .row(
                    spin(t, strip::PREVIEW_TIMEOUT, "Wait", (0.0, 10000.0))
                        .step(100.0, 0)
                        .subtitle("Milliseconds"),
                ),
        ),
    )
    .group(
        group("Gestures")
            .row(combo(
                t,
                strip::TOUCHPAD,
                "Swipes Work Like",
                &[("niri", "Niri"), ("gnome", "GNOME")],
            ))
            .row(combo(t, strip::STRIP_FINGERS, "Scroll the Strip", fingers))
            .row(combo(
                t,
                strip::WORKSPACE_FINGERS,
                "Switch Workspaces",
                fingers,
            ))
            .row(slider(
                t,
                strip::SENSITIVITY,
                "Sensitivity",
                (0.1, 10.0),
                ("Low", "High"),
            ))
            .row(slider(
                t,
                strip::FRICTION,
                "Friction",
                (0.1, 10.0),
                ("Low", "High"),
            )),
    )
    .group(
        group("Reserved Space")
            .description("Pixels kept free around the strip")
            .row(spin(t, strip::STRUT_LEFT, "Left", (0.0, 1024.0)))
            .row(spin(t, strip::STRUT_RIGHT, "Right", (0.0, 1024.0)))
            .row(spin(t, strip::STRUT_TOP, "Top", (0.0, 1024.0)))
            .row(spin(t, strip::STRUT_BOTTOM, "Bottom", (0.0, 1024.0))),
    )
    .group(
        PreferencesGroup::new().row(
            spin(t, strip::ANIMATION, "Animation Length", (0.0, 10.0))
                .step(0.05, 2)
                .subtitle("Seconds"),
        ),
    )
}

/// An entry for a CSS-style hex colour. Anything else is refused.
fn color(t: &Tuna, key: Key, title: &str) -> EntryRow<Tuna> {
    EntryRow::new(id(key), title)
        .bind(&t.settings, key)
        .on_apply(move |t: &mut Tuna, text, ev| {
            let text = text.trim();
            let digits = text.strip_prefix('#').unwrap_or("");
            if matches!(digits.len(), 3 | 4 | 6 | 8)
                && digits.chars().all(|c| c.is_ascii_hexdigit())
            {
                t.set(ev, |s| s.set_string(key, text));
            } else {
                ev.toast("Write a color like #7fc8ff");
            }
        })
}

fn dock(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    if !t.settings.has(dock::ENABLED) {
        return Page::status(
            "Dock",
            StatusPage::new("view-app-grid-symbolic", "No Dock")
                .description("The dock is part of Tuna Desktop, which isn’t installed."),
        );
    }
    page.group(
        PreferencesGroup::new()
            .row(
                switch(t, dock::ENABLED, "Show the Dock")
                    .subtitle("Keep the dash on the desktop, outside the overview"),
            )
            .row(open("dock-behavior").subtitle("Hiding, clicking and scrolling")),
    )
    .group(
        group("Look")
            .row(combo(
                t,
                dock::POSITION,
                "Position",
                &[
                    ("BOTTOM", "Bottom"),
                    ("LEFT", "Left"),
                    ("RIGHT", "Right"),
                    ("TOP", "Top"),
                ],
            ))
            .row(
                slider(
                    t,
                    dock::ICON_SIZE,
                    "Icon Size",
                    (16.0, 128.0),
                    ("Small", "Large"),
                )
                .step(4.0),
            )
            .row(
                switch(t, dock::ICON_FIXED, "Keep the Icon Size When Full")
                    .subtitle("Scroll instead of shrinking"),
            )
            .row(switch(t, dock::EXTEND, "Extend to the Screen Edges"))
            .row(switch(t, dock::ALL_MONITORS, "Show on Every Display"))
            .row(combo(
                t,
                dock::INDICATOR,
                "Running Apps Are Marked With",
                &[
                    ("DEFAULT", "Default"),
                    ("DOTS", "Dots"),
                    ("DOT", "One Dot"),
                    ("SQUARES", "Squares"),
                    ("DASHES", "Dashes"),
                    ("SEGMENTED", "Segments"),
                    ("SOLID", "A Line"),
                    ("CILIORA", "Ciliora"),
                    ("METRO", "Metro"),
                    ("BINARY", "Binary"),
                ],
            )),
    )
    .group(
        group("Items")
            .row(switch(t, dock::FAVORITES, "Pinned Apps"))
            .row(switch(t, dock::RUNNING, "Running Apps"))
            .row(switch(t, dock::APPS_BUTTON, "Show Apps Button"))
            .row(
                switch(t, dock::APPS_FIRST, "Put Show Apps First")
                    .visible(t.settings.bool(dock::APPS_BUTTON)),
            )
            .row(switch(t, dock::TRASH, "Trash"))
            .row(switch(t, dock::MOUNTS, "Volumes and Devices"))
            .row(
                switch(t, dock::MOUNTS_NETWORK, "Network Volumes")
                    .visible(t.settings.bool(dock::MOUNTS)),
            ),
    )
}

fn dock_behavior(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let hides = !t.settings.bool(dock::FIXED);
    let clicks = &[
        ("skip", "Raise the Window"),
        ("cycle-windows", "Cycle Through Windows"),
        ("minimize", "Minimize"),
        ("launch", "Open a New Window"),
        ("minimize-or-overview", "Minimize or Show Overview"),
        ("previews", "Show Previews"),
        ("minimize-or-previews", "Minimize or Show Previews"),
        ("focus-or-previews", "Focus or Show Previews"),
        ("focus-or-appspread", "Focus or Spread Windows"),
        (
            "focus-minimize-or-previews",
            "Focus, Minimize or Show Previews",
        ),
        (
            "focus-minimize-or-appspread",
            "Focus, Minimize or Spread Windows",
        ),
        ("quit", "Quit"),
    ];
    page.group(
        group("Hiding")
            .row(
                switch(t, dock::FIXED, "Always Visible").subtitle("Windows make room for the dock"),
            )
            .row(
                switch(t, dock::INTELLIHIDE, "Dodge Windows")
                    .subtitle("Hide when a window would be covered")
                    .visible(hides),
            )
            .row(
                combo(
                    t,
                    dock::INTELLIHIDE_MODE,
                    "Dodge",
                    &[
                        ("ALL_WINDOWS", "All Windows"),
                        ("FOCUS_APPLICATION_WINDOWS", "Windows of the Focused App"),
                        ("MAXIMIZED_WINDOWS", "Maximized Windows"),
                        ("ALWAYS_ON_TOP", "Nothing"),
                    ],
                )
                .visible(hides && t.settings.bool(dock::INTELLIHIDE)),
            )
            .row(
                switch(t, dock::AUTOHIDE, "Show at the Screen Edge")
                    .subtitle("Move the pointer there to see the dock")
                    .visible(hides),
            )
            .row(
                switch(t, dock::PRESSURE, "Push to Show")
                    .subtitle("Only when the pointer is pressed against the edge")
                    .visible(hides),
            )
            .row(switch(t, dock::FULLSCREEN, "Show Over Fullscreen Windows").visible(hides)),
    )
    .group(
        group("Actions")
            .row(combo(t, dock::CLICK, "Click", clicks))
            .row(combo(t, dock::MIDDLE_CLICK, "Middle Click", clicks))
            .row(combo(
                t,
                dock::SCROLL,
                "Scroll",
                &[
                    ("do-nothing", "Do Nothing"),
                    ("cycle-windows", "Cycle Through Windows"),
                    ("switch-workspace", "Switch Workspace"),
                ],
            )),
    )
    .group(
        PreferencesGroup::new().row(
            switch(t, dock::START_ON_DESKTOP, "Start on the Desktop")
                .subtitle("Don’t open the overview after login"),
        ),
    )
}

fn blur_page(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let on = t.settings.bool(blur::ENABLED);
    let part = |key, title: &str| switch(t, key, title).visible(on);
    page.group(PreferencesGroup::new().row(switch(t, blur::ENABLED, "Blur Behind the Shell")))
        .group(
            group("Effect")
                .row(
                    slider(
                        t,
                        blur_effect::STRENGTH,
                        "Strength",
                        (0.0, 200.0),
                        ("None", "Strong"),
                    )
                    .visible(on),
                )
                .row(
                    slider(
                        t,
                        blur_effect::BRIGHTNESS,
                        "Brightness",
                        (0.0, 1.0),
                        ("Dark", "Bright"),
                    )
                    .visible(on),
                ),
        )
        .group(
            group("Where")
                .row(part(blur::PANEL, "Top Bar"))
                .row(part(blur::PANEL_OPAQUE, "Opaque Top Bar Next to Windows"))
                .row(part(blur::DASH, "Dash and Dock"))
                .row(part(blur::QUICK_SETTINGS, "Quick Settings"))
                .row(part(blur::POPUPS, "Menus and Notifications"))
                .row(part(blur::APP_FOLDERS, "App Folders"))
                .row(part(blur::OVERVIEW, "Overview")),
        )
}

/// Two pictures of a desktop, light and dark.
struct StylePicker {
    dark: bool,
    enabled: bool,
}

impl Widget<Tuna> for StylePicker {
    fn build(self: Box<Self>, b: &mut Build<'_, Tuna>) -> El {
        let s = b.style;
        let choice = |dark: bool, title: &str| {
            let on = self.dark == dark;
            let (desk, window, bar) = if dark {
                (0x1a3a5c, 0x36363a, 0x222226)
            } else {
                (0x99c1f1, 0xffffff, 0xebebed)
            };
            let window = |x: f32, y: f32| {
                let title = el()
                    .w_full()
                    .h(12.0)
                    .fill(rune::Color::srgb(bar))
                    .corners([6.0, 6.0, 0.0, 0.0]);
                col()
                    .absolute(x, y)
                    .size(96.0, 62.0)
                    .radius(6.0)
                    .fill(rune::Color::srgb(window))
                    .child(title)
            };
            let picture = el()
                .size(200.0, 120.0)
                .radius(9.0)
                .clip_rounded(9.0)
                .fill(rune::Color::srgb(desk));
            let picture = picture.child(window(24.0, 18.0)).child(window(76.0, 40.0));
            let ring = if on { s.accent_bg } else { s.tint(0.0) };
            let frame = el()
                .px(4.0)
                .py(4.0)
                .radius(13.0)
                .border(3.0, ring)
                .child(picture);
            let card = col()
                .key(if dark { "style-dark" } else { "style-light" })
                .items_center()
                .gap(6.0);
            let card = card
                .role("radio")
                .checked(on)
                .label(title.to_owned())
                .focusable(self.enabled);
            let card = card
                .child(frame)
                .child(rune::text(title.to_owned()).font(s.body()).a11y_hidden());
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
            .justify_center()
            .flex_wrap()
            .gap(24.0)
            .py(18.0)
            .children(cards)
    }
}

/// A dot for each accent colour.
struct AccentPicker {
    accent: String,
    enabled: bool,
}

impl Widget<Tuna> for AccentPicker {
    fn build(self: Box<Self>, b: &mut Build<'_, Tuna>) -> El {
        let s = b.style;
        let dots = Accent::ALL.map(|a| {
            let on = a.nick() == self.accent;
            let dot = el().size(24.0, 24.0).radius(12.0).fill(a.color());
            let ring = if on { a.color() } else { s.tint(0.0) };
            let dot = row()
                .key(format!("accent-{}", a.nick()))
                .px(3.0)
                .py(3.0)
                .radius(17.0)
                .border(2.0, ring)
                .child(dot);
            let dot = dot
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
            .gap(4.0)
            .children(dots)
    }
}

fn appearance(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let s = &t.settings;
    let mut style = group("Style");
    if s.has(interface::COLOR_SCHEME) {
        style = style.row(ActionRow::new("style", "").prefix(StylePicker {
            dark: s.string(interface::COLOR_SCHEME) == "prefer-dark",
            enabled: s.is_writable(interface::COLOR_SCHEME),
        }));
    }
    if s.has(interface::ACCENT) {
        style = style.row(
            ActionRow::new("accent", "Accent Color").suffix(AccentPicker {
                accent: s.string(interface::ACCENT),
                enabled: s.is_writable(interface::ACCENT),
            }),
        );
    }
    page.group(style)
        .group(
            PreferencesGroup::new()
                .row(
                    open("blur")
                        .subtitle("Blur what is behind the shell")
                        .visible(s.has(blur::ENABLED)),
                )
                .row(switch(t, interface::ANIMATIONS, "Animations")),
        )
        .group(
            PreferencesGroup::new().row(
                NavigationRow::new("wallpaper", "Wallpaper")
                    .subtitle("Opens GNOME Settings")
                    .external()
                    .on_activated(|t: &mut Tuna, ev| t.open_gnome("background", ev)),
            ),
        )
}

fn power_page(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let sleep = [
        900.0, 1200.0, 1800.0, 2700.0, 3600.0, 4800.0, 5400.0, 6000.0, 7200.0,
    ];
    let suspend = |key: Key, title: &str| {
        let s = t.settings.clone();
        let on = s.string(key) != "nothing";
        SwitchRow::new(id(key), title)
            .active(on)
            .visible(s.has(key))
            .enabled(s.is_writable(key))
            .on_toggle(move |t: &mut Tuna, on, ev| {
                t.set(ev, |s| {
                    s.set_string(key, if on { "suspend" } else { "nothing" })
                });
            })
    };
    let on = |key| t.settings.string(key) != "nothing";
    page.group(
        group("Power Saving")
            .row(time(
                t,
                session::IDLE_DELAY,
                "Automatic Screen Blank",
                &[
                    60.0, 120.0, 180.0, 240.0, 300.0, 480.0, 600.0, 720.0, 900.0, 0.0,
                ],
                "Never",
            ))
            .row(
                switch(t, power::DIM, "Dim Screen")
                    .subtitle("Reduce brightness when the device is inactive"),
            )
            .row(
                switch(t, power::AMBIENT, "Automatic Screen Brightness")
                    .subtitle("Adjust brightness to the light around you"),
            )
            .row(
                switch(t, power::SAVER_ON_LOW, "Automatic Power Saver")
                    .subtitle("Turn on when the battery is low"),
            )
            .row(combo(
                t,
                brightness::FLOOR,
                "Lowest Screen Brightness",
                &[
                    ("gnome", "Comfortable"),
                    ("minimum", "As Dim as Possible"),
                    ("off", "Off"),
                ],
            )),
    )
    .group(
        group("Automatic Suspend")
            .row(suspend(power::BATTERY_TYPE, "On Battery Power"))
            .row(
                time(
                    t,
                    power::BATTERY_TIMEOUT,
                    "Delay on Battery",
                    &sleep,
                    "Never",
                )
                .visible(on(power::BATTERY_TYPE)),
            )
            .row(suspend(power::AC_TYPE, "When Plugged In"))
            .row(
                time(
                    t,
                    power::AC_TIMEOUT,
                    "Delay When Plugged In",
                    &sleep,
                    "Never",
                )
                .visible(on(power::AC_TYPE)),
            ),
    )
    .group(
        group("General")
            .row(combo(
                t,
                power::POWER_BUTTON,
                "Power Button Behavior",
                &[
                    ("suspend", "Suspend"),
                    ("interactive", "Power Off"),
                    ("hibernate", "Hibernate"),
                    ("nothing", "Do Nothing"),
                ],
            ))
            .row(switch(
                t,
                interface::BATTERY_PERCENTAGE,
                "Show Battery Percentage",
            )),
    )
}

fn notifications_page(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    page.group(
        PreferencesGroup::new()
            .row(
                SwitchRow::new(id(notifications::BANNERS), "Do Not Disturb")
                    .bind_inverted(&t.settings, notifications::BANNERS),
            )
            .row(switch(
                t,
                notifications::LOCK_SCREEN,
                "Lock Screen Notifications",
            )),
    )
    .group(
        PreferencesGroup::new().row(
            NavigationRow::new("app-notifications", "App Notifications")
                .subtitle("Opens GNOME Settings")
                .external()
                .on_activated(|t: &mut Tuna, ev| t.open_gnome("notifications", ev)),
        ),
    )
}

fn search(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    page.group(
        PreferencesGroup::new()
            .row(
                SwitchRow::new(id(search_providers::DISABLE_EXTERNAL), "App Search")
                    .subtitle("Include results from apps in the Activities Overview")
                    .bind_inverted(&t.settings, search_providers::DISABLE_EXTERNAL),
            )
            .row(
                switch(t, tuna_search::FUZZY, "Forgiving App Search")
                    .subtitle("Find apps despite typing mistakes"),
            ),
    )
    .group(
        PreferencesGroup::new().row(
            NavigationRow::new("search-results", "Search Results and Locations")
                .subtitle("Opens GNOME Settings")
                .external()
                .on_activated(|t: &mut Tuna, ev| t.open_gnome("search", ev)),
        ),
    )
}

fn mouse_page(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let s = &t.settings;
    let toggle = |key: Key, title: &str, on: &'static str, off: &'static str| {
        let row = SwitchRow::new(id(key), title).active(s.string(key) == on);
        row.visible(s.has(key))
            .enabled(s.is_writable(key))
            .on_toggle(move |t: &mut Tuna, set, ev| {
                t.set(ev, |s| s.set_string(key, if set { on } else { off }));
            })
    };
    let direction = |key: Key, choices: ToggleGroup<Tuna>| {
        ActionRow::new(format!("{}-row", id(key)), "Scroll Direction")
            .visible(s.has(key))
            .toggle_group(choices)
    };
    let natural = |key: Key| {
        let choices = [("traditional", "Traditional"), ("natural", "Natural")];
        ToggleGroup::new(id(key), "Scroll Direction", choices)
            .active(if s.bool(key) {
                "natural"
            } else {
                "traditional"
            })
            .on_select(move |t: &mut Tuna, id, ev| t.set(ev, |s| s.set_bool(key, id == "natural")))
    };
    let hand = ToggleGroup::new(
        id(mouse::LEFT_HANDED),
        "Primary Button",
        [("left", "Left"), ("right", "Right")],
    )
    .active(if s.bool(mouse::LEFT_HANDED) {
        "right"
    } else {
        "left"
    })
    .on_select(|t: &mut Tuna, id, ev| t.set(ev, |s| s.set_bool(mouse::LEFT_HANDED, id == "right")));
    page.group(
        group("General")
            .row(
                ActionRow::new("primary-button", "Primary Button")
                    .subtitle("Order of physical buttons on mice and touchpads")
                    .visible(s.has(mouse::LEFT_HANDED))
                    .toggle_group(hand),
            )
            .row(switch(t, pointer::SHAKE, "Shake to Find the Pointer"))
            .row(switch(
                t,
                interface::MIDDLE_CLICK_PASTE,
                "Middle Click Paste",
            )),
    )
    .group(
        group("Mouse")
            .row(slider(
                t,
                mouse::SPEED,
                "Pointer Speed",
                (-1.0, 1.0),
                ("Slow", "Fast"),
            ))
            .row(
                toggle(mouse::ACCELERATION, "Mouse Acceleration", "default", "flat")
                    .subtitle("Recommended for most users and applications"),
            )
            .row(direction(
                mouse::NATURAL_SCROLL,
                natural(mouse::NATURAL_SCROLL),
            )),
    )
    .group(
        group("Touchpad")
            .row(toggle(
                touchpad::SEND_EVENTS,
                "Touchpad",
                "enabled",
                "disabled",
            ))
            .row(switch(
                t,
                touchpad::WHILE_TYPING,
                "Disable Touchpad While Typing",
            ))
            .row(slider(
                t,
                touchpad::SPEED,
                "Touchpad Speed",
                (-1.0, 1.0),
                ("Slow", "Fast"),
            ))
            .row(switch(t, touchpad::TAP_TO_CLICK, "Tap to Click"))
            .row(combo(
                t,
                touchpad::CLICK_METHOD,
                "Secondary Click",
                &[
                    ("fingers", "Two Finger Push"),
                    ("areas", "Corner Push"),
                    ("default", "Device Default"),
                    ("none", "Off"),
                ],
            ))
            .row(switch(
                t,
                touchpad::TWO_FINGER_SCROLL,
                "Two Finger Scrolling",
            ))
            .row(direction(
                touchpad::NATURAL_SCROLL,
                natural(touchpad::NATURAL_SCROLL),
            )),
    )
}

fn keyboard_page(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    page.group(
        PreferencesGroup::new()
            .row(open("shortcuts").subtitle("What the keys do"))
            .row(
                NavigationRow::new("input-sources", "Input Sources")
                    .subtitle("Opens GNOME Settings")
                    .external()
                    .on_activated(|t: &mut Tuna, ev| t.open_gnome("keyboard", ev)),
            ),
    )
    .group(
        group("Typing")
            .row(
                switch(t, input_sources::PER_WINDOW, "Input Source for Each Window")
                    .subtitle("Remember which one a window used"),
            )
            .row(switch(t, keyboard::NUM_LOCK, "Remember Num Lock")),
    )
    .group(
        PreferencesGroup::new().row(
            ExpanderRow::new("key-repeat", "Repeat Keys")
                .subtitle("Keys repeat while they are held down")
                .bind_enable(&t.settings, keyboard::REPEAT)
                .row(
                    slider(
                        t,
                        keyboard::DELAY,
                        "Delay",
                        (100.0, 2000.0),
                        ("Short", "Long"),
                    )
                    .step(10.0),
                )
                .row(
                    slider(
                        t,
                        keyboard::INTERVAL,
                        "Time Between Repeats",
                        (10.0, 200.0),
                        ("Short", "Long"),
                    )
                    .step(5.0),
                ),
        ),
    )
}

fn shortcuts(t: &Tuna, mut page: Page<Tuna>) -> Page<Tuna> {
    let schemas = [
        ("Scrolling Layout", "org.tuna.shell.strip.keybindings"),
        ("Tuna Shell", "org.tuna.shell.keybindings"),
        ("Shell", "org.gnome.shell.keybindings"),
        ("Windows", "org.gnome.desktop.wm.keybindings"),
        ("Tiling", "org.gnome.mutter.keybindings"),
    ];
    for (title, schema) in schemas {
        let rows = t.settings.keys(schema).into_iter().filter_map(|key| {
            let keys = t
                .settings
                .strings(key)
                .into_iter()
                .find(|k| !k.is_empty())?;
            let title = t
                .settings
                .summary(key)
                .unwrap_or_else(|| key.name.replace('-', " "));
            Some(ActionRow::new(id(key), title.trim_end_matches('.')).shortcut(keys))
        });
        page = page.group(group(title).rows(rows));
    }
    page.group(
        PreferencesGroup::new().row(
            NavigationRow::new("change-shortcuts", "Change Shortcuts")
                .subtitle("Opens GNOME Settings")
                .external()
                .on_activated(|t: &mut Tuna, ev| t.open_gnome("keyboard", ev)),
        ),
    )
}

fn accessibility(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let s = &t.settings;
    page.group(
        PreferencesGroup::new().row(
            switch(t, a11y::ALWAYS_SHOW, "Always Show Accessibility Menu")
                .subtitle("Display the accessibility menu in the top bar"),
        ),
    )
    .group(
        group("Seeing")
            .row(
                switch(t, a11y_apps::SCREEN_READER, "Screen Reader")
                    .subtitle("Reads what is on the screen aloud"),
            )
            .row(switch(t, a11y_interface::HIGH_CONTRAST, "High Contrast"))
            .row(
                switch(t, a11y_interface::STATUS_SHAPES, "On/Off Shapes")
                    .subtitle("Switches show their state with shapes, not only color"),
            )
            .row(
                SwitchRow::new("large-text", "Large Text")
                    .active(s.number(interface::TEXT_SCALE) >= 1.25)
                    .visible(s.has(interface::TEXT_SCALE))
                    .enabled(s.is_writable(interface::TEXT_SCALE))
                    .on_toggle(|t: &mut Tuna, on, ev| {
                        t.set(ev, |s| {
                            s.set_number(interface::TEXT_SCALE, if on { 1.25 } else { 1.0 })
                        })
                    }),
            )
            .row(
                ComboRow::new(
                    id(interface::CURSOR_SIZE),
                    "Pointer Size",
                    [
                        ("24", "Default"),
                        ("32", "Medium"),
                        ("48", "Large"),
                        ("64", "Larger"),
                        ("96", "Largest"),
                    ],
                )
                .bind_number(s, interface::CURSOR_SIZE),
            )
            .row(
                switch(t, interface::LOCATE_POINTER, "Locate Pointer")
                    .subtitle("Press the left Ctrl key to show where it is"),
            )
            .row(
                SwitchRow::new(id(interface::OVERLAY_SCROLLING), "Always Show Scrollbars")
                    .bind_inverted(s, interface::OVERLAY_SCROLLING),
            )
            .row(switch(t, a11y_apps::MAGNIFIER, "Zoom"))
            .row(
                switch(t, magnifier::SCROLL_ZOOM, "Zoom by Scrolling")
                    .subtitle("Hold Super and scroll"),
            ),
    )
    .group(
        PreferencesGroup::new().row(
            ExpanderRow::new("color-filter", "Color Filter")
                .subtitle("Make colors easier to tell apart")
                .bind_enable(s, color_filter::ENABLED)
                .row(combo(
                    t,
                    color_filter::FILTER,
                    "Filter",
                    &[
                        ("protanopia-correction", "Red-Blind"),
                        ("deuteranopia-correction", "Green-Blind"),
                        ("tritanopia-correction", "Blue-Blind"),
                        ("grayscale", "Grayscale"),
                        ("protanopia-simulation", "Simulate Red-Blind"),
                        ("deuteranopia-simulation", "Simulate Green-Blind"),
                        ("tritanopia-simulation", "Simulate Blue-Blind"),
                    ],
                )),
        ),
    )
    .group(
        group("Hearing")
            .row(switch(t, wm_preferences::AUDIBLE_BELL, "Alert Sound"))
            .row(
                switch(t, wm_preferences::VISUAL_BELL, "Visual Alerts")
                    .subtitle("Flash when an alert sounds"),
            ),
    )
    .group(
        group("Typing")
            .row(switch(t, a11y_apps::SCREEN_KEYBOARD, "Screen Keyboard"))
            .row(
                switch(t, a11y_keyboard::BY_KEYBOARD, "Turn On by Keyboard")
                    .subtitle("Hold or tap Shift to use the features below"),
            )
            .row(switch(
                t,
                a11y_keyboard::TOGGLE,
                "Sound When Caps Lock or Num Lock Is Used",
            ))
            .row(
                switch(t, a11y_keyboard::STICKY, "Sticky Keys")
                    .subtitle("Press the keys of a shortcut one at a time"),
            )
            .row(
                switch(t, a11y_keyboard::SLOW, "Slow Keys")
                    .subtitle("Wait between a press and what it does"),
            )
            .row(
                slider(
                    t,
                    a11y_keyboard::SLOW_DELAY,
                    "Slow Keys Delay",
                    (0.0, 500.0),
                    ("Short", "Long"),
                )
                .visible(s.bool(a11y_keyboard::SLOW)),
            )
            .row(
                switch(t, a11y_keyboard::BOUNCE, "Bounce Keys")
                    .subtitle("Ignore quick repeated presses"),
            )
            .row(
                slider(
                    t,
                    a11y_keyboard::BOUNCE_DELAY,
                    "Bounce Keys Delay",
                    (0.0, 900.0),
                    ("Short", "Long"),
                )
                .visible(s.bool(a11y_keyboard::BOUNCE)),
            ),
    )
    .group(
        group("Pointing and Clicking")
            .row(
                switch(t, a11y_keyboard::MOUSE, "Mouse Keys")
                    .subtitle("Move the pointer with the number pad"),
            )
            .row(
                switch(t, a11y_mouse::SECONDARY_CLICK, "Simulated Secondary Click")
                    .subtitle("Hold the primary button"),
            )
            .row(
                slider(
                    t,
                    a11y_mouse::SECONDARY_DELAY,
                    "Secondary Click Delay",
                    (0.5, 3.0),
                    ("Short", "Long"),
                )
                .visible(s.bool(a11y_mouse::SECONDARY_CLICK)),
            )
            .row(
                switch(t, a11y_mouse::HOVER_CLICK, "Hover Click")
                    .subtitle("Click by resting the pointer"),
            )
            .row(
                slider(
                    t,
                    a11y_mouse::HOVER_DELAY,
                    "Hover Click Delay",
                    (0.2, 3.0),
                    ("Short", "Long"),
                )
                .visible(s.bool(a11y_mouse::HOVER_CLICK)),
            ),
    )
}

fn privacy_page(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let s = &t.settings;
    let days = |key: Key, title: &str, forever: Option<&str>| {
        let now = s.number(key);
        let mut days = vec![1.0, 7.0, 30.0];
        if s.has(key) && now > 0.0 && !days.contains(&now) {
            days.push(now);
        }
        let all = days
            .into_iter()
            .map(|d| Choice::new(d.to_string(), duration(d * 86400.0)));
        let all = all.chain(forever.map(|f| Choice::new("-1", f)));
        ComboRow::new(id(key), title, all).bind_number(s, key)
    };
    page.group(
        group("Screen Lock")
            .row(
                switch(t, screensaver::LOCK, "Automatic Screen Lock")
                    .subtitle("Lock the screen after it blanks"),
            )
            .row(
                time(
                    t,
                    screensaver::LOCK_DELAY,
                    "Lock After Blank For",
                    &[0.0, 30.0, 60.0, 120.0, 180.0, 300.0, 1800.0, 3600.0],
                    "No Delay",
                )
                .visible(s.bool(screensaver::LOCK)),
            )
            .row(switch(
                t,
                screensaver::LOCK_ON_SUSPEND,
                "Lock Screen on Suspend",
            ))
            .row(
                switch(t, privacy::USB, "Forbid New USB Devices")
                    .subtitle("While the screen is locked"),
            ),
    )
    .group(
        group("Devices")
            .row(
                switch(t, location::ENABLED, "Location Services")
                    .subtitle("Let apps ask where you are"),
            )
            .row(
                SwitchRow::new(id(privacy::NO_CAMERA), "Camera")
                    .bind_inverted(s, privacy::NO_CAMERA),
            )
            .row(
                SwitchRow::new(id(privacy::NO_MICROPHONE), "Microphone")
                    .bind_inverted(s, privacy::NO_MICROPHONE),
            )
            .row(
                SwitchRow::new(id(privacy::NO_SOUND), "Sound Output")
                    .bind_inverted(s, privacy::NO_SOUND),
            ),
    )
    .group(
        group("File History and Trash")
            .row(
                switch(t, privacy::RECENT, "File History").subtitle("Remember recently used files"),
            )
            .row(
                days(privacy::RECENT_AGE, "Keep History For", Some("Forever"))
                    .visible(s.bool(privacy::RECENT)),
            )
            .row(switch(
                t,
                privacy::EMPTY_TRASH,
                "Delete Trash Automatically",
            ))
            .row(switch(
                t,
                privacy::EMPTY_TEMP,
                "Delete Temporary Files Automatically",
            ))
            .row(
                days(privacy::OLD_AGE, "Delete After", None)
                    .visible(s.bool(privacy::EMPTY_TRASH) || s.bool(privacy::EMPTY_TEMP)),
            ),
    )
    .group(group("Diagnostics").row(switch(
        t,
        privacy::TECHNICAL_REPORTS,
        "Send Error Reports",
    )))
}

fn date_time(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    page.group(
        PreferencesGroup::new()
            .row(
                switch(t, datetime::AUTOMATIC_ZONE, "Automatic Time Zone")
                    .subtitle("Needs location services and an internet connection"),
            )
            .row(
                NavigationRow::new("set-time", "Set Date, Time and Time Zone")
                    .subtitle("Opens GNOME Settings")
                    .external()
                    .on_activated(|t: &mut Tuna, ev| t.open_gnome("system", ev)),
            ),
    )
    .group(
        group("Clock and Calendar")
            .row(combo(
                t,
                interface::CLOCK_FORMAT,
                "Time Format",
                &[("24h", "24-hour"), ("12h", "AM / PM")],
            ))
            .row(switch(t, interface::CLOCK_WEEKDAY, "Week Day"))
            .row(switch(t, interface::CLOCK_DATE, "Date"))
            .row(switch(t, interface::CLOCK_SECONDS, "Seconds"))
            .row(switch(t, calendar::WEEK_NUMBERS, "Week Numbers")),
    )
}

fn about_page(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let _ = t;
    let facts = about::facts();
    let rows = facts
        .iter()
        .map(|(name, value)| ActionRow::new(format!("about-{name}"), *name).value(value.clone()));
    let copied: Vec<_> = facts
        .iter()
        .map(|(name, value)| format!("{name}: {value}"))
        .collect();
    page.group(PreferencesGroup::new().rows(rows))
        .group(PreferencesGroup::new().row(
            ButtonRow::new("copy-about", "Copy System Details").on_activated(move |_, ev| {
                ev.tx.copy(copied.join("\n"));
                ev.toast("Copied");
            }),
        ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations() {
        assert_eq!(duration(60.0), "1 minute");
        assert_eq!(duration(5400.0), "90 minutes");
        assert_eq!(duration(7200.0), "2 hours");
        assert_eq!(duration(86400.0), "1 day");
        assert_eq!(duration(90.0), "90 seconds");
    }
}
