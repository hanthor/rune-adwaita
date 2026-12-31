//! A chat window with invented rooms and messages, over [`ListView`]:
//! `cargo run -p rune-adwaita --example chat`.

use std::collections::VecDeque;

use adw::prelude::*;

const PEOPLE: [&str; 6] = [
    "Ada Moss",
    "Ben Tide",
    "Cleo Park",
    "Dev Rao",
    "Eli Frost",
    "Fay Wren",
];
const WORDS: [&str; 6] = [
    "Morning!",
    "The new list only builds the rows you can see.",
    "Lunch at one?",
    "I pushed the branch. Could someone look at the second commit before the release, \
     the one that changes how heights are measured?",
    "Sounds good.",
    "Tide tables are on the wall by the kettle, as ever.",
];

struct Room {
    id: String,
    name: String,
    last: String,
    unread: u32,
}

struct Message {
    id: String,
    who: usize,
    text: String,
}

struct Chat {
    rooms: Vec<Room>,
    /// Changes when rooms move.
    order: u64,
    room: Option<String>,
    messages: VecDeque<Message>,
    /// How many older messages have been loaded.
    older: usize,
    draft: String,
    away: bool,
}

fn message(id: String, i: usize) -> Message {
    Message {
        id,
        who: i % PEOPLE.len(),
        text: WORDS[(i * 7 + i / 5) % WORDS.len()].into(),
    }
}

impl Chat {
    fn new() -> Self {
        let rooms = (0..2400).map(|i| Room {
            id: format!("!room{i}"),
            name: format!("{} {}", ["Harbour", "Reef", "Kelp", "Dune"][i % 4], i + 1),
            last: WORDS[i % WORDS.len()].into(),
            unread: if i % 9 == 1 { (i % 5) as u32 + 1 } else { 0 },
        });
        Self {
            rooms: rooms.collect(),
            order: 0,
            room: Some("!room0".into()),
            messages: (0..300).map(|i| message(format!("$m{i}"), i)).collect(),
            older: 0,
            draft: String::new(),
            away: false,
        }
    }

    fn load_older(&mut self) {
        // A history that ends, so that a short room doesn't load for ever.
        if self.older >= 1000 {
            return;
        }
        for _ in 0..30 {
            self.older += 1;
            let id = format!("$old{}", self.older);
            self.messages.push_front(message(id, self.older));
        }
    }

    fn send(&mut self, ev: &mut Event<'_>) {
        if self.draft.trim().is_empty() {
            return;
        }
        let id = format!("$sent{}", self.messages.len());
        self.messages.push_back(Message {
            id,
            who: 0,
            text: std::mem::take(&mut self.draft),
        });
        // The room with the news goes to the top.
        if let Some(i) = self
            .rooms
            .iter()
            .position(|r| Some(&r.id) == self.room.as_ref())
        {
            let room = self.rooms.remove(i);
            self.rooms.insert(0, room);
            self.order += 1;
        }
        ev.scroll_to_bottom("timeline");
    }

    fn rooms(&self) -> ListView<Self> {
        ListView::new(
            "rooms",
            self.rooms.len(),
            |c: &Chat, i| c.rooms[i].id.as_str().into(),
            |c: &Chat, row| {
                let room = &c.rooms[row.index];
                let words = vbox(2.0)
                    .expand()
                    .child(Label::new(room.name.clone()).style(LabelStyle::Heading))
                    .child(Label::new(preview(&room.last)).dimmed());
                let mut line = hbox(10.0)
                    .child(Avatar::new(32.0, room.name.clone()))
                    .child(words);
                if room.unread > 0 {
                    line = line.child(Label::new(format!("({})", room.unread)));
                }
                line
            },
        )
        .label("Rooms")
        .estimated_row_height(52.0)
        .revision(self.order)
        .row_names(|c: &Chat, i| c.rooms[i].name.as_str().into())
        .navigation_sidebar()
        .selected(self.room.clone())
        .on_select(|c: &mut Chat, id, ev| {
            c.room = Some(id);
            ev.show_content(true);
        })
        .context_menu(|c: &Chat, id| {
            let id = id.to_owned();
            let unread = c.rooms.iter().any(|r| r.id == id && r.unread > 0);
            let menu = Menu::new();
            if !unread {
                return menu;
            }
            menu.item("Mark as Read", move |c: &mut Chat, _| {
                for room in c.rooms.iter_mut().filter(|r| r.id == id) {
                    room.unread = 0;
                }
            })
        })
    }

    fn timeline(&self) -> ListView<Self> {
        ListView::new(
            "timeline",
            self.messages.len(),
            |c: &Chat, i| c.messages[i].id.as_str().into(),
            |c: &Chat, row| {
                let m = &c.messages[row.index];
                let words = vbox(2.0)
                    .expand()
                    .child(Label::new(PEOPLE[m.who]).style(LabelStyle::Heading))
                    .child(Label::new(m.text.clone()));
                hbox(10.0)
                    .child(Avatar::new(32.0, PEOPLE[m.who]))
                    .child(words)
            },
        )
        .label("Messages")
        .estimated_row_height(56.0)
        .stick_to_bottom()
        .on_reach_start(Chat::load_older)
        .on_at_bottom(|c: &mut Chat, at| c.away = !at)
        .context_menu(|_, id| {
            let id = id.to_owned();
            Menu::new().item("Delete", move |c: &mut Chat, _| {
                c.messages.retain(|m| m.id != id);
            })
        })
    }
}

fn preview(text: &str) -> String {
    match text.char_indices().nth(24) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.into(),
    }
}

impl App for Chat {
    fn view(&self, _: &ViewCx) -> Window<Self> {
        let name = self.room.as_ref().and_then(|id| {
            let room = self.rooms.iter().find(|r| &r.id == id)?;
            Some(room.name.clone())
        });
        let composer = Entry::new("composer", "Message", self.draft.clone())
            .placeholder("Send a message")
            .on_change(|c: &mut Chat, text, _| c.draft = text)
            .on_activate(Chat::send);
        let mut page = Page::fill(name.unwrap_or_default(), self.timeline()).bottom_bar(composer);
        if self.away {
            page = page.header_end(
                Button::icon("latest", "go-bottom-symbolic", "Jump to Latest")
                    .on_press(|_: &mut Chat, ev| ev.scroll_to_bottom("timeline")),
            );
        }
        Window::new(page).sidebar(Sidebar::new("Chats").body(self.rooms()))
    }
}

fn main() {
    Application::<Chat>::new("io.github.hanthor.RuneAdwaitaChat", "Chat")
        .size(900.0, 640.0)
        .scenes(&[
            // A room far down the list, which scrolls there.
            ("far", |s| s.app.room = Some("!room1200".into())),
        ])
        .run(|_| Chat::new());
}
