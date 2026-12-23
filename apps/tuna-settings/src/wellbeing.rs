//! Screen time and breaks.

use adw::Build;
use adw::prelude::*;
use gio::glib;
use rune::{Align, El, col, el, row, text};

use crate::Tuna;
use crate::keys::{breaks, eyesight, movement, screen_time};
use crate::panels::{group, id, switch};

/// What the panel remembers between frames.
#[derive(Default)]
pub struct State {
    /// Seconds in front of the screen on each of the last seven days, today last.
    days: Option<[i64; 7]>,
}

/// Reads the history the shell keeps.
pub fn enter(t: &mut Tuna) {
    let read = || {
        let path = glib::user_data_dir().join("gnome-shell/session-active-history.json");
        let history = serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()?;
        let now = glib::DateTime::now_local().ok()?;
        Some(week(&history, now.to_unix(), &midnights(&now)?))
    };
    t.bus.background(read, |t, days, _| t.wellbeing.days = days);
}

/// When each of the last seven days began, and when today ends.
fn midnights(now: &glib::DateTime) -> Option<[i64; 8]> {
    let (y, m, d) = now.ymd();
    let today = glib::DateTime::from_local(y, m, d, 0, 0, 0.0).ok()?;
    let mut all = [0; 8];
    for (i, at) in all.iter_mut().enumerate() {
        *at = today.add_days(i as i32 - 6).ok()?.to_unix();
    }
    Some(all)
}

/// Adds up the times between becoming active and inactive.
fn week(history: &serde_json::Value, now: i64, midnights: &[i64; 8]) -> [i64; 7] {
    let mut days = [0; 7];
    let mut add = |from: i64, to: i64| {
        for (day, pair) in days.iter_mut().zip(midnights.windows(2)) {
            *day += (to.min(pair[1]) - from.max(pair[0])).max(0);
        }
    };
    let mut since = None;
    for change in history.as_array().into_iter().flatten() {
        let (Some(state), Some(at)) =
            (change["newState"].as_i64(), change["wallTimeSecs"].as_i64())
        else {
            continue;
        };
        if let Some(from) = since.take() {
            add(from, at);
        }
        since = (state == 1).then_some(at);
    }
    if let Some(from) = since {
        add(from, now);
    }
    days
}

fn span(seconds: i64) -> String {
    let minutes = seconds / 60;
    match (minutes / 60, minutes % 60) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m} min"),
    }
}

pub fn panel(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let s = &t.settings;
    let recorded = s.bool(screen_time::HISTORY);
    let mut time = group("Screen Time").row(
        switch(t, screen_time::HISTORY, "Record Screen Time")
            .subtitle("Kept on this computer only"),
    );
    if recorded {
        time = match t.wellbeing.days {
            Some(days) => time
                .row(ActionRow::new("time-today", "Today").value(span(days[6])))
                .row(
                    ActionRow::new("time-average", "Average of the Last 7 Days")
                        .value(span(days.iter().sum::<i64>() / 7)),
                )
                .widget(Chart(days)),
            None => time.description("There is nothing recorded yet."),
        };
    }
    let limited = s.bool(screen_time::LIMITED);
    let limit = screen_time::LIMIT;
    let hours = (1..=32).map(|half| Choice::new((half * 1800).to_string(), span(half * 1800)));
    let limits = group("Screen Limits")
        .row(
            switch(t, screen_time::LIMITED, "Screen Time Limit")
                .enabled(recorded && s.is_writable(screen_time::LIMITED)),
        )
        .row(
            ComboRow::new(id(limit), "Daily Limit", hours)
                .bind_number(s, limit)
                .visible(limited && s.has(limit)),
        )
        .row(
            switch(t, screen_time::GRAY, "Grayscale")
                .subtitle("Black and white screen for screen limits"),
        );
    let kind = |name: &'static str, title: &str, about: &str| {
        let on = s.strings(breaks::SELECTED).iter().any(|k| k == name);
        SwitchRow::new(format!("break-{name}"), title)
            .subtitle(about)
            .active(on)
            .visible(s.has(breaks::SELECTED))
            .enabled(s.is_writable(breaks::SELECTED))
            .on_toggle(move |t: &mut Tuna, on, ev| {
                let mut all = t.settings.strings(breaks::SELECTED);
                all.retain(|k| k != name);
                if on {
                    all.push(name.into());
                }
                t.set(ev, |s| s.set_strings(breaks::SELECTED, &all));
            })
    };
    let moving = s.strings(breaks::SELECTED).iter().any(|k| k == "movement");
    let any = !s.strings(breaks::SELECTED).is_empty();
    let minutes = |key: Key, title: &str, all: &[i64]| {
        let choices = all
            .iter()
            .map(|m| Choice::new((m * 60).to_string(), span(m * 60)));
        ComboRow::new(id(key), title, choices)
            .bind_number(s, key)
            .visible(moving && s.has(key))
    };
    let sounds = s.bool(eyesight::SOUND) || s.bool(movement::SOUND);
    let reminders = group("Break Reminders")
        .row(kind(
            "eyesight",
            "Eyesight Reminders",
            "Reminders to look away from the screen",
        ))
        .row(kind(
            "movement",
            "Movement Reminders",
            "Reminders to move around",
        ))
        .row(minutes(
            movement::EVERY,
            "Move Every",
            &[15, 20, 30, 45, 60, 90, 120],
        ))
        .row(minutes(
            movement::LASTS,
            "Move For",
            &[1, 2, 3, 5, 10, 15, 20],
        ))
        .row(
            SwitchRow::new("break-sounds", "Sounds")
                .subtitle("Play a sound when a break ends")
                .active(sounds)
                .visible(s.has(movement::SOUND))
                .enabled(any)
                .on_toggle(|t: &mut Tuna, on, ev| {
                    t.set(ev, |s| {
                        s.set_bool(eyesight::SOUND, on) && s.set_bool(movement::SOUND, on)
                    });
                }),
        );
    page.group(time).group(limits).group(reminders)
}

/// A bar for each of the last seven days.
struct Chart([i64; 7]);

impl Widget<Tuna> for Chart {
    fn build(self: Box<Self>, b: &mut Build<'_, Tuna>) -> El {
        const HEIGHT: f32 = 96.0;
        let s = &b.style;
        let most = self.0.iter().copied().max().unwrap_or(0).max(3600) as f32;
        let today = glib::DateTime::now_local().ok();
        let bars = self.0.iter().enumerate().map(|(i, &seconds)| {
            let day = today
                .as_ref()
                .and_then(|t| t.add_days(i as i32 - 6).ok()?.format("%a").ok());
            let day = day.map(String::from).unwrap_or_default();
            let bar = el()
                .w(28.0)
                .h((HEIGHT * seconds as f32 / most).max(2.0))
                .radius(4.0);
            let bar = bar.fill(if i == 6 { s.accent_bg } else { s.tint(0.2) });
            col()
                .grow(1.0)
                .items_center()
                .gap(6.0)
                .role("img")
                .label(format!("{day}: {}", span(seconds)))
                .child(col().h(HEIGHT).justify_end().child(bar))
                .child(
                    text(day)
                        .font(s.smaller())
                        .color(s.dimmed())
                        .align(Align::Center)
                        .a11y_hidden(),
                )
        });
        row().w_full().px(14.0).py(14.0).children(bars)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_are_added_up() {
        let day = 86_400;
        let midnights: [i64; 8] = std::array::from_fn(|i| i as i64 * day);
        // An hour over midnight, then on since ten minutes ago.
        let history = serde_json::json!([
            {"oldState": 0, "newState": 1, "wallTimeSecs": day - 1200},
            {"oldState": 1, "newState": 0, "wallTimeSecs": day + 2400},
            {"oldState": 0, "newState": 1, "wallTimeSecs": 6 * day + 1000},
        ]);
        assert_eq!(
            week(&history, 6 * day + 1600, &midnights),
            [1200, 2400, 0, 0, 0, 0, 600]
        );
        assert_eq!(span(5400), "1 h 30 min");
    }
}
