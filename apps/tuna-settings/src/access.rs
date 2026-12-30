//! Accessibility.

use adw::Build;
use adw::prelude::*;
use rune::{El, row, text};

use crate::Tuna;
use crate::bus::{Call, ORCA};
use crate::keys::*;
use crate::panels::{combo, group, id, open, slider, spin, switch};

pub fn panel(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let part = |panel: &'static str, title: &str, icon: &str| {
        NavigationRow::new(format!("open-{panel}"), title)
            .icon(format!("org.gnome.Settings-accessibility-{icon}-symbolic"))
            .on_activated(move |t: &mut Tuna, ev| t.open(panel, ev))
    };
    page.group(
        PreferencesGroup::new().row(
            switch(t, a11y::ALWAYS_SHOW, "Always Show Accessibility Menu")
                .subtitle("Display the accessibility menu in the top bar"),
        ),
    )
    .group(
        PreferencesGroup::new()
            .row(part("seeing", "Seeing", "seeing"))
            .row(part("hearing", "Hearing", "hearing"))
            .row(part("typing", "Typing", "typing"))
            .row(part("pointing", "Pointing and Clicking", "pointing"))
            .row(part("zoom", "Zoom", "zoom")),
    )
}

/// A switch for two values of a string key.
fn either(t: &Tuna, key: Key, title: &str, on: &'static str, off: &'static str) -> SwitchRow<Tuna> {
    let s = &t.settings;
    SwitchRow::new(id(key), title)
        .active(s.string(key) == on)
        .visible(s.has(key))
        .enabled(s.is_writable(key))
        .on_toggle(move |t: &mut Tuna, set, ev| {
            t.set(ev, |s| s.set_string(key, if set { on } else { off }))
        })
}

pub fn seeing(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let s = &t.settings;
    let scale = s.number(interface::TEXT_SCALE);
    let motion = if s.has(a11y_interface::REDUCED_MOTION) {
        either(
            t,
            a11y_interface::REDUCED_MOTION,
            "Reduced Motion",
            "reduce",
            "no-preference",
        )
    } else {
        SwitchRow::new(id(interface::ANIMATIONS), "Reduced Motion")
            .bind_inverted(s, interface::ANIMATIONS)
    };
    let filter = ExpanderRow::new("color-filter", "Color Filter")
        .subtitle("Make colors easier to tell apart")
        .bind_enable(s, color_filter::ENABLED)
        .row(combo(
            t,
            color_filter::FILTER,
            "Filter",
            &[
                ("protanopia-correction", "Red-Blind"),
                ("deuteranopia-correction", "Green-Blind"),
                ("tritanopia-correction", "Blue-Blind"),
                ("grayscale", "Grayscale"),
                ("protanopia-simulation", "Simulate Red-Blind"),
                ("deuteranopia-simulation", "Simulate Green-Blind"),
                ("tritanopia-simulation", "Simulate Blue-Blind"),
            ],
        ));
    page.group(
        PreferencesGroup::new()
            .separate_rows()
            .row(
                switch(t, a11y_apps::SCREEN_READER, "Screen Reader")
                    .subtitle("The screen reader reads displayed text as you move the focus"),
            )
            .row(
                open("read-aloud")
                    .subtitle("The voice that reads text to you")
                    .visible(s.has(speech::VOICE)),
            )
            .row(
                ButtonRow::new("screen-reader-configure", "Configure Screen Reader")
                    .end_icon("external-link-symbolic")
                    .enabled(s.bool(a11y_apps::SCREEN_READER))
                    .on_activated(|t: &mut Tuna, _| {
                        let path = "/org/gnome/Orca1/Service";
                        let call = Call::new(ORCA, path, ORCA.name, "ShowPreferences");
                        t.bus
                            .tell(call, "Couldn’t open the screen reader’s settings");
                    }),
            ),
    )
    .group(
        PreferencesGroup::new()
            .row(
                switch(t, a11y_interface::HIGH_CONTRAST, "High Contrast").subtitle(
                    "Increase color contrast of foreground and background interface elements",
                ),
            )
            .row(
                switch(t, a11y_interface::STATUS_SHAPES, "On/Off Shapes")
                    .subtitle("Use shapes to indicate state in addition to or instead of color"),
            )
            .row(motion.subtitle("Toggle reduced motion animations throughout the user interface"))
            .row(
                NavigationRow::new("open-text-size", "Text Size")
                    .value(if scale == 1.0 {
                        "Default".into()
                    } else {
                        format!("{:.0}%", scale * 100.0)
                    })
                    .visible(s.has(interface::TEXT_SCALE))
                    .on_activated(|t: &mut Tuna, _| {
                        t.text_size = Some(t.settings.number(interface::TEXT_SCALE));
                    }),
            )
            .row(
                open("cursor-size")
                    .subtitle("Increase the size of the cursor")
                    .value(cursor_name(s.number(interface::CURSOR_SIZE)))
                    .visible(s.has(interface::CURSOR_SIZE)),
            )
            .row(
                switch(t, a11y_keyboard::TOGGLE, "Sound Keys")
                    .subtitle("Beep when Num Lock or Caps Lock are turned on or off"),
            )
            .row(
                SwitchRow::new(id(interface::OVERLAY_SCROLLING), "Always Show Scrollbars")
                    .subtitle("Make scrollbars always visible")
                    .bind_inverted(s, interface::OVERLAY_SCROLLING),
            )
            .row(
                SwitchRow::new(
                    id(a11y_interface::FOCUS_TIMEOUT),
                    "Always Show Keyboard Focus",
                )
                .subtitle("Keep the focus always visible when navigating with the keyboard")
                .active(s.number(a11y_interface::FOCUS_TIMEOUT) == 0.0)
                .visible(s.has(a11y_interface::FOCUS_TIMEOUT))
                .enabled(s.is_writable(a11y_interface::FOCUS_TIMEOUT))
                .on_toggle(|t: &mut Tuna, on, ev| {
                    let to = if on { 0.0 } else { -1.0 };
                    t.set(ev, |s| s.set_number(a11y_interface::FOCUS_TIMEOUT, to))
                }),
            ),
    )
    .group(PreferencesGroup::new().row(filter))
}

const CURSORS: [(f64, &str); 5] = [
    (24.0, "Default"),
    (32.0, "Medium"),
    (48.0, "Large"),
    (64.0, "Larger"),
    (96.0, "Largest"),
];

fn cursor_name(size: f64) -> String {
    let known = CURSORS.iter().find(|(s, _)| *s == size);
    known.map_or_else(|| format!("{size:.0} pixels"), |(_, name)| (*name).into())
}

pub fn cursor_size(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let now = t.settings.number(interface::CURSOR_SIZE);
    page.description("Cursor size can be combined with Zoom to make it easier to see the cursor")
        .group(PreferencesGroup::new().widget(Cursors(now)))
}

/// A cursor of each size to pick from.
struct Cursors(f64);

impl Widget<Tuna> for Cursors {
    fn build(self: Box<Self>, b: &mut Build<'_, Tuna>) -> El {
        let s = b.style;
        let cards = CURSORS.map(|(size, name)| {
            let on = size == self.0;
            let svg = "M4 1.5v17.2l4.4-4.2 2.9 6.6 2.9-1.3-2.9-6.4h6z";
            let shape = format!(
                "<svg viewBox=\"0 0 24 24\"><path d=\"{svg}\" fill=\"black\" stroke=\"white\" \
                 stroke-width=\"1.2\" stroke-linejoin=\"round\"/></svg>"
            );
            let picture = rune::image::svg_rgba(shape.as_bytes(), size as u32 * 2)
                .map(|(w, h, rgba)| rune::Pixels::from_rgba(w, h, rgba));
            let picture = match picture {
                Ok(p) => rune::el().size(size as f32, size as f32).pixels(&p),
                Err(_) => rune::el().size(size as f32, size as f32),
            };
            row()
                .key(format!("cursor-{size}"))
                .size(100.0, 100.0)
                .center()
                .radius(9.0)
                .fill(s.tint(if on { 0.3 } else { 0.1 }))
                .hover(s.tint(if on { 0.35 } else { 0.15 }))
                .press(s.tint(0.4))
                .role("radio")
                .label(name)
                .checked(on)
                .focusable(true)
                .child(picture)
                .on_press(b.press(move |t: &mut Tuna, ev| {
                    t.set(ev, |s| s.set_number(interface::CURSOR_SIZE, size))
                }))
        });
        row()
            .role("radiogroup")
            .label("Cursor Size")
            .w_full()
            .gap(6.0)
            .flex_wrap()
            .children(cards)
    }
}

/// The dialog to change the size of text.
pub fn dialog(t: &Tuna) -> Option<Dialog<Tuna>> {
    let now = t.text_size?;
    let cancel =
        Button::new("text-size-cancel", "Cancel").on_press(|t: &mut Tuna, _| t.text_size = None);
    let apply = Button::new("text-size-apply", "Apply")
        .style(ButtonStyle::Suggested)
        .on_press(|t: &mut Tuna, ev| {
            if let Some(size) = t.text_size.take() {
                t.set(ev, |s| s.set_number(interface::TEXT_SCALE, size));
            }
        });
    let content = vbox(0.0)
        .child(HeaderBar::new("Text Size").start(cancel).end(apply))
        .child(Clamp::new(
            vbox(24.0)
                .child(
                    Label::new("Use the slider to adjust the size of user interface text")
                        .dimmed()
                        .centered(),
                )
                .child(
                    PreferencesGroup::new().row(
                        SliderRow::new("text-size", "", 1.0, 2.0)
                            .value(now)
                            .step(0.01)
                            .on_change(|t: &mut Tuna, size, _| t.text_size = Some(size)),
                    ),
                )
                .child(Sample(now)),
        ));
    Some(
        Dialog::new("Text Size", content)
            .size(500.0, 360.0)
            .on_close(|t: &mut Tuna, _| t.text_size = None),
    )
}

/// Text as large as it would be.
struct Sample(f64);

impl Widget<Tuna> for Sample {
    fn build(self: Box<Self>, b: &mut Build<'_, Tuna>) -> El {
        let s = b.style;
        let mut font = s.body();
        font.size = font.size / s.prefs.text_scale * self.0 as f32;
        let sample = text("Sample text").font(font).color(s.dimmed());
        row().w_full().center().py(24.0).child(sample)
    }
}

pub fn hearing(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let on = t.settings.bool(wm_preferences::VISUAL_BELL);
    page.group(
        PreferencesGroup::new()
            .row(
                switch(t, sound::LOUDER, "Overamplification")
                    .subtitle("Allow volume to exceed 100%, with reduced sound quality"),
            )
            .widget(SoundLink),
    )
    .group(
        group("Visual Alerts")
            .description("Use a visual indication when an alert sound occurs")
            .row(switch(t, wm_preferences::VISUAL_BELL, "Visual Alerts"))
            .row(
                combo(
                    t,
                    wm_preferences::VISUAL_BELL_TYPE,
                    "Flash Area",
                    &[
                        ("fullscreen-flash", "Entire Screen"),
                        ("frame-flash", "Entire Window"),
                    ],
                )
                .enabled(on),
            ),
    )
    .group(
        PreferencesGroup::new().row(
            ButtonRow::new("flash-test", "Test Flash")
                .enabled(on)
                .on_activated(|t: &mut Tuna, _| {
                    t.bus
                        .run(vec!["canberra-gtk-play".into(), "-i".into(), "bell".into()])
                }),
        ),
    )
}

/// Points to the panel for the volume.
struct SoundLink;

impl Widget<Tuna> for SoundLink {
    fn build(self: Box<Self>, b: &mut Build<'_, Tuna>) -> El {
        let s = b.style;
        let part = |t: &'static str| text(t).font(s.body()).color(s.dimmed());
        let link = text("Sound")
            .text_decoration(rune::TextDecoration::underline(0..5))
            .key("sound-link")
            .font(s.body())
            .color(s.accent.alpha(s.dimmed().a))
            .role("link")
            .focusable(true)
            .on_press(b.press(|t: &mut Tuna, ev| t.open("sound", ev)));
        row()
            .pt(3.0)
            .child(part("System volume can be adjusted in\u{a0}"))
            .child(link)
            .child(part("\u{a0}settings"))
    }
}

/// A slider for a number that is shown the other way around, as speed for a duration.
fn reversed(t: &Tuna, key: Key, title: &str, range: (f64, f64), middle: f64) -> SliderRow<Tuna> {
    let s = &t.settings;
    SliderRow::new(id(key), title, -range.1, -range.0)
        .value(-s.number(key))
        .ends("Slow", "Fast")
        .mark(-middle)
        .visible(s.has(key))
        .enabled(s.is_writable(key))
        .on_change(move |t: &mut Tuna, value, ev| t.set(ev, |s| s.set_number(key, -value)))
}

pub fn typing(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let s = &t.settings;
    let short = ("Short", "Long");
    page.group(
        PreferencesGroup::new()
            .row(
                switch(t, a11y_apps::SCREEN_KEYBOARD, "Screen Keyboard")
                    .subtitle("Use the on-screen keyboard to type in input fields"),
            )
            .row(
                switch(t, a11y_keyboard::BY_KEYBOARD, "Enable by Keyboard")
                    .subtitle("Turn accessibility features on or off using the keyboard"),
            ),
    )
    .group(
        group("Text Cursor")
            .row(
                switch(t, interface::CURSOR_BLINK, "Cursor Blinking")
                    .subtitle("Change if the cursor blinks in text fields"),
            )
            .row(
                reversed(
                    t,
                    interface::CURSOR_BLINK_TIME,
                    "Blink Speed",
                    (100.0, 2500.0),
                    1200.0,
                )
                .enabled(s.bool(interface::CURSOR_BLINK)),
            )
            .row(EntryRow::new("blink-test", "Test Entry")),
    )
    .group(
        group("Typing Assist")
            .row(
                ExpanderRow::new("repeat-keys", "Repeat Keys")
                    .subtitle("Key presses repeat when the key is held down")
                    .bind_enable(s, keyboard::REPEAT)
                    .row(reversed(t, keyboard::INTERVAL, "Speed", (1.5, 110.0), 30.0).step(1.0))
                    .row(
                        slider(t, keyboard::DELAY, "Delay", (100.0, 2000.0), short)
                            .mark(500.0)
                            .step(10.0),
                    ),
            )
            .row(
                ExpanderRow::new("sticky-keys", "Sticky Keys")
                    .subtitle("Sequences of modifier keys act as a key combination")
                    .bind_enable(s, a11y_keyboard::STICKY)
                    .row(switch(
                        t,
                        a11y_keyboard::STICKY_OFF,
                        "Disable if two keys are pressed together",
                    ))
                    .row(switch(
                        t,
                        a11y_keyboard::STICKY_BEEP,
                        "Beep when modifier key is pressed",
                    )),
            )
            .row(
                ExpanderRow::new("slow-keys", "Slow Keys")
                    .subtitle("Delay between when a key is pressed and when it is accepted")
                    .bind_enable(s, a11y_keyboard::SLOW)
                    .row(
                        slider(
                            t,
                            a11y_keyboard::SLOW_DELAY,
                            "Acceptance Delay",
                            (0.0, 500.0),
                            short,
                        )
                        .mark(300.0)
                        .step(10.0),
                    )
                    .row(switch(
                        t,
                        a11y_keyboard::SLOW_PRESSED,
                        "Beep when a key is pressed",
                    ))
                    .row(switch(
                        t,
                        a11y_keyboard::SLOW_ACCEPTED,
                        "Beep when a key is accepted",
                    ))
                    .row(switch(
                        t,
                        a11y_keyboard::SLOW_REJECTED,
                        "Beep when a key is rejected",
                    )),
            )
            .row(
                ExpanderRow::new("bounce-keys", "Bounce Keys")
                    .subtitle("Ignore fast duplicate keypresses")
                    .bind_enable(s, a11y_keyboard::BOUNCE)
                    .row(
                        slider(
                            t,
                            a11y_keyboard::BOUNCE_DELAY,
                            "Acceptance Delay",
                            (0.0, 900.0),
                            short,
                        )
                        .mark(300.0)
                        .step(10.0),
                    )
                    .row(switch(
                        t,
                        a11y_keyboard::BOUNCE_REJECTED,
                        "Beep when a key is rejected",
                    )),
            ),
    )
}

pub fn pointing(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let s = &t.settings;
    let short = ("Short", "Long");
    let hover = SwitchRow::new(id(wm_preferences::FOCUS), "Activate Windows on Hover")
        .subtitle("Place the pointer over a window to activate it")
        .active(s.string(wm_preferences::FOCUS) != "click")
        .visible(s.has(wm_preferences::FOCUS))
        .enabled(s.is_writable(wm_preferences::FOCUS))
        .on_toggle(|t: &mut Tuna, on, ev| {
            let to = if on { "sloppy" } else { "click" };
            t.set(ev, |s| s.set_string(wm_preferences::FOCUS, to))
        });
    page.group(
        PreferencesGroup::new()
            .row(
                switch(t, a11y_keyboard::MOUSE, "Mouse Keys")
                    .subtitle("Use numeric keypad to move your mouse pointer"),
            )
            .row(
                switch(t, interface::LOCATE_POINTER, "Locate Pointer")
                    .subtitle("Reveal pointer location by pressing Left Ctrl"),
            )
            .row(hover)
            .row(
                slider(
                    t,
                    mouse::DOUBLE_CLICK,
                    "Double-Click Delay",
                    (100.0, 1000.0),
                    short,
                )
                .mark(400.0)
                .step(100.0),
            ),
    )
    .group(
        group("Click Assist")
            .row(
                ExpanderRow::new("secondary-click", "Simulated Secondary Click")
                    .subtitle("Secondary click by holding down the primary mouse button")
                    .bind_enable(s, a11y_mouse::SECONDARY_CLICK)
                    .row(
                        slider(
                            t,
                            a11y_mouse::SECONDARY_DELAY,
                            "Acceptance Delay",
                            (0.5, 3.0),
                            short,
                        )
                        .mark(1.2)
                        .step(0.1),
                    ),
            )
            .row(
                ExpanderRow::new("hover-click", "Hover Click")
                    .subtitle("Trigger a click when the pointer hovers")
                    .bind_enable(s, a11y_mouse::HOVER_CLICK)
                    .row(
                        slider(t, a11y_mouse::HOVER_DELAY, "Delay", (0.2, 3.0), short)
                            .mark(1.2)
                            .step(0.1),
                    )
                    .row(
                        slider(
                            t,
                            a11y_mouse::HOVER_THRESHOLD,
                            "Motion Threshold",
                            (0.0, 30.0),
                            ("Small", "Large"),
                        )
                        .mark(10.0)
                        .step(1.0),
                    ),
            ),
    )
}

/// The lengths of the crosshairs grow faster towards the end, up to all of the screen.
const LENGTHS: (f64, f64) = (20.0, 4095.0);

fn crosshair_length(at: f64) -> f64 {
    (LENGTHS.0 * 2f64.powf((LENGTHS.1 / LENGTHS.0).log2() * at / 100.0)).round()
}

fn crosshair_place(length: f64) -> f64 {
    ((length / LENGTHS.0).log2() / (LENGTHS.1 / LENGTHS.0).log2() * 100.0).clamp(0.0, 100.0)
}

/// One slider for the same amount of red, green and blue.
fn all_colors(t: &Tuna, keys: [Key; 3], title: &str) -> SliderRow<Tuna> {
    let s = &t.settings;
    let [red, green, blue] = keys.map(|k| s.number(k));
    SliderRow::new(id(keys[0]), title, -0.8, 0.8)
        .value(0.299 * red + 0.587 * green + 0.114 * blue)
        .ends("Low", "High")
        .mark(0.0)
        .slider_width(240.0)
        .visible(s.has(keys[0]))
        .enabled(s.is_writable(keys[0]))
        .on_change(move |t: &mut Tuna, value, ev| {
            t.set(ev, |s| keys.iter().all(|k| s.set_number(*k, value)))
        })
}

pub fn zoom(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    use a11y_magnifier as m;
    let s = &t.settings;
    let lens = s.bool(m::LENS);
    let view = ComboRow::new(
        id(m::LENS),
        "Magnifier View",
        [("lens", "Follow Mouse Cursor"), ("screen", "Screen Area")],
    )
    .selected(if lens { "lens" } else { "screen" })
    .visible(s.has(m::LENS))
    .enabled(s.is_writable(m::LENS))
    .on_select(|t: &mut Tuna, to, ev| t.set(ev, |s| s.set_bool(m::LENS, to == "lens")));
    page.group(
        PreferencesGroup::new()
            .row(
                switch(t, a11y_apps::MAGNIFIER, "Desktop Zoom")
                    .subtitle("Magnify the entire screen"),
            )
            .row(
                switch(t, magnifier::SCROLL_ZOOM, "Zoom by Scrolling")
                    .subtitle("Hold Super and scroll"),
            ),
    )
    .group(
        group("Magnifier")
            .row(spin(t, m::FACTOR, "Magnification Factor", (1.0, 20.0)).step(0.25, 2))
            .row(view)
            .row(switch(t, m::EDGES, "Extend Outside Screen Edges").enabled(!lens))
            .row(
                combo(
                    t,
                    m::AREA,
                    "Screen Area",
                    &[
                        ("full-screen", "Full Screen"),
                        ("top-half", "Top Half"),
                        ("bottom-half", "Bottom Half"),
                        ("left-half", "Left Half"),
                        ("right-half", "Right Half"),
                    ],
                )
                .enabled(!lens),
            )
            .row(
                combo(
                    t,
                    m::FOLLOW,
                    "Follow Behavior",
                    &[
                        ("proportional", "Moves with Contents"),
                        ("push", "Pushes Contents Around"),
                        ("centered", "Remains Centered"),
                    ],
                )
                .enabled(!lens),
            ),
    )
    .group(
        group("Crosshairs").row(
            ExpanderRow::new("crosshairs", "Crosshair Lines")
                .subtitle("Mark the cursor location in the magnifier region using lines")
                .bind_enable(s, m::CROSS)
                .row(
                    SwitchRow::new(id(m::CROSS_CLIP), "Overlap Mouse Cursor")
                        .bind_inverted(s, m::CROSS_CLIP),
                )
                .row(
                    slider(
                        t,
                        m::CROSS_THICKNESS,
                        "Thickness",
                        (1.0, 100.0),
                        ("Thin", "Thick"),
                    )
                    .mark(8.0)
                    .step(1.0)
                    .slider_width(240.0),
                )
                .row(
                    SliderRow::new(id(m::CROSS_LENGTH), "Length", 0.0, 100.0)
                        .value(crosshair_place(s.number(m::CROSS_LENGTH)))
                        .ends("Short", "Long")
                        .mark(20.0)
                        .slider_width(240.0)
                        .visible(s.has(m::CROSS_LENGTH))
                        .enabled(s.is_writable(m::CROSS_LENGTH))
                        .on_change(|t: &mut Tuna, at, ev| {
                            t.set(ev, |s| s.set_number(m::CROSS_LENGTH, crosshair_length(at)))
                        }),
                )
                .row(crate::panels::color(t, m::CROSS_COLOR, "Color")),
        ),
    )
    .group(
        group("Color Filters")
            .row(switch(t, m::INVERT, "Inverted").subtitle("Invert colors in the magnifier region"))
            .row(all_colors(
                t,
                [m::BRIGHTNESS_RED, m::BRIGHTNESS_GREEN, m::BRIGHTNESS_BLUE],
                "Brightness",
            ))
            .row(all_colors(
                t,
                [m::CONTRAST_RED, m::CONTRAST_GREEN, m::CONTRAST_BLUE],
                "Contrast",
            ))
            .row(
                slider(t, m::SATURATION, "Color", (0.0, 1.0), ("None", "Full")).slider_width(240.0),
            ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crosshairs_reach_the_edges() {
        assert_eq!(crosshair_length(0.0), 20.0);
        assert_eq!(crosshair_length(100.0), 4095.0);
        assert!((crosshair_place(crosshair_length(35.0)) - 35.0).abs() < 0.5);
        assert_eq!(crosshair_place(4096.0), 100.0);
    }
}
