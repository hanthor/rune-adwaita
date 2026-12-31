//! What a lock screen has besides its clock and its question: buttons and menus of its own, since
//! nothing may open over it, notifications, and the motion of its two pages under a finger.

use super::*;

/// How far the pages of a lock screen go, and how small they get: see [`curtain_at`].
const AWAY: f32 = 200.0;
const SMALL: f32 = 0.3;
/// The buttons in the corners.
pub const LOCK_BUTTON: f32 = 48.0;

/// How the page at the front of a lock screen is `there`, from 1 to 0, where a finger has it. It
/// leaves upwards when it goes `up`, and comes back from there. `motion` is how it gets there.
pub fn curtain_at(e: El, there: f32, up: bool, motion: Curve) -> El {
    let gone = 1.0 - there.clamp(0.0, 1.0);
    let way = if up { -AWAY } else { AWAY };
    let e = e.opacity(1.0 - gone).opacity_motion(motion);
    match motion::moves() {
        true => e
            .offset(0.0, way * gone)
            .offset_motion(motion)
            .scale(1.0 - (1.0 - SMALL) * gone)
            .scale_motion(motion),
        false => e,
    }
}

/// How a page settles in `seconds` once the finger is off it.
pub fn curtain_settles(seconds: f32) -> Curve {
    tween(seconds, EASE_OUT_CUBIC)
}

/// A round button in a corner, which is `on` while its menu is open.
pub fn lock_button(key: &str, label: &str, icon: &str, on: bool) -> El {
    outlined(corner(key, label, on))
        .w(LOCK_BUTTON)
        .child(symbolic(icon, 16.0, FG))
}

/// The same with words, called `label` by screen readers.
pub fn lock_button_text(key: &str, label: &str, text: &str) -> El {
    outlined(corner(key, label, false))
        .px(16.0)
        .child(line(text, body()).a11y_hidden())
}

fn corner(key: &str, label: &str, on: bool) -> El {
    pressable(row(), key, label)
        .h(LOCK_BUTTON)
        .items_center()
        .justify_center()
        .radius(LOCK_BUTTON / 2.0)
        .fill(tint(if on { 0.2 } else { 0.1 }))
        .hover_fill(tint(if on { 0.2 } else { 0.15 }))
}

/// A button of a lock screen's top bar.
pub fn lock_panel_button(key: &str, label: &str, on: bool) -> El {
    pressable(row(), key, label)
        .h(24.0)
        .px(8.0)
        .gap(6.0)
        .items_center()
        .radius(12.0)
        .fill(tint(if on { 0.2 } else { 0.0 }))
        .hover_fill(tint(0.15))
}

/// A menu that a lock screen draws itself.
pub fn lock_menu(key: &str, label: &str) -> El {
    outlined(col())
        .key(key.to_owned())
        .role("menu")
        .label(label.to_owned())
        .padding(12.0)
        .radius(18.0)
        .fill(Color::srgb(pick(0x36363a, 0x000000)))
        .hit()
}

/// What a [`lock_menu`] is about.
pub fn lock_menu_title(content: &str) -> El {
    line(content, bold()).px(12.0).py(6.0)
}

/// A row of a [`lock_menu`]: one of several when it says whether it is `on`, or an action.
pub fn lock_menu_row(key: &str, label: &str, on: Option<bool>, enabled: bool) -> El {
    let row = pressable(row(), key, label)
        .w_full()
        .h(room(36.0, body().line_height, 14.0))
        .px(12.0)
        .items_center()
        .radius(9.0)
        .disabled(!enabled)
        .hover_fill(tint(0.1))
        .focus_fill(tint(0.1));
    let row = match on {
        Some(on) => row
            .role("menuitemradio")
            .checked(on)
            .fill(tint(if on { 0.15 } else { 0.0 })),
        None => row.role("menuitem"),
    };
    let color = tint(if enabled { 1.0 } else { 0.5 });
    row.child(line(label, body()).color(color).a11y_hidden())
}

/// One of the things a lock screen lets the user choose in place of typing.
pub fn lock_choice(key: &str, title: &str, detail: Option<&str>, enabled: bool) -> El {
    let choice = pressable(col(), key, title)
        .w_full()
        .padding(12.0)
        .gap(2.0)
        .radius(12.0)
        .fill(tint(0.1))
        .hover_fill(tint(0.15))
        .focus_fill(tint(0.2))
        .disabled(!enabled)
        .child(line(title, body()).a11y_hidden());
    let choice = match detail {
        Some(detail) => choice
            .description(detail.to_owned())
            .child(line(detail, small(400.0)).color(secondary()).a11y_hidden()),
        None => choice,
    };
    outlined(choice)
}

/// A button in the place of a lock screen's field.
pub fn lock_action(key: &str, label: &str, enabled: bool) -> El {
    let action = pressable(row(), key, label)
        .h(room(38.0, body().line_height, 18.0))
        .px(24.0)
        .items_center()
        .justify_center()
        .radius(12.0)
        .fill(tint(0.1))
        .hover_fill(tint(0.15))
        .focus_ring(2.0, -2.0, tint(0.2))
        .disabled(!enabled)
        .child(
            line(label, body())
                .color(tint(if enabled { 1.0 } else { 0.5 }))
                .a11y_hidden(),
        );
    outlined(action)
}

/// How wide the notifications on a lock screen are, as measured in GNOME 51.
pub fn lock_notices_width() -> f32 {
    433.0
}

/// How high a [`lock_notice`] with so many lines is.
pub fn lock_notice_height(lines: usize) -> f32 {
    24.0 + (lines as f32 * body().line_height).max(32.0)
}

/// What an app has to say on a lock screen: its name, and either how many notifications there are
/// or their lines, each a title and the rest.
pub fn lock_notice(
    app: &str,
    icon: El,
    count: usize,
    lines: Option<&[(String, String)]>,
    critical: bool,
) -> El {
    let detail = |(title, rest): &(String, String)| {
        let words = match rest.is_empty() {
            true => title.clone(),
            false => format!("{title} {rest}"),
        };
        let heavy = Span::new(0, title.len()).weight(700.0);
        message_text(words, vec![heavy], 1).w_full()
    };
    let words = col()
        .grow(1.0)
        .min_w(0.0)
        .child(line(app, bold()))
        .children(lines.unwrap_or_default().iter().map(detail));
    let pill = (lines.is_none() && count > 1).then(|| {
        row()
            .px(12.0)
            .radius(12.0)
            .fill(tint(0.1))
            .child(line(count.to_string(), bold()))
    });
    let card = row()
        .role("group")
        .w_full()
        .h(lock_notice_height(1 + lines.map_or(0, <[_]>::len)))
        .px(16.0)
        .gap(12.0)
        .items_center()
        .radius(16.0)
        .fill(tint(if critical { 0.2 } else { 0.1 }))
        .child(icon)
        .child(words)
        .children(pill);
    outlined(card)
}

/// How high a [`lock_player`] is.
pub fn lock_player_height() -> f32 {
    24.0 + (2.0 * body().line_height).max(48.0)
}

/// What a media player plays, with its `controls`.
pub fn lock_player(title: &str, artists: &str, cover: El, controls: El) -> El {
    let words = col()
        .grow(1.0)
        .min_w(0.0)
        .child(line(title, bold()))
        .child(line(artists, body()));
    let card = row()
        .role("group")
        .label(title.to_owned())
        .description(artists.to_owned())
        .w_full()
        .h(lock_player_height())
        .px(16.0)
        .gap(12.0)
        .items_center()
        .radius(16.0)
        .fill(tint(0.1))
        .child(cover)
        .child(words)
        .child(controls);
    outlined(card)
}

/// Somebody's picture, as round as an [`avatar`].
pub fn avatar_of(picture: Option<&Pixels>, size: f32) -> El {
    match picture {
        Some(picture) => col()
            .size(size, size)
            .radius(size / 2.0)
            .clip_rounded(size / 2.0)
            .child(app_icon(Some(picture), size)),
        None => avatar(size),
    }
}

/// Says that something about the keyboard may be in the way of a password.
pub fn lock_warning(content: &str) -> El {
    line(content, small(400.0)).color(Color::srgb(pick(0xcd9309, 0xffc845)))
}

#[cfg(test)]
mod tests {
    use rune::{Cx, Env, Runtime};

    use super::*;

    #[derive(Default)]
    struct Demo {
        there: f32,
        chosen: usize,
    }

    fn view(d: &Demo, _: &mut Cx<Demo>) -> El {
        let page = curtain_at(
            col().key("page").size(400.0, 40.0),
            d.there,
            true,
            Curve::Instant,
        );
        let row = |i: usize, on, enabled| {
            lock_menu_row(&format!("row-{i}"), &format!("Row {i}"), on, enabled)
                .on_press(move |d: &mut Demo| d.chosen = i)
        };
        let menu = lock_menu("menu", "Options")
            .child(lock_menu_title("Options"))
            .child(row(1, Some(true), true))
            .child(row(2, None, false))
            .child(row(3, None, true));
        let lines = [("Bob".to_owned(), "Dinner?".to_owned())];
        let notices = col()
            .w(lock_notices_width())
            .child(lock_notice("Mail", el(), 3, None, false).key("mail"))
            .child(lock_notice("Chat", el(), 1, Some(&lines), true).key("chat"))
            .child(lock_player("Song", "Band", el(), row_of()).key("song"));
        col()
            .size(800.0, 800.0)
            .child(page)
            .child(menu)
            .child(notices)
    }

    fn row_of() -> El {
        rune::row()
    }

    fn demo(there: f32) -> Runtime<Demo> {
        let demo = Demo { there, chosen: 0 };
        let mut rt = Runtime::new(demo, view, (800.0, 800.0), Env::new(true, 1.0));
        rt.frame(0.0);
        rt
    }

    #[test]
    fn a_menu_row_is_pressed_unless_it_is_disabled() {
        let mut rt = demo(1.0);
        rt.click("row-3");
        assert_eq!(rt.state.chosen, 3);
        let _ = rt.try_click("row-2");
        assert_eq!(rt.state.chosen, 3);
        rt.click("row-1");
        assert_eq!(rt.state.chosen, 1);
    }

    #[test]
    fn an_app_shows_its_count_or_its_lines_and_is_as_high_as_said() {
        let rt = demo(1.0);
        let read = rt.accessibility_json().to_string();
        for text in ["Mail", "3", "Chat", "Bob Dinner?", "Song", "Band"] {
            assert!(read.contains(text), "{text} is missing from {read}");
        }
        let height = |key: &str| {
            let all = rt.elements();
            let found = all.iter().find(|e| {
                let last = e.key.as_deref().and_then(|k| k.rsplit('/').next());
                last == Some(key)
            });
            found.map(|e| e.rect[3])
        };
        assert_eq!(height("mail"), Some(lock_notice_height(1)));
        assert_eq!(height("chat"), Some(lock_notice_height(2)));
        assert_eq!(height("song"), Some(lock_player_height()));
        assert!(lock_notice_height(2) > lock_notice_height(1));
    }
}
