use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;

use rune::edit::{Key, KeyEvent};
use rune::{Color, El, Span, row, text};

use crate::icon::icon;
use crate::style::{Style, blend, units};
use crate::{Action, App, Build, Event};

thread_local! {
    /// The letters of the buttons on screen, with what they do.
    static LETTERS: RefCell<Vec<(char, Rc<dyn Any>)>> = const { RefCell::new(Vec::new()) };
}

/// Forgets the letters of the view before.
pub(crate) fn forget_letters() {
    LETTERS.with_borrow_mut(Vec::clear);
}

/// Does what the button with the letter of `key` does, when Alt is down. Call it from
/// [`App::key`]. True when there is such a button.
pub fn mnemonic<A: App>(app: &mut A, key: &KeyEvent, ev: &mut Event<'_>) -> bool {
    let Key::Text(typed) = &key.key else {
        return false;
    };
    if !key.mods.alt || key.mods.ctrl {
        return false;
    }
    let typed = typed.chars().next().map(lower);
    let found = LETTERS.with_borrow(|letters| {
        let hit = letters.iter().rev().find(|(c, _)| Some(*c) == typed);
        hit.and_then(|(_, f)| f.downcast_ref::<Action<A>>().cloned())
    });
    found.inspect(|f| f(app, ev)).is_some()
}

fn lower(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

/// `label` without the `&` before its letter, and where the letter is. `&&` is an `&`.
pub(crate) fn letter(label: &str) -> (String, Option<usize>) {
    let (mut plain, mut at) = (String::new(), None);
    let mut chars = label.chars();
    while let Some(c) = chars.next() {
        if c != '&' {
            plain.push(c);
        } else if let Some(next) = chars.next() {
            if next != '&' && at.is_none() {
                at = Some(plain.len());
            }
            plain.push(next);
        }
    }
    (plain, at)
}

/// A push button with a label, an icon or both. An `&` in the label comes before the letter
/// that presses it together with Alt.
pub struct Button<A> {
    key: String,
    label: String,
    icon: Option<String>,
    icon_after: bool,
    only_icon: bool,
    flat: bool,
    text: Option<Color>,
    tint: Option<Color>,
    large: bool,
    enabled: bool,
    shortcut: Option<String>,
    on_press: Action<A>,
}

impl<A: App> Button<A> {
    /// A button reading `label`. `key` must be unique in the window.
    pub fn new(key: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            icon: None,
            icon_after: false,
            only_icon: false,
            flat: false,
            text: None,
            tint: None,
            large: false,
            enabled: true,
            shortcut: None,
            on_press: Rc::new(|_, _| {}),
        }
    }

    /// Puts an icon before the label.
    pub fn icon(mut self, name: impl Into<String>) -> Self {
        self.icon = Some(name.into()).filter(|n| !n.is_empty());
        self
    }

    /// Puts an icon after the label.
    pub fn icon_after(mut self, name: impl Into<String>) -> Self {
        self.icon_after = true;
        self.icon(name)
    }

    /// Shows the icon only. The label becomes the tooltip.
    pub fn only_icon(mut self) -> Self {
        self.only_icon = true;
        self
    }

    /// Without a frame until the pointer is on it.
    pub fn flat(mut self) -> Self {
        self.flat = true;
        self
    }

    /// Reads in `color`, such as [`Style::negative`] for what destroys.
    pub fn text_color(mut self, color: Color) -> Self {
        self.text = Some(color);
        self
    }

    /// Has some of `color` in its frame, as Breeze draws the default button of a window: such
    /// as [`Style::highlight`] for the usual way on.
    pub fn tint(mut self, color: Color) -> Self {
        self.tint = Some(color);
        self
    }

    /// Takes more room, for the choices of a page.
    pub fn large(mut self) -> Self {
        self.large = true;
        self
    }

    /// Whether it can be pressed.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Another shortcut that does the same, for people who hear the button.
    pub fn shortcut(mut self, keys: impl Into<String>) -> Self {
        self.shortcut = Some(keys.into());
        self
    }

    /// Runs `f` when pressed.
    pub fn on_press(mut self, f: impl Fn(&mut A, &mut Event<'_>) + 'static) -> Self {
        self.on_press = Rc::new(f);
        self
    }

    /// Draws the button.
    pub fn build(self, b: &Build<'_, A>) -> El {
        let s = Style::of(&b.look);
        let enabled = self.enabled && b.enabled;
        let fg = match (enabled, self.text) {
            (false, _) => blend(s.window, s.text, 0.4),
            (true, Some(color)) => color,
            (true, None) => s.text,
        };
        let (plain, at) = letter(&self.label);
        if let (true, Some(at)) = (enabled, at)
            && let Some(c) = plain[at..].chars().next()
        {
            let action: Rc<dyn Any> = Rc::new(self.on_press.clone());
            LETTERS.with_borrow_mut(|l| l.push((lower(c), action)));
        }

        let picture = self.icon.map(|name| icon(&name, units::ICON_SMALL, fg));
        let picture = picture.map(|e| if enabled { e } else { e.opacity(0.4) });
        let label = (!self.only_icon).then(|| {
            let e = text(plain.clone()).font(s.body()).color(fg).a11y_hidden();
            match at.filter(|_| enabled) {
                Some(at) => {
                    let end = at + plain[at..].chars().next().map_or(0, char::len_utf8);
                    e.spans(vec![Span::new(at, end).underline(fg)])
                }
                None => e,
            }
        });
        let has_both = picture.is_some() && label.is_some();
        let (first, second) = match self.icon_after {
            true => (label, picture),
            false => (picture, label),
        };
        let gap = if has_both { 2.0 } else { 0.0 };
        let mut e = row().key(self.key).center().gap(gap);
        for part in [first, second].into_iter().flatten() {
            e = e.child(part);
        }
        let e = if self.only_icon {
            e.size(26.0, 26.0)
        } else {
            let more = if self.large { 8.0 } else { 0.0 };
            // The icon is closer to its edge than the label.
            let (left, right) = match (has_both, self.icon_after) {
                (false, _) => (11.0, 11.0),
                (true, false) => (11.0, 14.5),
                (true, true) => (14.5, 11.0),
            };
            e.pl(left + more)
                .pr(right + more)
                .min_w(80.0)
                .min_h(26.0 + more)
        };
        let e = match self.tint.filter(|_| enabled) {
            Some(color) => e
                .radius(2.5)
                .focus_border(s.focus_border())
                .fill(blend(s.button, color, 0.33))
                .border(1.0, blend(color, s.text, 0.2))
                .hover(color.alpha(0.15))
                .press(color.alpha(0.3)),
            None => frame(e, &s, enabled, self.flat),
        };
        let e = e.role("button").label(plain).disabled(!enabled);
        let e = match self.shortcut {
            Some(keys) => e.shortcut_hint(keys),
            None => e,
        };
        let e = if self.only_icon {
            let (plain, _) = letter(&self.label);
            e.help(plain)
        } else {
            e
        };
        if !enabled {
            return e;
        }
        let on_press = self.on_press;
        e.focusable(true)
            .on_press(b.press(move |app, ev| on_press(app, ev)))
    }
}

/// The frame of a button around `e`.
pub(crate) fn frame(e: El, s: &Style, enabled: bool, flat: bool) -> El {
    let e = e.radius(2.5).focus_border(s.focus_border());
    if flat {
        return e
            .border(1.0, Color::TRANSPARENT)
            .hover(s.highlight.alpha(0.15))
            .press(s.highlight.alpha(0.3));
    }
    let bottom = match (enabled, s.look.dark) {
        (true, false) => blend(s.button, Color::BLACK, 0.01),
        (true, true) => blend(s.button, Color::BLACK, 0.1),
        (false, _) => blend(s.window, s.text, 0.05),
    };
    let top = match s.look.dark {
        true => blend(s.button, Color::WHITE, 0.03),
        false if enabled => Color::WHITE,
        false => blend(s.window, Color::WHITE, 0.6),
    };
    let e = e
        .linear_gradient(std::f32::consts::PI, [(0.0, top), (1.0, bottom)])
        .border(1.0, s.control_border());
    match enabled {
        true => e.hover(s.highlight.alpha(0.08)).press(s.text.alpha(0.12)),
        false => e,
    }
}

#[cfg(test)]
mod tests {
    use super::letter;

    #[test]
    fn the_letter_is_found() {
        assert_eq!(letter("&Next"), ("Next".into(), Some(0)));
        assert_eq!(letter("Try A&gain"), ("Try Again".into(), Some(5)));
        assert_eq!(letter("Fish && chips"), ("Fish & chips".into(), None));
        assert_eq!(letter("Fran&çais"), ("Français".into(), Some(4)));
        assert_eq!(letter("odd&"), ("odd".into(), None));
    }
}
