//! The settings this app reads and writes.

use std::cell::RefCell;
use std::collections::HashSet;

use adw::prelude::Key;

/// Keeps a path, as keys hold static strings; there are only as many as apps and shortcuts.
pub fn kept(path: &str) -> &'static str {
    thread_local!(static PATHS: RefCell<HashSet<&'static str>> = RefCell::default());
    PATHS.with_borrow_mut(|paths| {
        paths.get(path).copied().unwrap_or_else(|| {
            let path: &'static str = path.to_owned().leak();
            paths.insert(path);
            path
        })
    })
}

macro_rules! path {
    () => {
        None
    };
    ($path:literal) => {
        Some($path)
    };
}
macro_rules! keys {
    ($($module:ident $schema:literal $(at $path:literal)? { $($name:ident $key:literal)* })*) => {
        $(pub mod $module {
            use super::Key;
            pub const SCHEMA: (&str, Option<&str>) = ($schema, path!($($path)?));
            $(pub const $name: Key = Key { schema: SCHEMA.0, path: SCHEMA.1, name: $key };)*
        })*

        /// All of them.
        #[cfg(test)]
        pub const ALL: &[Key] = &[$($($module::$name,)*)*];

        /// Their schemas, to follow changes made elsewhere.
        pub const SCHEMAS: &[(&str, Option<&str>)] = &[$($module::SCHEMA,)*];
    };
}

keys! {
    interface "org.gnome.desktop.interface" {
        COLOR_SCHEME "color-scheme"
        ACCENT "accent-color"
        ANIMATIONS "enable-animations"
        HOT_CORNERS "enable-hot-corners"
        TEXT_SCALE "text-scaling-factor"
        CURSOR_SIZE "cursor-size"
        LOCATE_POINTER "locate-pointer"
        CURSOR_BLINK "cursor-blink"
        CURSOR_BLINK_TIME "cursor-blink-time"
        OVERLAY_SCROLLING "overlay-scrolling"
        BATTERY_PERCENTAGE "show-battery-percentage"
        CLOCK_FORMAT "clock-format"
        CLOCK_WEEKDAY "clock-show-weekday"
        CLOCK_DATE "clock-show-date"
        CLOCK_SECONDS "clock-show-seconds"
        MIDDLE_CLICK_PASTE "gtk-enable-primary-paste"
    }
    mutter "org.gnome.mutter" {
        EDGE_TILING "edge-tiling"
        DYNAMIC_WORKSPACES "dynamic-workspaces"
        PRIMARY_ONLY "workspaces-only-on-primary"
        OVERLAY "overlay-key"
    }
    sound "org.gnome.desktop.sound" {
        EVENTS "event-sounds"
        THEME "theme-name"
        LOUDER "allow-volume-above-100-percent"
    }
    audio_devices "org.tuna.shell.audio-devices" {
        HIDDEN "excluded-output-names"
        NAMES "output-names-map"
        NOISE "noise-cancelled-inputs"
        LOUD_SPEAKERS "compress-built-in-speakers"
    }
    wm_preferences "org.gnome.desktop.wm.preferences" {
        WORKSPACES "num-workspaces"
        VISUAL_BELL "visual-bell"
        VISUAL_BELL_TYPE "visual-bell-type"
        FOCUS "focus-mode"
    }
    proxy "org.gnome.system.proxy" { MODE "mode" URL "autoconfig-url" IGNORE "ignore-hosts" }
    proxy_http "org.gnome.system.proxy.http" { HOST "host" PORT "port" }
    proxy_https "org.gnome.system.proxy.https" { HOST "host" PORT "port" }
    proxy_ftp "org.gnome.system.proxy.ftp" { HOST "host" PORT "port" }
    proxy_socks "org.gnome.system.proxy.socks" { HOST "host" PORT "port" }
    app_switcher "org.gnome.shell.app-switcher" { CURRENT_WORKSPACE "current-workspace-only" }
    notifications "org.gnome.desktop.notifications" {
        BANNERS "show-banners"
        LOCK_SCREEN "show-in-lock-screen"
        CHILDREN "application-children"
    }
    search_providers "org.gnome.desktop.search-providers" {
        DISABLE_EXTERNAL "disable-external"
        DISABLED "disabled"
        ENABLED "enabled"
        ORDER "sort-order"
    }
    indexing "org.freedesktop.Tracker3.Miner.Files" {
        RECURSIVE "index-recursive-directories"
        SINGLE "index-single-directories"
    }
    media "org.gnome.desktop.media-handling" {
        NEVER "autorun-never"
        START "autorun-x-content-start-app"
        IGNORE "autorun-x-content-ignore"
        FOLDER "autorun-x-content-open-folder"
    }
    mouse "org.gnome.desktop.peripherals.mouse" {
        LEFT_HANDED "left-handed"
        SPEED "speed"
        ACCELERATION "accel-profile"
        NATURAL_SCROLL "natural-scroll"
        DOUBLE_CLICK "double-click"
    }
    touchpad "org.gnome.desktop.peripherals.touchpad" {
        SEND_EVENTS "send-events"
        SPEED "speed"
        TAP_TO_CLICK "tap-to-click"
        NATURAL_SCROLL "natural-scroll"
        TWO_FINGER_SCROLL "two-finger-scrolling-enabled"
        EDGE_SCROLL "edge-scrolling-enabled"
        WHILE_TYPING "disable-while-typing"
        CLICK_METHOD "click-method"
    }
    pointing_stick "org.gnome.desktop.peripherals.pointingstick" {
        SPEED "speed"
        ACCELERATION "accel-profile"
    }
    keyboard "org.gnome.desktop.peripherals.keyboard" {
        REPEAT "repeat"
        DELAY "delay"
        INTERVAL "repeat-interval"
    }
    input_sources "org.gnome.desktop.input-sources" {
        PER_WINDOW "per-window"
        SOURCES "sources"
        OPTIONS "xkb-options"
    }
    file_sharing "org.gnome.desktop.file-sharing" { PASSWORD "require-password" }
    media_keys "org.gnome.settings-daemon.plugins.media-keys" { OWN "custom-keybindings" }
    background "org.gnome.desktop.background" {
        LIGHT "picture-uri"
        DARK "picture-uri-dark"
        STYLE "picture-options"
        SHADING "color-shading-type"
        COLOR "primary-color"
        COLOR_2 "secondary-color"
    }
    screen_time "org.gnome.desktop.screen-time-limits" {
        HISTORY "history-enabled"
        LIMITED "daily-limit-enabled"
        LIMIT "daily-limit-seconds"
        GRAY "grayscale"
    }
    breaks "org.gnome.desktop.break-reminders" { SELECTED "selected-breaks" }
    eyesight "org.gnome.desktop.break-reminders.eyesight" { SOUND "play-sound" }
    movement "org.gnome.desktop.break-reminders.movement" {
        SOUND "play-sound"
        EVERY "interval-seconds"
        LASTS "duration-seconds"
    }
    power "org.gnome.settings-daemon.plugins.power" {
        AMBIENT "ambient-enabled"
        DIM "idle-dim"
        POWER_BUTTON "power-button-action"
        SAVER_ON_LOW "power-saver-profile-on-low-battery"
        AC_TYPE "sleep-inactive-ac-type"
        AC_TIMEOUT "sleep-inactive-ac-timeout"
        BATTERY_TYPE "sleep-inactive-battery-type"
        BATTERY_TIMEOUT "sleep-inactive-battery-timeout"
    }
    session "org.gnome.desktop.session" { IDLE_DELAY "idle-delay" }
    a11y "org.gnome.desktop.a11y" { ALWAYS_SHOW "always-show-universal-access-status" }
    a11y_apps "org.gnome.desktop.a11y.applications" {
        SCREEN_READER "screen-reader-enabled"
        MAGNIFIER "screen-magnifier-enabled"
        SCREEN_KEYBOARD "screen-keyboard-enabled"
    }
    a11y_interface "org.gnome.desktop.a11y.interface" {
        HIGH_CONTRAST "high-contrast"
        STATUS_SHAPES "show-status-shapes"
        REDUCED_MOTION "reduced-motion"
        FOCUS_TIMEOUT "keyboard-focus-visible-timeout"
    }
    a11y_keyboard "org.gnome.desktop.a11y.keyboard" {
        BY_KEYBOARD "enable"
        STICKY "stickykeys-enable"
        STICKY_OFF "stickykeys-two-key-off"
        STICKY_BEEP "stickykeys-modifier-beep"
        SLOW "slowkeys-enable"
        SLOW_DELAY "slowkeys-delay"
        SLOW_PRESSED "slowkeys-beep-press"
        SLOW_ACCEPTED "slowkeys-beep-accept"
        SLOW_REJECTED "slowkeys-beep-reject"
        BOUNCE "bouncekeys-enable"
        BOUNCE_DELAY "bouncekeys-delay"
        BOUNCE_REJECTED "bouncekeys-beep-reject"
        MOUSE "mousekeys-enable"
        TOGGLE "togglekeys-enable"
    }
    a11y_mouse "org.gnome.desktop.a11y.mouse" {
        SECONDARY_CLICK "secondary-click-enabled"
        SECONDARY_DELAY "secondary-click-time"
        HOVER_CLICK "dwell-click-enabled"
        HOVER_DELAY "dwell-time"
        HOVER_THRESHOLD "dwell-threshold"
    }
    a11y_magnifier "org.gnome.desktop.a11y.magnifier" {
        FACTOR "mag-factor"
        LENS "lens-mode"
        EDGES "scroll-at-edges"
        AREA "screen-position"
        FOLLOW "mouse-tracking"
        CROSS "show-cross-hairs"
        CROSS_CLIP "cross-hairs-clip"
        CROSS_THICKNESS "cross-hairs-thickness"
        CROSS_LENGTH "cross-hairs-length"
        CROSS_COLOR "cross-hairs-color"
        INVERT "invert-lightness"
        BRIGHTNESS_RED "brightness-red"
        BRIGHTNESS_GREEN "brightness-green"
        BRIGHTNESS_BLUE "brightness-blue"
        CONTRAST_RED "contrast-red"
        CONTRAST_GREEN "contrast-green"
        CONTRAST_BLUE "contrast-blue"
        SATURATION "color-saturation"
    }
    screensaver "org.gnome.desktop.screensaver" {
        PICTURE "picture-uri"
        LOCK "lock-enabled"
        LOCK_DELAY "lock-delay"
    }
    privacy "org.gnome.desktop.privacy" {
        NO_CAMERA "disable-camera"
        NO_MICROPHONE "disable-microphone"
        NO_SOUND "disable-sound-output"
        RECENT "remember-recent-files"
        RECENT_AGE "recent-files-max-age"
        EMPTY_TRASH "remove-old-trash-files"
        EMPTY_TEMP "remove-old-temp-files"
        OLD_AGE "old-files-age"
        USB "usb-protection"
        SCREEN "privacy-screen"
        TECHNICAL_REPORTS "report-technical-problems"
    }
    location "org.gnome.system.location" { ENABLED "enabled" }
    night_light "org.gnome.settings-daemon.plugins.color" {
        ENABLED "night-light-enabled"
        AUTOMATIC "night-light-schedule-automatic"
        FROM "night-light-schedule-from"
        TO "night-light-schedule-to"
        TEMPERATURE "night-light-temperature"
    }
    datetime "org.gnome.desktop.datetime" { AUTOMATIC_ZONE "automatic-timezone" }
    calendar "org.gnome.desktop.calendar" { WEEK_NUMBERS "show-weekdate" WEEK_START "week-start-day" }

    tuna_wm "org.tuna.shell.wm" {
        LAYOUT "layout-mode"
        CORNERS "corner-tiling"
    }
    strip "org.tuna.shell.strip" {
        DEFAULT_WIDTH "default-column-width"
        GAPS "gaps"
        CENTER "center-focused-column"
        OPEN_POSITION "open-window-position"
        KEEP_NAMED "keep-named-workspaces"
        INSERT_HINT "insert-hint"
        HOVER_SCROLL "focus-follows-mouse-max-scroll"
        STRUT_LEFT "strut-left"
        STRUT_RIGHT "strut-right"
        STRUT_TOP "strut-top"
        STRUT_BOTTOM "strut-bottom"
        INDICATOR "focus-indicator"
        SELECTION_SIZE "selection-border-size"
        RING_WIDTH "focus-ring-width"
        RING_ACTIVE "focus-ring-active-color"
        RING_INACTIVE "focus-ring-inactive-color"
        RING_URGENT "focus-ring-urgent-color"
        PREVIEW "edge-preview-enable"
        PREVIEW_SCALE "edge-preview-scale"
        PREVIEW_CLICK "edge-preview-click-enable"
        PREVIEW_WAIT "edge-preview-timeout-enable"
        PREVIEW_TIMEOUT "edge-preview-timeout"
        TOUCHPAD "touchpad-swipe"
        STRIP_FINGERS "strip-swipe-fingers"
        WORKSPACE_FINGERS "workspace-swipe-fingers"
        SENSITIVITY "strip-swipe-sensitivity"
        FRICTION "strip-swipe-friction"
        ANIMATION "animation-time"
        WIDTHS "preset-column-widths"
        RULES "window-rules"
        SELECTION_RADIUS "selection-border-radius"
        GRADIENT_ACTIVE "focus-ring-active-gradient"
        GRADIENT_INACTIVE "focus-ring-inactive-gradient"
        GRADIENT_URGENT "focus-ring-urgent-gradient"
        SWITCH_ANIMATION "workspace-switch-animation"
        VIEW_ANIMATION "view-movement-animation"
        MOVE_ANIMATION "window-movement-animation"
        RESIZE_ANIMATION "window-resize-animation"
        OPEN_ANIMATION "window-open-animation"
        CLOSE_ANIMATION "window-close-animation"
    }
    mosaic "org.tuna.shell.mosaic" { OVERFLOW "overflow" }
    blur "org.tuna.shell.blur" {
        ENABLED "enabled"
        PANEL "panel"
        PANEL_OPAQUE "panel-opaque-near-windows"
        DASH "dash"
        QUICK_SETTINGS "quick-settings"
        POPUPS "popups"
        APP_FOLDERS "app-folder"
        OVERVIEW "overview"
    }
    blur_effect "org.tuna.shell.blur-my-shell" at "/org/gnome/shell/extensions/blur-my-shell/" {
        STRENGTH "sigma"
        BRIGHTNESS "brightness"
    }
    dock "org.tuna.shell.dock" at "/org/gnome/shell/extensions/dash-to-dock/" {
        ENABLED "enabled"
        POSITION "dock-position"
        FIXED "dock-fixed"
        AUTOHIDE "autohide"
        INTELLIHIDE "intellihide"
        INTELLIHIDE_MODE "intellihide-mode"
        FULLSCREEN "autohide-in-fullscreen"
        PRESSURE "require-pressure-to-show"
        ALL_MONITORS "multi-monitor"
        EXTEND "extend-height"
        ICON_SIZE "dash-max-icon-size"
        ICON_FIXED "icon-size-fixed"
        FAVORITES "show-favorites"
        RUNNING "show-running"
        APPS_BUTTON "show-show-apps-button"
        APPS_FIRST "show-apps-at-top"
        TRASH "show-trash"
        MOUNTS "show-mounts"
        MOUNTS_NETWORK "show-mounts-network"
        CLICK "click-action"
        MIDDLE_CLICK "middle-click-action"
        SCROLL "scroll-action"
        INDICATOR "running-indicator-style"
        START_ON_DESKTOP "disable-overview-on-startup"
        PUSH "pressure-threshold"
        SHOW_DELAY "show-delay"
        HIDE_DELAY "hide-delay"
        LENGTH "height-fraction"
        MONITOR "preferred-monitor-by-connector"
        MOUNTS_MOUNTED "show-mounts-only-mounted"
        SHIFT_CLICK "shift-click-action"
        SHIFT_MIDDLE_CLICK "shift-middle-click-action"
    }
    restore "org.tuna.desktop.session" {
        APPS "app-restore"
        WINDOWS "restore-windows"
    }
    color_filter "org.tuna.shell.color-filter" {
        ENABLED "enabled"
        FILTER "filter"
    }
    screenshot "org.tuna.shell.screenshot" { GRADIA "gradia-integration" }
    clipboard "org.tuna.shell.clipboard" {
        ENABLED "enabled"
        MAX_ITEMS "max-items"
        MAX_AGE "max-age"
        SENSITIVE_AGE "sensitive-max-age"
    }
    pointer "org.tuna.shell.pointer" { SHAKE "shake-to-find" }
    tray "org.tuna.shell.tray" { ENABLED "enabled" }
    extensions "org.tuna.shell.extensions" {
        DISABLE_USER "disable-user-extensions"
        ENABLED "enabled-extensions"
        REVOKED "revoked-capabilities"
    }
    remote_desktop "org.gnome.desktop.remote-desktop.rdp" {
        ENABLED "enable"
        VIEW_ONLY "view-only"
        PORT "port"
        CERTIFICATE "tls-cert"
        KEY "tls-key"
    }
    tuna_shell "org.tuna.shell" { AGENT "default-agent" }
    speech "org.tuna.speech" {
        PROVIDER "provider"
        VOICE "voice"
        RATE "rate"
        PITCH "pitch"
        HIGHLIGHT "highlight-words"
        SHORTCUTS "shortcuts-enabled"
        NOTIFICATIONS "read-notifications"
        CLIPBOARD "read-clipboard"
        TOGGLE "quick-settings-toggle"
    }
    read_aloud_keys "org.tuna.shell.keybindings" {
        SELECTION "speak-selection"
        WINDOW "read-window"
    }
    spiel "org.monotonous.libspiel" {
        DEFAULT_VOICE "default-voice"
        LANGUAGE_VOICES "language-voice-mapping"
    }
    orca_speech "org.gnome.Orca.Speech" at "/org/gnome/orca/default/speech/" {
        SERVER "speech-server-factory"
        SYNTHESIZER "synthesizer"
    }
    orca_voice "org.gnome.Orca.Voice" at "/org/gnome/orca/default/voice-sets/default/default/" {
        NAME "family-name"
        LANGUAGE "family-lang"
        RATE "rate"
        PITCH "pitch"
        ESTABLISHED "established"
    }
    dictation "org.tuna.dictation" {
        SERVER "endpoint"
        MODEL "model"
        REMOTE "allow-remote"
    }
    launcher "org.tuna.shell.launcher" {
        WINDOWS_YES "list-windows-allowed-clients"
        WINDOWS_NO "list-windows-denied-clients"
        CLIPBOARD_YES "clipboard-history-allowed-clients"
        CLIPBOARD_NO "clipboard-history-denied-clients"
        APPS "app-ids"
    }
    blur_popup "org.tuna.shell.blur-my-shell.popup" at "/org/gnome/shell/extensions/blur-my-shell/popup/" {
        MENUS "blur-menus"
        CALENDAR "blur-calendar"
        NOTIFICATIONS "blur-notifications"
        OSDS "blur-osds"
        SWITCHERS "blur-switchers"
        DIALOGS "blur-dialogs"
        BEHIND_DIALOGS "blur-behind-dialogs"
        CANDIDATES "blur-candidates"
        KEYBOARD "blur-keyboard"
        SCREENSHOT "blur-screenshot"
    }
    blur_app "org.tuna.shell.blur-my-shell.applications" at "/org/gnome/shell/extensions/blur-my-shell/applications/" {
        ENABLED "blur"
        ALL "enable-all"
        ONLY "whitelist"
        NEVER "blacklist"
    }
    tuna_search "org.tuna.shell.search" { FUZZY "fuzzy-app-search" }
    caffeine "org.tuna.shell.caffeine" {
        TOGGLE "show-toggle"
        RESTORE "restore-state"
        INDICATOR "show-indicator"
        NOTIFY "show-notifications"
        TIMER "show-timer"
        TIMES "duration-timer-list"
    }
    app_menu "org.tuna.shell.app-menu" {
        STORE_PAGES "flatpak-store-pages"
        STORE "store-app-id"
    }
    updates "org.tuna.shell.updates" {
        ENABLED "enabled"
        INTERVAL "check-interval"
        SOURCES "sources"
    }
    brightness "org.tuna.shell.brightness" { FLOOR "floor" }
    quick_settings "org.tuna.shell.quick-settings" {
        EDITABLE "editable"
        AUTO_BRIGHTNESS "auto-brightness"
    }
    magnifier "org.tuna.shell.magnifier" { SCROLL_ZOOM "scroll-zoom" }
    workspaces "org.tuna.shell.workspaces" { EDGE_FEEDBACK "edge-feedback" }
    top_bar "org.tuna.shell.panel" { BATTERY_GAUGE "battery-gauge" }
}
