//! Long lists made from a model, as `GtkListView` shows them: only the rows in sight are built.
//!
//! The work of windowing is Rune's [`virtual_rows`](rune::El::virtual_rows): rows of any height,
//! measured as they appear, kept by id, with the row being read holding its place when rows are
//! added or moved above it. [`ListView`] adds what an app expects of a list on top of that.

use std::borrow::Cow;
use std::collections::HashSet;
use std::ops::Range;
use std::rc::Rc;

use rune::{
    El, GrowthSpec, Mods, OverscrollBehavior, PointerPress, ScrollSpec, Tx, col, el, row, text,
};

use crate::app::{App, Build, Callback, Event, Shell};
use crate::style::MENU_RADIUS;
use crate::widgets::{Menu, Widget};

/// How many rows from an end of the list count as having reached it.
const REACH: usize = 10;

/// What the builder of a row is told about it.
#[derive(Clone, Copy, Debug)]
pub struct ListRow {
    /// Where the row is now. Use it to read the model while building, never in a handler: rows
    /// move.
    pub index: usize,
    /// Whether it is selected.
    pub selected: bool,
    /// Whether it is one of the [`ListView::headers`].
    pub header: bool,
    /// The look of this frame.
    pub style: crate::Style,
}

type Id<A> = Rc<dyn for<'a> Fn(&'a A, usize) -> Cow<'a, str>>;
type BuildRow<A> = Rc<dyn Fn(&A, ListRow) -> Box<dyn Widget<A>>>;
type ContextMenu<A> = Rc<dyn Fn(&A, &str) -> Menu<A>>;
type Change<A, T> = Rc<dyn Fn(&mut A, T)>;

/// A list of `count` rows made from the app's state (`GtkListView` and its factory).
///
/// Only the rows in and near the viewport are built, so it can hold tens of thousands. A row
/// has an **id**, which must be unique in the list and stay with its item: heights, focus,
/// selection and the reader's place are kept by it.
///
/// It scrolls itself, so give it room that doesn't scroll: [`Page::fill`](crate::Page::fill),
/// [`Sidebar::body`](crate::Sidebar::body) or [`Window::custom`](crate::Window::custom).
///
/// ```
/// use adw::prelude::*;
///
/// struct Chat { rooms: Vec<(String, String)>, open: Option<String> }
///
/// impl App for Chat {
///     fn view(&self, _: &ViewCx) -> Window<Self> {
///         let rooms = ListView::new(
///             "rooms",
///             self.rooms.len(),
///             |c: &Chat, i| c.rooms[i].0.as_str().into(),
///             |c: &Chat, row| Label::new(c.rooms[row.index].1.clone()),
///         )
///         .navigation_sidebar()
///         .selected(self.open.clone())
///         .on_select(|c: &mut Chat, id, _| c.open = Some(id));
///         Window::new(Page::fill("Rooms", rooms))
///     }
/// }
/// ```
///
/// A row has GTK's padding around what it shows: 6 points above and below, and 12 beside (8 in a
/// [`ListView::navigation_sidebar`]).
///
/// Widgets in a row can't open popovers, such as a [`crate::MenuButton`]'s: what a row opens is
/// drawn with the window, which is built before the rows are. Use [`ListView::context_menu`].
pub struct ListView<A> {
    key: String,
    label: String,
    count: usize,
    estimate: f32,
    id: Id<A>,
    row: BuildRow<A>,
    revision: Option<u64>,
    headers: Rc<[usize]>,
    names: Option<Id<A>>,
    selected: Option<String>,
    many: Option<Rc<HashSet<String>>>,
    on_select: Option<Callback<A, String>>,
    on_selection: Option<Callback<A, Vec<String>>>,
    menu: Option<ContextMenu<A>>,
    on_reach_start: Option<Change<A, ()>>,
    on_reach_end: Option<Change<A, ()>>,
    on_visible: Option<Change<A, Range<usize>>>,
    on_at_bottom: Option<Change<A, bool>>,
    stick_to_bottom: bool,
    sidebar: bool,
    separators: bool,
    placeholder: Option<Box<dyn Widget<A>>>,
}

impl<A: App> ListView<A> {
    /// A list of `count` rows. `key` must be unique in the window, `id` names the row at an
    /// index, and `row` draws it.
    pub fn new<W: Widget<A> + 'static>(
        key: impl Into<String>,
        count: usize,
        id: impl for<'a> Fn(&'a A, usize) -> Cow<'a, str> + 'static,
        row: impl Fn(&A, ListRow) -> W + 'static,
    ) -> Self {
        let key = key.into();
        Self {
            label: key.clone(),
            key,
            count,
            estimate: 40.0,
            id: Rc::new(id),
            row: Rc::new(move |app, state| Box::new(row(app, state))),
            revision: None,
            headers: Rc::from([]),
            names: None,
            selected: None,
            many: None,
            on_select: None,
            on_selection: None,
            menu: None,
            on_reach_start: None,
            on_reach_end: None,
            on_visible: None,
            on_at_bottom: None,
            stick_to_bottom: false,
            sidebar: false,
            separators: false,
            placeholder: None,
        }
    }

    /// What assistive technology calls the list.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    /// About how tall a row is, 40 by default. Rows not seen yet count as this much.
    pub fn estimated_row_height(mut self, height: f32) -> Self {
        self.estimate = height;
        self
    }

    /// A number that the app changes whenever ids are added, removed or move. While it is the
    /// same, ids aren't read again, so a long list costs as little to update as a short one.
    /// Without it every id is read for every frame the app draws.
    pub fn revision(mut self, revision: u64) -> Self {
        self.revision = Some(revision);
        self
    }

    /// The rows that are section headers. They stay at the top while their section scrolls by,
    /// and can't be selected or focused.
    pub fn headers(mut self, indices: impl IntoIterator<Item = usize>) -> Self {
        let mut indices: Vec<usize> = indices.into_iter().collect();
        indices.sort_unstable();
        indices.dedup();
        self.headers = indices.into();
        self
    }

    /// The name of the row at an index, read out for it and searched when letters are typed, also
    /// for rows that aren't built.
    pub fn row_names(
        mut self,
        name: impl for<'a> Fn(&'a A, usize) -> Cow<'a, str> + 'static,
    ) -> Self {
        self.names = Some(Rc::new(name));
        self
    }

    /// The selected row. When it changes, the list scrolls to it.
    pub fn selected(mut self, id: Option<impl Into<String>>) -> Self {
        self.selected = id.map(Into::into);
        self
    }

    /// Makes rows selectable: runs `f` with the id of the row pressed, or reached by the arrow
    /// keys and pressed with Enter or Space.
    pub fn on_select(mut self, f: impl Fn(&mut A, String, &mut Event<'_>) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }

    /// The selected rows, when several can be.
    pub fn selected_many<I: Into<String>>(mut self, ids: impl IntoIterator<Item = I>) -> Self {
        self.many = Some(Rc::new(ids.into_iter().map(Into::into).collect()));
        self
    }

    /// Lets several rows be selected, with Ctrl and Shift as in GTK. `f` gets all of them, in
    /// the list's order. Takes the place of [`ListView::on_select`].
    pub fn on_selection(
        mut self,
        f: impl Fn(&mut A, Vec<String>, &mut Event<'_>) + 'static,
    ) -> Self {
        self.on_selection = Some(Rc::new(f));
        self
    }

    /// The menu of the row with an id, opened by the secondary button, a long press, the Menu key
    /// or Shift+F10. A menu with nothing in it isn't shown.
    pub fn context_menu(mut self, f: impl Fn(&A, &str) -> Menu<A> + 'static) -> Self {
        self.menu = Some(Rc::new(f));
        self
    }

    /// Runs `f` when one of the first ten rows comes into sight, to load older ones. It runs again
    /// as the list scrolls or changes there, so ignore it while already loading.
    ///
    /// This and the three after it run while the list is laid out, so they can change the app but
    /// get no [`Event`]. Use a [`crate::Handle`] for what takes time.
    pub fn on_reach_start(mut self, f: impl Fn(&mut A) + 'static) -> Self {
        self.on_reach_start = Some(Rc::new(move |app, ()| f(app)));
        self
    }

    /// The same for the last ten rows.
    pub fn on_reach_end(mut self, f: impl Fn(&mut A) + 'static) -> Self {
        self.on_reach_end = Some(Rc::new(move |app, ()| f(app)));
        self
    }

    /// Runs `f` with the indices of the rows in sight, when they change: to mark messages read,
    /// or to fetch avatars.
    pub fn on_visible(mut self, f: impl Fn(&mut A, Range<usize>) + 'static) -> Self {
        self.on_visible = Some(Rc::new(f));
        self
    }

    /// Runs `f` when the end of the list comes into or goes out of sight, for a button that jumps
    /// to it.
    pub fn on_at_bottom(mut self, f: impl Fn(&mut A, bool) + 'static) -> Self {
        self.on_at_bottom = Some(Rc::new(f));
        self
    }

    /// Starts at the end and stays there as rows arrive, until scrolled away from, as a chat does.
    /// Rows too few to fill the list sit at its end.
    pub fn stick_to_bottom(mut self) -> Self {
        self.stick_to_bottom = true;
        self
    }

    /// The look of a sidebar's rows (`.navigation-sidebar`): inset, rounded and a little apart.
    pub fn navigation_sidebar(mut self) -> Self {
        self.sidebar = true;
        self
    }

    /// A line between rows (`show-separators`).
    pub fn separators(mut self) -> Self {
        self.separators = true;
        self
    }

    /// What is shown while there are no rows, usually a [`crate::StatusPage`].
    pub fn placeholder(mut self, widget: impl Widget<A> + 'static) -> Self {
        self.placeholder = Some(Box::new(widget));
        self
    }
}

impl<A: App> Widget<A> for ListView<A> {
    fn build(self: Box<Self>, b: &mut Build<'_, A>) -> El {
        let list = *self;
        context_menu(&list.key, b);
        let fill = col().w_full().grow(1.0).shrink().min_h(0.0);
        if list.count == 0
            && let Some(placeholder) = list.placeholder
        {
            return fill.key(list.key).child(placeholder.build(b));
        }
        let mut viewport = fill
            .key(list.key.clone())
            .scroll(ScrollSpec {
                stick_bottom: list.stick_to_bottom,
            })
            .overscroll_behavior(OverscrollBehavior::None)
            // Also for rows that only change places, which Rune would let slide.
            .scroll_anchor();
        // At its top, a list shows what arrives there, as a room list does a room with news.
        // A chat's history instead arrives above what is being read.
        if !list.stick_to_bottom {
            viewport = viewport.scroll_anchor_off_top();
        }
        if let Some(f) = list.on_at_bottom.clone() {
            viewport = viewport.on_at_bottom(move |s: &mut Shell<A>, at| f(&mut s.app, at));
        }
        if list.stick_to_bottom {
            viewport = viewport.child(el().grow(1.0));
        }
        viewport.child(rows(list, b))
    }
}

/// The growth stack that holds the rows.
fn rows<A: App>(list: ListView<A>, b: &Build<'_, A>) -> El {
    let selectable = list.on_select.is_some() || list.on_selection.is_some();
    let count = list.count;
    let mut stack = col()
        .key(format!("{}-rows", list.key))
        .w_full()
        .shrink_by(0.0)
        .growth(GrowthSpec::default())
        .role(if selectable { "listbox" } else { "list" })
        .label(list.label.clone())
        .focus_group()
        // As GtkListView, the arrows stop at the ends.
        .focus_group_wrap(false);
    if list.on_selection.is_some() {
        stack = stack.multiselectable(true);
    }
    if list.sidebar {
        stack = stack.py(6.0).gap(2.0);
    }

    // Rows are built after this frame's view, so their builder owns what it needs.
    let shared = Rc::new(Shared {
        key: list.key.clone(),
        count,
        id: list.id.clone(),
        headers: list.headers.clone(),
        row: list.row,
        names: list.names.clone(),
        selected: list.selected.clone(),
        many: list.many,
        on_select: list.on_select,
        on_selection: list.on_selection,
        menu: list.menu,
        sidebar: list.sidebar,
        separators: list.separators,
        selectable,
    });
    let frame = Frame {
        style: b.style,
        width: b.width,
        height: b.height,
        pane: b.pane,
        maximized: b.maximized,
        focused: b.focused,
        enabled: b.enabled,
        corners: b.corners,
    };
    let id = list.id;
    stack = stack.virtual_rows(
        count,
        list.estimate,
        move |s: &Shell<A>, i| id(&s.app, i),
        move |s: &Shell<A>, i| one_row(&shared, frame, s, i),
    );
    if let Some(revision) = list.revision {
        stack = stack.virtual_rows_version(revision);
    }
    if !list.headers.is_empty() {
        stack = stack.virtual_sticky_headers(list.headers.iter().copied());
    }
    if let Some(names) = list.names {
        let headers = list.headers;
        stack = stack.virtual_row_labels(move |s: &Shell<A>, i| {
            if headers.binary_search(&i).is_ok() {
                Cow::Borrowed("")
            } else {
                names(&s.app, i)
            }
        });
    }
    if let Some(selected) = &list.selected {
        stack = stack
            .reveal_selected(true)
            .virtual_selected_row(Some(selected));
    }

    let (reach_start, reach_end, visible) =
        (list.on_reach_start, list.on_reach_end, list.on_visible);
    if reach_start.is_some() || reach_end.is_some() || visible.is_some() {
        stack = stack.on_visible_rows(move |s: &mut Shell<A>, range: Range<usize>| {
            let mut changed = false;
            if let Some(f) = reach_start.as_ref().filter(|_| range.start < REACH) {
                f(&mut s.app, ());
                changed = true;
            }
            if let Some(f) = reach_end.as_ref().filter(|_| range.end + REACH > count) {
                f(&mut s.app, ());
                changed = true;
            }
            if let Some(f) = &visible {
                f(&mut s.app, range);
                changed = true;
            }
            changed
        });
    }
    stack
}

/// What every row of a list is built from.
struct Shared<A> {
    key: String,
    count: usize,
    id: Id<A>,
    headers: Rc<[usize]>,
    row: BuildRow<A>,
    names: Option<Id<A>>,
    selected: Option<String>,
    many: Option<Rc<HashSet<String>>>,
    on_select: Option<Callback<A, String>>,
    on_selection: Option<Callback<A, Vec<String>>>,
    menu: Option<ContextMenu<A>>,
    sidebar: bool,
    separators: bool,
    selectable: bool,
}

/// What [`Build`] says about the window, kept for rows built later.
#[derive(Clone, Copy)]
struct Frame {
    style: crate::Style,
    width: f32,
    height: f32,
    pane: f32,
    maximized: bool,
    focused: bool,
    enabled: bool,
    corners: [f32; 4],
}

fn one_row<A: App>(list: &Rc<Shared<A>>, frame: Frame, shell: &Shell<A>, i: usize) -> El {
    let id = (list.id)(&shell.app, i).into_owned();
    let header = list.headers.binary_search(&i).is_ok();
    let selected = match &list.many {
        Some(many) => many.contains(&id),
        None => list.selected.as_deref() == Some(&id),
    };
    let s = frame.style;
    let mut b = Build {
        style: s,
        ui: &shell.ui,
        overlays: Vec::new(),
        width: frame.width,
        height: frame.height,
        pane: frame.pane,
        maximized: frame.maximized,
        focused: frame.focused,
        edges: (false, false),
        back: None,
        enabled: frame.enabled,
        corners: frame.corners,
    };
    let state = ListRow {
        index: i,
        selected,
        header,
        style: s,
    };
    let content = (list.row)(&shell.app, state).build(&mut b);
    // A header covers the rows that scroll under it.
    if header {
        let e = col().w_full().fill(s.window_bg);
        return e.child(content);
    }

    // One element for the row, so that its id finds what is focused and pressed.
    let mut body = row().shrink_by(0.0).items_center().py(6.0);
    body = if list.sidebar {
        // Stretched, not `w_full`, which would leave no room for the margin at the end.
        body.self_stretch().mx(6.0).px(8.0).radius(MENU_RADIUS)
    } else {
        body.w_full().px(12.0)
    };
    if list.separators && i > 0 && list.headers.binary_search(&(i - 1)).is_err() {
        body = body.border_sides([1.0, 0.0, 0.0, 0.0], s.separator());
    }
    body = body
        .child(content.grow(1.0).shrink().min_w(0.0))
        .role(if list.selectable {
            "option"
        } else {
            "listitem"
        })
        .focusable(true)
        .focus_ring(2.0, -2.0, s.focus());
    if let Some(names) = &list.names {
        body = body.label(names(&shell.app, i).into_owned());
    }
    if list.selectable {
        let (fill, hover, press) = if selected {
            (0.1, 0.13, 0.19)
        } else {
            (0.0, 0.07, 0.16)
        };
        body = body
            .a11y_selected(selected)
            .fill(s.tint(fill))
            .hover(s.tint(hover))
            .press(s.tint(press));
        body = select_on_press(body, list, &id);
    }
    if list.menu.is_some() {
        let (shared, row_id) = (list.clone(), id.clone());
        let open = move |shell: &mut Shell<A>, at: PointerPress, _: &mut Tx| {
            open_menu(shell, &shared, row_id.clone(), [at.x, at.y]);
        };
        let held = open.clone();
        body = body
            .on_secondary_press(open)
            .on_long_press(move |shell: &mut Shell<A>, p, tx| held(shell, p.window(), tx));
    }
    body
}

/// What a plain press does, and with Ctrl and Shift.
fn select_on_press<A: App>(e: El, list: &Rc<Shared<A>>, id: &str) -> El {
    let pressed = |how: Mods| {
        let (list, id) = (list.clone(), id.to_owned());
        move |shell: &mut Shell<A>, tx: &mut Tx| select(shell, tx, &list, &id, how)
    };
    let mut e = e.on_press(pressed(Mods::NONE));
    if list.on_selection.is_some() {
        e = e
            .on_press_with(Mods::CMD, pressed(Mods::CMD))
            .on_press_with(Mods::SHIFT, pressed(Mods::SHIFT));
    }
    e
}

fn select<A: App>(shell: &mut Shell<A>, tx: &mut Tx, list: &Shared<A>, id: &str, how: Mods) {
    if let Some(f) = &list.on_selection {
        let index_of = |app: &A, id: &str| (0..list.count).find(|&i| (list.id)(app, i) == id);
        let was = list.many.as_deref();
        let anchor = shell.ui.anchors.get(&list.key).cloned();
        let range = how.shift.then(|| {
            let from = index_of(&shell.app, anchor.as_deref()?)?;
            let to = index_of(&shell.app, id)?;
            Some(from.min(to)..=from.max(to))
        });
        let ids: Vec<String> = if let Some(Some(range)) = range {
            range
                .filter(|i| list.headers.binary_search(i).is_err())
                .map(|i| (list.id)(&shell.app, i).into_owned())
                .collect()
        } else {
            shell.ui.anchors.insert(list.key.clone(), id.to_owned());
            if how.cmd {
                let mut set = was.cloned().unwrap_or_default();
                if !set.remove(id) {
                    set.insert(id.to_owned());
                }
                let all = (0..list.count).map(|i| (list.id)(&shell.app, i));
                all.filter(|i| set.contains(i.as_ref()))
                    .map(Cow::into_owned)
                    .collect()
            } else {
                vec![id.to_owned()]
            }
        };
        shell.event(tx, |app, ev| f(app, ids, ev));
    } else if let Some(f) = &list.on_select {
        let id = id.to_owned();
        shell.event(tx, |app, ev| f(app, id, ev));
    }
}

/// The context menu a list has open, kept from when it was asked for.
pub(crate) struct OpenMenu {
    list: String,
    row: String,
    at: [f32; 2],
    /// A `Menu<A>`, for the app's own `A`.
    menu: Box<dyn std::any::Any>,
}

fn menu_key(list: &str) -> String {
    format!("{list}-context")
}

fn open_menu<A: App>(shell: &mut Shell<A>, list: &Shared<A>, row: String, at: [f32; 2]) {
    let Some(menu) = &list.menu else {
        return;
    };
    let menu = menu(&shell.app, &row);
    if menu.is_empty() {
        return;
    }
    shell.ui.popup = Some(menu_key(&list.key));
    shell.ui.context = Some(OpenMenu {
        list: list.key.clone(),
        row,
        at,
        menu: Box::new(menu),
    });
}

/// Draws the menu of the list keyed `list` while it is open.
fn context_menu<A: App>(list: &str, b: &mut Build<'_, A>) {
    let key = menu_key(list);
    if b.ui.popup.as_deref() != Some(&key) {
        return;
    }
    let Some(open) = b.ui.context.as_ref().filter(|c| c.list == list) else {
        return;
    };
    let Some(menu) = open.menu.downcast_ref::<Menu<A>>() else {
        return;
    };
    // Something for the popover to hang from, where the pointer was.
    let [x, y] = open.at;
    b.overlays
        .push(el().key(key.clone()).absolute(x, y).size(1.0, 1.0));
    let row = open.row.clone();
    menu.clone().build_at(b, &key, &row);
}

impl Event<'_> {
    /// Scrolls the [`ListView`] keyed `list` to the middle of the row with this id, built or not.
    pub fn scroll_to_item(&mut self, list: &str, id: &str) {
        self.tx.release_stick_bottom(list);
        self.tx.scroll_center_in(list, id);
    }

    /// Scrolls a [`ListView`] to its first row.
    pub fn scroll_to_start(&mut self, list: &str) {
        self.tx.release_stick_bottom(list);
        self.tx.scroll_to_y(list, 0.0);
    }

    /// Scrolls a [`ListView`] to its end. One that sticks there does again.
    pub fn scroll_to_bottom(&mut self, list: &str) {
        self.tx.scroll_to_bottom(list);
    }
}

/// A title over a section, for the rows named by [`ListView::headers`].
pub struct ListHeader(String);

impl ListHeader {
    /// A header that reads `title`.
    pub fn new(title: impl Into<String>) -> Self {
        Self(title.into())
    }
}

impl<A: App> Widget<A> for ListHeader {
    fn build(self: Box<Self>, b: &mut Build<'_, A>) -> El {
        let s = b.style;
        let title = text(self.0).font(s.smaller()).color(s.dimmed()).truncate();
        row()
            .w_full()
            .px(14.0)
            .pt(12.0)
            .pb(6.0)
            .child(title.role("heading").shrink())
    }
}
