//! Screen time and breaks.

use adw::prelude::*;
use adw::{Build, Row};
use gio::glib;
use rune::{Align, El, col, el, row, text};

use crate::Tuna;
use crate::keys::{breaks, eyesight, movement, screen_time};
use crate::panels::{group, id, switch};

/// What the panel remembers between frames.
#[derive(Default)]
pub struct State {
    /// Seconds in front of the screen on each day there is something about, today last.
    days: Vec<i64>,
    /// How many days before today the chosen one is.
    ago: usize,
    /// The day weeks begin with, from Sunday.
    first: i32,
}

/// Reads the history the shell keeps.
pub fn enter(t: &mut Tuna) {
    let first = t.settings.string(crate::keys::calendar::WEEK_START);
    let read = move || {
        let first = crate::system::week_start(&first);
        let path = glib::user_data_dir().join("gnome-shell/session-active-history.json");
        let read = || {
            let history = serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()?;
            let now = glib::DateTime::now_local().ok()?;
            Some(daily(&history, now.to_unix(), &midnights(&history, &now)?))
        };
        (first, read().unwrap_or_default())
    };
    t.bus.background(read, |t, (first, days), _| {
        t.wellbeing = State {
            days,
            ago: 0,
            first,
        };
    });
}

/// When each day since the first in the history began, and when today ends.
fn midnights(history: &serde_json::Value, now: &glib::DateTime) -> Option<Vec<i64>> {
    let first = history
        .as_array()?
        .iter()
        .find_map(|c| c["wallTimeSecs"].as_i64())?;
    let (y, m, d) = now.ymd();
    let today = glib::DateTime::from_local(y, m, d, 0, 0, 0.0).ok()?;
    let mut all = vec![today.add_days(1).ok()?.to_unix(), today.to_unix()];
    // The shell keeps a few weeks; a wrong clock mustn't make that centuries.
    while *all.last()? > first && all.len() < 1000 {
        all.push(today.add_days(1 - all.len() as i32).ok()?.to_unix());
    }
    all.reverse();
    Some(all)
}

/// Adds up the times between becoming active and inactive.
fn daily(history: &serde_json::Value, now: i64, midnights: &[i64]) -> Vec<i64> {
    let mut days = vec![0; midnights.len().saturating_sub(1)];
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

/// A time as in "3h 15m".
fn short(seconds: i64) -> String {
    let minutes = seconds / 60;
    match (minutes / 60, minutes % 60) {
        (0, m) => format!("{m}m"),
        (h, 0) => format!("{h}h"),
        (h, m) => format!("{h}h {m}m"),
    }
}

/// A time as in "3 hours 15 minutes".
fn long(seconds: i64) -> String {
    let some = |n: i64, one: &str| match n {
        1 => format!("1 {one}"),
        n => format!("{n} {one}s"),
    };
    let minutes = seconds / 60;
    match (minutes / 60, minutes % 60) {
        (0, m) => some(m, "minute"),
        (h, 0) => some(h, "hour"),
        (h, m) => format!("{} {}", some(h, "hour"), some(m, "minute")),
    }
}

/// How long movement breaks are, and how often.
const BREAKS: [(i64, i64); 4] = [(60, 1200), (120, 1200), (180, 1800), (300, 1800)];

pub fn panel(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let s = &t.settings;
    let recorded = s.bool(screen_time::HISTORY);
    let limit = screen_time::LIMIT;
    let mut time = group("Screen Time");
    if recorded {
        let off = Button::new("time-off", "Disable Screen Time")
            .style(ButtonStyle::Destructive)
            .enabled(s.is_writable(screen_time::HISTORY))
            .on_press(|t: &mut Tuna, ev| {
                ev.close_popover();
                t.set(ev, |s| s.set_bool(screen_time::HISTORY, false));
            });
        time = time.suffix(
            MenuButton::icon(
                "time-more",
                "view-more-symbolic",
                "More Information",
                Menu::new(),
            )
            .popover(Stopping(off)),
        );
    }
    let status = |title: &str, about: &str| {
        StatusPage::new("org.gnome.Settings-screen-time-symbolic", title)
            .description(about)
            .compact()
    };
    let time = if !recorded {
        let on = Button::new("time-on", "Enable")
            .pill()
            .enabled(s.is_writable(screen_time::HISTORY))
            .on_press(|t: &mut Tuna, ev| t.set(ev, |s| s.set_bool(screen_time::HISTORY, true)));
        let about = "Enable recording to view screen usage history";
        time.row(crate::art::Tall(
            status("Screen Time Recording Disabled", about).button(on),
            300.0,
        ))
    } else if t.wellbeing.days.iter().all(|d| *d == 0) {
        let about = "Screen time information will appear here after a period of usage";
        time.row(crate::art::Tall(
            status("Screen Time Unavailable", about),
            240.0,
        ))
    } else {
        time.row(Chart {
            week: Week::of(&t.wellbeing),
            limit: s.number(limit) as i64,
        })
    };
    let limited = s.bool(screen_time::LIMITED);
    let hours = (1..=32).map(|half| Choice::new((half * 1800).to_string(), long(half * 1800)));
    let limits = group("Screen Limits")
        .row(
            switch(t, screen_time::LIMITED, "Screen Time Limit")
                .enabled(recorded && s.is_writable(screen_time::LIMITED)),
        )
        .row(
            ComboRow::new(id(limit), "Daily Limit", hours)
                .bind_number(s, limit)
                .enabled(recorded && limited && s.is_writable(limit)),
        )
        .row(
            switch(t, screen_time::GRAY, "Grayscale")
                .subtitle("Black and white screen for screen limits")
                .enabled(recorded && limited && s.is_writable(screen_time::GRAY)),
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
    let now = (
        s.number(movement::LASTS) as i64,
        s.number(movement::EVERY) as i64,
    );
    let mut schedules = BREAKS.to_vec();
    if !schedules.contains(&now) {
        schedules.push(now);
    }
    let named = |(lasts, every): (i64, i64)| {
        Choice::new(
            format!("{lasts}/{every}"),
            format!("{} / {}", long(lasts), long(every)),
        )
    };
    let schedule = ComboRow::new(
        "break-schedule",
        "Movement Break Schedule",
        schedules.into_iter().map(named),
    )
    .selected(format!("{}/{}", now.0, now.1))
    .visible(s.has(movement::EVERY))
    .enabled(moving && s.is_writable(movement::EVERY))
    .on_select(|t: &mut Tuna, id, ev| {
        let Some((lasts, every)) = id.split_once('/') else {
            return;
        };
        let (Ok(lasts), Ok(every)) = (lasts.parse(), every.parse()) else {
            return;
        };
        t.set(ev, |s| {
            s.set_number(movement::LASTS, lasts) && s.set_number(movement::EVERY, every)
        });
    });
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
        .row(schedule)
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

/// Asks in a popover before screen time is no longer recorded.
struct Stopping(Button<Tuna>);

impl Widget<Tuna> for Stopping {
    fn build(self: Box<Self>, b: &mut Build<'_, Tuna>) -> El {
        let s = b.style;
        let about = "Disabling screen time recording stops screen time data from being saved. This \
                     data is never shared outside this device.";
        let about = text(about).font(s.body()).wrap().align(Align::Center);
        col()
            .w(s.sp(250.0))
            .px(6.0)
            .py(6.0)
            .gap(12.0)
            .items_center()
            .child(about)
            .child(Box::new(self.0).build(b))
    }
}

/// The days of the week with the chosen one, and what is typical.
struct Week {
    /// By place in the week; none before the history begins and after today.
    days: [Option<i64>; 7],
    /// How many days before today each is. Negative for coming ones.
    ago: [i64; 7],
    chosen: usize,
    first: i32,
    average_day: i64,
    average_week: i64,
    /// Whether there are earlier weeks and later ones.
    more: (bool, bool),
}

/// The day of the week some days ago, from Sunday.
fn weekday(ago: i64) -> i32 {
    let now = glib::DateTime::now_local().ok();
    let day = now.and_then(|n| n.add_days(-ago as i32).ok());
    day.map_or(0, |d| d.day_of_week() % 7)
}

impl Week {
    fn of(state: &State) -> Self {
        let (all, count) = (&state.days, state.days.len());
        let chosen = (weekday(state.ago as i64) - state.first).rem_euclid(7) as usize;
        let ago: [i64; 7] = std::array::from_fn(|i| state.ago as i64 + chosen as i64 - i as i64);
        let day = |ago: i64| {
            let ago = usize::try_from(ago).ok()?;
            all.get(count.checked_sub(ago + 1)?).copied()
        };
        // The chosen day of every week.
        let same: Vec<_> = (0..count)
            .filter(|i| (count - 1 - i) % 7 == state.ago % 7)
            .map(|i| all[i])
            .collect();
        let weeks = count / 7;
        let sum: i64 = all[..if weeks > 0 { weeks * 7 } else { count }]
            .iter()
            .sum();
        Self {
            days: ago.map(day),
            ago,
            chosen,
            first: state.first,
            average_day: same.iter().sum::<i64>() / same.len().max(1) as i64,
            average_week: sum / weeks.max(1) as i64,
            more: (ago[0] < count as i64 - 1, ago[6] > 0),
        }
    }

    fn name(&self) -> String {
        if self.ago[6] <= 0 {
            return "This Week".into();
        }
        let now = glib::DateTime::now_local().ok();
        let date = |ago: i64, format: &str| {
            let day = now.as_ref().and_then(|n| n.add_days(-ago as i32).ok());
            let day = day.and_then(|d| d.format(format).ok());
            day.map(String::from).unwrap_or_default()
        };
        let (from, to) = (self.ago[0], self.ago[6]);
        if date(from, "%m") == date(to, "%m") {
            format!("{}–{}", date(from, "%-d"), date(to, "%-d %B"))
        } else {
            format!("{}–{}", date(from, "%-d %B"), date(to, "%-d %B"))
        }
    }

    fn day_name(&self) -> String {
        let ago = self.ago[self.chosen];
        if ago == 0 {
            return "Today".into();
        }
        let day = glib::DateTime::now_local().and_then(|n| n.add_days(-ago as i32));
        let day = day.ok().and_then(|d| d.format("%-d %B").ok());
        day.map(String::from).unwrap_or_default()
    }
}

/// A bar for each day of a week.
struct Chart {
    week: Week,
    /// Seconds a day.
    limit: i64,
}

impl Row<Tuna> for Chart {
    fn info(&self) -> adw::RowInfo {
        adw::RowInfo {
            key: "time-chart".into(),
            title: "Screen Time".into(),
            subtitle: None,
            visible: true,
        }
    }

    fn build(self: Box<Self>, b: &mut Build<'_, Tuna>) -> El {
        const DAYS: [&str; 7] = [
            "Sunday",
            "Monday",
            "Tuesday",
            "Wednesday",
            "Thursday",
            "Friday",
            "Saturday",
        ];
        const HEIGHT: f32 = 300.0;
        // Beside the bars, for the hours.
        const AXIS: f32 = 32.0;
        let s = b.style;
        let w = &self.week;
        let day = |i: usize| DAYS[(w.first as usize + i) % 7];
        let facts = |title: String, time: i64, about: String, average: i64| {
            let small = rune::TextStyle {
                size: s.body().size * 0.82,
                ..s.body()
            };
            col()
                .grow(1.0)
                .w(0.0)
                .child(text(title).font(s.body()).truncate())
                .child(text(short(time)).font(s.title_1()).mt(6.0).ml(-2.0))
                .child(
                    text(about.to_uppercase())
                        .font(small)
                        .color(s.dimmed())
                        .mt(6.0)
                        .mb(0.5),
                )
                .child(text(short(average)).font(s.body()))
        };
        let about = format!("Average {}", day(w.chosen));
        let total = w.days.iter().flatten().sum();
        let head = row()
            .w_full()
            .gap(10.0)
            .child(facts(
                w.day_name(),
                w.days[w.chosen].unwrap_or(0),
                about,
                w.average_day,
            ))
            .child(facts(
                w.name(),
                total,
                "Average Week".into(),
                w.average_week,
            ));
        // A line every two hours, up to one above everything.
        const EVERY: i64 = 7200;
        let most = w.days.iter().flatten().copied().max().unwrap_or(0);
        let lines = most.max(self.limit) / EVERY + 1;
        let high = |seconds: i64| HEIGHT * seconds as f32 / (lines * EVERY) as f32;
        let strong = s.prefs.high_contrast;
        let contrast = if s.prefs.dark {
            rune::Color::WHITE
        } else {
            rune::Color::BLACK
        };
        let line = contrast.alpha(if strong { 0.5 } else { 0.15 });
        let mut chart = el().w_full().h(HEIGHT + 8.0 + 24.0);
        for i in 0..=lines {
            let y = 8.0 + HEIGHT - high(i * EVERY);
            let rule = el()
                .pin(Some(0.0), Some(y), Some(AXIS), None)
                .h(1.0)
                .fill(line);
            let hours = text(format!("{}h", i * EVERY / 3600))
                .font(s.smaller())
                .color(s.dimmed());
            let hours = row()
                .pin(None, Some(y - 7.0), Some(0.0), None)
                .w(AXIS - 6.0)
                .h(16.0)
                .items_center()
                .child(hours);
            chart = chart.child(rule).child(hours);
        }
        let bars = (0..7).map(|i| {
            let spent = w.days[i];
            let ago = w.ago[i];
            let fill = match (i == w.chosen, strong) {
                (true, _) => s.accent_bg,
                (_, true) => s.accent_bg.alpha(0.6),
                _ => s.accent_bg.alpha(0.27),
            };
            let bar = el()
                .pin(Some(10.0), None, Some(12.0), Some(25.0))
                .h(high(spent.unwrap_or(0)))
                .corners([5.0, 5.0, 0.0, 0.0])
                .fill(fill);
            let letter = text(day(i)[..1].to_owned()).font(s.body()).a11y_hidden();
            let letter = row()
                .pin(Some(0.0), None, Some(1.0), Some(0.0))
                .h(18.0)
                .center()
                .child(letter);
            let group = el()
                .key(format!("time-day-{i}"))
                .role("button")
                .label(format!("{}: {}", day(i), long(spent.unwrap_or(0))))
                .grow(1.0)
                .h_full()
                .child(letter);
            if spent.is_none() {
                return group;
            }
            let hover = el()
                .pin(Some(4.0), Some(8.0), Some(6.0), Some(25.0))
                .radius(6.0);
            group
                .child(hover.group_fill(s.tint(0.07)))
                .child(bar)
                .hover_group()
                .focusable(true)
                .on_press(b.press(move |t: &mut Tuna, _| t.wellbeing.ago = ago.max(0) as usize))
        });
        chart = chart.child(
            row()
                .pin(Some(0.0), Some(0.0), Some(AXIS), Some(0.0))
                .children(bars),
        );
        if self.limit > 0 {
            let y = 8.0 + HEIGHT - high(self.limit);
            let over = contrast.alpha(if strong { 0.8 } else { 0.5 });
            let dashes = rune::el()
                .pin(Some(0.0), Some(y - 1.0), Some(AXIS), None)
                .h(2.0)
                .clip_rounded(0.0)
                .child(
                    row()
                        .absolute(0.0, 0.0)
                        .gap(6.0)
                        .children((0..200).map(|_| el().size(8.0, 2.0).fill(over))),
                );
            chart = chart.child(dashes);
        }
        let step = |key: &str, icon: &str, label: &str, days: i64, on: bool| {
            Button::icon(key, icon, label)
                .style(ButtonStyle::Regular)
                .circular()
                .enabled(on)
                .on_press(move |t: &mut Tuna, _| {
                    let last = t.wellbeing.days.len().saturating_sub(1) as i64;
                    let to = (t.wellbeing.ago as i64 + days).clamp(0, last);
                    t.wellbeing.ago = to as usize;
                })
        };
        let steps = [
            step(
                "time-before",
                "go-previous-symbolic",
                "Previous Week",
                7,
                w.more.0,
            ),
            step("time-after", "go-next-symbolic", "Next Week", -7, w.more.1),
        ];
        let steps = steps.map(|button| Box::new(button).build(b));
        col()
            .w_full()
            .px(18.0)
            .pt(14.0)
            .pb(13.5)
            .gap(12.0)
            .child(head)
            .child(chart)
            .child(row().self_center().gap(10.0).children(steps))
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
            daily(&history, 6 * day + 1600, &midnights),
            [1200, 2400, 0, 0, 0, 0, 600]
        );
        assert_eq!(short(5400), "1h 30m");
        assert_eq!(long(3660), "1 hour 1 minute");
    }
}
