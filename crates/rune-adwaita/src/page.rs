use rune::{Align, El, col, el, row, text};

use crate::app::{Action, App, Build, Event};
use crate::button::Button;
use crate::rows::{Row, RowInfo};
use crate::status::StatusPage;
use crate::style::{CARD_RADIUS, clamped};
use crate::widgets::{Paragraph, Widget};
use std::rc::Rc;

/// A titled card of rows (`AdwPreferencesGroup`).
pub struct PreferencesGroup<A> {
    name: Option<String>,
    title: Option<String>,
    description: Option<String>,
    suffix: Option<Box<dyn Widget<A>>>,
    beside: Option<Box<dyn Widget<A>>>,
    placeholder: Option<String>,
    enabled: bool,
    separate: bool,
    extra: Vec<Box<dyn Widget<A>>>,
    rows: Vec<Box<dyn Row<A>>>,
}

impl<A: App> Default for PreferencesGroup<A> {
    fn default() -> Self {
        Self {
            name: None,
            title: None,
            description: None,
            suffix: None,
            beside: None,
            placeholder: None,
            enabled: true,
            separate: false,
            extra: Vec::new(),
            rows: Vec::new(),
        }
    }
}

impl<A: App> PreferencesGroup<A> {
    /// An empty group. A group with nothing visible in it isn't drawn.
    pub fn new() -> Self {
        Self::default()
    }

    /// Tells the group apart from others beside it that have no title and no rows.
    pub(crate) fn name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// Text above the card.
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// Dimmed text under the title. Empty text takes no room.
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into()).filter(|d| !d.is_empty());
        self
    }

    /// Adds a widget under the card.
    pub fn widget(mut self, widget: impl Widget<A> + 'static) -> Self {
        self.extra.push(Box::new(widget));
        self
    }

    /// A small widget right after the title, such as a [`crate::Spinner`].
    pub fn title_suffix(mut self, widget: impl Widget<A> + 'static) -> Self {
        self.beside = Some(Box::new(widget));
        self
    }

    /// Dimmed text in the place of the rows while there are none.
    pub fn placeholder(mut self, text: impl Into<String>) -> Self {
        self.placeholder = Some(text.into());
        self
    }

    /// A widget at the end of the title, usually a button.
    pub fn suffix(mut self, widget: impl Widget<A> + 'static) -> Self {
        self.suffix = Some(Box::new(widget));
        self
    }

    /// Whether anything in it can be used.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Gives each row its own card (`separate-rows`).
    pub fn separate_rows(mut self) -> Self {
        self.separate = true;
        self
    }

    /// Adds a row.
    pub fn row(mut self, row: impl Row<A> + 'static) -> Self {
        self.rows.push(Box::new(row));
        self
    }

    /// Adds several rows of one kind.
    pub fn rows<R: Row<A> + 'static>(mut self, rows: impl IntoIterator<Item = R>) -> Self {
        self.rows
            .extend(rows.into_iter().map(|r| Box::new(r) as Box<dyn Row<A>>));
        self
    }

    fn visible(&self) -> bool {
        self.rows.iter().any(|r| r.info().visible)
            || !self.extra.is_empty()
            || self.placeholder.is_some()
            || (self.rows.is_empty() && self.description.is_some())
    }

    fn build(self, key: String, b: &mut Build<'_, A>) -> El {
        let s = b.style;
        let mut group = col().key(key).w_full().gap(6.0);
        let empty = !self.rows.iter().any(|r| r.info().visible);
        if self.title.is_some() || self.description.is_some() || self.suffix.is_some() {
            let beside = self.beside.is_some();
            // A heading alone is as tall as a button, so that groups with one line up.
            let single = self.description.is_none();
            let mut labels = col().grow(1.0).shrink().min_w(0.0).gap(6.0);
            if let Some(title) = self.title {
                let title = text(title).role("heading").font(s.heading()).wrap();
                labels = labels.child(match self.beside {
                    Some(widget) => row()
                        .items_center()
                        .gap(6.0)
                        .child(title)
                        .child(widget.build(b)),
                    None => title,
                });
            }
            if let Some(description) = self.description {
                labels = labels.child(
                    text(description)
                        .font(s.paragraph())
                        .color(s.dimmed())
                        .wrap(),
                );
            }
            let mut header = row().w_full().items_center().gap(6.0).child(labels);
            if let Some(suffix) = self.suffix {
                header = header.child(suffix.build(b));
            }
            header = if beside {
                header.mb(6.0)
            } else if single {
                header.min_h(s.sp(34.0).max(34.0))
            } else {
                header.mb(6.5)
            };
            group = group.child(header);
        }
        // A group of a file has nothing between what is in it.
        let gap = if self.name.is_some() { 0.0 } else { 6.0 };
        let mut body = col().w_full().gap(if self.separate { 12.0 } else { gap });
        let lists = if self.separate {
            self.rows.into_iter().map(|r| vec![r]).collect()
        } else {
            vec![self.rows]
        };
        let outer = b.enabled;
        b.enabled &= self.enabled;
        if let Some(text) = self.placeholder.filter(|_| empty) {
            let text = rune::text(text).font(s.body()).color(s.dimmed()).wrap();
            let row = row().w_full().center().px(18.0).py(18.0).child(text);
            body = body.child(s.card(row));
        }
        for rows in lists {
            if let Some(rows) = list(rows, b) {
                body = body.child(s.card(rows.w_full()));
            }
        }
        for widget in self.extra {
            let e = widget.build(b);
            body = body.child(if b.enabled { e } else { e.opacity(0.5) });
        }
        b.enabled = outer;
        group.child(body)
    }
}

/// Stacks the visible rows with separators, telling each which corners it must round.
pub(crate) fn list<A: App>(rows: Vec<Box<dyn Row<A>>>, b: &mut Build<'_, A>) -> Option<El> {
    let rows: Vec<_> = rows.into_iter().filter(|r| r.info().visible).collect();
    let (outer, last) = (b.corners, rows.len().checked_sub(1)?);
    let mut list = col();
    for (i, r) in rows.into_iter().enumerate() {
        let [tl, tr, br, bl] = outer;
        let (top, bottom) = (i == 0, i == last);
        let pick = |on: bool, r: f32| if on { r } else { 0.0 };
        b.corners = [
            pick(top, tl),
            pick(top, tr),
            pick(bottom, br),
            pick(bottom, bl),
        ];
        if !top {
            list = list.child(el().w_full().h(1.0).fill(b.style.separator()));
        }
        // The card stays as it is when all of a group is off.
        let dim = !b.enabled && r.is_enabled();
        let e = r.build(b);
        list = list.child(if dim { e.opacity(0.5) } else { e });
    }
    b.corners = outer;
    Some(list)
}

enum Body<A> {
    Groups(Vec<PreferencesGroup<A>>),
    Status(StatusPage<A>),
    Content(Box<dyn Widget<A>>),
}

/// Which side of something.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// Above it.
    Before,
    /// Below it.
    After,
}

/// One screen of content under a header bar: groups of rows, or a [`StatusPage`].
pub struct Page<A> {
    pub(crate) title: String,
    pub(crate) subtitle: Option<String>,
    pub(crate) back: Option<Action<A>>,
    pub(crate) header_start: Vec<Box<dyn Widget<A>>>,
    pub(crate) header_end: Vec<Box<dyn Widget<A>>>,
    pub(crate) title_widget: Option<Box<dyn Widget<A>>>,
    pub(crate) window_buttons: bool,
    top: Option<Box<dyn Widget<A>>>,
    bottom: Option<Box<dyn Widget<A>>>,
    banner: Option<(String, Option<Button<A>>)>,
    description: Option<Paragraph<A>>,
    body: Body<A>,
}

impl<A: App> Page<A> {
    /// A page with a header bar title.
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            subtitle: None,
            back: None,
            header_start: Vec::new(),
            header_end: Vec::new(),
            title_widget: None,
            window_buttons: true,
            top: None,
            bottom: None,
            banner: None,
            description: None,
            body: Body::Groups(Vec::new()),
        }
    }

    /// A page showing one message instead of groups.
    pub fn status(title: impl Into<String>, status: StatusPage<A>) -> Self {
        Self {
            body: Body::Status(status),
            ..Self::new(title)
        }
    }

    /// Dimmed text under the title, in the header bar.
    pub fn subtitle(mut self, subtitle: impl Into<String>) -> Self {
        self.subtitle = Some(subtitle.into()).filter(|s| !s.is_empty());
        self
    }

    /// Changes the title.
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    /// Hides the buttons to close the window and so on, e.g. while there is a choice to make.
    pub fn without_window_buttons(mut self) -> Self {
        self.window_buttons = false;
        self
    }

    /// Adds a group.
    pub fn group(mut self, group: PreferencesGroup<A>) -> Self {
        if let Body::Groups(groups) = &mut self.body {
            groups.push(group);
        }
        self
    }

    /// Dimmed text above the groups.
    pub fn description(mut self, description: impl Into<String>) -> Self {
        let description = description.into();
        self.description = (!description.is_empty()).then(|| Paragraph::new(description));
        self
    }

    /// Makes these words of the description a link, which runs `f`.
    pub fn description_link(
        mut self,
        words: &str,
        f: impl Fn(&mut A, &mut Event<'_>) + 'static,
    ) -> Self {
        self.description = self.description.map(|d| d.link(words, f));
        self
    }

    /// Makes this a subpage: shows a back button that runs `f`.
    pub fn back(mut self, f: impl Fn(&mut A, &mut Event<'_>) + 'static) -> Self {
        self.back = Some(Rc::new(f));
        self
    }

    /// A page with any widget as its content, which scrolls when it is too tall.
    pub fn content(title: impl Into<String>, content: impl Widget<A> + 'static) -> Self {
        Self {
            body: Body::Content(Box::new(content)),
            ..Self::new(title)
        }
    }

    /// Adds a widget to the start of the header bar.
    pub fn header_start(mut self, widget: impl Widget<A> + 'static) -> Self {
        self.header_start.push(Box::new(widget));
        self
    }

    /// Adds a widget to the end of the header bar.
    pub fn header_end(mut self, widget: impl Widget<A> + 'static) -> Self {
        self.header_end.push(Box::new(widget));
        self
    }

    /// Shows `widget`, usually a [`crate::ViewSwitcher`], in place of the title.
    pub fn title_widget(mut self, widget: impl Widget<A> + 'static) -> Self {
        self.title_widget = Some(Box::new(widget));
        self
    }

    /// Shows a bar under the header bar that doesn't scroll, such as a search field.
    pub fn top_bar(mut self, widget: impl Widget<A> + 'static) -> Self {
        self.top = Some(Box::new(widget));
        self
    }

    /// Shows a bar at the bottom that doesn't scroll.
    pub fn bottom_bar(mut self, widget: impl Widget<A> + 'static) -> Self {
        self.bottom = Some(Box::new(widget));
        self
    }

    /// Shows a bar across the top of the page (`AdwBanner`).
    pub fn banner(mut self, message: impl Into<String>, button: Option<Button<A>>) -> Self {
        self.banner = Some((message.into(), button));
        self
    }

    /// Every visible row with the title of its group, e.g. to search a settings app.
    pub fn index(&self) -> Vec<(Option<String>, RowInfo)> {
        let Body::Groups(groups) = &self.body else {
            return Vec::new();
        };
        let rows = |g: &PreferencesGroup<A>| {
            let title = g.title.clone();
            let infos = g.rows.iter().flat_map(|r| {
                std::iter::once(r.info())
                    .chain(r.nested())
                    .filter(|i| i.visible)
            });
            infos.map(|i| (title.clone(), i)).collect::<Vec<_>>()
        };
        groups.iter().flat_map(rows).collect()
    }

    /// Takes out the row with this key. A group with nothing left in it goes too. Rows inside
    /// other rows aren't found.
    pub fn without_row(mut self, key: &str) -> Self {
        if let Some((at, row)) = self.place_of(key)
            && let Body::Groups(groups) = &mut self.body
        {
            groups[at].rows.remove(row);
            if groups[at].rows.is_empty() && groups[at].extra.is_empty() {
                groups.remove(at);
            }
        }
        self
    }

    /// Puts a row right before or after the one with this key, or in a group of its own at the
    /// end when there is none.
    pub fn row_at(mut self, key: &str, side: Side, row: impl Row<A> + 'static) -> Self {
        match (self.place_of(key), &mut self.body) {
            (Some((at, beside)), Body::Groups(groups)) => {
                let beside = beside + usize::from(side == Side::After);
                groups[at].rows.insert(beside, Box::new(row));
                self
            }
            _ => self.group(PreferencesGroup::new().row(row)),
        }
    }

    /// Puts a group right before or after the one that has the row with this key, or at the end
    /// when there is none.
    pub fn group_at(mut self, key: &str, side: Side, group: PreferencesGroup<A>) -> Self {
        match (self.place_of(key), &mut self.body) {
            (Some((at, _)), Body::Groups(groups)) => {
                groups.insert(at + usize::from(side == Side::After), group);
                self
            }
            _ => self.group(group),
        }
    }

    /// The group a row is in, and where in it.
    fn place_of(&self, key: &str) -> Option<(usize, usize)> {
        let Body::Groups(groups) = &self.body else {
            return None;
        };
        groups.iter().enumerate().find_map(|(at, group)| {
            let row = group.rows.iter().position(|r| r.info().key == key)?;
            Some((at, row))
        })
    }

    /// The page below its header bar.
    pub(crate) fn build(self, b: &mut Build<'_, A>) -> El {
        let mut page = col().w_full().grow(1.0).shrink().min_h(0.0);
        if let Some(top) = self.top {
            page = page.child(top.build(b));
        }
        if let Some((message, button)) = self.banner {
            page = page.child(banner(b, message, button));
        }
        // Keyed by title so each page has its own scroll position.
        let scroll = col()
            .key(format!("page-{}", self.title))
            .w_full()
            .grow(1.0)
            .shrink()
            .min_h(0.0)
            .scroll(rune::ScrollSpec::default())
            .overscroll_behavior(rune::OverscrollBehavior::None);
        let bottom = self.bottom.map(|w| w.build(b));
        let page = page.child(match self.body {
            Body::Content(content) => scroll.child(content.build(b)),
            Body::Status(status) => scroll.child(status.build(b)),
            Body::Groups(groups) => {
                let width = clamped(b.pane);
                // On a whole pixel, as GTK does.
                let left = ((b.pane - width) / 2.0).floor();
                let mut content = col().w(width).ml(left).self_start().gap(24.0);
                content = content.px(12.0).py(24.0);
                b.corners = [CARD_RADIUS; 4];
                if let Some(description) = self.description {
                    content = content.child(Box::new(description).build(b).pb(0.75));
                }
                for (i, group) in groups.into_iter().enumerate() {
                    if group.visible() {
                        content = content.child(group.build(format!("group-{i}"), b));
                    }
                }
                scroll.child(content)
            }
        });
        match bottom {
            Some(bar) => page.child(bar),
            None => page,
        }
    }
}

pub(crate) fn banner<A: App>(b: &Build<'_, A>, message: String, button: Option<Button<A>>) -> El {
    let s = b.style;
    // Centered if that leaves room for the button, going by the usual width of a letter.
    let wide = message.chars().count() as f32 * 7.6 * s.prefs.text_scale;
    let align = match button {
        Some(_) if b.pane - wide < 340.0 => Align::Start,
        _ => Align::Center,
    };
    let label = text(message).font(s.heading()).align(align).wrap();
    let label = label.grow(1.0).shrink().min_w(0.0);
    let bar = row().key("banner").role("status").w_full().items_center();
    let bar = bar
        .gap(12.0)
        .pl(12.0)
        .pr(6.0)
        .py(6.0)
        .min_h(46.0)
        .fill(s.banner_bg())
        .child(label);
    match button {
        Some(button) => bar.child(button.build(b)),
        None => bar,
    }
}

impl<A: App> PreferencesGroup<A> {
    /// Builds the group under a key the caller knows to be unique among its siblings.
    pub(crate) fn build_keyed(self, key: String, b: &mut Build<'_, A>) -> El {
        let outer = std::mem::replace(&mut b.corners, [CARD_RADIUS; 4]);
        let group = self.build(key, b);
        b.corners = outer;
        group
    }
}

impl<A: App> Widget<A> for PreferencesGroup<A> {
    fn build(self: Box<Self>, b: &mut Build<'_, A>) -> El {
        let first = || self.rows.first().map(|r| r.info().key);
        let name = self.name.clone().or_else(|| self.title.clone());
        let key = format!("group-{}", name.or_else(first).unwrap_or_default());
        (*self).build_keyed(key, b)
    }
}
