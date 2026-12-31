use std::rc::Rc;

use rune::{Color, El, Shadow, TextEdit, col, el, row, text, text_input};

use crate::app::{App, Build, Callback, Event, Shell, UiState};
use crate::button::{Button, ButtonStyle};
use crate::dialog::{AlertDialog, Dialog};
use crate::icon::symbolic;
use crate::page::Page;
use crate::status::StatusPage;
use crate::style::{BUTTON_RADIUS, COLLAPSE_WIDTH, HEADER_HEIGHT, MENU_RADIUS, Style, shadow};
use crate::widgets::{Avatar, Widget};

/// A row of a [`Sidebar`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SidebarItem {
    id: String,
    title: String,
    subtitle: Option<String>,
    icon: Option<String>,
    avatar: bool,
    badge: Option<(u64, bool)>,
}

impl SidebarItem {
    /// An item that reads `title` and selects `id`.
    pub fn new(id: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            subtitle: None,
            icon: None,
            avatar: false,
            badge: None,
        }
    }

    /// The id it was made with.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// A symbolic icon before the title.
    pub fn icon(mut self, icon: impl Into<String>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    /// Dimmed text under the title.
    pub fn subtitle(mut self, subtitle: impl Into<String>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }

    /// Initials of the title in a circle before it, as for a person or a chat.
    pub fn avatar(mut self) -> Self {
        self.avatar = true;
        self
    }

    /// A count after the title, such as of unread messages; nothing for zero. `prominent`
    /// draws it in the accent colour, as for a mention.
    pub fn badge(mut self, count: u64, prominent: bool) -> Self {
        self.badge = (count > 0).then_some((count, prominent));
        self
    }
}

/// The navigation pane of a [`Window`].
pub struct Sidebar<A> {
    title: String,
    sections: Vec<Vec<SidebarItem>>,
    selected: Option<String>,
    searchable: bool,
    body: Option<Box<dyn Widget<A>>>,
    header_end: Vec<Box<dyn Widget<A>>>,
    empty: String,
    search_placeholder: String,
    row_height: f32,
    on_select: Callback<A, String>,
}

impl<A: App> Sidebar<A> {
    /// An empty sidebar with a header bar title.
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            sections: Vec::new(),
            selected: None,
            searchable: false,
            body: None,
            header_end: Vec::new(),
            empty: "No Results Found".into(),
            search_placeholder: "Search settings".into(),
            row_height: 42.0,
            on_select: Rc::new(|_, _, _| {}),
        }
    }

    /// Adds a widget to the end of the header bar, usually the main menu.
    pub fn header_end(mut self, widget: impl Widget<A> + 'static) -> Self {
        self.header_end.push(Box::new(widget));
        self
    }

    /// Fills the sidebar with a widget that scrolls itself, such as a [`crate::ListView`], in
    /// place of the items.
    pub fn body(mut self, widget: impl Widget<A> + 'static) -> Self {
        self.body = Some(Box::new(widget));
        self
    }

    /// Adds items, set apart from the ones before by a line.
    pub fn section(mut self, items: impl IntoIterator<Item = SidebarItem>) -> Self {
        self.sections.push(items.into_iter().collect());
        self
    }

    /// The id of the item whose page is showing.
    pub fn selected(mut self, id: impl Into<String>) -> Self {
        self.selected = Some(id.into());
        self
    }

    /// Adds a search button and Ctrl+F. What is typed is in [`crate::ViewCx::search`]; the app
    /// decides which items to show for it.
    pub fn searchable(mut self) -> Self {
        self.searchable = true;
        self
    }

    /// What the empty search field says, “Search settings” by default.
    pub fn search_placeholder(mut self, text: impl Into<String>) -> Self {
        self.search_placeholder = text.into();
        self
    }

    /// How tall the items are, 42 by default.
    pub fn row_height(mut self, height: f32) -> Self {
        self.row_height = height;
        self
    }

    /// Runs `f` with the id of the item pressed. A narrow window then shows the content.
    pub fn on_select(mut self, f: impl Fn(&mut A, String, &mut Event<'_>) + 'static) -> Self {
        self.on_select = Rc::new(f);
        self
    }

    fn build(self, b: &mut Build<'_, A>) -> El {
        let s = b.style;
        let searching = b.ui.searching;
        let mut bar = HeaderBar::new(self.title.clone());
        if self.searchable {
            let find = Button::icon("search-toggle", "edit-find-symbolic", "Search").on_press(
                |_: &mut A, ev| {
                    let on = !ev.ui.searching;
                    ev.set_searching(on);
                },
            );
            let find = if searching {
                find.style(ButtonStyle::Regular)
            } else {
                find
            };
            b.ui.searchable.set(true);
            bar = bar.start(find);
        }
        for w in self.header_end {
            bar.end.push(w);
        }
        let last = b.width < COLLAPSE_WIDTH;
        b.edges = (true, last);
        let mut pane = col().h_full().child(Box::new(bar).build(b));
        if searching {
            pane = pane.child(search_bar(b, self.search_placeholder));
        }
        if let Some(body) = self.body {
            let body = body.build(b).grow(1.0).shrink().min_h(0.0);
            return pane.child(body.w_full());
        }
        let empty = self.sections.iter().all(Vec::is_empty);
        let mut items = col().key("sidebar-items").w_full().py(6.0);
        items = items.role("listbox").label(self.title).focus_group();
        let mut first = true;
        for section in self.sections.into_iter().filter(|s| !s.is_empty()) {
            if !first {
                items = items.child(el().h(1.0).mx(6.0).my(6.0).fill(s.border()));
            }
            first = false;
            for item in section {
                // One pane at a time has no lasting selection.
                let selected = !last && self.selected.as_deref() == Some(&item.id);
                items = items.child(nav_row(
                    b,
                    item,
                    selected,
                    self.row_height,
                    self.on_select.clone(),
                ));
            }
        }
        if empty {
            let status = StatusPage::new("edit-find-symbolic", self.empty);
            let status = status.description("Try a different search").compact();
            items = col().w_full().grow(1.0).child(status.build(b));
        }
        let scroll = rune::ScrollSpec::default();
        pane.child(
            col()
                .w_full()
                .grow(1.0)
                .shrink()
                .min_h(0.0)
                .scroll(scroll)
                .overscroll_behavior(rune::OverscrollBehavior::None)
                .child(items),
        )
    }
}

fn nav_row<A: App>(
    b: &mut Build<'_, A>,
    item: SidebarItem,
    selected: bool,
    height: f32,
    f: Callback<A, String>,
) -> El {
    let s = b.style;
    let title = text(item.title.clone())
        .font(s.body())
        .truncate()
        .a11y_hidden();
    // Lines of text need more room than a name does.
    let room = if item.subtitle.is_some() { 12.0 } else { 6.0 };
    let mut labels = col().grow(1.0).shrink().min_w(0.0).py(room).child(title);
    if let Some(subtitle) = &item.subtitle {
        let subtitle = text(subtitle.clone())
            .font(s.body())
            .color(s.dimmed())
            .wrap();
        labels = labels.child(subtitle.a11y_hidden());
    }
    let mut e = row()
        .key(format!("nav-{}", item.id))
        .items_center()
        .gap(12.0);
    if item.subtitle.is_some() {
        e = e.items_start();
    }
    if let Some(icon) = &item.icon {
        let icon = symbolic(icon, 16.0, s.fg);
        let top = if item.subtitle.is_some() { 13.0 } else { 0.0 };
        e = e.child(icon.mt(top));
    }
    if item.avatar {
        let avatar = Box::new(Avatar::new(32.0, item.title.clone()));
        e = e.child(Widget::<A>::build(avatar, b));
    }
    let id = item.id;
    let (fill, hover, press) = if selected {
        (0.1, 0.13, 0.19)
    } else {
        (0.0, 0.07, 0.16)
    };
    let mut e = e.child(labels);
    if let Some((count, prominent)) = item.badge {
        let fill = if prominent { s.accent_bg } else { s.tint(0.15) };
        let color = if prominent { s.accent_fg } else { s.fg };
        let number = text(count.to_string())
            .font(s.smaller())
            .color(color)
            .a11y_hidden();
        let pill = row().min_w(20.0).h(20.0).px(6.0).radius(10.0).center();
        e = e.child(pill.self_center().fill(fill).child(number));
    }
    let description = match (item.subtitle, item.badge) {
        (Some(subtitle), Some((count, _))) => Some(format!("{subtitle}, {count} unread")),
        (None, Some((count, _))) => Some(format!("{count} unread")),
        (subtitle, None) => subtitle,
    };
    let mut e = e.min_h(height).mx(6.0).mb(2.0).px(14.0).radius(MENU_RADIUS);
    e = e
        .fill(s.tint(fill))
        .hover(s.tint(hover))
        .press(s.tint(press));
    e = e
        .role("option")
        .label(item.title)
        .a11y_selected(selected)
        .focusable(true);
    if let Some(description) = description {
        e = e.description(description);
    }
    e.on_press(b.press(move |app, ev| {
        ev.show_content(true);
        f(app, id.clone(), ev);
    }))
}

fn search_bar<A: App>(b: &Build<'_, A>, placeholder: String) -> El {
    let s = b.style;
    let fresh = TextEdit::new("");
    let edit = b.ui.edits.get(UiState::SEARCH).unwrap_or(&fresh);
    let field = text_input(edit, s.body())
        .key(UiState::SEARCH)
        .label("Search")
        .placeholder(placeholder, s.dimmed())
        .single_line()
        .color(s.fg)
        .grow(1.0)
        .shrink()
        .on_edit(|shell: &mut Shell<A>| shell.ui.edits.entry(UiState::SEARCH.into()).or_default())
        .on_escape(|shell: &mut Shell<A>, _| shell.ui.set_searching(false));
    let icon = symbolic("edit-find-symbolic", 16.0, s.dimmed());
    let e = row()
        .items_center()
        .gap(6.0)
        .min_h(34.0)
        .px(9.0)
        .radius(BUTTON_RADIUS);
    let mut e = e.w_full().fill(s.tint(0.1)).child(icon).child(field);
    if !edit.text.is_empty() {
        let clear = row().key("search-clear").role("button").label("Clear");
        let clear = clear.child(symbolic("edit-clear-symbolic", 16.0, s.dimmed()));
        e = e.child(clear.on_press(|shell: &mut Shell<A>, tx: &mut rune::Tx| {
            shell.ui.edits.remove(UiState::SEARCH);
            tx.focus(UiState::SEARCH, true);
        }));
    }
    let e = s.field_ring(e, UiState::SEARCH);
    el().w_full().px(6.0).pb(6.0).child(e)
}

/// The bar at the top of a window or pane, with the window buttons (`AdwHeaderBar`).
///
/// A [`Page`] has one already.
pub struct HeaderBar<A> {
    title: String,
    subtitle: Option<String>,
    title_widget: Option<Box<dyn Widget<A>>>,
    start: Vec<Box<dyn Widget<A>>>,
    end: Vec<Box<dyn Widget<A>>>,
    pub(crate) buttons: bool,
}

impl<A: App> HeaderBar<A> {
    /// A header bar with a title.
    pub fn new(title: impl Into<String>) -> Self {
        let title = title.into();
        let (start, end) = (Vec::new(), Vec::new());
        Self {
            title,
            subtitle: None,
            title_widget: None,
            start,
            end,
            buttons: true,
        }
    }

    /// Smaller text under the title (`AdwWindowTitle`).
    pub fn subtitle(mut self, subtitle: impl Into<String>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }

    /// Shows `widget` in place of the title.
    pub fn title_widget(mut self, widget: impl Widget<A> + 'static) -> Self {
        self.title_widget = Some(Box::new(widget));
        self
    }

    /// Adds a widget at the start.
    pub fn start(mut self, widget: impl Widget<A> + 'static) -> Self {
        self.start.push(Box::new(widget));
        self
    }

    /// Adds a widget at the end.
    pub fn end(mut self, widget: impl Widget<A> + 'static) -> Self {
        self.end.push(Box::new(widget));
        self
    }
}

impl<A: App> Widget<A> for HeaderBar<A> {
    fn build(self: Box<Self>, b: &mut Build<'_, A>) -> El {
        let s = b.style;
        let at_start = s.prefs.buttons.at_start;
        let (first, last) = if self.buttons {
            b.edges
        } else {
            (false, false)
        };
        let mut left = row().items_center().gap(6.0);
        let mut right = row().items_center().gap(6.0);
        if first && at_start {
            left = left.children(window_buttons(b));
        }
        if let Some(f) = b.back.take() {
            let back = Button::icon("back", "go-previous-symbolic", "Back");
            left = left.child(back.on_press(move |app, ev| f(app, ev)).build(b));
        }
        for w in self.start {
            left = left.child(w.build(b));
        }
        for w in self.end {
            right = right.child(w.build(b));
        }
        if last && !at_start {
            right = right.children(window_buttons(b));
        }
        let title = match self.title_widget {
            Some(w) => w.build(b),
            None => window_title(&s, self.title, self.subtitle),
        };
        // Centred in the bar whatever is beside it.
        let title = row()
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .center()
            .px(48.0)
            .child(title);
        let bar = row()
            .w_full()
            .h(HEADER_HEIGHT)
            .items_center()
            .px(6.0)
            .window_drag();
        let dim = if b.focused { 1.0 } else { 0.5 };
        bar.child(title.opacity(dim))
            .child(left)
            .child(el().grow(1.0))
            .child(right)
    }
}

pub(crate) fn window_title(s: &Style, title: String, subtitle: Option<String>) -> El {
    let named = !title.is_empty();
    let title = text(title).font(s.heading()).truncate();
    let title = if named { title.role("heading") } else { title };
    match subtitle.filter(|t| !t.is_empty()) {
        Some(subtitle) => {
            let subtitle = text(subtitle)
                .font(s.smaller())
                .color(s.dimmed())
                .truncate();
            col().items_center().child(title).child(subtitle)
        }
        None => title,
    }
}

fn window_buttons<A: App>(b: &Build<'_, A>) -> Vec<El> {
    let (s, layout) = (b.style, b.style.prefs.buttons);
    let button = |key: &str, icon: &str, label: &str| {
        let circle = row()
            .size(24.0, 24.0)
            .radius(12.0)
            .center()
            .fill(s.tint(0.1));
        let circle = circle.child(symbolic(icon, 16.0, s.fg));
        let e = row()
            .key(key.to_owned())
            .size(34.0, 34.0)
            .radius(17.0)
            .center();
        // As in GTK, the keyboard has its own ways to do these.
        let e = e.hover(s.tint(0.05)).press(s.tint(0.15));
        e.role("button").label(label.to_owned()).child(circle)
    };
    let (icon, label) = if b.maximized {
        ("window-restore-symbolic", "Restore")
    } else {
        ("window-maximize-symbolic", "Maximize")
    };
    let mut buttons = Vec::new();
    if layout.minimize {
        let e = button("window-minimize", "window-minimize-symbolic", "Minimize");
        buttons.push(e.on_press(|_: &mut Shell<A>, tx: &mut rune::Tx| tx.minimize()));
    }
    if layout.maximize {
        let e = button("window-maximize", icon, label);
        buttons.push(e.on_press(|_: &mut Shell<A>, tx: &mut rune::Tx| tx.toggle_maximized()));
    }
    if layout.close {
        let e = button("window-close", "window-close-symbolic", "Close");
        buttons.push(e.on_press(Shell::<A>::ask_to_close));
    }
    if layout.at_start {
        buttons.reverse();
    }
    buttons
}

/// A window: a [`Page`], optionally beside a [`Sidebar`].
///
/// With a sidebar this is `AdwNavigationSplitView`: a narrow window shows one pane at a time,
/// with a back button on the content.
pub struct Window<A> {
    page: Page<A>,
    custom: Option<Box<dyn Widget<A>>>,
    sidebar: Option<Sidebar<A>>,
    dialog: Option<AlertDialog<A>>,
    dialogs: Vec<Dialog<A>>,
}

impl<A: App> Window<A> {
    /// A window showing `page`.
    pub fn new(page: Page<A>) -> Self {
        Self {
            page,
            custom: None,
            sidebar: None,
            dialog: None,
            dialogs: Vec::new(),
        }
    }

    /// A window that `content` fills completely; it must draw its own [`HeaderBar`].
    pub fn custom(content: impl Widget<A> + 'static) -> Self {
        Self {
            custom: Some(Box::new(content)),
            ..Self::new(Page::new(""))
        }
    }

    /// Adds navigation.
    pub fn sidebar(mut self, sidebar: Sidebar<A>) -> Self {
        self.sidebar = Some(sidebar);
        self
    }

    /// Shows a dialog while it is `Some`. A later one goes on top.
    pub fn dialog(mut self, dialog: Option<impl Into<Dialog<A>>>) -> Self {
        self.dialogs.extend(dialog.map(Into::into));
        self
    }

    /// Asks a question over everything while it is `Some`.
    pub fn alert(mut self, dialog: Option<AlertDialog<A>>) -> Self {
        self.dialog = dialog;
        self
    }

    pub(crate) fn build(mut self, b: &mut Build<'_, A>) -> El {
        let s = b.style;
        let split = self.sidebar.is_some();
        let narrow = split && b.width < COLLAPSE_WIDTH;
        let show_sidebar = split && (!narrow || !b.ui.show_content);
        let show_content = !narrow || b.ui.show_content;
        let mut panes = row().w_full().h_full();
        if let Some(sidebar) = self.sidebar.take().filter(|_| show_sidebar) {
            let pane = sidebar.build(b);
            let width = (b.width * 0.25).clamp(180.0, 280.0);
            b.pane = if narrow { b.width } else { b.width - width };
            panes = panes.child(if narrow {
                pane.w_full().fill(s.window_bg)
            } else {
                let edge = [0.0, 1.0, 0.0, 0.0];
                pane.w(width)
                    .fill(s.sidebar_bg)
                    .border_sides(edge, s.sidebar_border)
            });
        }
        if let Some(custom) = self.custom.take() {
            let content = col().w_full().h_full();
            panes = panes.child(content.child(custom.build(b)));
        } else if show_content {
            b.back = match self.page.back.take() {
                None if narrow => Some(Rc::new(|_, ev| ev.show_content(false))),
                back => back,
            };
            b.edges = (!show_sidebar, true);
            let bar = HeaderBar {
                title_widget: self.page.title_widget.take(),
                buttons: self.page.window_buttons,
                subtitle: self.page.subtitle.take(),
                start: std::mem::take(&mut self.page.header_start),
                end: std::mem::take(&mut self.page.header_end),
                ..HeaderBar::new(self.page.title.clone())
            };
            let bar = Box::new(bar).build(b);
            let content = col().grow(1.0).shrink().min_w(0.0).h_full().child(bar);
            panes = panes.child(content.child(self.page.build(b)));
        }
        for dialog in self.dialogs {
            dialog.build(b);
        }
        if let Some(message) = b.ui.toasts.front() {
            b.overlays.push(toast(b, message));
        }
        if let Some(dialog) = self.dialog {
            dialog.build(b);
        }
        let root = el().w_full().h_full().fill(s.window_bg).child(panes);
        let root = root.children(std::mem::take(&mut b.overlays));
        // The hairline libadwaita draws inside dark windows.
        let inset = |c| Shadow {
            inset: true,
            ..shadow(0.0, 0.0, 1.0, c)
        };
        if s.prefs.dark {
            root.box_shadow(inset(Color::WHITE.alpha(0.07)))
        } else {
            root
        }
    }
}

fn toast<A: App>(b: &Build<'_, A>, message: &str) -> El {
    let s = b.style;
    let close = row()
        .key("toast-close")
        .size(34.0, 34.0)
        .radius(17.0)
        .center();
    let close = close
        .hover(Color::WHITE.alpha(0.07))
        .press(Color::WHITE.alpha(0.16));
    let close = close.role("button").label("Dismiss").focusable(true);
    let close = close.child(symbolic("window-close-symbolic", 16.0, Color::WHITE));
    let close =
        close.on_press(|shell: &mut Shell<A>, tx: &mut rune::Tx| shell.ui.dismiss_toast(tx));
    let label = text(message.to_owned())
        .font(s.heading())
        .color(Color::WHITE)
        .truncate();
    let pill = row()
        .key("toast")
        .role("status")
        .live_region(rune::LiveRegion::Polite)
        .items_center();
    let pill = pill
        .gap(6.0)
        .pl(17.0)
        .pr(6.0)
        .py(6.0)
        .radius(999.0)
        .fill(s.toast_bg);
    let pill =
        pill.max_w(b.width - 48.0)
            .box_shadow(shadow(2.0, 8.0, 2.0, Color::BLACK.alpha(0.13)));
    let lane = row()
        .pin(Some(0.0), None, Some(0.0), Some(24.0))
        .justify_center();
    lane.child(pill.child(label.shrink()).child(close))
}

#[cfg(test)]
mod tests {
    use crate::prelude::*;
    use crate::testing::Tester;

    struct Demo;

    impl App for Demo {
        fn view(&self, _: &ViewCx) -> Window<Self> {
            let row = ComboRow::new("paper", "Paper", [("a4", "A4"), ("a5", "A5")]);
            let group = PreferencesGroup::new().row(row.selected("a4"));
            Window::new(Page::new("Demo").group(group))
        }
    }

    /// A toast is a pill near the bottom, not a bar along a side.
    #[test]
    fn toasts_are_at_the_bottom() {
        let mut t = Tester::new(Demo, (600.0, 400.0));
        t.act(|_, ev| ev.toast("Saved"));
        let (x, y) = t.runtime().find("toast").expect("a toast");
        assert_eq!((x.round(), y), (300.0, 400.0 - 24.0 - 23.0));
        t.click("toast-close");
        assert!(!t.has("toast"));
    }

    struct Bell(u32);

    impl App for Bell {
        fn view(&self, _: &ViewCx) -> Window<Self> {
            let ring = Button::new("ring", "Ring").on_press(|b: &mut Bell, _| b.0 += 1);
            Window::new(Page::content("Bell", ring))
        }
    }

    #[test]
    fn enter_and_space_press_buttons() {
        let mut t = Tester::new(Bell(0), (600.0, 400.0));
        for (n, key) in [rune::Key::Enter, rune::Key::Text(" ".into())]
            .into_iter()
            .enumerate()
        {
            t.act(|_, ev| ev.tx.focus("ring", true));
            t.press(key);
            assert_eq!(t.app().0, n as u32 + 1);
        }
    }

    /// Says no to closing, and counts how often it was asked.
    struct Busy(u32);

    impl App for Busy {
        fn view(&self, _: &ViewCx) -> Window<Self> {
            Window::new(Page::new("Busy"))
        }

        fn may_close(&mut self, _: &mut Event<'_>) -> bool {
            self.0 += 1;
            false
        }
    }

    #[test]
    fn the_close_button_asks_the_app() {
        let mut t = Tester::new(Busy(0), (600.0, 400.0));
        t.click("window-close");
        assert_eq!(t.app().0, 1);
        t.act(|_, ev| ev.close());
        assert_eq!(t.app().0, 1);
    }

    struct Chats(String);

    impl App for Chats {
        fn view(&self, _: &ViewCx) -> Window<Self> {
            let item = SidebarItem::new("wren", "Wren Alder")
                .avatar()
                .badge(3, true);
            let quiet = SidebarItem::new("club", "Club").badge(0, false);
            let sidebar = Sidebar::new("Chats")
                .section([item, quiet])
                .on_select(|app: &mut Self, id, _| app.0 = id);
            Window::new(Page::new("")).sidebar(sidebar)
        }
    }

    #[test]
    fn a_sidebar_item_can_have_an_avatar_and_a_count() {
        let mut t = Tester::new(Chats(String::new()), (900.0, 400.0));
        assert!(t.reads("3 unread"));
        assert!(!t.reads("0 unread"));
        t.click("nav-wren");
        assert_eq!(t.app().0, "wren");
    }

    struct Asks(Vec<String>);

    impl App for Asks {
        fn view(&self, _: &ViewCx) -> Window<Self> {
            let question = AlertDialog::new("Erase?", "All of it.")
                .response("back", "Back", crate::ResponseStyle::Default)
                .response("erase", "Erase", crate::ResponseStyle::Destructive)
                .response_enabled("erase", !self.0.is_empty())
                .on_response(|app: &mut Self, id, _| app.0.push(id));
            Window::new(Page::new("")).alert(Some(question))
        }
    }

    #[test]
    fn a_response_that_is_not_enabled_can_not_be_given() {
        let mut t = Tester::new(Asks(Vec::new()), (500.0, 400.0));
        t.click("response-erase");
        assert!(t.app().0.is_empty());
        t.click("response-back");
        t.click("response-erase");
        assert_eq!(t.app().0, ["back", "erase"]);
    }
}
