//! Parts that let what is behind the shell show through, blurred by the compositor.

use std::cell::Cell;

use rune::{Color, El, SystemMaterial};

/// How the overview's parts are drawn over a backdrop that is blurred, in place of the usual.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OverviewStyle {
    /// Text and icons.
    pub text: Color,
    /// The search entry, the dash and folders.
    pub fill: Color,
    /// The search entry and folders under the pointer.
    pub hover: Color,
    /// The search entry with text in it.
    pub typing: Color,
    /// An item of the dash under the pointer, and one that is on.
    pub items: [Color; 2],
    /// The rings of the entry with text in it and of an app that wants to be looked at, where the
    /// usual ones would not show.
    pub rings: Option<[Color; 2]>,
    /// Whether the dash is drawn so too.
    pub dash: bool,
}

/// The colour of each part over the blur. `None` keeps the part opaque, with nothing behind it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glass {
    /// Whether the top bar is over a blur now, and its colour then: it fades in and out.
    pub panel: bool,
    /// What it draws over what shows through.
    pub panel_tint: Color,
    /// The dash and the dock.
    pub dash: Option<Color>,
    /// Quick settings.
    pub quick_settings: Option<Color>,
    /// Quick settings around an open menu.
    pub quick_settings_dimmed: Option<Color>,
    /// Menus of the top bar and of apps.
    pub menus: Option<Color>,
    /// The calendar with its notifications.
    pub calendar: Option<Color>,
    /// Notifications as they come.
    pub banners: Option<Color>,
    /// On-screen displays.
    pub osds: Option<Color>,
    /// The switchers of windows and of workspaces.
    pub switchers: Option<Color>,
    /// The size over a window that is being resized.
    pub resize: Option<Color>,
    /// Dialogs.
    pub dialogs: Option<Color>,
    /// The whole screen behind a dialog, which has a dark vignette of its own.
    pub backdrops: bool,
    /// What an input method offers.
    pub candidates: Option<Color>,
    /// The on-screen keyboard.
    pub keyboard: Option<Color>,
    /// An open folder of the app grid.
    pub folder: Option<Color>,
    /// Over a picture of the screen, which the shell draws and so blurs itself; with how far its
    /// corners are round.
    pub screenshot: Option<(Color, f32)>,
    /// The parts of the overview, which blur nothing themselves.
    pub overview: Option<OverviewStyle>,
}

impl Glass {
    /// Everything as it is without blur.
    pub const NONE: Self = Self {
        panel: false,
        panel_tint: Color::BLACK,
        dash: None,
        quick_settings: None,
        quick_settings_dimmed: None,
        menus: None,
        calendar: None,
        banners: None,
        osds: None,
        switchers: None,
        resize: None,
        dialogs: None,
        backdrops: false,
        candidates: None,
        keyboard: None,
        folder: None,
        screenshot: None,
        overview: None,
    };
}

impl Default for Glass {
    fn default() -> Self {
        Self::NONE
    }
}

thread_local! {
    static GLASS: Cell<Glass> = const { Cell::new(Glass::NONE) };
}

/// Makes parts look like this from now on, on this thread. Draw again after it.
pub fn set_glass(glass: Glass) {
    GLASS.set(glass);
}

/// What [`set_glass`] was last given on this thread.
pub fn glass() -> Glass {
    GLASS.get()
}

/// How the dash is drawn over the overview's backdrop, if not as usual.
pub(super) fn dash_style() -> Option<OverviewStyle> {
    glass().overview.filter(|style| style.dash)
}

/// `part` with this colour over a blur, or as it is.
pub fn behind(part: El, color: Option<Color>) -> El {
    match color {
        Some(color) => part.fill(color).system_material(SystemMaterial::Popover),
        None => part,
    }
}
