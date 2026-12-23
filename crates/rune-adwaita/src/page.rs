use rune::{Align, El, col, el, row, text};

use crate::app::{Action, App, Build, Event};
use crate::button::Button;
use crate::rows::{Row, RowInfo};
use crate::status::StatusPage;
use crate::style::{CARD_RADIUS, clamped};
use std::rc::Rc;

/// A titled card of rows (`AdwPreferencesGroup`).
pub struct PreferencesGroup<A> {
    title: Option<String>,
    description: Option<String>,
    suffix: Option<Button<A>>,
    rows: Vec<Box<dyn Row<A>>>,
}

impl<A: App> Default for PreferencesGroup<A> {
    fn default() -> Self {
        Self { title: None, description: None, suffix: None, rows: Vec::new() }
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

    /// Dimmed text under the title.
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// A button beside the title.
    pub fn suffix(mut self, button: Button<A>) -> Self {
        self.suffix = Some(button);
        self
    }

    /// Adds a row.
    pub fn row(mut self, row: impl Row<A> + 'static) -> Self {
        self.rows.push(Box::new(row));
        self
    }

    /// Adds several rows of one kind.
    pub fn rows<R: Row<A> + 'static>(mut self, rows: impl IntoIterator<Item = R>) -> Self {
        self.rows.extend(rows.into_iter().map(|r| Box::new(r) as Box<dyn Row<A>>));
        self
    }

    fn visible(&self) -> bool {
        self.rows.iter().any(|r| r.info().visible)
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
            if let Some(button) = self.suffix {
                header = header.child(button.build(b));
            }
            group = group.child(header);
        }
        match list(self.rows, b) {
            Some(rows) => group.child(s.card(rows.w_full())),
            None => group,
        }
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
        b.corners = [pick(top, tl), pick(top, tr), pick(bottom, br), pick(bottom, bl)];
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
}

/// One screen of content under a header bar: groups of rows, or a [`StatusPage`].
pub struct Page<A> {
    pub(crate) title: String,
    pub(crate) back: Option<Action<A>>,
    pub(crate) header: Vec<Button<A>>,
    banner: Option<(String, Option<Button<A>>)>,
    body: Body<A>,
}

impl<A: App> Page<A> {
    /// A page with a header bar title.
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            back: None,
            header: Vec::new(),
            banner: None,
            body: Body::Groups(Vec::new()),
        }
    }

    /// A page showing one message instead of groups.
    pub fn status(title: impl Into<String>, status: StatusPage<A>) -> Self {
        Self { body: Body::Status(status), ..Self::new(title) }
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

    /// Adds a button to the end of the header bar.
    pub fn header_button(mut self, button: Button<A>) -> Self {
        self.header.push(button);
        self
    }

    /// Shows a bar across the top of the page (`AdwBanner`).
    pub fn banner(mut self, message: impl Into<String>, button: Option<Button<A>>) -> Self {
        self.banner = Some((message.into(), button));
        self
    }

    /// Every visible row with the title of its group, e.g. to search a settings app.
    pub fn index(&self) -> Vec<(Option<String>, RowInfo)> {
        let Body::Groups(groups) = &self.body else { return Vec::new() };
        let rows = |g: &PreferencesGroup<A>| {
            let title = g.title.clone();
            let infos = g.rows.iter().flat_map(|r| {
                std::iter::once(r.info()).chain(r.nested()).filter(|i| i.visible)
            });
            infos.map(|i| (title.clone(), i)).collect::<Vec<_>>()
        };
        groups.iter().flat_map(rows).collect()
    }

    /// The page below its header bar.
    pub(crate) fn build(self, b: &mut Build<'_, A>) -> El {
        let s = b.style;
        let mut page = col().w_full().grow(1.0).shrink().min_h(0.0);
        if let Some((message, button)) = self.banner {
            let label = text(message).font(s.heading()).align(Align::Center).wrap();
            let label = label.grow(1.0).shrink().min_w(0.0);
            let mut bar = row().key("banner").role("status").w_full().items_center();
            bar = bar.gap(12.0).px(12.0).py(6.0).min_h(46.0).fill(s.tint(0.1)).child(label);
            if let Some(button) = button {
                bar = bar.child(button.build(b));
            }
            page = page.child(bar);
        }
        // Keyed by title so each page has its own scroll position.
        let scroll = col()
            .key(format!("page-{}", self.title))
            .w_full()
            .grow(1.0)
            .shrink()
            .min_h(0.0)
            .scroll(rune::ScrollSpec::default());
        page.child(match self.body {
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
        })
    }
}
