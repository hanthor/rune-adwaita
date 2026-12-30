//! Labels, and widgets that only show something.

use std::sync::Once;

use rune::{Color, El, GridTrack, col, el, row, text};
use rune_desktop::{App, Build, icon};

use crate::scroll::scrolled;
use crate::style::Style;

/// Text that wraps at the width there is (`GtkLabel`).
pub fn label<A: App>(b: &Build<'_, A>, words: impl Into<String>) -> El {
    let s = Style::of(b);
    text(words.into())
        .font(s.body())
        .color(s.ink(b.enabled))
        .wrap()
}

/// The title of a page, 1.2 times as large and bold.
pub fn title<A: App>(b: &Build<'_, A>, words: impl Into<String>) -> El {
    label(b, words).font(Style::of(b).title()).role("heading")
}

/// Bold text.
pub fn bold<A: App>(b: &Build<'_, A>, words: impl Into<String>) -> El {
    label(b, words).font(Style::of(b).bold())
}

/// Small text.
pub fn small<A: App>(b: &Build<'_, A>, words: impl Into<String>) -> El {
    let words = label(b, words).font(Style::of(b).small());
    words.mt(1.0).mb(-1.0)
}

/// Text of a fixed width that can be selected.
pub fn mono<A: App>(b: &Build<'_, A>, words: impl Into<String>) -> El {
    label(b, words).font(Style::of(b).mono()).selectable(true)
}

/// Text that says less (`.dim-label`).
pub fn dim<A: App>(b: &Build<'_, A>, words: impl Into<String>) -> El {
    label(b, words).color(Style::of(b).dimmed())
}

/// Text about a mistake (`.error`), which screen readers announce.
pub fn error<A: App>(b: &Build<'_, A>, words: impl Into<String>) -> El {
    label(b, words).color(Style::of(b).error).role("alert")
}

/// A warning sign and what it is about.
pub fn warning<A: App>(b: &Build<'_, A>, words: impl Into<String>) -> El {
    let sign = sign(Style::of(b).look.high_contrast, Style::of(b).fg);
    row()
        .w_full()
        .items_center()
        .gap(8.0)
        .child(sign)
        .child(label(b, words).grow(1.0).shrink().min_w(0.0))
}

/// The orange triangle of `dialog-warning`, or the plain one where contrast is what counts.
fn sign(plain: bool, fg: Color) -> El {
    const SIZE: f32 = 16.0;
    if plain {
        return icon::symbolic("dialog-warning-symbolic", SIZE, fg);
    }
    static ADDED: Once = Once::new();
    ADDED.call_once(|| icon::add([("rune-xfce-warning", WARNING)]));
    icon::any("rune-xfce-warning", SIZE, fg)
}

const WARNING: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16">
<path d="M8 1.5 15 14.5H1z" fill="#f57900" stroke="#ce5c00" stroke-width="1.6" stroke-linejoin="round"/>
<path d="M8 3 13.6 13.6H2.4z" fill="#f8a24b"/>
<path d="M7.2 6h1.6v4H7.2zM7.2 11h1.6v1.5H7.2z" fill="#2e3436"/>
</svg>"##;

/// A line around `content`, with `title` in it (`GtkFrame`).
pub fn frame<A: App>(b: &Build<'_, A>, title: impl Into<String>, content: El) -> El {
    let title = title.into();
    let s = Style::of(b);
    // The line runs through the middle of the title, which hides it.
    let line = s.body().line_height;
    let border = col()
        .pin(Some(0.0), Some((line / 2.0).ceil()), Some(0.0), Some(0.0))
        .border(1.0, s.borders);
    col()
        .w_full()
        .role("group")
        .label(title.clone())
        .child(border)
        .child(row().child(label(b, title).fill(s.bg)))
        .child(col().w_full().px(1.0).pt(1.0).pb(1.0).child(content))
}

/// Rows of two columns, the first as wide as its widest cell (`GtkGrid`).
pub fn grid(column_gap: f32, row_gap: f32, rows: Vec<(El, El)>) -> El {
    let mut grid = row()
        .w_full()
        .grid_columns(&[GridTrack::max_content(), GridTrack::new(0.0, 1.0)])
        .gap(row_gap);
    for (at, (name, value)) in rows.into_iter().enumerate() {
        // Rune has one gap for both ways.
        let name = name.mr(column_gap - row_gap);
        grid = grid
            .child(name.grid_place(0, 1, at, 1))
            .child(value.grid_place(1, 1, at, 1));
    }
    grid
}

/// How far something is (`GtkProgressBar`).
pub struct ProgressBar {
    label: String,
    fraction: f32,
}

impl ProgressBar {
    /// A bar filled up to `fraction` of 1. `label` is read, not shown.
    pub fn new(label: impl Into<String>, fraction: f32) -> Self {
        Self {
            label: label.into(),
            fraction: fraction.clamp(0.0, 1.0),
        }
    }

    /// Draws the bar, with its percentage above it.
    pub fn build<A: App>(self, b: &Build<'_, A>) -> El {
        let s = Style::of(b);
        let percent = format!("{:.0}%", self.fraction * 100.0);
        let (trough, line, fill) = if s.look.dark {
            (0x282828, s.borders, Color::srgb(0x030c17))
        } else {
            (0xe1dedb, s.borders, Color::srgb(0x185fb4))
        };
        let done = el()
            .grid_place(0, 1, 0, 1)
            .h(4.0)
            .radius(1.5)
            .fill(s.selected)
            .border(1.0, fill);
        let trough = row()
            .w_full()
            .h(4.0)
            .grid_columns(&[
                GridTrack::new(0.0, self.fraction),
                GridTrack::new(0.0, 1.0 - self.fraction),
            ])
            .radius(3.0)
            .fill(Color::srgb(trough))
            .border(1.0, line);
        let trough = if self.fraction > 0.0 {
            trough.child(done)
        } else {
            trough
        };
        col()
            .w_full()
            .items_center()
            .role("progressbar")
            .label(self.label)
            .a11y_value(percent.clone())
            .child(
                text(percent)
                    .font(s.small().features("'tnum' 1"))
                    .color(s.fg.alpha(0.4))
                    .a11y_hidden(),
            )
            .child(trough.a11y_hidden())
    }
}

/// Lines of text that can be read and selected but not changed (`GtkTextView`).
pub struct LogView {
    key: String,
    label: String,
    lines: String,
    mono: bool,
    margin: f32,
    follow: bool,
}

impl LogView {
    /// A view of `lines`. `label` is read, not shown.
    pub fn new(key: impl Into<String>, label: impl Into<String>, lines: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            lines: lines.into(),
            mono: false,
            margin: 0.0,
            follow: false,
        }
    }

    /// In letters of a fixed width.
    pub fn mono(mut self) -> Self {
        self.mono = true;
        self
    }

    /// Leaves room at the sides.
    pub fn margin(mut self, margin: f32) -> Self {
        self.margin = margin;
        self
    }

    /// Keeps the last line in view while lines are added.
    pub fn follow(mut self) -> Self {
        self.follow = true;
        self
    }

    /// Draws the view. Give it a height, or let it grow.
    pub fn build<A: App>(self, b: &Build<'_, A>) -> El {
        let s = Style::of(b);
        let font = if self.mono { s.mono() } else { s.body() };
        let lines = text(self.lines)
            .key(format!("{}-text", self.key))
            .font(font)
            .color(s.text)
            .wrap()
            .w_full()
            .px(self.margin)
            .selectable(true);
        scrolled(b, &self.key, self.follow, lines)
            .fill(s.base)
            .role("group")
            .label(self.label)
    }
}
