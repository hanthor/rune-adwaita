use std::rc::Rc;

use rune::{Align, Color, El, col, el, row, text};

use crate::app::{Action, App, Build, Callback, Event, Shell};
use crate::button::{Button, ButtonStyle};
use crate::icon::symbolic;
use crate::page::PreferencesGroup;
use crate::rows::{ActionRow, NavigationRow};
use crate::style::{ALERT_RADIUS, POPOVER_RADIUS, shadow};
use crate::widgets::{Image, Label, LabelStyle, Raw, Widget, vbox};
use crate::window::HeaderBar;

/// How a response button looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResponseStyle {
    /// An ordinary answer.
    Default,
    /// The answer to encourage.
    Suggested,
    /// An answer that destroys something.
    Destructive,
}

/// A question that blocks the window (`AdwAlertDialog`).
pub struct AlertDialog<A> {
    heading: String,
    body: String,
    responses: Vec<(String, String, ResponseStyle)>,
    disabled: Vec<String>,
    on_response: Callback<A, String>,
}

impl<A: App> AlertDialog<A> {
    /// A dialog with no responses yet. Escape answers `"close"`.
    pub fn new(heading: impl Into<String>, body: impl Into<String>) -> Self {
        Self {
            heading: heading.into(),
            body: body.into(),
            responses: Vec::new(),
            disabled: Vec::new(),
            on_response: Rc::new(|_, _, _| {}),
        }
    }

    /// Adds a button. Put the cancelling one first.
    pub fn response(
        mut self,
        id: impl Into<String>,
        label: impl Into<String>,
        style: ResponseStyle,
    ) -> Self {
        self.responses.push((id.into(), label.into(), style));
        self
    }

    /// Whether the button of the response `id` can be pressed.
    pub fn response_enabled(mut self, id: impl Into<String>, enabled: bool) -> Self {
        let id = id.into();
        self.disabled.retain(|other| *other != id);
        if !enabled {
            self.disabled.push(id);
        }
        self
    }

    /// Runs `f` with the id of the response. The app must stop showing the dialog.
    pub fn on_response(mut self, f: impl Fn(&mut A, String, &mut Event<'_>) + 'static) -> Self {
        self.on_response = Rc::new(f);
        self
    }

    pub(crate) fn build(self, b: &mut Build<'_, A>) {
        let s = b.style;
        let narrow = b.width < 420.0;
        let mut buttons = if narrow { col() } else { row() }.w_full().gap(12.0);
        for (id, label, style) in self.responses {
            let e = row()
                .key(format!("response-{id}"))
                .center()
                .px(20.0)
                .py(10.0);
            let e = if narrow {
                e.w_full()
            } else {
                e.grow(1.0).shrink()
            };
            let (e, fg) = match style {
                ResponseStyle::Default => ButtonStyle::Regular,
                ResponseStyle::Suggested => ButtonStyle::Suggested,
                ResponseStyle::Destructive => ButtonStyle::Destructive,
            }
            .paint(e.radius(12.0), &s);
            let on_response = self.on_response.clone();
            let e = e.role("button").label(label.clone());
            let e = e.child(text(label).font(s.heading()).color(fg).a11y_hidden());
            buttons = buttons.child(if self.disabled.contains(&id) {
                e.disabled(true).opacity(0.5)
            } else {
                e.focusable(true)
                    .on_press(b.press(move |app, ev| on_response(app, id.clone(), ev)))
            });
        }
        let line = |t: String| text(t).wrap().align(Align::Center).w_full();
        let panel: El = col()
            .w((b.width - 60.0).clamp(280.0, 372.0))
            .px(24.0)
            .py(24.0)
            .gap(24.0)
            .radius(ALERT_RADIUS)
            .fill(s.dialog_bg)
            .box_shadow(shadow(0.0, 0.0, 1.0, s.card_shade))
            .box_shadow(shadow(2.0, 24.0, 4.0, Color::BLACK.alpha(0.12)))
            .child(
                col()
                    .w_full()
                    .gap(10.0)
                    .pt(8.0)
                    .child(line(self.heading.clone()).font(s.title_2()))
                    .child(line(self.body.clone()).font(s.body())),
            )
            .child(buttons);
        let on_response = self.on_response;
        rune_headless::AlertDialog::new("alert")
            .open(true)
            .label(self.heading)
            .description(self.body)
            .scrim(el().fill(s.scrim()))
            .content(panel)
            .on_close_tx(move |shell: &mut Shell<A>, tx| {
                shell.event(tx, |app, ev| on_response(app, "close".into(), ev));
            })
            .build(&mut b.overlays);
    }
}

/// A panel over the window with a header bar and a close button (`AdwDialog`). In a narrow
/// window it is a sheet at the bottom.
pub struct Dialog<A> {
    title: String,
    size: (f32, f32),
    content: Box<dyn Widget<A>>,
    /// The content draws its own header bar.
    pub(crate) bare: bool,
    answers: Option<(Button<A>, Button<A>)>,
    on_close: Action<A>,
}

impl<A: App> Dialog<A> {
    /// A dialog showing `content`, which scrolls when it is too tall.
    pub fn new(title: impl Into<String>, content: impl Widget<A> + 'static) -> Self {
        Self {
            title: title.into(),
            size: (420.0, 0.0),
            content: Box::new(content),
            bare: false,
            answers: None,
            on_close: Rc::new(|_, _| {}),
        }
    }

    /// A dialog of settings (`AdwPreferencesDialog`).
    pub fn preferences(
        title: impl Into<String>,
        groups: impl IntoIterator<Item = PreferencesGroup<A>>,
    ) -> Self {
        let groups = groups
            .into_iter()
            .fold(vbox(24.0).margin(12.0, 24.0), |v, g| v.child(g));
        Self::new(title, groups).size(640.0, 576.0)
    }

    /// The width, and the least height, to use when the window has room.
    pub fn size(mut self, width: f32, height: f32) -> Self {
        self.size = (width, height);
        self
    }

    /// Buttons in the header bar instead of the one that closes, such as Cancel and Done.
    pub fn answers(mut self, start: Button<A>, end: Button<A>) -> Self {
        self.answers = Some((start, end));
        self
    }

    /// Runs `f` when it should close. The app must then stop showing the dialog.
    pub fn on_close(mut self, f: impl Fn(&mut A, &mut Event<'_>) + 'static) -> Self {
        self.on_close = Rc::new(f);
        self
    }

    pub(crate) fn build(self, b: &mut Build<'_, A>) {
        let s = b.style;
        let sheet = b.width < 450.0;
        let width = if sheet {
            b.width
        } else {
            self.size.0.min(b.width - 48.0)
        };
        // Popovers opened in here belong above the dialog, not under it.
        let below = std::mem::take(&mut b.overlays);
        let (pane, edges) = (b.pane, b.edges);
        (b.pane, b.edges) = (width, (false, false));
        let close = self.on_close.clone();
        let x = row()
            .key("dialog-close")
            .size(34.0, 34.0)
            .radius(17.0)
            .center();
        let x = x.role("button").label("Close");
        let x = x.hover(s.tint(0.05)).press(s.tint(0.15));
        let circle = row()
            .size(24.0, 24.0)
            .radius(12.0)
            .center()
            .fill(s.tint(0.1));
        let x = x.child(circle.child(symbolic("window-close-symbolic", 16.0, s.fg)));
        let x = x.on_press(b.press(move |app, ev| close(app, ev)));
        let body = if self.bare {
            let content = self.content.build(b);
            // The content's own header bar leaves room for the button.
            let content = col().w_full().shrink().min_h(0.0).child(content);
            el().w_full()
                .shrink()
                .min_h(0.0)
                .child(content)
                .child(x.pin(None, Some(6.0), Some(6.0), None))
        } else {
            let bar = HeaderBar::new(self.title.clone());
            let bar = match self.answers {
                Some((start, end)) => bar.start(start).end(end),
                None => bar.end(Raw(x)),
            };
            let bar = Box::new(bar).build(b);
            let content = self.content.build(b).w_full();
            let scroll = col().key("dialog-content").w_full().shrink().min_h(0.0);
            let scroll = scroll
                .scroll(rune::ScrollSpec::default())
                .overscroll_behavior(rune::OverscrollBehavior::None)
                .child(content);
            col().w_full().shrink().min_h(0.0).child(bar).child(scroll)
        };
        let radius = POPOVER_RADIUS;
        let panel = col()
            .w(width)
            .min_h(self.size.1.min(b.height - 48.0))
            .max_h(b.height - 48.0);
        let panel = panel.fill(s.dialog_bg).child(body.grow(1.0));
        let panel = panel.box_shadow(shadow(0.0, 0.0, 1.0, s.card_shade));
        let panel = panel.box_shadow(shadow(2.0, 24.0, 4.0, Color::BLACK.alpha(0.12)));
        let (panel, layer) = if sheet {
            (
                panel.corners([radius, radius, 0.0, 0.0]),
                col().justify_end(),
            )
        } else {
            (panel.radius(radius), col().center())
        };
        let above = std::mem::replace(&mut b.overlays, below);
        (b.pane, b.edges) = (pane, edges);
        let close = self.on_close;
        rune_headless::Dialog::new(format!("dialog-{}", self.title))
            .open(true)
            .label(self.title)
            .scrim(el().fill(s.scrim()))
            .layer_box(layer)
            .content(panel)
            .on_close_tx(b.press(move |app, ev| close(app, ev)))
            .build(&mut b.overlays);
        b.overlays.extend(above);
    }
}

/// Who made an app, and under which terms (`AdwAboutDialog`).
pub struct AboutDialog<A> {
    name: String,
    icon: String,
    developer: String,
    version: String,
    comments: Option<String>,
    links: Vec<(String, String)>,
    license: Option<String>,
    on_close: Action<A>,
}

impl<A: App> AboutDialog<A> {
    /// An about dialog for the app called `name`, with a symbolic icon.
    pub fn new(
        name: impl Into<String>,
        icon: impl Into<String>,
        developer: impl Into<String>,
        version: impl Into<String>,
    ) -> Self {
        Self {
            name: name.into(),
            icon: icon.into(),
            developer: developer.into(),
            version: version.into(),
            comments: None,
            links: Vec::new(),
            license: None,
            on_close: Rc::new(|_, _| {}),
        }
    }

    /// What the app does.
    pub fn comments(mut self, comments: impl Into<String>) -> Self {
        self.comments = Some(comments.into());
        self
    }

    /// Adds a link, such as the website or the issue tracker.
    pub fn link(mut self, title: impl Into<String>, url: impl Into<String>) -> Self {
        self.links.push((title.into(), url.into()));
        self
    }

    /// The name of the license.
    pub fn license(mut self, license: impl Into<String>) -> Self {
        self.license = Some(license.into());
        self
    }

    /// Runs `f` when it should close.
    pub fn on_close(mut self, f: impl Fn(&mut A, &mut Event<'_>) + 'static) -> Self {
        self.on_close = Rc::new(f);
        self
    }
}

impl<A: App> From<AboutDialog<A>> for Dialog<A> {
    fn from(about: AboutDialog<A>) -> Self {
        let version = Label::new(about.version)
            .style(LabelStyle::Numeric)
            .selectable();
        let mut page = vbox(18.0).margin(12.0, 18.0).child(
            vbox(12.0)
                .centered()
                .child(Image::new(about.icon).size(128.0))
                .child(
                    Label::new(about.name.clone())
                        .style(LabelStyle::Title1)
                        .centered(),
                )
                .child(Label::new(about.developer).centered())
                .child(version),
        );
        if let Some(comments) = about.comments {
            page = page.child(Label::new(comments).centered());
        }
        let mut details = PreferencesGroup::new();
        for (title, url) in about.links {
            let row = NavigationRow::new(format!("about-{url}"), title).external();
            details = details.row(row.on_activated(move |_, ev| {
                if ev.tx.open_url(&url).is_err() {
                    ev.toast("Couldn’t open the link");
                }
            }));
        }
        if let Some(license) = about.license {
            details = details.row(ActionRow::new("about-license", "License").value(license));
        }
        let title = format!("About {}", about.name);
        let on_close = about.on_close;
        Self {
            on_close,
            ..Self::new(title, page.child(details)).size(360.0, 0.0)
        }
    }
}

/// The keyboard shortcuts of an app (`AdwShortcutsDialog`).
pub struct ShortcutsDialog<A> {
    sections: Vec<(String, Vec<(String, String)>)>,
    on_close: Action<A>,
}

impl<A: App> Default for ShortcutsDialog<A> {
    fn default() -> Self {
        Self {
            sections: Vec::new(),
            on_close: Rc::new(|_, _| {}),
        }
    }
}

impl<A: App> ShortcutsDialog<A> {
    /// An empty dialog.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a titled section of (what it does, GTK accelerator) pairs.
    pub fn section<T: Into<String>, K: Into<String>>(
        mut self,
        title: impl Into<String>,
        shortcuts: impl IntoIterator<Item = (T, K)>,
    ) -> Self {
        let shortcuts = shortcuts
            .into_iter()
            .map(|(t, k)| (t.into(), k.into()))
            .collect();
        self.sections.push((title.into(), shortcuts));
        self
    }

    /// Runs `f` when it should close.
    pub fn on_close(mut self, f: impl Fn(&mut A, &mut Event<'_>) + 'static) -> Self {
        self.on_close = Rc::new(f);
        self
    }
}

impl<A: App> From<ShortcutsDialog<A>> for Dialog<A> {
    fn from(all: ShortcutsDialog<A>) -> Self {
        let groups = all.sections.into_iter().map(|(title, shortcuts)| {
            let rows = shortcuts.into_iter().map(|(what, keys)| {
                ActionRow::new(format!("shortcut-{what}"), what).shortcut(keys)
            });
            PreferencesGroup::new().title(title).rows(rows)
        });
        let dialog = Self::preferences("Keyboard Shortcuts", groups).size(520.0, 0.0);
        Self {
            on_close: all.on_close,
            ..dialog
        }
    }
}
