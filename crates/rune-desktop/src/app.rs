//! The app trait, the state its widgets need, and the context that handlers get.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;

use rune::edit::KeyEvent;
use rune::{AppHandle, AppSpec, CloseResponse, Color, Cx, El, TextEdit, Titlebar, Tx, text_input};

use crate::restore::{Keeper, Restored};

/// An app. Its toolkit has the widgets.
pub trait App: Sized + 'static {
    /// Describes the window for the current state. Runs after every change.
    fn view(&self, b: &mut Build<'_, Self>) -> El;

    /// Changes what the system asked for, such as the dark style in a picture for the docs.
    fn look(&self, system: SystemLook) -> SystemLook {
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
}

/// What the system asks of every app.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SystemLook {
    /// The dark style.
    pub dark: bool,
    /// More contrast.
    pub high_contrast: bool,
    /// Less motion.
    pub reduced_motion: bool,
    /// Text size, 1 being the default.
    pub text_scale: f32,
    /// The accent colour, when the desktop has one.
    pub accent: Option<Color>,
}

impl SystemLook {
    fn of<S>(cx: &Cx<S>) -> Self {
        // Rune answers with macOS's blue when the desktop has no accent.
        let accent = cx.accent();
        let unset = rune::SystemAccent::DEFAULT.accent(cx.system_dark()) == accent;
        Self {
            dark: cx.system_dark(),
            high_contrast: cx.system_increased_contrast(),
            reduced_motion: cx.system_reduced_motion(),
            text_scale: cx.system_text_scale().clamp(0.5, 3.0),
            accent: (!unset).then_some(accent),
        }
    }
}

/// A handler taking a value.
pub type Callback<A, T> = Rc<dyn Fn(&mut A, T, &mut Event<'_>)>;
/// A handler for a plain press.
pub type Action<A> = Rc<dyn Fn(&mut A, &mut Event<'_>)>;

/// What a handler can do besides changing the app.
pub struct Event<'a> {
    ui: &'a mut UiState,
    /// Rune's transaction, for anything this library doesn't wrap.
    pub tx: &'a mut Tx,
}

impl Event<'_> {
    /// Opens the popup of the widget with this key, and closes any other. `None` closes it.
    pub fn set_popup(&mut self, key: Option<&str>) {
        self.ui.popup = key.map(str::to_owned);
    }

    /// Opens or closes what the widget with this key can expand.
    pub fn set_expanded(&mut self, key: &str, open: bool) {
        match open {
            true => self.ui.expanded.insert(key.into()),
            false => self.ui.expanded.remove(key),
        };
    }

    /// Gives the widget with this key the focus.
    pub fn focus(&mut self, key: &str) {
        self.tx.focus(key.to_owned(), true);
    }

    /// Asks the user for a file. `filters` name kinds of files by their extensions. `then` runs
    /// with the one picked, if any was, or with why the dialog didn't open.
    pub fn open_file<A: App>(
        &mut self,
        title: impl Into<String>,
        filters: &[(&str, &[&str])],
        then: impl FnOnce(&mut A, Result<PathBuf, String>, &mut Event<'_>) + 'static,
    ) {
        let mut options = rune::FileDialogOptions::new();
        options.title = title.into();
        for (name, extensions) in filters {
            options = options.filter(*name, extensions);
        }
        self.tx.open_file(options, picked(then));
    }

    /// Asks the user for a folder, like [`open_file`](Self::open_file).
    pub fn open_folder<A: App>(
        &mut self,
        title: impl Into<String>,
        then: impl FnOnce(&mut A, Result<PathBuf, String>, &mut Event<'_>) + 'static,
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

/// Hands what a file dialog answered to `then`.
fn picked<A: App>(
    then: impl FnOnce(&mut A, Result<PathBuf, String>, &mut Event<'_>) + 'static,
) -> impl FnOnce(&mut Shell<A>, rune::FileDialogResult, &mut Tx) + 'static {
    move |s, answer, tx| {
        s.act(tx, |app, ev| match answer {
            Ok(Some(path)) => then(app, Ok(path), ev),
            Ok(None) => {}
            Err(error) => then(app, Err(format!("{error:?}")), ev),
        });
    }
}

/// State that widgets need while they are being used, by widget key.
#[derive(Default)]
struct UiState {
    popup: Option<String>,
    expanded: HashSet<String>,
    edits: HashMap<String, Editing>,
    /// Counts the views.
    frame: Cell<u64>,
}

/// A text field in use.
#[derive(Default)]
struct Editing {
    edit: TextEdit,
    /// The frame whose field last took the text of the app.
    frame: u64,
}

/// The state Rune holds: the app, and what its widgets need. Seen in scenes and tests.
pub struct Shell<A> {
    /// The app.
    pub app: A,
    ui: UiState,
    titlebar: Option<f32>,
    keeper: Option<Keeper>,
}

impl<A: App> Shell<A> {
    /// Wraps `app`, for a headless `rune::Runtime` in tests (see [`view`](Self::view)).
    pub fn new(app: A) -> Self {
        Self {
            app,
            ui: UiState::default(),
            titlebar: None,
            keeper: None,
        }
    }

    /// Puts back what was there when the app last ran, and keeps what is there from now on.
    fn keep_with(&mut self, mut keeper: Keeper) {
        if let Some((state, why)) = keeper.restored() {
            self.app.restore(&state, why);
        }
        self.keeper = Some(keeper);
    }

    fn keep(&mut self) {
        if let Some(keeper) = &mut self.keeper {
            keeper.keep(self.app.save());
        }
    }

    fn closing(&mut self) {
        self.keep();
        self.app.closing();
        if let Some(mut keeper) = self.keeper.take() {
            keeper.end();
        }
    }

    /// Runs `f` as a handler would.
    pub fn act(&mut self, tx: &mut Tx, f: impl FnOnce(&mut A, &mut Event<'_>)) {
        let ui = &mut self.ui;
        f(&mut self.app, &mut Event { ui, tx });
    }

    fn may_close(&mut self, tx: &mut Tx) -> bool {
        let mut may = true;
        self.act(tx, |app, ev| may = app.may_close(ev));
        may
    }

    /// The Rune view of the app.
    pub fn view(&self, cx: &mut Cx<Self>) -> El {
        if let Some(height) = self.titlebar {
            cx.titlebar_height(height);
        }
        self.ui.frame.set(self.ui.frame.get() + 1);
        let look = self.app.look(SystemLook::of(cx));
        cx.reduced_motion(look.reduced_motion);
        let (width, height) = cx.window_size();
        let mut build = Build {
            look,
            width,
            height,
            maximized: cx.is_maximized() || cx.is_full_screen(),
            focused: cx.window_focused(),
            enabled: true,
            overlays: Vec::new(),
            ui: &self.ui,
            frame: Frame::default(),
            app: std::marker::PhantomData,
        };
        let view = self.app.view(&mut build);
        let (frame, overlays) = (build.frame, build.overlays);
        if let Some(color) = frame.foreground {
            cx.foreground(color);
        }
        if let Some((width, offset, color)) = frame.focus_ring {
            cx.focus_ring(width, offset, color);
        }
        if frame.press_on_return {
            cx.press_on_return();
        }
        overlays.into_iter().fold(view, El::child)
    }
}

/// What a toolkit asks of Rune for the whole window.
#[derive(Default)]
struct Frame {
    foreground: Option<Color>,
    focus_ring: Option<(f32, f32, Color)>,
    press_on_return: bool,
}

/// What widgets are built with.
pub struct Build<'a, A> {
    /// What the system asks for.
    pub look: SystemLook,
    /// Width of the window in points.
    pub width: f32,
    /// Height of the window in points.
    pub height: f32,
    /// Whether the window is maximized or full-screen, which has no rounded corners.
    pub maximized: bool,
    /// Whether the window has the focus.
    pub focused: bool,
    /// False while something that can't be used is built: no handler in it runs.
    pub enabled: bool,
    /// Popups and dialogs, drawn over the window in order. Each is a child of the root, so it
    /// needs its own position (`absolute`), layer and role.
    pub overlays: Vec<El>,
    ui: &'a UiState,
    frame: Frame,
    app: std::marker::PhantomData<fn(A)>,
}

impl<A: App> Build<'_, A> {
    /// Whether the popup of the widget with this key is open.
    pub fn is_popup(&self, key: &str) -> bool {
        self.ui.popup.as_deref() == Some(key)
    }

    /// Whether the widget with this key is expanded.
    pub fn is_expanded(&self, key: &str) -> bool {
        self.ui.expanded.contains(key)
    }

    /// A one-line text field bound to `value`: `typed` runs with the new text at every change, and
    /// the field shows what the app then has. It has no frame; the toolkit draws that around it
    /// and styles it further ([`rune::El::secure`], a placeholder, a label).
    pub fn field(
        &self,
        key: &str,
        value: &str,
        style: rune::TextStyle,
        typed: impl Fn(&mut A, String, &mut Event<'_>) + 'static,
    ) -> El {
        let mut edit = match self.ui.edits.get(key) {
            Some(editing) => editing.edit.clone(),
            None => TextEdit::new(value),
        };
        // The same model with other text: Rune tells fields apart by it, and drops a key for one
        // that it doesn't know.
        if edit.text != value {
            edit.replace_text(value);
        }
        let input = text_input(&edit, style).key(key.to_owned());
        let input = input.single_line();
        if !self.enabled {
            return input.disabled(true);
        }
        let (own, value) = (key.to_owned(), value.to_owned());
        let (changed, frame) = (own.clone(), self.ui.frame.get());
        input
            .on_edit(move |s: &mut Shell<A>| {
                let editing = s.ui.edits.entry(own.clone()).or_default();
                // What the app has stands over what was typed before. Rune also asks between
                // a change and the view that shows it, when `value` is out of date.
                if editing.frame < frame {
                    if editing.edit.text != value {
                        editing.edit.replace_text(value.clone());
                    }
                    editing.frame = frame;
                }
                &mut editing.edit
            })
            .on_input_change(move |s: &mut Shell<A>, tx: &mut Tx| {
                if let Some(editing) = s.ui.edits.get(&changed) {
                    let text = editing.edit.text.to_string();
                    s.act(tx, |app, ev| typed(app, text, ev));
                }
            })
    }

    /// The colour of text that says none.
    pub fn foreground(&mut self, color: Color) {
        self.frame.foreground = Some(color);
    }

    /// How the widget with the keyboard's focus is marked.
    pub fn focus_ring(&mut self, width: f32, offset: f32, color: Color) {
        self.frame.focus_ring = Some((width, offset, color));
    }

    /// Lets Enter do what Space does on a button.
    pub fn press_on_return(&mut self) {
        self.frame.press_on_return = true;
    }

    /// Turns an app handler into one Rune can call.
    pub fn press(
        &self,
        f: impl Fn(&mut A, &mut Event<'_>) + 'static,
    ) -> impl Fn(&mut Shell<A>, &mut Tx) + 'static {
        let enabled = self.enabled;
        move |s: &mut Shell<A>, tx: &mut Tx| {
            if enabled {
                s.act(tx, &f)
            }
        }
    }

    /// Does what the close button of the window does.
    pub fn close(&self) -> impl Fn(&mut Shell<A>, &mut Tx) + 'static {
        |s: &mut Shell<A>, tx: &mut Tx| {
            if s.may_close(tx) {
                tx.close_window();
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
        self.0.update(move |s, tx| s.act(tx, f));
    }
}

/// A named state for `--scene`.
pub type Scene<A> = (&'static str, fn(&mut Shell<A>));

/// Starts an [`App`].
pub struct Application<A: App> {
    id: String,
    title: String,
    size: (f32, f32),
    min_size: (f32, f32),
    families: (&'static str, &'static str),
    titlebar: Option<f32>,
    scenes: &'static [Scene<A>],
    saves_state: bool,
}

impl<A: App> Application<A> {
    /// An app with a reverse-DNS `id` matching its desktop file, and a window title.
    pub fn new(id: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            size: (800.0, 600.0),
            min_size: (360.0, 294.0),
            families: ("sans-serif", "ui-monospace"),
            titlebar: None,
            scenes: &[],
            saves_state: false,
        }
    }

    /// The window's first size, in points.
    pub fn size(mut self, width: f32, height: f32) -> Self {
        self.size = (width, height);
        self
    }

    /// The smallest the window gets.
    pub fn min_size(mut self, width: f32, height: f32) -> Self {
        self.min_size = (width, height);
        self
    }

    /// The interface font and the one for code, each as CSS's `font-family`.
    pub fn families(mut self, interface: &'static str, code: &'static str) -> Self {
        self.families = (interface, code);
        self
    }

    /// The app draws its own title bar, this high, with its own buttons. Without it the desktop
    /// draws one.
    pub fn titlebar(mut self, height: f32) -> Self {
        self.titlebar = Some(height);
        self
    }

    /// After a logout or a crash the app comes back with what [`App::save`] gave, on a desktop that
    /// does this. The app needs a desktop file named by its id, which starts it without arguments.
    pub fn saves_state(mut self) -> Self {
        self.saves_state = true;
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
        rune::set_app_id(self.id.clone());
        // Not for `--snap` and the like, which open no window.
        let saves_state = self.saves_state && !rune::is_headless();
        let saves_state = saves_state.then(|| self.id.clone());
        let titlebar = self.titlebar;
        let spec = AppSpec::<Shell<A>> {
            min_size: Some(self.min_size),
            scenes: self.scenes,
            families: self.families,
            poll: Some(|s, _, _| {
                let changed = s.app.poll();
                s.keep();
                changed
            }),
            on_key: Some(|s, key, tx| {
                let mut used = false;
                s.act(tx, |app, ev| used = app.key(key, ev));
                used
            }),
            ..AppSpec::without_init(self.title, self.size, |s: &Shell<A>, cx| s.view(cx))
        };
        let mut app = rune::App::new(spec)
            .app_id(self.id)
            .on_close_request(|s, tx| match s.may_close(tx) {
                true => CloseResponse::Close,
                false => CloseResponse::Defer,
            })
            .on_close(|s, _| s.closing());
        if let Some(height) = titlebar {
            app = app.titlebar(Titlebar::new(height).controls(false).own_frame(true));
        }
        let handle = Handle(app.handle());
        let closer = handle.clone();
        let keeper = saves_state
            .and_then(|id| Keeper::start(&id, move || closer.update(|_, ev| ev.close())));
        app.init(move || {
            let mut shell = Shell::new(init(handle));
            shell.titlebar = titlebar;
            if let Some(keeper) = keeper {
                shell.keep_with(keeper);
            }
            shell
        })
        .run();
    }
}
