//! Widgets for free-form layouts, outside groups of rows.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::SystemTime;

use rune::{
    Align, Color, El, HasPopup, Icon, LoopSpec, Pixels, Side, SurfaceFit, col, el, icon, row, text,
    text_input,
};

use crate::app::{Action, App, Build, Callback, Event, Shell};
use crate::button::{Button, ButtonStyle};
use crate::controls::{Scale, ToggleGroup, radio, switch};
use crate::icon::symbolic;
use crate::rows::entry;
use crate::style::{BUTTON_RADIUS, MENU_RADIUS, Style, clamped, shadow};

/// Anything that can be drawn. Implement it for a widget of your own, or wrap a Rune element
/// in [`Raw`].
pub trait Widget<A: App> {
    /// Draws the widget.
    fn build(self: Box<Self>, b: &mut Build<'_, A>) -> El;
}

/// Any Rune element, for what this library has no widget for.
pub struct Raw(pub El);

/// Widgets of different kinds where one type is needed, such as the rows of a
/// [`crate::ListView`].
impl<A: App> Widget<A> for Box<dyn Widget<A>> {
    fn build(self: Box<Self>, b: &mut Build<'_, A>) -> El {
        (*self).build(b)
    }
}

impl<A: App> Widget<A> for Raw {
    fn build(self: Box<Self>, _: &mut Build<'_, A>) -> El {
        self.0
    }
}

impl<A: App> Widget<A> for Button<A> {
    fn build(self: Box<Self>, b: &mut Build<'_, A>) -> El {
        (*self).build(b)
    }
}

impl<A: App> Widget<A> for ToggleGroup<A> {
    fn build(self: Box<Self>, b: &mut Build<'_, A>) -> El {
        (*self).build(b)
    }
}

/// Widgets in a line, like `GtkBox`. Made by [`hbox`], [`vbox`] and [`wrap_box`].
pub struct Container<A> {
    base: El,
    children: Vec<Box<dyn Widget<A>>>,
    card: bool,
}

/// Widgets side by side.
pub fn hbox<A: App>(spacing: f32) -> Container<A> {
    Container {
        base: row().gap(spacing).items_center(),
        children: Vec::new(),
        card: false,
    }
}

/// Widgets one above the other.
pub fn vbox<A: App>(spacing: f32) -> Container<A> {
    Container {
        base: col().gap(spacing),
        children: Vec::new(),
        card: false,
    }
}

/// Widgets side by side, continuing on another line when they don't fit (`AdwWrapBox`).
pub fn wrap_box<A: App>(spacing: f32) -> Container<A> {
    let base = row().w_full().gap(spacing).flex_wrap().items_center();
    Container {
        base,
        children: Vec::new(),
        card: false,
    }
}

impl<A: App> Container<A> {
    /// Adds a widget.
    pub fn child(mut self, child: impl Widget<A> + 'static) -> Self {
        self.children.push(Box::new(child));
        self
    }

    /// Adds several widgets of one kind.
    pub fn children<W: Widget<A> + 'static>(mut self, all: impl IntoIterator<Item = W>) -> Self {
        self.children
            .extend(all.into_iter().map(|w| Box::new(w) as Box<dyn Widget<A>>));
        self
    }

    /// Space around the children, inside the card if there is one.
    pub fn margin(mut self, x: f32, y: f32) -> Self {
        self.base = self.base.px(x).py(y);
        self
    }

    /// Centres the children in both directions.
    pub fn centered(mut self) -> Self {
        self.base = self.base.center();
        self
    }

    /// Takes all the room left over.
    pub fn expand(mut self) -> Self {
        self.base = self.base.grow(1.0).shrink().min_w(0.0).min_h(0.0);
        self
    }

    /// Draws a card behind the children.
    pub fn card(mut self) -> Self {
        self.card = true;
        self
    }
}

impl<A: App> Widget<A> for Container<A> {
    fn build(self: Box<Self>, b: &mut Build<'_, A>) -> El {
        let base = if self.card {
            b.style.card(self.base)
        } else {
            self.base
        };
        self.children
            .into_iter()
            .fold(base, |e, w| e.child(w.build(b)))
    }
}

/// Keeps a widget from growing wider than a page (`AdwClamp`).
pub struct Clamp<A> {
    child: Box<dyn Widget<A>>,
    max: Option<f32>,
}

impl<A: App> Clamp<A> {
    /// Clamps `child`.
    pub fn new(child: impl Widget<A> + 'static) -> Self {
        Self {
            child: Box::new(child),
            max: None,
        }
    }

    /// The most it can be wide, instead of as much as a page's groups.
    pub fn max_width(mut self, width: f32) -> Self {
        self.max = Some(width);
        self
    }
}

impl<A: App> Widget<A> for Clamp<A> {
    fn build(self: Box<Self>, b: &mut Build<'_, A>) -> El {
        let child = self.child.build(b);
        let width = match self.max {
            Some(max) => b.pane.min(max + 24.0),
            None => clamped(b.pane),
        };
        col().w(width).self_center().px(12.0).child(child.w_full())
    }
}

/// The text styles of the [typography page] of GNOME's interface guidelines.
///
/// [typography page]: https://developer.gnome.org/hig/guidelines/typography.html
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[allow(missing_docs)]
pub enum LabelStyle {
    #[default]
    Body,
    /// Text in paragraphs, with more room between lines (`.body`).
    Paragraph,
    Title1,
    Title2,
    Title3,
    Title4,
    Heading,
    Caption,
    CaptionHeading,
    Numeric,
    Monospace,
}

/// Text.
pub struct Label {
    text: String,
    style: LabelStyle,
    dimmed: bool,
    align: Align,
    selectable: bool,
    bold: Vec<std::ops::Range<usize>>,
}

impl Label {
    /// Text that wraps.
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            style: LabelStyle::Body,
            dimmed: false,
            align: Align::Start,
            selectable: false,
            bold: Vec::new(),
        }
    }

    /// Sets the text style.
    pub fn style(mut self, style: LabelStyle) -> Self {
        self.style = style;
        self
    }

    /// Less prominent.
    pub fn dimmed(mut self) -> Self {
        self.dimmed = true;
        self
    }

    /// Centres the lines.
    pub fn centered(mut self) -> Self {
        self.align = Align::Center;
        self
    }

    /// Makes the first of these words in the text bold.
    pub fn bold(mut self, words: &str) -> Self {
        if let Some(at) = self.text.find(words) {
            self.bold.push(at..at + words.len());
        }
        self
    }

    /// Lets people select and copy it.
    pub fn selectable(mut self) -> Self {
        self.selectable = true;
        self
    }
}

impl<A: App> Widget<A> for Label {
    fn build(self: Box<Self>, b: &mut Build<'_, A>) -> El {
        let s = &b.style;
        let color = if self.dimmed { s.dimmed() } else { s.fg };
        let e = text(self.text).font(s.label(self.style)).color(color);
        let bold = self.bold.iter();
        let e = e.spans(
            bold.map(|r| rune::Span::new(r.start, r.end).weight(700.0))
                .collect::<Vec<_>>(),
        );
        let e = e.wrap().align(self.align);
        if self.selectable {
            e.selectable(true)
        } else {
            e
        }
    }
}

/// A symbolic icon.
pub struct Image {
    name: String,
    size: f32,
    dimmed: bool,
}

impl Image {
    /// The icon called `name`, 16 px.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            size: 16.0,
            dimmed: false,
        }
    }

    /// Sets the size.
    pub fn size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }

    /// Less prominent.
    pub fn dimmed(mut self) -> Self {
        self.dimmed = true;
        self
    }
}

impl<A: App> Widget<A> for Image {
    fn build(self: Box<Self>, b: &mut Build<'_, A>) -> El {
        let s = &b.style;
        symbolic(
            &self.name,
            self.size,
            if self.dimmed { s.dimmed() } else { s.fg },
        )
    }
}

/// Font, top and bottom colours of the 14 avatars.
const AVATARS: [(u32, u32, u32); 14] = [
    (0xcfe1f5, 0x83b6ec, 0x337fdc),
    (0xcaeaf2, 0x7ad9f1, 0x0f9ac8),
    (0xcef8d8, 0x8de6b1, 0x29ae74),
    (0xe6f9d7, 0xb5e98a, 0x6ab85b),
    (0xf9f4e1, 0xf8e359, 0xd29d09),
    (0xffead1, 0xffcb62, 0xd68400),
    (0xffe5c5, 0xffa95a, 0xed5b00),
    (0xf8d2ce, 0xf78773, 0xe62d42),
    (0xfac7de, 0xe973ab, 0xe33b6a),
    (0xe7c2e8, 0xcb78d4, 0x9945b5),
    (0xd5d2f5, 0x9e91e8, 0x7a59ca),
    (0xf2eade, 0xe3cf9c, 0xb08952),
    (0xe5d6ca, 0xbe916d, 0x785336),
    (0xd8d7d3, 0xc0bfbc, 0x6e6d71),
];

type Known = HashMap<(PathBuf, u32, bool), (SystemTime, Option<Pixels>)>;

/// The picture in a file, `size` wide and high at twice the resolution. It is read again when
/// the file changes. `cover` crops it to a square; otherwise all of it shows.
fn picture_of(file: &Path, size: f32, cover: bool) -> Option<Pixels> {
    thread_local!(static KNOWN: RefCell<Known> = RefCell::default());
    let changed = std::fs::metadata(file).ok()?.modified().ok()?;
    let px = size as u32 * 2;
    let read = || {
        let bytes = std::fs::read(file).ok()?;
        if cover {
            let rgba = rune::raster_rgba_cover(&bytes, px, Default::default()).ok()?;
            return Some(Pixels::from_rgba(px, px, rgba));
        }
        // Rune has a function for drawings and one for photos, and each refuses the other's.
        let (w, h, rgba) = rune::raster_rgba_contain(&bytes, px, px, Default::default())
            .or_else(|_| rune::svg_rgba_with_options(&bytes, &rune::SvgRasterOptions::new(px)))
            .ok()?;
        Some(Pixels::from_rgba(w, h, rgba))
    };
    KNOWN.with_borrow_mut(|known| {
        let key = (file.to_owned(), px, cover);
        match known.get(&key) {
            Some((when, picture)) if *when == changed => picture.clone(),
            _ => {
                let picture = read();
                known.insert(key, (changed, picture.clone()));
                picture
            }
        }
    })
}

/// All of the picture in a file, centred in a square (a `GtkImage` or `GtkPicture` with one).
/// `None` when it can't be read.
pub(crate) fn file_picture(file: &Path, size: f32) -> Option<El> {
    let picture = picture_of(file, size, false)?;
    let square = el().size(size, size).min_w(size).min_h(size);
    Some(square.pixels_fit(&picture, SurfaceFit::Fit))
}

/// Someone's initials in a circle, in a colour that follows from the name (`AdwAvatar`).
pub struct Avatar {
    size: f32,
    name: String,
    image: Option<PathBuf>,
}

impl Avatar {
    /// An avatar for `name`.
    pub fn new(size: f32, name: impl Into<String>) -> Self {
        Self {
            size,
            name: name.into(),
            image: None,
        }
    }

    /// Shows the picture in a file instead of the initials, when it can be read
    /// (`custom-image`).
    pub fn image(mut self, file: impl Into<PathBuf>) -> Self {
        self.image = Some(file.into());
        self
    }

    /// `g_str_hash`, so a name gets the colour it has in GTK apps.
    fn color(name: &str) -> (u32, u32, u32) {
        let hash = |h: u32, b: u8| h.wrapping_mul(33).wrapping_add(b as i8 as u32);
        AVATARS[name.bytes().fold(5381, hash) as usize % AVATARS.len()]
    }

    fn initials(name: &str) -> String {
        let mut words = name.split_whitespace();
        let first = words.next().and_then(|w| w.chars().next());
        let last = words.last().and_then(|w| w.chars().next());
        first
            .into_iter()
            .chain(last)
            .flat_map(char::to_uppercase)
            .collect()
    }
}

impl<A: App> Widget<A> for Avatar {
    fn build(self: Box<Self>, b: &mut Build<'_, A>) -> El {
        let photo = self.image.as_deref();
        if let Some(photo) = photo.and_then(|file| picture_of(file, self.size, true)) {
            return el()
                .size(self.size, self.size)
                .min_w(self.size)
                .min_h(self.size)
                .radius(self.size / 2.0)
                .pixels_fit(&photo, SurfaceFit::Fill)
                .a11y_hidden();
        }
        let (fg, top, bottom) = Self::color(&self.name);
        let e = row()
            .size(self.size, self.size)
            .min_w(self.size)
            .min_h(self.size)
            .radius(self.size / 2.0)
            .center();
        let e = e
            .gradient(Color::srgb(top), Color::srgb(bottom))
            .a11y_hidden();
        let initials = Self::initials(&self.name);
        e.child(if initials.is_empty() {
            symbolic("avatar-default-symbolic", self.size / 2.0, Color::srgb(fg))
        } else {
            let font = b.style.heading();
            // As big as fits the square in the circle; libadwaita leaves the same padding.
            let room = self.size / std::f32::consts::SQRT_2 - (self.size * 0.4 - 5.0).max(0.0);
            let width = initials.chars().count() as f32 * font.size * 0.67;
            let scale = (font.line_height * room / width).min(room) / font.size;
            let line_height = font.line_height * scale;
            let font = rune::TextStyle {
                size: font.size * scale,
                line_height,
                ..font
            };
            text(initials).font(font).color(Color::srgb(fg))
        })
    }
}

static SPINNER: Icon = Icon {
    name: "adw-spinner",
    view: 16.0,
    body: r#"<path d="M8 2a6 6 0 0 1 6 6" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"/>"#,
};

/// Something is happening (`AdwSpinner`).
pub struct Spinner {
    size: f32,
}

impl Spinner {
    /// A spinner `size` points across.
    pub fn new(size: f32) -> Self {
        Self { size }
    }
}

impl<A: App> Widget<A> for Spinner {
    fn build(self: Box<Self>, b: &mut Build<'_, A>) -> El {
        let s = &b.style;
        let size = self.size.min(64.0);
        let ring = el().absolute(0.0, 0.0).size(size, size).radius(size / 2.0);
        let ring = ring.border(size / 8.0, s.trough());
        let arc = icon(&SPINNER, size)
            .icon_one_color()
            .color(s.dimmed())
            .key("arc");
        let arc = arc.looping(LoopSpec::rotation(1.2));
        let e = el().size(size, size).role("progressbar").label("Loading");
        e.child(ring).child(arc)
    }
}

/// How far along something is, or how full.
pub struct ProgressBar {
    fraction: f32,
    label: String,
}

impl ProgressBar {
    /// A bar filled from 0 to 1.
    pub fn new(fraction: f64) -> Self {
        let fraction = if fraction.is_finite() {
            fraction.clamp(0.0, 1.0) as f32
        } else {
            0.0
        };
        Self {
            fraction,
            label: String::new(),
        }
    }

    /// What a screen reader says it is the progress of. It isn't drawn.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }
}

impl<A: App> Widget<A> for ProgressBar {
    fn build(self: Box<Self>, b: &mut Build<'_, A>) -> El {
        let s = &b.style;
        let (done, left) = (self.fraction, 1.0 - self.fraction);
        let fill = el().w(0.0).grow(done).h(8.0).radius(4.0).fill(s.accent_bg);
        let bar = row()
            .w_full()
            .h(8.0)
            .radius(4.0)
            .fill(s.trough())
            .role("progressbar")
            .label(self.label);
        let bar = bar.range_value(done as f64, 0.0, 1.0);
        bar.child(fill).child(el().w(0.0).grow(left))
    }
}

/// A line between things.
pub struct Separator {
    vertical: bool,
}

impl Separator {
    /// A line across a column.
    pub fn horizontal() -> Self {
        Self { vertical: false }
    }

    /// A line down a row.
    pub fn vertical() -> Self {
        Self { vertical: true }
    }
}

impl<A: App> Widget<A> for Separator {
    fn build(self: Box<Self>, b: &mut Build<'_, A>) -> El {
        let e = el().fill(b.style.border());
        if self.vertical {
            e.w(1.0).self_stretch()
        } else {
            e.h(1.0).w_full()
        }
    }
}

/// A switch by itself. In a list, use a [`crate::SwitchRow`].
pub struct Switch<A> {
    pub(crate) key: String,
    pub(crate) label: String,
    pub(crate) active: bool,
    pub(crate) enabled: bool,
    pub(crate) on_toggle: Callback<A, bool>,
}

impl<A: App> Switch<A> {
    /// A switch with an accessible `label`. `key` must be unique in the window.
    pub fn new(key: impl Into<String>, label: impl Into<String>, active: bool) -> Self {
        let on_toggle: Callback<A, bool> = Rc::new(|_, _, _| {});
        Self {
            key: key.into(),
            label: label.into(),
            active,
            enabled: true,
            on_toggle,
        }
    }

    /// Whether it can be changed.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Runs `f` with the new state.
    pub fn on_toggle(mut self, f: impl Fn(&mut A, bool, &mut Event<'_>) + 'static) -> Self {
        self.on_toggle = Rc::new(f);
        self
    }
}

impl<A: App> Widget<A> for Switch<A> {
    fn build(self: Box<Self>, b: &mut Build<'_, A>) -> El {
        let (active, f) = (self.active, self.on_toggle);
        let e = row()
            .key(self.key)
            .radius(13.0)
            .child(switch(active, &b.style));
        let e = e
            .role("switch")
            .label(self.label)
            .checked(active)
            .disabled(!self.enabled);
        if self.enabled {
            e.focusable(true)
                .on_press(b.press(move |app, ev| f(app, !active, ev)))
        } else {
            e.opacity(0.5)
        }
    }
}

/// A check box, or a radio button, with a label.
pub struct CheckButton<A> {
    key: String,
    label: String,
    active: bool,
    radio: bool,
    enabled: bool,
    on_toggle: Callback<A, bool>,
}

impl<A: App> CheckButton<A> {
    /// A check box. `key` must be unique in the window.
    pub fn new(key: impl Into<String>, label: impl Into<String>, active: bool) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            active,
            radio: false,
            enabled: true,
            on_toggle: Rc::new(|_, _, _| {}),
        }
    }

    /// Makes it one of several exclusive options.
    pub fn radio(mut self) -> Self {
        self.radio = true;
        self
    }

    /// Whether it can be changed.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Runs `f` with the new state.
    pub fn on_toggle(mut self, f: impl Fn(&mut A, bool, &mut Event<'_>) + 'static) -> Self {
        self.on_toggle = Rc::new(f);
        self
    }
}

impl<A: App> Widget<A> for CheckButton<A> {
    fn build(self: Box<Self>, b: &mut Build<'_, A>) -> El {
        let s = &b.style;
        let active = self.active;
        let mark = if self.radio {
            radio(active, s)
        } else {
            let e = row().size(20.0, 20.0).radius(6.0).center().a11y_hidden();
            if active {
                let check = symbolic("object-select-symbolic", 14.0, s.accent_fg);
                e.fill(s.accent_bg).child(check)
            } else {
                e.border(2.0, s.trough())
            }
        };
        let mut e = row()
            .key(self.key)
            .items_center()
            .gap(8.0)
            .px(3.0)
            .radius(6.0)
            .child(mark);
        if !self.label.is_empty() {
            let label = text(self.label.clone()).font(s.body()).color(s.fg);
            e = e.child(label.wrap().shrink().a11y_hidden());
        }
        let e = e.role(if self.radio { "radio" } else { "checkbox" });
        let e = e.label(self.label).checked(active).disabled(!self.enabled);
        let (f, radio) = (self.on_toggle, self.radio);
        if self.enabled {
            e.focusable(true).on_press(b.press(move |app, ev| {
                if !(radio && active) {
                    f(app, !active, ev);
                }
            }))
        } else {
            e.opacity(0.5)
        }
    }
}

/// A slider by itself. In a list, use a [`crate::SliderRow`].
pub struct Slider<A>(pub(crate) Scale<A>);

impl<A: App> Slider<A> {
    /// A slider with an accessible `label`. `key` must be unique in the window.
    pub fn new(
        key: impl Into<String>,
        label: impl Into<String>,
        value: f64,
        range: (f64, f64),
    ) -> Self {
        Self(Scale {
            value,
            range,
            ..Scale::new(key, label)
        })
    }

    /// Snaps to multiples of `step`.
    pub fn step(mut self, step: f64) -> Self {
        self.0.step = step;
        self
    }

    /// A tick under the bar at `value`, over `word` unless that is empty.
    pub fn mark(mut self, value: f64, word: &str) -> Self {
        let word = Some(word.to_owned()).filter(|w| !w.is_empty());
        self.0.marks.push((value, word));
        self
    }

    /// Leaves the bar empty, for values that don't add up from its start (`has-origin`).
    pub fn unfilled(mut self) -> Self {
        self.0.filled = false;
        self
    }

    /// Fills the bar from one color to another, rather than up to the value.
    pub fn gradient(mut self, from: rune::Color, to: rune::Color) -> Self {
        self.0.gradient = Some((from, to));
        self
    }

    /// Whether it can be changed.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.0.enabled = enabled;
        self
    }

    /// Runs `f` with every new value.
    pub fn on_change(mut self, f: impl Fn(&mut A, f64, &mut Event<'_>) + 'static) -> Self {
        self.0.on_change = Rc::new(f);
        self
    }
}

impl<A: App> Widget<A> for Slider<A> {
    fn build(self: Box<Self>, b: &mut Build<'_, A>) -> El {
        let enabled = self.0.enabled;
        let e = self.0.build(&b.style);
        if enabled { e } else { e.opacity(0.5) }
    }
}

/// A one-line text field.
pub struct Entry<A> {
    key: String,
    label: String,
    text: String,
    placeholder: String,
    icon: Option<String>,
    end_icon: Option<(String, String)>,
    secret: bool,
    error: bool,
    enabled: bool,
    on_change: Option<Callback<A, String>>,
    on_apply: Callback<A, String>,
    on_activate: Option<Action<A>>,
}

impl<A: App> Entry<A> {
    /// A field with an accessible `label`. `key` must be unique in the window.
    pub fn new(key: impl Into<String>, label: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            text: text.into(),
            placeholder: String::new(),
            icon: None,
            end_icon: None,
            secret: false,
            error: false,
            enabled: true,
            on_change: None,
            on_apply: Rc::new(|_, _, _| {}),
            on_activate: None,
        }
    }

    /// Text shown while it is empty.
    pub fn placeholder(mut self, text: impl Into<String>) -> Self {
        self.placeholder = text.into();
        self
    }

    /// A symbolic icon before the text.
    pub fn icon(mut self, icon: impl Into<String>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    /// A symbolic icon after the text, with a tooltip, such as a warning about it.
    pub fn end_icon(mut self, icon: impl Into<String>, tooltip: impl Into<String>) -> Self {
        self.end_icon = Some((icon.into(), tooltip.into()));
        self
    }

    /// Shows that what is typed is wrong (the `error` style class).
    pub fn error(mut self, error: bool) -> Self {
        self.error = error;
        self
    }

    /// Hides what is typed.
    pub fn secret(mut self) -> Self {
        self.secret = true;
        self
    }

    /// Whether it can be changed.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Runs `f` with the text whenever it changes.
    pub fn on_change(mut self, f: impl Fn(&mut A, String, &mut Event<'_>) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    /// Runs `f` with the text on Enter, or when the field loses focus.
    pub fn on_apply(mut self, f: impl Fn(&mut A, String, &mut Event<'_>) + 'static) -> Self {
        self.on_apply = Rc::new(f);
        self
    }

    /// Runs `f` on Enter only, after [`on_apply`](Self::on_apply) (`GtkEntry::activate`).
    pub fn on_activate(mut self, f: impl Fn(&mut A, &mut Event<'_>) + 'static) -> Self {
        self.on_activate = Some(Rc::new(f));
        self
    }
}

impl<A: App> Widget<A> for Entry<A> {
    fn build(self: Box<Self>, b: &mut Build<'_, A>) -> El {
        let s = b.style;
        let f = self.on_apply;
        let field = if self.enabled {
            let field = entry(
                b,
                &self.key,
                &self.text,
                self.on_change,
                move |app, t, ev| f(app, t, ev),
                self.on_activate,
                None,
            );
            let field = if self.error {
                field.color(s.destructive)
            } else {
                field
            };
            field
                .label(self.label)
                .placeholder(self.placeholder, s.dimmed())
        } else {
            text_input(&rune::TextEdit::new(self.text), s.body()).disabled(true)
        };
        let field = if self.secret { field.secure() } else { field };
        let mut e = row()
            .items_center()
            .gap(6.0)
            .min_h(34.0)
            .px(9.0)
            .radius(BUTTON_RADIUS);
        e = e.min_w(160.0).fill(s.tint(0.1));
        if let Some(icon) = &self.icon {
            e = e.child(symbolic(icon, 16.0, s.dimmed()));
        }
        let mut e = e.child(field.grow(1.0).shrink().min_w(0.0));
        if let Some((icon, tooltip)) = self.end_icon {
            let icon = symbolic(&icon, 16.0, s.fg);
            e = e.child(if tooltip.is_empty() {
                icon
            } else {
                row().label(tooltip.clone()).help(tooltip).child(icon)
            });
        }
        let e = s.field_ring(e, &format!("{}-entry", self.key));
        if self.enabled { e } else { e.opacity(0.5) }
    }
}

/// One command of a [`Menu`].
struct MenuItem<A> {
    label: String,
    checked: Option<bool>,
    enabled: bool,
    f: Action<A>,
}

// Not derived: the app needn't be `Clone` for its menus to be.
impl<A> Clone for MenuItem<A> {
    fn clone(&self) -> Self {
        Self {
            label: self.label.clone(),
            checked: self.checked,
            enabled: self.enabled,
            f: self.f.clone(),
        }
    }
}

impl<A> Clone for Menu<A> {
    fn clone(&self) -> Self {
        Self {
            sections: self.sections.clone(),
        }
    }
}

/// Commands in a popover, grouped into sections.
pub struct Menu<A> {
    sections: Vec<Vec<MenuItem<A>>>,
}

impl<A: App> Default for Menu<A> {
    fn default() -> Self {
        Self {
            sections: vec![Vec::new()],
        }
    }
}

impl<A: App> Menu<A> {
    /// An empty menu.
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether there is no command in it.
    pub fn is_empty(&self) -> bool {
        self.sections.iter().all(Vec::is_empty)
    }

    /// Adds a command.
    pub fn item(
        self,
        label: impl Into<String>,
        f: impl Fn(&mut A, &mut Event<'_>) + 'static,
    ) -> Self {
        self.push(MenuItem {
            label: label.into(),
            checked: None,
            enabled: true,
            f: Rc::new(f),
        })
    }

    /// Adds a command with a check mark.
    pub fn check_item(
        self,
        label: impl Into<String>,
        checked: bool,
        f: impl Fn(&mut A, &mut Event<'_>) + 'static,
    ) -> Self {
        let checked = Some(checked);
        self.push(MenuItem {
            label: label.into(),
            checked,
            enabled: true,
            f: Rc::new(f),
        })
    }

    fn push(mut self, item: MenuItem<A>) -> Self {
        self.sections
            .last_mut()
            .expect("a menu starts with a section")
            .push(item);
        self
    }

    /// Starts a new section, set apart by a line.
    pub fn section(mut self) -> Self {
        self.sections.push(Vec::new());
        self
    }

    fn build(self, b: &mut Build<'_, A>, key: &str, label: &str) {
        let list = self.items(b, key, label);
        popover(b, key, list);
    }

    /// Opens under the element keyed `key`, with its start there as a context menu has, and gives
    /// the focus back to `from` when it closes.
    pub(crate) fn build_at(self, b: &mut Build<'_, A>, key: &str, from: &str) {
        let list = self.items(b, key, "Context menu");
        popover_from(b, key, from, Align::Start, 0.0, list);
    }

    fn items(self, b: &mut Build<'_, A>, key: &str, label: &str) -> El {
        let s = b.style;
        let mut list = col().min_w(160.0).px(6.0).py(6.0);
        let mut first = true;
        for section in self.sections.into_iter().filter(|s| !s.is_empty()) {
            if !first {
                list = list.child(el().h(1.0).my(6.0).fill(s.border()));
            }
            for item in section {
                let name = text(item.label.clone())
                    .font(s.body())
                    .color(s.fg)
                    .a11y_hidden();
                let mut e = row().items_center().gap(12.0).min_h(32.0).px(12.0);
                e = e
                    .key(format!("{key}-{}", item.label))
                    .radius(MENU_RADIUS)
                    .child(name.grow(1.0));
                if let Some(checked) = item.checked {
                    let color = if checked { s.fg } else { Color::TRANSPARENT };
                    e = e
                        .checked(checked)
                        .child(symbolic("object-select-symbolic", 16.0, color));
                }
                let role = if item.checked.is_some() {
                    "menuitemcheckbox"
                } else {
                    "menuitem"
                };
                e = e.role(role).label(item.label).disabled(!item.enabled);
                e = if item.enabled {
                    let f = item.f;
                    e.hover(s.tint(0.07))
                        .press(s.tint(0.16))
                        .focusable(true)
                        .on_press(b.press(move |app, ev| {
                            ev.ui.popup = None;
                            f(app, ev);
                        }))
                } else {
                    e.opacity(0.5)
                };
                if first {
                    e = e.autofocus();
                    first = false;
                }
                list = list.child(e);
            }
        }
        list.role("menu").label(label.to_owned()).focus_group()
    }
}

/// Shows `content` in a popover under the element keyed `key`, until something else is pressed.
fn popover<A: App>(b: &mut Build<'_, A>, key: &str, content: El) {
    popover_from(b, key, key, Align::Center, 6.0, content);
}

fn popover_from<A: App>(
    b: &mut Build<'_, A>,
    key: &str,
    from: &str,
    align: Align,
    gap: f32,
    content: El,
) {
    let close = |shell: &mut Shell<A>, _: &mut rune::Tx| shell.ui.popup = None;
    let scrim = el()
        .key(format!("{key}-scrim"))
        .absolute(0.0, 0.0)
        .w_full()
        .h_full();
    b.overlays.push(scrim.on_press(close).a11y_hidden());
    let surface = b
        .style
        .popover(col().key(format!("{key}-popover")).child(content));
    let surface = surface.focus_return(from.to_owned()).on_escape(close);
    b.overlays
        .push(surface.anchored(key.to_owned(), Side::Bottom, align, gap));
}

/// A button that opens a [`Menu`], or any widget in a popover.
pub struct MenuButton<A> {
    key: String,
    label: String,
    icon: Option<String>,
    flat: bool,
    menu: Option<Menu<A>>,
    popover: Option<Box<dyn Widget<A>>>,
}

impl<A: App> MenuButton<A> {
    /// Draws a background, as buttons outside header bars have.
    pub fn raised(mut self) -> Self {
        self.flat = false;
        self
    }

    /// A button reading `label`, with an arrow. `key` must be unique in the window.
    pub fn new(key: impl Into<String>, label: impl Into<String>, menu: Menu<A>) -> Self {
        let (key, label) = (key.into(), label.into());
        Self {
            key,
            label,
            icon: None,
            flat: false,
            menu: Some(menu),
            popover: None,
        }
    }

    /// A flat icon button, such as a window's main menu. `label` is its tooltip.
    pub fn icon(
        key: impl Into<String>,
        icon: impl Into<String>,
        label: impl Into<String>,
        menu: Menu<A>,
    ) -> Self {
        Self {
            icon: Some(icon.into()),
            flat: true,
            ..Self::new(key, label, menu)
        }
    }

    /// Opens `content` instead of a menu.
    pub fn popover(mut self, content: impl Widget<A> + 'static) -> Self {
        self.popover = Some(Box::new(content));
        self.menu = None;
        self
    }
}

impl<A: App> Widget<A> for MenuButton<A> {
    fn build(self: Box<Self>, b: &mut Build<'_, A>) -> El {
        let s = b.style;
        let open = b.ui.popup.as_deref() == Some(&self.key);
        let e = row()
            .key(self.key.clone())
            .center()
            .gap(6.0)
            .min_h(34.0)
            .min_w(34.0);
        let style = if self.flat {
            ButtonStyle::Flat
        } else {
            ButtonStyle::Regular
        };
        let (mut e, fg) = style.paint(e.radius(BUTTON_RADIUS), &s);
        if open {
            e = e.fill(s.tint(if self.flat { 0.16 } else { 0.3 }));
        }
        e = match &self.icon {
            Some(icon) => e.help(self.label.clone()).child(symbolic(icon, 16.0, fg)),
            None => {
                let label = text(self.label.clone())
                    .font(s.heading())
                    .color(fg)
                    .a11y_hidden();
                e.pl(17.0)
                    .pr(12.0)
                    .child(label)
                    .child(symbolic("pan-down-symbolic", 16.0, fg))
            }
        };
        if open {
            match (self.menu, self.popover) {
                (Some(menu), _) => menu.build(b, &self.key, &self.label),
                (None, Some(content)) => {
                    let content = content.build(b);
                    popover(b, &self.key, col().px(9.0).py(9.0).child(content));
                }
                (None, None) => {}
            }
        }
        let key = self.key;
        e.role("button")
            .label(self.label)
            .expanded(open)
            .has_popup(HasPopup::Menu)
            .focusable(true)
            .on_press(b.press(move |_, ev| {
                ev.ui.popup = (ev.ui.popup.as_deref() != Some(&key)).then(|| key.clone());
            }))
    }
}

/// A button with a menu of related commands beside it (`AdwSplitButton`).
pub struct SplitButton<A> {
    button: Button<A>,
    menu: MenuButton<A>,
}

impl<A: App> SplitButton<A> {
    /// Joins `button` and `menu`.
    pub fn new(button: Button<A>, menu_key: impl Into<String>, menu: Menu<A>) -> Self {
        let menu = MenuButton::icon(menu_key, "pan-down-symbolic", "More Options", menu);
        Self {
            button,
            menu: menu.raised(),
        }
    }
}

impl<A: App> Widget<A> for SplitButton<A> {
    fn build(self: Box<Self>, b: &mut Build<'_, A>) -> El {
        let button = self.button.build(b);
        let menu = Box::new(self.menu).build(b);
        split(&b.style, button, menu, false)
    }
}

/// Joins a button and the menu button beside it.
pub(crate) fn split(s: &Style, button: El, menu: El, flat: bool) -> El {
    let r = BUTTON_RADIUS;
    let button = button.min_w(33.0).px(9.0).corners([r, 0.0, 0.0, r]);
    let menu = menu.min_w(23.0).corners([0.0, r, r, 0.0]);
    let line = el().w(1.0).self_stretch();
    let line = if flat {
        line.my(6.0).fill(s.tint(0.3))
    } else {
        line.fill(s.tint(0.2))
    };
    row().child(button).child(line).child(menu)
}

/// One view of a [`ViewSwitcher`], or one tab of a [`TabBar`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct View {
    /// What handlers get.
    pub id: String,
    /// What people read.
    pub title: String,
    /// A symbolic icon.
    pub icon: Option<String>,
}

impl View {
    /// A view called `title`.
    pub fn new(id: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            icon: None,
        }
    }

    /// Sets the icon.
    pub fn icon(mut self, icon: impl Into<String>) -> Self {
        self.icon = Some(icon.into());
        self
    }
}

/// Switches between the few main views of an app (`AdwViewSwitcher`). Put it in a header bar,
/// or, [`narrow`](Self::narrow), at the bottom of a small window.
pub struct ViewSwitcher<A> {
    views: Vec<View>,
    active: String,
    narrow: bool,
    on_select: Callback<A, String>,
}

impl<A: App> ViewSwitcher<A> {
    /// A switcher showing the view with the id `active`.
    pub fn new(views: impl IntoIterator<Item = View>, active: impl Into<String>) -> Self {
        Self {
            views: views.into_iter().collect(),
            active: active.into(),
            narrow: false,
            on_select: Rc::new(|_, _, _| {}),
        }
    }

    /// Puts the icons above the titles, filling the width (`AdwViewSwitcherBar`).
    pub fn narrow(mut self) -> Self {
        self.narrow = true;
        self
    }

    /// Runs `f` with the id of the view picked.
    pub fn on_select(mut self, f: impl Fn(&mut A, String, &mut Event<'_>) + 'static) -> Self {
        self.on_select = Rc::new(f);
        self
    }
}

impl<A: App> Widget<A> for ViewSwitcher<A> {
    fn build(self: Box<Self>, b: &mut Build<'_, A>) -> El {
        let s = b.style;
        let mut e = row().gap(3.0).role("tablist").focus_group();
        // Every tab is as wide as the widest, by holding the titles of all of them.
        let titles: Vec<_> = self.views.iter().map(|v| v.title.clone()).collect();
        for v in self.views {
            let selected = v.id == self.active;
            let (fill, hover, press) = if selected {
                (0.1, 0.13, 0.19)
            } else {
                (0.0, 0.07, 0.16)
            };
            let mut tab = if self.narrow {
                col().gap(2.0).py(4.0)
            } else {
                row().gap(6.0)
            };
            tab = tab
                .key(format!("view-{}", v.id))
                .center()
                .min_h(34.0)
                .px(12.0);
            tab = tab.radius(BUTTON_RADIUS).fill(s.tint(fill));
            tab = tab.hover(s.tint(hover)).press(s.tint(press));
            if let Some(icon) = &v.icon {
                tab = tab.child(symbolic(icon, 16.0, s.fg));
            }
            let font = if self.narrow {
                s.label(LabelStyle::CaptionHeading)
            } else {
                s.heading()
            };
            let title = text(v.title.clone())
                .font(font)
                .color(s.fg)
                .truncate()
                .a11y_hidden();
            tab = tab.child(title);
            if self.narrow {
                tab = tab.grow(1.0).shrink().min_w(0.0);
            } else {
                let room = titles.iter().map(|t| {
                    let icon = v.icon.as_ref().map(|_| el().w(16.0));
                    let title = text(t.clone()).font(s.heading()).a11y_hidden();
                    row()
                        .h(0.0)
                        .gap(6.0)
                        .opacity(0.0)
                        .children(icon)
                        .child(title)
                });
                tab = tab.px(0.0).min_h(0.0).h(34.0);
                tab = col()
                    .key(format!("view-{}", v.id))
                    .center()
                    .h(34.0)
                    .px(12.0)
                    .radius(BUTTON_RADIUS)
                    .fill(s.tint(fill))
                    .hover(s.tint(hover))
                    .press(s.tint(press))
                    .child(tab.key(format!("view-{}-title", v.id)).fill(s.tint(0.0)))
                    .children(room);
            }
            let (id, f) = (v.id, self.on_select.clone());
            let tab = tab
                .role("tab")
                .label(v.title)
                .a11y_selected(selected)
                .focusable(true);
            e = e.child(tab.on_press(b.press(move |app, ev| f(app, id.clone(), ev))));
        }
        if self.narrow {
            e.w_full().px(6.0).py(6.0)
        } else {
            e
        }
    }
}

/// Tabs for documents, which can be closed (`AdwTabBar`).
pub struct TabBar<A> {
    tabs: Vec<View>,
    active: String,
    on_select: Callback<A, String>,
    on_close: Callback<A, String>,
}

impl<A: App> TabBar<A> {
    /// A tab bar with the tab `active` selected.
    pub fn new(tabs: impl IntoIterator<Item = View>, active: impl Into<String>) -> Self {
        Self {
            tabs: tabs.into_iter().collect(),
            active: active.into(),
            on_select: Rc::new(|_, _, _| {}),
            on_close: Rc::new(|_, _, _| {}),
        }
    }

    /// Runs `f` with the id of the tab picked.
    pub fn on_select(mut self, f: impl Fn(&mut A, String, &mut Event<'_>) + 'static) -> Self {
        self.on_select = Rc::new(f);
        self
    }

    /// Runs `f` with the id of the tab whose close button was pressed.
    pub fn on_close(mut self, f: impl Fn(&mut A, String, &mut Event<'_>) + 'static) -> Self {
        self.on_close = Rc::new(f);
        self
    }
}

impl<A: App> Widget<A> for TabBar<A> {
    fn build(self: Box<Self>, b: &mut Build<'_, A>) -> El {
        let s = b.style;
        let mut e = row()
            .w_full()
            .gap(3.0)
            .px(6.0)
            .py(6.0)
            .role("tablist")
            .focus_group();
        for t in self.tabs {
            let selected = t.id == self.active;
            let (fill, hover, press) = if selected {
                (0.1, 0.13, 0.19)
            } else {
                (0.0, 0.07, 0.16)
            };
            let label = format!("Close {}", t.title);
            let (id, close) = (t.id.clone(), self.on_close.clone());
            let x = row()
                .key(format!("tab-close-{}", t.id))
                .size(24.0, 24.0)
                .radius(12.0)
                .center();
            let x = x
                .hover(s.tint(0.1))
                .press(s.tint(0.2))
                .role("button")
                .label(label);
            let x = x
                .child(symbolic("window-close-symbolic", 16.0, s.fg))
                .focusable(true);
            let x = x.on_press(b.press(move |app, ev| close(app, id.clone(), ev)));
            let mut title = row().grow(1.0).shrink().min_w(0.0).center().gap(6.0);
            if let Some(icon) = &t.icon {
                title = title.child(symbolic(icon, 16.0, s.fg));
            }
            title = title.child(
                text(t.title.clone())
                    .font(s.body())
                    .truncate()
                    .a11y_hidden(),
            );
            let tab = row()
                .key(format!("tab-{}", t.id))
                .grow(1.0)
                .shrink()
                .w(0.0)
                .min_h(34.0);
            let tab = tab
                .items_center()
                .pl(34.0)
                .pr(5.0)
                .gap(5.0)
                .radius(BUTTON_RADIUS);
            let tab = tab
                .fill(s.tint(fill))
                .hover(s.tint(hover))
                .press(s.tint(press));
            let (id, f) = (t.id, self.on_select.clone());
            let tab = tab
                .role("tab")
                .label(t.title)
                .a11y_selected(selected)
                .focusable(true);
            let tab = tab.on_press(b.press(move |app, ev| f(app, id.clone(), ev)));
            e = e.child(tab.child(title).child(x));
        }
        e
    }
}

/// One of several pages, with dots to change it (`AdwCarousel`).
pub struct Carousel<A> {
    pages: Vec<Box<dyn Widget<A>>>,
    position: usize,
    dots: bool,
    on_change: Callback<A, usize>,
}

impl<A: App> Carousel<A> {
    /// A carousel showing the page at `position`.
    pub fn new(position: usize) -> Self {
        Self {
            pages: Vec::new(),
            position,
            dots: true,
            on_change: Rc::new(|_, _, _| {}),
        }
    }

    /// Adds a page.
    pub fn page(mut self, page: impl Widget<A> + 'static) -> Self {
        self.pages.push(Box::new(page));
        self
    }

    /// Whether the dots that pick a page show, as they do unless told otherwise.
    pub fn dots(mut self, dots: bool) -> Self {
        self.dots = dots;
        self
    }

    /// Runs `f` with the position picked.
    pub fn on_change(mut self, f: impl Fn(&mut A, usize, &mut Event<'_>) + 'static) -> Self {
        self.on_change = Rc::new(f);
        self
    }
}

impl<A: App> Widget<A> for Carousel<A> {
    fn build(mut self: Box<Self>, b: &mut Build<'_, A>) -> El {
        let s = b.style;
        let count = self.pages.len();
        let mut e = col().w_full().grow(1.0).shrink().min_h(0.0).gap(12.0);
        if count == 0 {
            return e;
        }
        let at = self.position.min(count - 1);
        let page = self.pages.swap_remove(at).build(b);
        e = e.child(col().w_full().grow(1.0).shrink().min_h(0.0).child(page));
        if !self.dots {
            return e;
        }
        let mut dots = row()
            .justify_center()
            .items_center()
            .role("tablist")
            .focus_group();
        for i in 0..count {
            let f = self.on_change.clone();
            let dot = el()
                .size(8.0, 8.0)
                .radius(4.0)
                .fill(s.tint(if i == at { 0.9 } else { 0.3 }));
            let e = row()
                .key(format!("carousel-{i}"))
                .size(24.0, 24.0)
                .radius(12.0)
                .center();
            let e = e
                .role("tab")
                .label(format!("Page {}", i + 1))
                .a11y_selected(i == at);
            let e = e
                .focusable(true)
                .on_press(b.press(move |app, ev| f(app, i, ev)));
            dots = dots.child(e.child(dot));
        }
        e.child(dots)
    }
}

/// Keys to press, drawn as key caps (`AdwShortcutLabel`).
pub struct ShortcutLabel {
    accelerator: String,
}

impl ShortcutLabel {
    /// Shows a GTK accelerator such as `<Control><Shift>q`; several are separated by spaces.
    pub fn new(accelerator: impl Into<String>) -> Self {
        Self {
            accelerator: accelerator.into(),
        }
    }

    fn keys(accelerator: &str) -> Vec<String> {
        let mut keys = Vec::new();
        let mut rest = accelerator;
        while let Some((modifier, after)) = rest.strip_prefix('<').and_then(|r| r.split_once('>')) {
            keys.push(match modifier.to_ascii_lowercase().as_str() {
                "control" | "ctrl" | "ctl" | "primary" => "Ctrl".to_owned(),
                "super" | "mod4" | "meta" => "Super".to_owned(),
                "alt" | "mod1" => "Alt".to_owned(),
                "shift" | "shft" => "Shift".to_owned(),
                _ => modifier.to_owned(),
            });
            rest = after;
        }
        let key = match rest {
            "Left" => "←",
            "Right" => "→",
            "Up" => "↑",
            "Down" => "↓",
            "Page_Up" | "Prior" => "Page Up",
            "Page_Down" | "Next" => "Page Down",
            "Return" => "Enter",
            "Escape" => "Esc",
            "space" => "Space",
            "comma" => ",",
            "period" => ".",
            "slash" => "/",
            "question" => "?",
            "plus" => "+",
            "minus" => "−",
            "grave" => "`",
            "equal" => "=",
            "semicolon" => ";",
            "apostrophe" => "'",
            "backslash" => "\\",
            "bracketleft" => "[",
            "bracketright" => "]",
            "less" => "<",
            "greater" => ">",
            "numbersign" => "#",
            "asterisk" => "*",
            "BackSpace" => "Backspace",
            "Print" => "Print Screen",
            "Above_Tab" => "Key Above Tab",
            other => other,
        };
        let single = key.chars().count() == 1;
        let key = if single {
            key.to_uppercase()
        } else {
            key.replace('_', " ")
        };
        keys.extend(Some(key).filter(|k| !k.is_empty()));
        keys
    }

    /// The keys in words: `Ctrl+Shift+Q`.
    pub fn text(accelerator: &str) -> String {
        let all = accelerator
            .split_whitespace()
            .map(|a| Self::keys(a).join("+"));
        all.collect::<Vec<_>>().join(" or ")
    }

    pub(crate) fn draw(&self, s: &Style) -> El {
        let mut e = row()
            .items_center()
            .gap(6.0)
            .role("img")
            .label(Self::text(&self.accelerator));
        for (i, accelerator) in self.accelerator.split_whitespace().enumerate() {
            if i > 0 {
                e = e.child(text("/").font(s.body()).color(s.dimmed()).a11y_hidden());
            }
            for (j, key) in Self::keys(accelerator).into_iter().enumerate() {
                if j > 0 {
                    e = e.child(text("+").font(s.body()).color(s.dimmed()).a11y_hidden());
                }
                let cap = row()
                    .center()
                    .min_w(32.0)
                    .px(6.0)
                    .py(6.0)
                    .radius(6.0)
                    .fill(s.tint(0.1));
                let edge = rune::Shadow {
                    inset: true,
                    ..shadow(-2.0, 0.0, 0.0, s.card_shade)
                };
                e = e.child(
                    cap.box_shadow(edge)
                        .child(text(key).font(s.body()).a11y_hidden()),
                );
            }
        }
        e
    }
}

impl<A: App> Widget<A> for ShortcutLabel {
    fn build(self: Box<Self>, b: &mut Build<'_, A>) -> El {
        self.draw(&b.style)
    }
}

/// A whole number to step up and down, with the buttons above and below it
/// (a vertical `GtkSpinButton`). Goes around at the ends.
pub struct SpinButton<A> {
    key: String,
    label: String,
    value: u32,
    range: (u32, u32),
    enabled: bool,
    on_change: Callback<A, u32>,
}

impl<A: App> SpinButton<A> {
    /// A number with an accessible `label`. `key` must be unique in the window.
    pub fn new(
        key: impl Into<String>,
        label: impl Into<String>,
        value: u32,
        range: (u32, u32),
    ) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            value,
            range,
            enabled: true,
            on_change: Rc::new(|_, _, _| {}),
        }
    }

    /// Whether it can be changed.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Runs `f` with every new number.
    pub fn on_change(mut self, f: impl Fn(&mut A, u32, &mut Event<'_>) + 'static) -> Self {
        self.on_change = Rc::new(f);
        self
    }
}

impl<A: App> Widget<A> for SpinButton<A> {
    fn build(self: Box<Self>, b: &mut Build<'_, A>) -> El {
        let s = b.style;
        // What it is in dims it already when that is off.
        let live = self.enabled && b.enabled;
        let (value, (low, high)) = (self.value, self.range);
        let digits = high.to_string().len();
        let set = {
            let (key, f) = (self.key.clone(), self.on_change);
            Rc::new(move |app: &mut A, to: i64, ev: &mut Event<'_>| {
                ev.ui.edits.remove(&key);
                let count = i64::from(high - low) + 1;
                let to = low + (to - i64::from(low)).rem_euclid(count) as u32;
                if to != value {
                    f(app, to, ev);
                }
            })
        };
        let step = |icon: &str, what: &str, by: i64| {
            let e = row()
                .key(format!("{}-{}", self.key, what.to_lowercase()))
                .w_full()
                .h(34.0)
                .center()
                .role("button")
                .label(format!("{what} {}", self.label))
                .child(symbolic(icon, 16.0, s.fg));
            if !live {
                return e.disabled(true);
            }
            let set = set.clone();
            e.hover(s.tint(0.07))
                .press(s.tint(0.16))
                .on_press(b.press(move |app, ev| set(app, i64::from(value) + by, ev)))
        };
        let shown = format!("{value:0digits$}");
        let field = if live {
            let (typed, stepped) = (set.clone(), set.clone());
            entry(
                b,
                &self.key,
                &shown,
                None,
                move |app, text, ev| {
                    if let Ok(to) = text.trim().parse::<u32>() {
                        typed(app, i64::from(to.clamp(low, high)), ev);
                    }
                },
                None,
                None,
            )
            .label(self.label.clone())
            .on_step(move |shell: &mut Shell<A>, by: i32, tx| {
                shell.event(tx, |app, ev| {
                    stepped(app, i64::from(value) + i64::from(by), ev)
                });
            })
        } else {
            text(shown).font(s.numeric())
        };
        let line = || el().w_full().h(1.0).fill(s.tint(0.02));
        let field = row()
            .w_full()
            .h(30.0)
            .center()
            .child(field.w_full().align(Align::Center));
        let e = col()
            .w(s.sp(40.0))
            .radius(BUTTON_RADIUS)
            .clip_rounded(BUTTON_RADIUS)
            .fill(s.tint(0.1));
        e.child(step("value-increase-symbolic", "Increase", 1))
            .child(line())
            .child(field)
            .child(line())
            .child(step("value-decrease-symbolic", "Decrease", -1))
            .opacity(if self.enabled { 1.0 } else { 0.5 })
    }
}

/// Dimmed text of several lines, in which some words can be links.
pub struct Paragraph<A> {
    text: String,
    links: Vec<(std::ops::Range<usize>, Action<A>)>,
    centered: bool,
}

impl<A: App> Paragraph<A> {
    /// Text without links.
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            links: Vec::new(),
            centered: false,
        }
    }

    /// Makes the last of these words in the text a link, which runs `f`.
    pub fn link(mut self, words: &str, f: impl Fn(&mut A, &mut Event<'_>) + 'static) -> Self {
        if let Some(at) = self.text.rfind(words) {
            self.links.push((at..at + words.len(), Rc::new(f)));
        }
        self
    }

    /// Centers the lines.
    pub fn centered(mut self) -> Self {
        self.centered = true;
        self
    }
}

impl<A: App> Widget<A> for Paragraph<A> {
    fn build(self: Box<Self>, b: &mut Build<'_, A>) -> El {
        let s = b.style;
        let color = s.accent.alpha(s.dimmed().a);
        let spans: Vec<_> = self
            .links
            .iter()
            .map(|(r, _)| rune::Span::new(r.start, r.end).color(color))
            .collect();
        let mut e = text(self.text);
        for (i, (range, _)) in self.links.iter().enumerate() {
            let under = rune::TextDecoration::underline(range.start..range.end).color(color);
            e = e
                .link(rune::Link::new(range.clone(), i.to_string()))
                .text_decoration(under);
        }
        let e = e
            .spans(spans)
            .font(s.paragraph())
            .color(s.dimmed())
            .w_full()
            .wrap();
        let e = if self.centered {
            e.align(Align::Center)
        } else {
            e
        };
        let (enabled, actions) = (b.enabled, self.links);
        if actions.is_empty() {
            return e;
        }
        e.on_link(move |shell: &mut Shell<A>, id: &str, tx| {
            let found = id.parse().ok().and_then(|i: usize| actions.get(i));
            if let Some((_, f)) = found.filter(|_| enabled) {
                shell.event(tx, |app, ev| f(app, ev));
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accelerators() {
        assert_eq!(ShortcutLabel::text("<Control><Shift>q"), "Ctrl+Shift+Q");
        assert_eq!(
            ShortcutLabel::text("<Super>Left <Super>Page_Up"),
            "Super+← or Super+Page Up"
        );
        assert_eq!(ShortcutLabel::text(""), "");
    }

    #[test]
    fn avatars() {
        assert_eq!(Avatar::initials("ada king lovelace"), "AL");
        assert_eq!(Avatar::initials("tuna"), "T");
        assert_eq!(Avatar::initials(" "), "");
        // g_str_hash("a") is 5381 * 33 + 97 = 177670, and 177670 % 14 is 10.
        assert_eq!(Avatar::color("a"), AVATARS[10]);
    }
}
