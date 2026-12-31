//! What a frame of a long `ListView` costs. Times depend on the computer, so this only prints:
//! `cargo test --release -p rune-adwaita --test list_cost -- --ignored --nocapture`

use std::time::Instant;

use adw::prelude::*;
use adw::testing::Tester;

const SIZE: (f32, f32) = (360.0, 720.0);
const TEXT: [&str; 4] = [
    "Morning!",
    "Lunch at one?",
    "The new list only builds the rows you can see, however many there are.",
    "I pushed the branch. Could someone look at the second commit before the release, the one \
     that changes how heights are measured?",
];

struct Chat {
    rows: Vec<(String, usize)>,
    revision: u64,
    versioned: bool,
    typing: u32,
}

fn chat(rows: usize, versioned: bool) -> Chat {
    Chat {
        rows: (0..rows).map(|i| (format!("!room{i}"), i % 4)).collect(),
        revision: 0,
        versioned,
        typing: 0,
    }
}

impl App for Chat {
    fn view(&self, _: &ViewCx) -> Window<Self> {
        let list = ListView::new(
            "rooms",
            self.rows.len(),
            |c: &Chat, i| c.rows[i].0.as_str().into(),
            |c: &Chat, row| {
                let (id, words) = &c.rows[row.index];
                let words = vbox(2.0)
                    .expand()
                    .child(Label::new(id.clone()).style(LabelStyle::Heading))
                    .child(Label::new(TEXT[*words]).dimmed());
                hbox(10.0).child(Avatar::new(32.0, id.clone())).child(words)
            },
        )
        .estimated_row_height(64.0)
        .navigation_sidebar()
        .on_select(|_, _, _| {});
        let list = if self.versioned {
            list.revision(self.revision)
        } else {
            list
        };
        Window::new(Page::fill(format!("Rooms {}", self.typing), list))
    }
}

/// Times `frames` of: what `change` does, and the frame that shows it.
fn measure(t: &mut Tester<Chat>, what: &str, frames: usize, change: impl Fn(&mut Tester<Chat>)) {
    let mut times = Vec::new();
    for _ in 0..frames {
        let start = Instant::now();
        change(t);
        t.runtime().frame(1.0 / 60.0);
        times.push(start.elapsed().as_secs_f64() * 1000.0);
        // Not timed: what is built over later frames.
        for _ in 0..4 {
            t.runtime().frame(1.0 / 60.0);
        }
    }
    times.sort_by(f64::total_cmp);
    let at = |part: f64| times[((times.len() - 1) as f64 * part) as usize];
    println!(
        "  {what:<40} median {:7.3} ms   p95 {:7.3} ms   max {:7.3} ms",
        at(0.5),
        at(0.95),
        at(1.0)
    );
}

fn act(t: &mut Tester<Chat>, f: impl FnOnce(&mut Chat, &mut Event<'_>)) {
    t.runtime().update(|s, tx| s.act(tx, f));
}

#[test]
#[ignore = "a measurement, not a test"]
fn frame_and_layout_cost() {
    for rows in [2400, 50_000] {
        for versioned in [false, true] {
            let start = Instant::now();
            let mut t = Tester::new(chat(rows, versioned), SIZE);
            let first = start.elapsed().as_secs_f64() * 1000.0;
            t.settle();
            t.settle();
            // Each notch then moves at once, within the frame that is timed.
            t.runtime().set_wheel_glide(false);
            let all = t.runtime().elements().into_iter();
            let built = all.filter(|e| e.role == "option").count();
            println!(
                "{rows} rows, {}: {built} rows mounted, first frames {first:.1} ms",
                if versioned {
                    "with revision"
                } else {
                    "no revision"
                }
            );
            measure(&mut t, "update elsewhere in the window", 200, |t| {
                act(t, |c, _| c.typing += 1)
            });
            measure(&mut t, "a row's text changes", 200, |t| {
                act(t, |c, _| c.rows[2].1 = (c.rows[2].1 + 1) % 4)
            });
            measure(&mut t, "a row moves to the top", 100, |t| {
                act(t, |c, _| {
                    let row = c.rows.remove(c.rows.len() / 2);
                    c.rows.insert(0, row);
                    c.revision += 1;
                })
            });
            let top = |t: &mut Tester<Chat>| {
                let all = t.runtime().elements().into_iter();
                let mut rows = all.filter(|e| e.role == "option" && e.rect[1] >= 0.0);
                rows.next().and_then(|e| e.key)
            };
            let before = top(&mut t);
            measure(&mut t, "scroll one notch of the wheel", 300, |t| {
                t.runtime().wheel(180.0, 360.0, -100.0);
            });
            assert_ne!(before, top(&mut t), "the wheel scrolled");
            measure(&mut t, "jump to a row not built yet", 40, |t| {
                act(t, |c, ev| {
                    c.typing += 1;
                    let i = (c.typing as usize * 997) % c.rows.len();
                    let id = c.rows[i].0.clone();
                    ev.tx.instant();
                    ev.scroll_to_item("rooms", &id);
                })
            });
            measure(&mut t, "30 rows arrive above", 40, |t| {
                act(t, |c, _| {
                    let n = c.rows.len();
                    let new = (0..30).map(|i| (format!("$old{}", n + i), i % 4));
                    c.rows.splice(0..0, new);
                    c.revision += 1;
                })
            });
        }
    }
}
