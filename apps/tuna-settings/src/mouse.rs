//! Mouse, touchpad and pointing stick.

use std::time::{Duration, Instant};

use adw::Build;
use adw::prelude::*;
use rune::{El, col, row, text};

use crate::Tuna;
use crate::art::{Illustration, Side, info, split};
use crate::keys::*;
use crate::panels::{group, id, slider, switch};

/// What the test page saw last.
#[derive(Default)]
pub struct State {
    pressed: Option<(Click, Instant)>,
}

#[derive(Clone, Copy, PartialEq)]
enum Click {
    Primary,
    Secondary,
    Double,
}

pub fn panel(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let devices = t.input;
    let mut views = vec![View::new("mouse", "Mouse").icon("input-mouse-symbolic")];
    if devices.touchpad {
        views.push(View::new("touchpad", "Touchpad").icon("input-touchpad-symbolic"));
    }
    if devices.stick {
        views.push(View::new("stick", "Pointing Stick").icon("input-pointing-stick-symbolic"));
    }
    let (page, view) = t.views(page, "mouse", views);
    let page = match view.as_str() {
        "touchpad" => touchpad(t, page),
        "stick" => stick(t, page),
        _ => mouse(t, page),
    };
    let on = view != "touchpad" || t.settings.string(touchpad::SEND_EVENTS) != "disabled";
    page.group(
        PreferencesGroup::new().row(
            ButtonRow::new("mouse-test-open", "Test Settings")
                .end_icon("go-next-symbolic")
                .enabled(on)
                .on_activated(|t: &mut Tuna, ev| t.open("mouse-test", ev)),
        ),
    )
}

fn speed(t: &Tuna, key: Key) -> SliderRow<Tuna> {
    slider(t, key, "Pointer Speed", (-1.0, 1.0), ("Slow", "Fast"))
        .mark(0.0)
        .step(0.1)
}

/// Two values of a string key as a switch.
fn toggle(t: &Tuna, key: Key, title: &str, on: &'static str, off: &'static str) -> SwitchRow<Tuna> {
    let s = &t.settings;
    SwitchRow::new(format!("{}-{on}", id(key)), title)
        .active(s.string(key) == on)
        .visible(s.has(key))
        .enabled(s.is_writable(key))
        .on_toggle(move |t: &mut Tuna, set, ev| {
            t.set(ev, |s| s.set_string(key, if set { on } else { off }));
        })
}

fn acceleration(t: &Tuna, key: Key, title: &str, what: &str) -> SwitchRow<Tuna> {
    let about = format!(
        "Turning {what} acceleration off can allow faster and more precise movements, but can \
         also make the {what} more difficult to use."
    );
    toggle(t, key, title, "default", "flat")
        .active(t.settings.string(key) != "flat")
        .subtitle("Recommended for most users and applications")
        .suffix(info(&id(key), &about))
}

fn mouse(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let s = &t.settings;
    let hand = ToggleGroup::new(
        id(mouse::LEFT_HANDED),
        "Primary Button",
        [("left", "Left"), ("right", "Right")],
    )
    .homogeneous()
    .active(if s.bool(mouse::LEFT_HANDED) {
        "right"
    } else {
        "left"
    })
    .on_select(|t: &mut Tuna, id, ev| t.set(ev, |s| s.set_bool(mouse::LEFT_HANDED, id == "right")));
    let general = group("General")
        .row(
            ActionRow::new("primary-button", "Primary Button")
                .subtitle("Order of physical buttons on mice and touchpads")
                .visible(s.has(mouse::LEFT_HANDED))
                .toggle_group(hand),
        )
        .row(switch(t, pointer::SHAKE, "Shake to Find the Pointer"))
        .row(switch(t, interface::MIDDLE_CLICK_PASTE, "Middle Click Paste").visible(t.is_tuna()));
    let page = page.group(general);
    if !t.input.mouse {
        return page;
    }
    page.group(
        group("Mouse")
            .row(speed(t, mouse::SPEED))
            .row(acceleration(
                t,
                mouse::ACCELERATION,
                "Mouse Acceleration",
                "mouse",
            ))
            .row(
                split(
                    "mouse-direction",
                    "Scroll Direction",
                    [
                        Side {
                            key: "mouse-traditional",
                            title: "Traditional",
                            about: "Scrolling moves the view",
                            picture: "scroll-traditional",
                        },
                        Side {
                            key: "mouse-natural",
                            title: "Natural",
                            about: "Scrolling moves the content",
                            picture: "scroll-natural",
                        },
                    ],
                    s.bool(mouse::NATURAL_SCROLL),
                    s.is_writable(mouse::NATURAL_SCROLL),
                    |t, natural, ev| t.set(ev, |s| s.set_bool(mouse::NATURAL_SCROLL, natural)),
                )
                .visible(s.has(mouse::NATURAL_SCROLL)),
            ),
    )
}

fn touchpad(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let s = &t.settings;
    let events = s.string(touchpad::SEND_EVENTS);
    let on = events != "disabled";
    let devices = t.input;
    // Turning off the only thing that points would be hard to undo.
    let other = devices.mouse || devices.touchscreen || devices.stick || events != "enabled";
    let off = SwitchRow::new("touchpad-on", "Touchpad")
        .active(on)
        .visible(s.has(touchpad::SEND_EVENTS) && other)
        .enabled(s.is_writable(touchpad::SEND_EVENTS))
        .on_toggle(|t: &mut Tuna, on, ev| {
            let to = if on { "enabled" } else { "disabled" };
            t.set(ev, |s| s.set_string(touchpad::SEND_EVENTS, to));
        });
    page.group(PreferencesGroup::new().row(off))
        .group(
            group("General")
                .enabled(on)
                .row(switch(t, touchpad::WHILE_TYPING, "Disable While Typing"))
                .row(toggle(
                    t,
                    touchpad::SEND_EVENTS,
                    "Disable While a Mouse Is Connected",
                    "disabled-on-external-mouse",
                    "enabled",
                ))
                .row(speed(t, touchpad::SPEED)),
        )
        .group(
            group("Clicking").enabled(on).row(
                split(
                    "touchpad-secondary",
                    "Secondary Click",
                    [
                        Side {
                            key: "click-fingers",
                            title: "Two Finger Push",
                            about: "Push anywhere with 2 fingers",
                            picture: "push-to-click-anywhere",
                        },
                        Side {
                            key: "click-areas",
                            title: "Corner Push",
                            about: "Push with a single finger in the corner",
                            picture: "push-areas",
                        },
                    ],
                    s.string(touchpad::CLICK_METHOD) != "fingers",
                    s.is_writable(touchpad::CLICK_METHOD),
                    |t, corner, ev| {
                        let to = if corner { "areas" } else { "fingers" };
                        t.set(ev, |s| s.set_string(touchpad::CLICK_METHOD, to));
                    },
                )
                .visible(s.has(touchpad::CLICK_METHOD)),
            ),
        )
        .group(
            PreferencesGroup::new().enabled(on).row(
                switch(t, touchpad::TAP_TO_CLICK, "Tap to Click")
                    .subtitle("Quickly touch the touchpad to click")
                    .below(Illustration("tap-to-click")),
            ),
        )
        .group(
            group("Scrolling").enabled(on).row(
                split(
                    "touchpad-method",
                    "Scroll Method",
                    [
                        Side {
                            key: "scroll-two",
                            title: "Two Finger",
                            about: "Drag two fingers on the touchpad",
                            picture: "scroll-2finger",
                        },
                        Side {
                            key: "scroll-edge",
                            title: "Edge",
                            about: "Drag one finger on the edge",
                            picture: "edge-scroll",
                        },
                    ],
                    !s.bool(touchpad::TWO_FINGER_SCROLL),
                    s.is_writable(touchpad::TWO_FINGER_SCROLL),
                    |t, edge, ev| {
                        t.set(ev, |s| {
                            s.set_bool(touchpad::TWO_FINGER_SCROLL, !edge)
                                && s.set_bool(touchpad::EDGE_SCROLL, edge)
                        })
                    },
                )
                .visible(s.has(touchpad::TWO_FINGER_SCROLL)),
            ),
        )
        .group(
            PreferencesGroup::new().enabled(on).row(
                split(
                    "touchpad-direction",
                    "Scroll Direction",
                    [
                        Side {
                            key: "touchpad-traditional",
                            title: "Traditional",
                            about: "Scrolling moves the view",
                            picture: "touch-scroll-traditional",
                        },
                        Side {
                            key: "touchpad-natural",
                            title: "Natural",
                            about: "Scrolling moves the content",
                            picture: "touch-scroll-natural",
                        },
                    ],
                    s.bool(touchpad::NATURAL_SCROLL),
                    s.is_writable(touchpad::NATURAL_SCROLL),
                    |t, natural, ev| t.set(ev, |s| s.set_bool(touchpad::NATURAL_SCROLL, natural)),
                )
                .visible(s.has(touchpad::NATURAL_SCROLL)),
            ),
        )
}

fn stick(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    page.group(
        group("Pointing Stick")
            .row(speed(t, pointing_stick::SPEED))
            .row(acceleration(
                t,
                pointing_stick::ACCELERATION,
                "Pointing Stick Acceleration",
                "pointing stick",
            )),
    )
}

pub fn test(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let views = [
        View::new("clicking", "Clicking").icon("input-mouse-symbolic"),
        View::new("scrolling", "Scrolling").icon("view-list-symbolic"),
    ];
    let (page, view) = t.views(page, "mouse-test", views);
    if view == "scrolling" {
        let lines = (1..=60).map(|n| ActionRow::new(format!("line-{n}"), format!("Line {n}")));
        return page
            .description("Scroll with the wheel, the touchpad or the pointing stick")
            .group(PreferencesGroup::new().rows(lines));
    }
    let shown = t.settings.number(mouse::DOUBLE_CLICK).max(100.0) * 2.0;
    let seen = t
        .mouse
        .pressed
        .filter(|(_, at)| at.elapsed().as_millis() as f64 <= shown);
    page.group(PreferencesGroup::new().widget(Target(seen.map(|(click, _)| click))))
}

fn clicked(t: &mut Tuna, secondary: bool) {
    let within = Duration::from_millis(t.settings.number(mouse::DOUBLE_CLICK).max(100.0) as u64);
    let twice = matches!(t.mouse.pressed, Some((Click::Primary, at)) if at.elapsed() < within);
    let click = match (secondary, twice) {
        (true, _) => Click::Secondary,
        (_, true) => Click::Double,
        _ => Click::Primary,
    };
    t.mouse.pressed = Some((click, Instant::now()));
    // Seen for a moment only.
    if let Some(handle) = t.bus.handle() {
        std::thread::spawn(move || {
            std::thread::sleep(within * 2 + Duration::from_millis(20));
            handle.update(|_, _| {});
        });
    }
}

/// Something to click, and what it noticed.
struct Target(Option<Click>);

impl Widget<Tuna> for Target {
    fn build(self: Box<Self>, b: &mut Build<'_, Tuna>) -> El {
        let s = b.style;
        let title = s.label(LabelStyle::Title4);
        let circle = row()
            .key("mouse-target")
            .size(256.0, 256.0)
            .radius(128.0)
            .center()
            .fill(s.tint(0.1))
            .hover(s.tint(0.15))
            .press(s.tint(0.3))
            .role("button")
            .label("Click Here")
            .child(text("Click Here").font(s.title_1()).a11y_hidden())
            .on_press(b.press(|t: &mut Tuna, _| clicked(t, false)))
            .on_secondary_press_local(|shell: &mut adw::Shell<Tuna>, _, tx| {
                shell.act(tx, |t, _| clicked(t, true))
            });
        let all = [
            (Click::Primary, "Primary Click"),
            (Click::Secondary, "Secondary Click"),
            (Click::Double, "Double Click"),
        ];
        let lines = all.map(|(click, name)| {
            let on = self.0 == Some(click);
            let (fill, fg) = if on {
                (rune::Color::srgb(0x2ec27e), rune::Color::WHITE)
            } else {
                (s.tint(0.2), s.tint(0.5))
            };
            let emblem = row().size(36.0, 36.0).radius(18.0).center().fill(fill);
            row()
                .role("status")
                .items_center()
                .gap(10.0)
                .child(emblem.child(adw::icon::symbolic("check-plain-symbolic", 16.0, fg)))
                .child(text(name).font(title))
        });
        col()
            .w_full()
            .items_center()
            .gap(48.0)
            .py(32.0)
            .child(circle)
            .child(col().gap(10.0).children(lines))
    }
}
