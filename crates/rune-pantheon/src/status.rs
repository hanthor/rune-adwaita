use rune::{El, ScrollSpec, col, el, row, text};

use crate::icon::{self, symbolic};
use crate::style::{CONTROL_RADIUS, Style};
use crate::{App, Build};

/// A page that says one thing (`GranitePlaceholder`).
pub struct Placeholder {
    title: String,
    description: Option<String>,
    icon: Option<&'static str>,
}

impl Placeholder {
    /// A placeholder saying `title`.
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            description: None,
            icon: None,
        }
    }

    /// Longer text under the title.
    pub fn description(mut self, text: impl Into<String>) -> Self {
        self.description = Some(text.into());
        self
    }

    /// Puts a status icon such as `process-completed` before it.
    pub fn icon(mut self, name: &'static str) -> Self {
        self.icon = Some(name);
        self
    }

    /// The element: as wide as its words need, up to about 45 letters a line.
    pub fn build<A: App>(self, b: &Build<'_, A>) -> El {
        let s = Style::new(b.look);
        let title = text(self.title).font(s.title_1()).color(s.fg);
        let mut words = col().gap(3.0).shrink().child(title.wrap().role("heading"));
        if let Some(description) = self.description {
            let description = text(description).font(s.description()).color(s.dim());
            // GTK counts a line's length in average letters.
            let most = 45.5 * 10.0 * s.look.text_scale;
            words = words.child(description.wrap().max_w(most));
        }
        let e = row().px(12.0).py(12.0).gap(12.0).items_start();
        match self.icon {
            Some(name) => e.child(icon::colorful(name, 32.0, &s)).child(words),
            None => e.pl(21.0).child(words),
        }
    }
}

/// How far something is (`GtkProgressBar`).
pub struct ProgressBar {
    key: String,
    label: String,
    fraction: f32,
    text: Option<String>,
}

impl ProgressBar {
    /// A bar at `fraction`, from 0 to 1. `label` is its accessible name.
    pub fn new(key: impl Into<String>, label: impl Into<String>, fraction: f32) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            fraction: fraction.clamp(0.0, 1.0),
            text: None,
        }
    }

    /// Shows words above the bar.
    pub fn text(mut self, text: impl Into<String>) -> Self {
        self.text = Some(text.into());
        self
    }

    /// The element. It takes the width it is given.
    pub fn build<A: App>(self, b: &Build<'_, A>) -> El {
        const HEIGHT: f32 = 9.0;
        let s = Style::new(b.look);
        let bar = |e: El| s.lifted_little(s.raised(s.lit(e)).border(1.0, s.border));
        let mut trough = bar(el()
            .w_full()
            .h(HEIGHT)
            .radius(CONTROL_RADIUS - 1.0)
            .fill(s.control));
        if self.fraction > 0.0 {
            let full = bar(el()
                .pin(Some(0.0), Some(0.0), None, None)
                .h(HEIGHT)
                .w_frac(self.fraction)
                .min_w(4.0)
                .radius(CONTROL_RADIUS - 1.0)
                .fill(s.accent));
            trough = trough.child(full);
        }
        let mut e = col()
            .key(self.key)
            .w_full()
            .role("progressbar")
            .label(self.label)
            .a11y_value(format!("{:.0} %", self.fraction * 100.0));
        if let Some(words) = self.text {
            let words = text(words).font(s.body()).color(s.fg).a11y_hidden();
            e = e.child(row().w_full().justify_center().child(words));
        }
        e.child(trough.a11y_hidden())
    }
}

/// Text that grows at its end and follows it, such as a log.
pub struct LogView {
    key: String,
    label: String,
    text: String,
    mono: bool,
    follow: bool,
}

impl LogView {
    /// A view of `text`. `label` is its accessible name.
    pub fn new(key: impl Into<String>, label: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            text: text.into(),
            mono: true,
            follow: true,
        }
    }

    /// A long text to read instead: in the interface font and from its start.
    pub fn document(mut self) -> Self {
        (self.mono, self.follow) = (false, false);
        self
    }

    /// The element. It takes the size it is given, and scrolls.
    pub fn build<A: App>(self, b: &Build<'_, A>) -> El {
        let s = Style::new(b.look);
        let font = if self.mono { s.mono() } else { s.body() };
        // Pango rounds the ascent of code up.
        let lower = if self.mono { 1.0 } else { 0.0 };
        let words = text(self.text).font(font).color(s.fg).wrap_anywhere();
        let e = col()
            .key(self.key)
            .w_full()
            .min_h(0.0)
            .shrink()
            .grow(1.0)
            .fill(s.view)
            .role(if self.follow { "log" } else { "document" })
            .label(self.label)
            .focusable(true)
            .focus_ring(2.0, -2.0, s.focus());
        e.scroll(ScrollSpec {
            stick_bottom: self.follow,
        })
        .overscroll_behavior(rune::OverscrollBehavior::None)
        .child(words.w_full().selectable(true).offset(0.0, lower))
    }
}

/// Something to open and close under a label (`GtkExpander`).
pub struct Expander {
    key: String,
    label: String,
    content: El,
}

impl Expander {
    /// An expander that shows `content` when it is open. It keeps its own state; see
    /// [`crate::Event::set_expanded`].
    pub fn new(key: impl Into<String>, label: impl Into<String>, content: El) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            content,
        }
    }

    /// The element.
    pub fn build<A: App>(self, b: &Build<'_, A>) -> El {
        let s = Style::new(b.look);
        let open = b.is_expanded(&self.key);
        let turn = if open {
            std::f32::consts::FRAC_PI_2
        } else {
            0.0
        };
        let arrow = symbolic("pan-end-symbolic", 16.0, s.fg).rotate(turn);
        let label = text(self.label.clone())
            .font(s.body())
            .color(s.fg)
            .min_h(16.0);
        let key = self.key.clone();
        let head = row()
            .key(self.key)
            .items_center()
            .radius(CONTROL_RADIUS)
            .role("button")
            .label(self.label)
            .expanded(open)
            .focusable(true)
            .on_press(b.press(move |_, ev| ev.set_expanded(&key, !open)))
            .child(arrow)
            .child(label.a11y_hidden());
        let e = col().w_full().items_start().child(head);
        if open { e.child(self.content) } else { e }
    }
}

#[cfg(test)]
mod tests {
    use crate::rune::{El, col};
    use crate::testing::Tester;
    use crate::{App, Build, Expander, Label, LogView, Placeholder, ProgressBar, window};

    struct Report;

    impl App for Report {
        fn view(&self, b: &mut Build<'_, Self>) -> El {
            let more = Label::new("Exit code 1").build(b);
            let page = col()
                .w_full()
                .h_full()
                .child(Placeholder::new("It failed").description("Sorry").build(b))
                .child(ProgressBar::new("bar", "Installing", 0.36).build(b))
                .child(Expander::new("details", "Details", more).build(b))
                .child(LogView::new("log", "Log", "line\n".repeat(200)).build(b));
            window(b, "Report", page)
        }
    }

    #[test]
    fn details_open_and_close() {
        let mut t = Tester::new(Report, (400.0, 400.0));
        assert!(t.reads("It failed") && t.reads("36 %") && !t.reads("Exit code 1"));
        t.click("details");
        assert!(t.reads("Exit code 1"));
        t.click("details");
        assert!(!t.reads("Exit code 1"));
    }
}
