//! Every panel of the app.

use adw::prelude::*;
use adw::{Accent, Build};
use rune::{El, col, el, row};

use crate::art::Illustration;
use crate::keys::*;
use crate::{
    Tuna, access, apps, battery, bluetooth, color, displays, hardware, mouse, network, online,
    printers, privacy, proxy, remote, sharing, system, tablet, tuna, typing, users, wallpaper,
    wellbeing, wwan,
};

/// One panel, or a page inside one.
pub struct Panel {
    pub id: &'static str,
    pub title: &'static str,
    pub icon: &'static str,
    /// The panel a page is inside.
    pub parent: Option<&'static str>,
    pub build: fn(&Tuna, Page<Tuna>) -> Page<Tuna>,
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
        build: f,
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
        build: f,
    }
}

/// The panels, in the order and sections GNOME Settings has them.
pub const SECTIONS: &[&[Panel]] = &[
    &[
        page("wifi", "Wi-Fi", "network-wireless-symbolic", network::wifi),
        sub("wifi", "wifi-saved", "Saved Networks", network::wifi_saved),
        page(
            "network",
            "Network",
            "org.gnome.Settings-network-symbolic",
            network::network,
        ),
        sub("network", "proxy", "Proxy", proxy::page),
        page(
            "wwan",
            "Mobile Network",
            "org.gnome.Settings-mobile-network-symbolic",
            wwan::panel,
        ),
        page(
            "bluetooth",
            "Bluetooth",
            "org.gnome.Settings-bluetooth-symbolic",
            bluetooth::panel,
        ),
    ],
    &[
        page(
            "display",
            "Displays",
            "org.gnome.Settings-display-symbolic",
            displays::panel,
        ),
        sub(
            "display",
            "night-light",
            "Night Light",
            displays::night_light,
        ),
        page(
            "sound",
            "Sound",
            "org.gnome.Settings-sound-symbolic",
            crate::sound::panel,
        ),
        sub(
            "sound",
            "volume-levels",
            "Volume Levels",
            crate::sound::levels,
        ),
        sub("sound", "alert-sound", "Alert Sound", crate::sound::alerts),
        sub(
            "sound",
            "sound-menu",
            "Devices in Quick Settings",
            crate::sound::menu,
        ),
        page(
            "power",
            "Power",
            "org.gnome.Settings-power-symbolic",
            battery::panel,
        ),
        page(
            "windows",
            "Multitasking",
            "org.gnome.Settings-multitasking-symbolic",
            windows,
        ),
        sub("windows", "scrolling", "Scrolling Layout", scrolling),
        sub(
            "scrolling",
            "window-rules",
            "Window Rules",
            tuna::window_rules,
        ),
        sub("scrolling", "animations", "Animations", tuna::animations),
        page(
            "appearance",
            "Appearance",
            "org.gnome.Settings-appearance-symbolic",
            appearance,
        ),
        sub("appearance", "wallpaper", "Wallpaper", wallpaper::panel),
        sub("appearance", "dock", "Dock", dock),
        sub("dock", "dock-behavior", "Dock Behavior", dock_behavior),
        sub("appearance", "top-bar", "Top Bar", top_bar_page),
        sub("appearance", "blur", "Blur", blur_page),
        sub("blur", "blur-popups", "Blurred Menus", tuna::blur_popups),
        sub("blur", "blur-apps", "Blurred Apps", tuna::blur_apps),
    ],
    &[
        page(
            "applications",
            "Apps",
            "org.gnome.Settings-applications-symbolic",
            apps::panel,
        ),
        sub(
            "applications",
            "default-apps",
            "Default Apps",
            apps::defaults,
        ),
        sub(
            "applications",
            "extensions",
            "Extensions",
            tuna::extensions_page,
        ),
        sub("applications", "app-details", "App Settings", apps::app),
        page(
            "notifications",
            "Notifications",
            "org.gnome.Settings-notifications-symbolic",
            apps::notifications_panel,
        ),
        sub(
            "notifications",
            "app-notifications",
            "App Notifications",
            apps::app_notifications,
        ),
        page(
            "search",
            "Search",
            "org.gnome.Settings-search-symbolic",
            apps::search,
        ),
        sub(
            "search",
            "search-locations",
            "Search Locations",
            apps::locations,
        ),
        page(
            "online-accounts",
            "Online Accounts",
            "org.gnome.Settings-online-accounts-symbolic",
            online::panel,
        ),
        sub(
            "online-accounts",
            "online-account",
            "Account",
            online::account,
        ),
        page(
            "sharing",
            "Sharing",
            "org.gnome.Settings-sharing-symbolic",
            sharing::panel,
        ),
        sub("sharing", "file-sharing", "File Sharing", sharing::files),
        sub("sharing", "media-sharing", "Media Sharing", sharing::media),
        page(
            "wellbeing",
            "Wellbeing",
            "org.gnome.Settings-wellbeing-symbolic",
            wellbeing::panel,
        ),
    ],
    &[
        page(
            "mouse",
            "Mouse & Touchpad",
            "org.gnome.Settings-mouse-symbolic",
            mouse::panel,
        ),
        sub("mouse", "mouse-test", "Test Mouse & Touchpad", mouse::test),
        page(
            "keyboard",
            "Keyboard",
            "org.gnome.Settings-keyboard-symbolic",
            keyboard_page,
        ),
        sub(
            "keyboard",
            "shortcuts",
            "Keyboard Shortcuts",
            typing::shortcuts,
        ),
        sub(
            "keyboard",
            "alternate-characters",
            "Alternate Characters Key",
            typing::alternate,
        ),
        sub("keyboard", "compose-key", "Compose Key", typing::compose),
        page(
            "color",
            "Color Management",
            "org.gnome.Settings-color-symbolic",
            color::panel,
        ),
        page(
            "printers",
            "Printers",
            "org.gnome.Settings-printers-symbolic",
            printers::panel,
        ),
        sub("printers", "printer", "Printer", printers::printer),
        sub("printers", "add-printer", "Add Printer", printers::add),
        page(
            "tablet",
            "Graphics Tablets",
            "org.gnome.Settings-wacom-symbolic",
            tablet::panel,
        ),
    ],
    &[
        page(
            "accessibility",
            "Accessibility",
            "org.gnome.Settings-accessibility-symbolic",
            access::panel,
        ),
        sub("accessibility", "seeing", "Seeing", access::seeing),
        sub("accessibility", "hearing", "Hearing", access::hearing),
        sub("accessibility", "typing", "Typing", access::typing),
        sub(
            "accessibility",
            "pointing",
            "Pointing & Clicking",
            access::pointing,
        ),
        sub("accessibility", "zoom", "Zoom", access::zoom),
        sub("seeing", "cursor-size", "Cursor Size", access::cursor_size),
        page(
            "privacy",
            "Privacy & Security",
            "org.gnome.Settings-privacy-symbolic",
            privacy::panel,
        ),
        sub(
            "privacy",
            "screen-lock",
            "Screen Lock",
            privacy::screen_lock,
        ),
        sub("privacy", "location", "Location", privacy::location),
        sub(
            "privacy",
            "file-history",
            "File History & Trash",
            privacy::file_history,
        ),
        sub(
            "privacy",
            "clipboard",
            "Clipboard History",
            privacy::clipboard,
        ),
        sub(
            "privacy",
            "diagnostics",
            "Diagnostics",
            privacy::diagnostics,
        ),
        sub("privacy", "cameras", "Cameras", privacy::cameras),
        sub("privacy", "app-access", "App Access", tuna::app_access),
        sub(
            "privacy",
            "thunderbolt",
            "Thunderbolt",
            hardware::thunderbolt,
        ),
        sub(
            "privacy",
            "device-security",
            "Device Security",
            hardware::security,
        ),
        page(
            "system",
            "System",
            "org.gnome.Settings-system-symbolic",
            system::panel,
        ),
        sub("system", "region", "Region & Language", system::region),
        sub("system", "datetime", "Date & Time", system::date_time),
        sub("system", "users", "Users", users::panel),
        sub("system", "remote-desktop", "Remote Desktop", remote::page),
        sub("system", "updates", "Updates", system::updates_page),
        sub(
            "system",
            "secure-shell",
            "Secure Shell",
            system::secure_shell,
        ),
        sub("system", "about", "About", system::about_page),
    ],
];

/// The panel in the sidebar that a page is inside.
pub fn root(panel: &'static Panel) -> &'static Panel {
    panel.parent.and_then(find).map_or(panel, root)
}

/// The panel or inner page called `id`.
pub fn find(id: &str) -> Option<&'static Panel> {
    SECTIONS.iter().copied().flatten().find(|p| p.id == id)
}

pub fn group(title: &str) -> PreferencesGroup<Tuna> {
    PreferencesGroup::new().title(title)
}

pub fn switch(t: &Tuna, key: Key, title: &str) -> SwitchRow<Tuna> {
    SwitchRow::new(id(key), title).bind(&t.settings, key)
}

pub fn combo(t: &Tuna, key: Key, title: &str, choices: &[(&str, &str)]) -> ComboRow<Tuna> {
    ComboRow::new(id(key), title, choices.iter().copied()).bind(&t.settings, key)
}

pub fn spin(t: &Tuna, key: Key, title: &str, range: (f64, f64)) -> SpinRow<Tuna> {
    SpinRow::new(id(key), title, range.0, range.1).bind(&t.settings, key)
}

pub fn slider(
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

pub fn open(id: &'static str) -> NavigationRow<Tuna> {
    let title = find(id).map_or(id, |p| p.title);
    NavigationRow::new(format!("open-{id}"), title)
        .on_activated(move |t: &mut Tuna, ev| t.open(id, ev))
}

/// A widget key unique among all settings.
pub fn id(key: Key) -> String {
    format!("{}.{}", key.schema, key.name)
}

/// A choice of times, in seconds, in the order given. `zero` is what no time means, if it is
/// offered. A value set elsewhere is as well.
pub fn time(t: &Tuna, key: Key, title: &str, times: &[f64], zero: Option<&str>) -> ComboRow<Tuna> {
    let now = t.settings.number(key);
    let mut times = times.to_vec();
    if t.settings.has(key) && now > 0.0 && !times.contains(&now) {
        let at = times.iter().position(|s| *s > now);
        let end = times.len() - usize::from(times.len() > 1 && times.last() == Some(&0.0));
        times.insert(at.unwrap_or(end), now);
    }
    let choice = |s: &f64| match zero {
        Some(zero) if *s == 0.0 => Choice::new("0", zero),
        _ => Choice::new(s.to_string(), duration(*s)),
    };
    ComboRow::new(id(key), title, times.iter().map(choice)).bind_number(&t.settings, key)
}

/// "2 hours 5 minutes".
pub fn duration(seconds: f64) -> String {
    let seconds = seconds as u64;
    let one = |n: u64, unit: &str| match n {
        0 => None,
        1 => Some(format!("1 {unit}")),
        n => Some(format!("{n} {unit}s")),
    };
    if seconds >= 86400 && seconds.is_multiple_of(86400) {
        return one(seconds / 86400, "day").unwrap_or_default();
    }
    let parts = [
        one(seconds / 3600, "hour"),
        one(seconds / 60 % 60, "minute"),
        one(seconds % 60, "second"),
    ];
    let parts: Vec<_> = parts.into_iter().flatten().collect();
    if parts.is_empty() {
        return "0 seconds".into();
    }
    parts.join(" ")
}

fn top_bar_page(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    page.group(
        PreferencesGroup::new()
            .row(
                switch(t, tray::ENABLED, "Tray Icons")
                    .subtitle("Show the icons of apps running in the background"),
            )
            .row(switch(t, top_bar::BATTERY_GAUGE, "Battery Gauge"))
            .row(switch(
                t,
                interface::BATTERY_PERCENTAGE,
                "Battery Percentage",
            )),
    )
    .group(
        group("Quick Settings")
            .row(
                switch(t, quick_settings::EDITABLE, "Editable Quick Settings")
                    .subtitle("Reorder and hide toggles"),
            )
            .row(switch(
                t,
                quick_settings::AUTO_BRIGHTNESS,
                "Automatic Brightness Toggle",
            )),
    )
}

pub fn caffeine_group(t: &Tuna) -> PreferencesGroup<Tuna> {
    group("Caffeine")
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
        .row(tuna::caffeine_times(t))
        .row(switch(t, caffeine::NOTIFY, "Caffeine Notifications"))
        .row(switch(t, caffeine::RESTORE, "Keep Caffeine On After Login"))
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
    let monitors = |on: bool, title: &str, picture| {
        RadioRow::new(if on { "primary-only" } else { "all-displays" }, title)
            .active(s.bool(mutter::PRIMARY_ONLY) == on)
            .visible(s.has(mutter::PRIMARY_ONLY))
            .enabled(s.is_writable(mutter::PRIMARY_ONLY))
            .below(Illustration(picture))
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
            .separate_rows()
            .row(
                switch(t, interface::HOT_CORNERS, "Hot Corner")
                    .subtitle("Touch the top-left corner to open the Activities Overview")
                    .below(Illustration("hot-corner")),
            )
            .row(
                switch(t, mutter::EDGE_TILING, "Window Resize")
                    .subtitle(
                        "Drag windows against the top, left, and right screen edges to resize them",
                    )
                    .below(Illustration("active-screen-edges")),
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
                .enabled(!s.bool(mutter::DYNAMIC_WORKSPACES)),
            )
            .row(switch(
                t,
                workspaces::EDGE_FEEDBACK,
                "Bump at the First and Last Workspace",
            )),
    )
    .group(
        group("Multi-Monitor")
            .row(monitors(
                true,
                "Workspaces on primary display only",
                "workspaces-primary-display",
            ))
            .row(monitors(
                false,
                "Workspaces on all displays",
                "workspaces-span-displays",
            )),
    )
    .group(
        group("App Switching")
            .row(switcher(false, "Include apps from all workspaces"))
            .row(switcher(
                true,
                "Include apps from the current workspace only",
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
    page.group(tuna::scrolling_pages(t))
        .group(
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
                .row(tuna::widths(t))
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
                .row(
                    spin(
                        t,
                        strip::SELECTION_RADIUS,
                        "Selection Roundness",
                        (-1.0, 64.0),
                    )
                    .subtitle("−1 follows the window")
                    .visible(s.string(strip::INDICATOR) == "paperwm"),
                )
                .row(spin(t, strip::RING_WIDTH, "Ring Width", (0.0, 64.0)).visible(ring))
                .row(color(t, strip::RING_ACTIVE, "Ring Color").visible(ring))
                .row(color(t, strip::RING_INACTIVE, "Ring Color When Inactive").visible(ring))
                .row(color(t, strip::RING_URGENT, "Ring Color When Urgent").visible(ring))
                .row(tuna::gradient(t, strip::GRADIENT_ACTIVE, "Ring Gradient").visible(ring))
                .row(
                    tuna::gradient(t, strip::GRADIENT_INACTIVE, "Ring Gradient When Inactive")
                        .visible(ring),
                )
                .row(
                    tuna::gradient(t, strip::GRADIENT_URGENT, "Ring Gradient When Urgent")
                        .visible(ring),
                )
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
pub fn color(t: &Tuna, key: Key, title: &str) -> EntryRow<Tuna> {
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
                switch(t, dock::MOUNTS_MOUNTED, "Only Mounted Volumes")
                    .visible(t.settings.bool(dock::MOUNTS)),
            )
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
    let [timing, place] = tuna::dock_details(t);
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
            .row(combo(t, dock::SHIFT_CLICK, "Shift and Click", clicks))
            .row(combo(
                t,
                dock::SHIFT_MIDDLE_CLICK,
                "Shift and Middle Click",
                clicks,
            ))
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
    .group(timing)
    .group(place)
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
                .row(open("blur-popups").subtitle("Choose which ones").visible(
                    on && t.settings.bool(blur::POPUPS) && t.settings.has(blur_popup::MENUS),
                ))
                .row(part(blur::APP_FOLDERS, "App Folders"))
                .row(part(blur::OVERVIEW, "Overview"))
                .row(
                    open("blur-apps")
                        .subtitle("Blur behind see-through windows")
                        .visible(on && t.settings.has(blur_app::ENABLED)),
                ),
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
                )
                .row(switch(t, interface::ANIMATIONS, "Animations")),
        )
        .group(PreferencesGroup::new().row(open("wallpaper")))
}

fn keyboard_page(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    page.group(typing::sources(t))
        .group(typing::switching(t))
        .group(typing::special(t))
        .group(tuna::dictation_group(t))
        .group(
            group("Keyboard Shortcuts").row(
                NavigationRow::new("open-shortcuts", "View and Customize Shortcuts")
                    .on_activated(|t: &mut Tuna, ev| t.open("shortcuts", ev)),
            ),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations() {
        assert_eq!(duration(60.0), "1 minute");
        assert_eq!(duration(5400.0), "1 hour 30 minutes");
        assert_eq!(duration(7200.0), "2 hours");
        assert_eq!(duration(86400.0), "1 day");
        assert_eq!(duration(90.0), "1 minute 30 seconds");
    }
}
