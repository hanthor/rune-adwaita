//! The app trait, its runtime state, and the context handlers get.

use std::cell::Cell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;

use rune::edit::KeyEvent;
use rune::{AppHandle, AppSpec, CloseResponse, Cx, El, TextEdit, Titlebar, Tx};

use rune_desktop::restore::{Keeper, Restored};

use crate::style::{HEADER_HEIGHT, Preferences, Style};
use crate::window::Window;

/// GNOME's interface and monospace fonts, for `AppSpec::families`.
pub const FONTS: (&str, &str) = ("Adwaita Sans, Inter", "Adwaita Mono, ui-monospace");

/// What Pango takes for style and not for the name of a font, at the end of a description,
/// without the dashes.
#[rustfmt::skip]
const STYLES: [&str; 46] = [
    "normal", "roman", "oblique", "italic", "smallcaps", "allsmallcaps", "petitecaps",
    "allpetitecaps", "unicase", "titlecaps", "thin", "ultralight", "extralight", "light",
    "semilight", "demilight", "book", "regular", "medium", "semibold", "demibold", "bold",
    "ultrabold", "extrabold", "heavy", "black", "ultraheavy", "extraheavy", "ultrablack",
    "extrablack", "ultracondensed", "extracondensed", "condensed", "semicondensed",
    "semiexpanded", "expanded", "extraexpanded", "ultraexpanded", "notrotated", "south",
    "upsidedown", "north", "rotatedleft", "east", "rotatedright", "west",
];

/// The families to draw in for a Pango font description such as `Inter Bold 11`, as in
/// `org.gnome.desktop.interface font-name`, with [`FONTS`] for when they aren't there.
pub fn font_families(description: &str) -> String {
    let size = |word: &str| {
        let number = word.strip_suffix("px");
        let number = number.unwrap_or_else(|| word.strip_suffix("pt").unwrap_or(word));
        number.parse().is_ok_and(|n: f32| n > 0.0 && n.is_finite())
    };
    let style = |word: &str| STYLES.contains(&word.replace('-', "").to_ascii_lowercase().as_str());
    let mut words: Vec<&str> = description.split_whitespace().collect();
    if words.last().is_some_and(|word| size(word)) {
        words.pop();
    }
    // A comma ends the families: what is before it is no style.
    while words.last().is_some_and(|word| style(word)) {
        words.pop();
    }
    match words.join(" ").trim_end_matches(',') {
        "" => FONTS.0.to_owned(),
        family => format!("{family}, {}", FONTS.0),
    }
}

const TOAST_SECONDS: f64 = 5.0;

/// An Adwaita app.
pub trait App: Sized + 'static {
    /// Describes the window for the current state. Runs after every change.
    fn view(&self, cx: &ViewCx) -> Window<Self>;

    /// Adjusts what the system asked for, e.g. to honour a setting this app is editing before
    /// the desktop has applied it.
    fn preferences(&self, system: Preferences) -> Preferences {
        system
    }

    /// Hears keys no widget used. True consumes the key.
    fn key(&mut self, _key: &KeyEvent, _ev: &mut Event<'_>) -> bool {
        false
    }

    /// Runs at the start of a frame, for housekeeping. True redraws.
    fn poll(&mut self) -> bool {
        false
    }

    /// Whether the window may close when the desktop or its close button asks for it. An app
    /// that says no can ask the user first and call [`Event::close`] afterwards, which doesn't
    /// come here.
    fn may_close(&mut self, _ev: &mut Event<'_>) -> bool {
        true
    }

    /// Runs as the window closes.
    fn closing(&mut self) {}

    /// What the app has to know to come back as it is now, as text of its own making, in an app
    /// that [saves its state](Application::saves_state). Asked at the start of every frame, so it
    /// has to be cheap. Don't put passwords or codes in it: it is kept in a file. At most 1 MiB.
    fn save(&self) -> String {
        String::new()
    }

    /// Goes back to what [`save`](Self::save) gave when the app last ran. Runs once, before the
    /// window opens, and only if there was any. The text may be from another version of the app.
    fn restore(&mut self, _state: &str, _why: Restored) {}

    /// The app was started again with these arguments, while it is running: see
    /// [`Application::single`].
    fn started_again(&mut self, _args: &[String], _ev: &mut Event<'_>) {}
}

/// What a view can read about its window.
#[derive(Clone, Debug)]
pub struct ViewCx {
    /// The look of this frame.
    pub style: Style,
    /// Width in points.
    pub width: f32,
    /// Height in points.
    pub height: f32,
    /// What is typed in the search bar of a [`crate::Sidebar::searchable`] sidebar.
    pub search: String,
}

/// A handler taking a value.
pub(crate) type Callback<A, T> = Rc<dyn Fn(&mut A, T, &mut Event<'_>)>;
/// A handler for a plain press.
pub(crate) type Action<A> = Rc<dyn Fn(&mut A, &mut Event<'_>)>;

/// What a handler can do besides changing the app.
pub struct Event<'a> {
    pub(crate) ui: &'a mut UiState,
    /// Rune's transaction, for anything this library doesn't wrap.
    pub tx: &'a mut Tx,
}

impl Event<'_> {
    /// Closes the open menu or popover, from a button inside it.
    pub fn close_popover(&mut self) {
        self.ui.popup = None;
    }

    /// Shows a toast for five seconds, after any already waiting.
    pub fn toast(&mut self, message: impl Into<String>) {
        self.ui.toasts.push_back(message.into());
        if self.ui.toasts.len() == 1 {
            self.ui.show_toast(self.tx);
        }
    }

    /// In a narrow window, shows the content pane (true) or the sidebar (false).
    pub fn show_content(&mut self, shown: bool) {
        self.ui.show_content = shown;
    }

    /// Opens or closes the sidebar's search bar, emptying it.
    pub fn set_searching(&mut self, on: bool) {
        self.ui.set_searching(on);
        if on {
            self.tx.focus(UiState::SEARCH, true);
        }
    }

    /// Asks the user for a file. `filters` name kinds of files by their extensions. `then` runs
    /// with the one picked, if any was.
    pub fn open_file<A: App>(
        &mut self,
        title: impl Into<String>,
        filters: &[(&str, &[&str])],
        then: impl FnOnce(&mut A, std::path::PathBuf, &mut Event<'_>) + 'static,
    ) {
        let mut options = rune::FileDialogOptions::new();
        options.title = title.into();
        for (name, extensions) in filters {
            options = options.filter(*name, extensions);
        }
        self.tx.open_file(options, picked(then));
    }

    /// Asks the user where to save a file, suggesting `name`. `then` runs with the place picked, if
    /// any was. The file may be there already.
    pub fn save_file<A: App>(
        &mut self,
        title: impl Into<String>,
        name: impl Into<String>,
        then: impl FnOnce(&mut A, std::path::PathBuf, &mut Event<'_>) + 'static,
    ) {
        let mut options = rune::FileDialogOptions::new();
        options.title = title.into();
        options.file_name = Some(name.into());
        self.tx.save_file(options, picked(then));
    }

    /// Forgets what is typed in the field with this key and hasn't been applied, such as a
    /// password that was used. A secret that was shown is hidden again.
    pub fn forget_typed(&mut self, key: &str) {
        self.ui.edits.remove(key);
        self.ui.expanded.remove(&format!("{key}-shown"));
    }

    /// Moves the keyboard to the field with this key.
    pub fn focus_field(&mut self, key: &str) {
        self.tx.focus(format!("{key}-entry"), true);
    }

    /// Asks the user for a folder. `then` runs with the one picked, if any was.
    pub fn open_folder<A: App>(
        &mut self,
        title: impl Into<String>,
        then: impl FnOnce(&mut A, std::path::PathBuf, &mut Event<'_>) + 'static,
    ) {
        let mut options = rune::FileDialogOptions::new();
        options.title = title.into();
        self.tx.open_folder(options, picked(then));
    }

    /// Closes the window.
    pub fn close(&mut self) {
        self.tx.close_window();
    }
}

/// Opens the sidebar's search with the letter typed, when nothing else wanted it.
fn start_search(key: &KeyEvent, ev: &mut Event<'_>) -> bool {
    let rune::Key::Text(text) = &key.key else {
        return false;
    };
    let held = key.mods.ctrl || key.mods.alt || key.mods.cmd;
    let free = ev.ui.searchable.get() && !ev.ui.searching && ev.ui.popup.is_none();
    if held || !free || text.trim().is_empty() || text.chars().any(char::is_control) {
        return false;
    }
    ev.set_searching(true);
    let typed = rune::TextEdit::new(text.clone());
    ev.ui.edits.insert(UiState::SEARCH.into(), typed);
    true
}

/// Hands what a file dialog answered to `then`.
fn picked<A: App>(
    then: impl FnOnce(&mut A, std::path::PathBuf, &mut Event<'_>) + 'static,
) -> impl FnOnce(&mut Shell<A>, rune::FileDialogResult, &mut Tx) + 'static {
    move |s, answer, tx| {
        s.event(tx, |app, ev| match answer {
            Ok(Some(path)) => then(app, path, ev),
            Ok(None) => {}
            Err(_) => ev.toast("Couldn’t open the file dialog"),
        });
    }
}

/// State widgets need while they are being used.
#[derive(Default)]
pub(crate) struct UiState {
    /// The text field with the focus, by widget key.
    pub(crate) field: Option<String>,
    /// The one open popover, by widget key.
    pub popup: Option<String>,
    pub expanded: HashSet<String>,
    /// Text being edited, by widget key.
    pub edits: HashMap<String, TextEdit>,
    pub toasts: VecDeque<String>,
    toast_due: f64,
    pub show_content: bool,
    pub searching: bool,
    /// Whether there is a sidebar to search, so that typing anywhere starts it.
    pub searchable: Cell<bool>,
}

impl UiState {
    pub(crate) const SEARCH: &str = "sidebar-search";

    fn search_text(&self) -> &str {
        match self.edits.get(Self::SEARCH) {
            Some(edit) if self.searching => edit.text.as_str(),
            _ => "",
        }
    }

    pub(crate) fn set_searching(&mut self, on: bool) {
        self.searching = on;
        self.edits.remove(Self::SEARCH);
    }

    fn show_toast(&mut self, tx: &mut Tx) {
        self.toast_due = tx.clock() + TOAST_SECONDS;
        tx.wake_at(self.toast_due);
    }

    pub(crate) fn dismiss_toast(&mut self, tx: &mut Tx) {
        self.toasts.pop_front();
        if !self.toasts.is_empty() {
            self.show_toast(tx);
        }
    }
}

/// The state Rune holds: the app, and what its widgets need. Seen in scenes and tests.
pub struct Shell<A> {
    /// The app.
    pub app: A,
    pub(crate) ui: UiState,
    keeper: Option<Keeper>,
}

impl<A: App> Shell<A> {
    /// Wraps `app`, for a headless `rune::Runtime` in tests (see [`view`](Self::view)).
    pub fn new(app: A) -> Self {
        Self {
            app,
            ui: UiState::default(),
            keeper: None,
        }
    }

    pub(crate) fn event(&mut self, tx: &mut Tx, f: impl FnOnce(&mut A, &mut Event<'_>)) {
        f(
            &mut self.app,
            &mut Event {
                ui: &mut self.ui,
                tx,
            },
        );
    }

    /// Runs `f` as a handler would, for scenes and tests.
    pub fn act(&mut self, tx: &mut Tx, f: impl FnOnce(&mut A, &mut Event<'_>)) {
        self.event(tx, f);
    }

    /// A key that no widget used. Whether something here did.
    pub(crate) fn unused_key(&mut self, key: &KeyEvent, tx: &mut Tx) -> bool {
        let mut used = false;
        self.event(tx, |app, ev| {
            used = app.key(key, ev) || start_search(key, ev)
        });
        used
    }

    fn may_close(&mut self, tx: &mut Tx) -> bool {
        let mut may = true;
        self.event(tx, |app, ev| may = app.may_close(ev));
        may
    }

    /// What the close button in the header does.
    pub(crate) fn ask_to_close(&mut self, tx: &mut Tx) {
        if self.may_close(tx) {
            tx.close_window();
        }
    }

    /// The Rune view of the app.
    pub fn view(&self, cx: &mut Cx<Self>) -> El {
        let style = Style::new(self.app.preferences(Preferences::system(cx)));
        cx.reduced_motion(style.prefs.reduced_motion);
        cx.foreground(style.fg);
        cx.focus_ring(2.0, -2.0, style.focus());
        // As in GTK, Enter does what Space does.
        cx.press_on_return();
        cx.titlebar_height(HEADER_HEIGHT);
        let (width, height) = cx.window_size();
        let search = self.ui.search_text().to_owned();
        let view = ViewCx {
            style,
            width,
            height,
            search,
        };
        let window = self.app.view(&view);
        let mut build = Build {
            style,
            ui: &self.ui,
            overlays: Vec::new(),
            width,
            height,
            pane: width,
            maximized: cx.is_maximized() || cx.is_full_screen(),
            focused: cx.window_focused(),
            enabled: true,
            edges: (true, true),
            back: None,
            corners: [0.0; 4],
        };
        window.build(&mut build)
    }

    /// Puts back what was there when the app last ran, and keeps what is there from now on.
    fn keep_with(&mut self, mut keeper: Keeper) {
        if let Some((state, why)) = keeper.restored()
            && let Some((pane, state)) = state.split_once('\n')
        {
            self.ui.show_content = why.was_open() && pane == "content";
            if !state.is_empty() {
                self.app.restore(state, why);
            }
        }
        self.keeper = Some(keeper);
    }

    /// Hands what the app wants back to the one who keeps it, with the pane a narrow window shows.
    fn keep(&mut self) {
        if let Some(keeper) = &mut self.keeper {
            let pane = if self.ui.show_content {
                "content"
            } else {
                "sidebar"
            };
            keeper.keep(format!("{pane}\n{}", self.app.save()));
        }
    }

    fn closing(&mut self) {
        self.keep();
        self.app.closing();
        if let Some(mut keeper) = self.keeper.take() {
            keeper.end();
        }
    }

    fn poll(&mut self, tx: &mut Tx) -> bool {
        let mut changed = self.app.poll();
        self.keep();
        // The user's font, at the start and whenever something wakes the app: an app that
        // [watches](crate::gsettings::Settings::watch) `org.gnome.desktop.interface` follows
        // it as it changes. Asking for the families that are in use costs nothing.
        #[cfg(feature = "gsettings")]
        tx.set_font_families(font_families(&crate::gsettings::font_name()), FONTS.1);
        if !self.ui.toasts.is_empty() && tx.clock() >= self.ui.toast_due {
            self.ui.dismiss_toast(tx);
            changed = true;
        }
        changed
    }
}

/// What widgets are built with. Custom [`crate::Row`]s get one.
pub struct Build<'a, A> {
    /// The look of this frame.
    pub style: Style,
    pub(crate) ui: &'a UiState,
    /// Popovers and dialogs, drawn over the window in order.
    pub overlays: Vec<El>,
    pub(crate) width: f32,
    pub(crate) height: f32,
    /// Width of the pane a page is in.
    pub(crate) pane: f32,
    pub(crate) maximized: bool,
    pub(crate) focused: bool,
    /// Whether a header bar here touches the window's start and end, where the buttons go.
    pub(crate) edges: (bool, bool),
    /// What a header bar's back button does.
    pub(crate) back: Option<Action<A>>,
    /// False while a group that can't be used is built: nothing in it reacts.
    pub(crate) enabled: bool,
    /// Corner radii (from the top left, clockwise) of the row being built, for its highlight.
    pub corners: [f32; 4],
}

impl<A: App> Build<'_, A> {
    /// How wide the window is.
    pub fn width(&self) -> f32 {
        self.width
    }

    /// How wide the pane a page is in is: the window without its sidebar.
    pub fn pane_width(&self) -> f32 {
        self.pane
    }

    /// Turns a handler of pinches, and of Ctrl with the wheel, into one Rune can call with
    /// [`rune::El::on_magnify`].
    pub fn magnify(
        &self,
        f: impl Fn(&mut A, rune::MagnifyEvent, &mut Event<'_>) + 'static,
    ) -> impl Fn(&mut Shell<A>, rune::MagnifyEvent, &mut Tx) -> bool + 'static {
        let enabled = self.enabled;
        move |s: &mut Shell<A>, pinch, tx: &mut Tx| {
            if enabled {
                s.event(tx, |app, ev| f(app, pinch, ev));
            }
            enabled
        }
    }

    /// Turns an app handler into one Rune can call.
    pub fn press(
        &self,
        f: impl Fn(&mut A, &mut Event<'_>) + 'static,
    ) -> impl Fn(&mut Shell<A>, &mut Tx) + 'static {
        let enabled = self.enabled;
        move |s: &mut Shell<A>, tx: &mut Tx| {
            if enabled {
                s.event(tx, &f)
            }
        }
    }
}

/// Reaches a running app from another thread.
pub struct Handle<A: App>(AppHandle<Shell<A>>);

impl<A: App> Clone for Handle<A> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<A: App> Handle<A> {
    /// Runs `f` on the UI thread and redraws.
    pub fn update(&self, f: impl FnOnce(&mut A, &mut Event<'_>) + Send + 'static) {
        self.0.update(move |s, tx| s.event(tx, f));
    }

    /// Brings the window to the front, as far as the desktop lets it.
    pub fn present(&self) {
        self.0.open();
    }
}

/// A named state for `--scene`.
pub type Scene<A> = (&'static str, fn(&mut Shell<A>));

/// Starts an [`App`].
pub struct Application<A: App> {
    id: String,
    title: String,
    size: (f32, f32),
    scenes: &'static [Scene<A>],
    single: bool,
    saves_state: bool,
}

impl<A: App> Application<A> {
    /// An app with a reverse-DNS `id` matching its desktop file, and a window title.
    pub fn new(id: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            size: (800.0, 600.0),
            scenes: &[],
            single: false,
            saves_state: false,
        }
    }

    /// Runs once for each user. Starting it again hands the arguments to the one that runs, which
    /// comes to the front: see [`App::started_again`].
    pub fn single(mut self) -> Self {
        self.single = true;
        self
    }

    /// After a logout or a crash the app comes back with what [`App::save`] gave, on a desktop that
    /// does this. The app needs a desktop file named by its id, which starts it without arguments.
    pub fn saves_state(mut self) -> Self {
        self.saves_state = true;
        self
    }

    /// The window's first size, in points.
    pub fn size(mut self, width: f32, height: f32) -> Self {
        self.size = (width, height);
        self
    }

    /// States that `--snap out.png --scene NAME` can render.
    pub fn scenes(mut self, scenes: &'static [Scene<A>]) -> Self {
        self.scenes = scenes;
        self
    }

    /// Opens the window and runs until it closes. `init` makes the app; the handle it gets
    /// reaches the app from other threads.
    pub fn run(self, init: impl FnOnce(Handle<A>) -> A + 'static) {
        // Not for `--snap` and the like, which are about this very program.
        let tool = std::env::args().any(|a| a.starts_with("--"));
        if self.single && !tool && !rune::single_instance(&self.id) {
            return;
        }
        rune::set_app_id(self.id.clone());
        let saves_state = (self.saves_state && !tool).then(|| self.id.clone());
        let spec = AppSpec::<Shell<A>> {
            min_size: Some((360.0, 294.0)),
            scenes: self.scenes,
            families: FONTS,
            poll: Some(|s, _, tx| s.poll(tx)),
            on_key: Some(|s, key, tx| s.unused_key(key, tx)),
            ..AppSpec::without_init(self.title, self.size, |s: &Shell<A>, cx| s.view(cx))
        };
        let app = rune::App::new(spec)
            .app_id(self.id)
            .titlebar(Titlebar::new(HEADER_HEIGHT).controls(false).own_frame(true))
            .on_close_request(|s, tx| match s.may_close(tx) {
                true => CloseResponse::Close,
                false => CloseResponse::Defer,
            })
            .on_close(|s, _| s.closing());
        let handle = Handle(app.handle());
        let window = app.handle();
        let app = app.on_open_args(move |s: &mut Shell<A>, launch, tx| {
            let args = launch.args.iter().map(|a| a.to_string_lossy().into_owned());
            let args: Vec<_> = args.collect();
            s.event(tx, |app, ev| app.started_again(&args, ev));
            window.open();
        });
        let closer = handle.clone();
        let keeper = saves_state
            .and_then(|id| Keeper::start(&id, move || closer.update(|_, ev| ev.close())));
        app.init(move || {
            let mut shell = Shell::new(init(handle));
            if let Some(keeper) = keeper {
                shell.keep_with(keeper);
            }
            shell
        })
        .run();
    }
}

#[cfg(test)]
mod font_tests {
    use super::{FONTS, font_families};

    #[test]
    fn a_font_description_gives_the_family_and_gnomes_behind_it() {
        let with = |family: &str| format!("{family}, {}", FONTS.0);
        assert_eq!(font_families("Inter 11"), with("Inter"));
        assert_eq!(
            font_families("DejaVu Sans Bold Italic 22"),
            with("DejaVu Sans")
        );
        assert_eq!(font_families("Archivo Black, 11"), with("Archivo Black"));
        assert_eq!(font_families("Inter 22px"), with("Inter"));
        assert_eq!(font_families(""), FONTS.0);
        assert_eq!(font_families("Bold 11"), FONTS.0);
    }
}
