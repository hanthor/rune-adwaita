use rune::{Align, Color, El, col, el, row, text};

use crate::app::{Action, App, Build, Event};
use crate::button::Button;
use crate::rows::{Row, RowInfo};
use crate::status::StatusPage;
use crate::style::{CARD_RADIUS, clamped};
use crate::widgets::Widget;
use std::rc::Rc;

/// A titled card of rows (`AdwPreferencesGroup`).
pub struct PreferencesGroup<A> {
    title: Option<String>,
    description: Option<String>,
    suffix: Option<Box<dyn Widget<A>>>,
    extra: Vec<Box<dyn Widget<A>>>,
    rows: Vec<Box<dyn Row<A>>>,
}

impl<A: App> Default for PreferencesGroup<A> {
    fn default() -> Self {
        Self {
            title: None,
            description: None,
            suffix: None,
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

    /// A widget beside the title, usually a button.
    pub fn suffix(mut self, widget: impl Widget<A> + 'static) -> Self {
        self.suffix = Some(Box::new(widget));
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
            || (self.rows.is_empty() && self.description.is_some())
    }

    fn build(self, key: String, b: &mut Build<'_, A>) -> El {
        let s = b.style;
        let mut group = col().key(key).w_full().gap(12.0);
        if self.title.is_some() || self.description.is_some() || self.suffix.is_some() {
            let mut labels = col().grow(1.0).shrink().min_w(0.0).gap(6.0);
            if let Some(title) = self.title {
                labels = labels.child(text(title).role("heading").font(s.heading()).wrap());
            }
            if let Some(description) = self.description {
                labels = labels.child(text(description).font(s.body()).color(s.dimmed()).wrap());
            }
            let mut header = row().w_full().items_center().gap(6.0).child(labels);
            if let Some(suffix) = self.suffix {
                header = header.child(suffix.build(b));
            }
            group = group.child(header);
        }
        if let Some(rows) = list(self.rows, b) {
            group = group.child(s.card(rows.w_full()));
        }
        self.extra
            .into_iter()
            .fold(group, |group, w| group.child(w.build(b)))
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
        list = list.child(r.build(b));
    }
    b.corners = outer;
    Some(list)
}

enum Body<A> {
    Groups(Vec<PreferencesGroup<A>>),
    Status(StatusPage<A>),
    Content(Box<dyn Widget<A>>),
}

/// One screen of content under a header bar: groups of rows, or a [`StatusPage`].
pub struct Page<A> {
    pub(crate) title: String,
    pub(crate) back: Option<Action<A>>,
    pub(crate) header_start: Vec<Box<dyn Widget<A>>>,
    pub(crate) header_end: Vec<Box<dyn Widget<A>>>,
    pub(crate) title_widget: Option<Box<dyn Widget<A>>>,
    bottom: Option<Box<dyn Widget<A>>>,
    banner: Option<(String, Option<Button<A>>)>,
    body: Body<A>,
}

impl<A: App> Page<A> {
    /// A page with a header bar title.
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            back: None,
            header_start: Vec::new(),
            header_end: Vec::new(),
            title_widget: None,
            bottom: None,
            banner: None,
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

    /// Adds a group.
    pub fn group(mut self, group: PreferencesGroup<A>) -> Self {
        if let Body::Groups(groups) = &mut self.body {
            groups.push(group);
        }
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

    /// The page below its header bar.
    pub(crate) fn build(self, b: &mut Build<'_, A>) -> El {
        let mut page = col().w_full().grow(1.0).shrink().min_h(0.0);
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
            .scroll(rune::ScrollSpec::default());
        let bottom = self.bottom.map(|w| w.build(b));
        let page = page.child(match self.body {
            Body::Content(content) => scroll.child(content.build(b)),
            Body::Status(status) => scroll.child(status.build(b)),
            Body::Groups(groups) => {
                let mut content = col().w(clamped(b.pane)).self_center().gap(24.0);
                content = content.px(12.0).py(24.0);
                b.corners = [CARD_RADIUS; 4];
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
        .fill(s.window_bg.mix(Color::srgb(0x7d7d83), 0.3))
        .child(label);
    match button {
        Some(button) => bar.child(button.build(b)),
        None => bar,
    }
}

impl<A: App> Widget<A> for PreferencesGroup<A> {
    fn build(self: Box<Self>, b: &mut Build<'_, A>) -> El {
        let outer = std::mem::replace(&mut b.corners, [CARD_RADIUS; 4]);
        let first = || self.rows.first().map(|r| r.info().key);
        let key = format!(
            "group-{}",
            self.title.clone().or_else(first).unwrap_or_default()
        );
        let group = (*self).build(key, b);
        b.corners = outer;
        group
    }
}
