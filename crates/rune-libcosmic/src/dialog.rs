use std::rc::Rc;

use rune::{Color, El, Shadow, col, el, row};
use rune_desktop::{Action, App, Build, Event, Shell};

use crate::style::{RADIUS, Style, space};

/// A card over the window (`cosmic::widget::dialog`): a picture, a title, words and controls,
/// and the answers at the end.
pub struct Dialog<A> {
    title: String,
    body: String,
    icon: Option<El>,
    content: Vec<El>,
    answers: Vec<El>,
    urgent: bool,
    on_close: Action<A>,
}

impl<A: App> Dialog<A> {
    /// A dialog that says `body` under its title.
    pub fn new(title: impl Into<String>, body: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            body: body.into(),
            icon: None,
            content: Vec::new(),
            answers: Vec::new(),
            urgent: false,
            on_close: Rc::new(|_, _| {}),
        }
    }

    /// A picture at the start.
    pub fn icon(mut self, icon: El) -> Self {
        self.icon = Some(icon);
        self
    }

    /// What is under the words.
    pub fn control(mut self, content: El) -> Self {
        self.content.push(content);
        self
    }

    /// The buttons, the one that goes on last.
    pub fn answers(mut self, answers: impl IntoIterator<Item = El>) -> Self {
        self.answers.extend(answers);
        self
    }

    /// Asks something that has to be answered, which screen readers read out.
    pub fn urgent(mut self) -> Self {
        self.urgent = true;
        self
    }

    /// Runs `f` when Escape is pressed. The app must then stop drawing the dialog.
    pub fn on_close(mut self, f: impl Fn(&mut A, &mut Event<'_>) + 'static) -> Self {
        self.on_close = Rc::new(f);
        self
    }

    /// Draws it over what else there is.
    pub fn build(self, b: &mut Build<'_, A>) {
        let s = Style::of(b.look);
        let title = s.text(self.title.clone(), s.title3()).color(s.title);
        let words = col().grow(1.0).shrink().min_w(0.0).gap(space::XXS);
        let words = words
            .child(title.a11y_hidden())
            .child(s.text(self.body, s.body()));
        let top = row().w_full().gap(space::S).items_start();
        let top = top.children(self.icon).child(words);
        let foot = row().w_full().justify_end().gap(space::XXS);
        let panel = col()
            .w(500.0_f32.min(b.width - space::L))
            .max_h(b.height - space::L)
            .padding(space::M)
            .gap(space::M)
            .radius(2.0 * RADIUS)
            .fill(s.component)
            .border(1.0, s.divider)
            .box_shadow(Shadow {
                x: 0.0,
                y: 8.0,
                blur: 32.0,
                spread: 0.0,
                color: Color::BLACK.alpha(0.4),
                inset: false,
            })
            .child(top)
            .children(self.content)
            .child(foot.children(self.answers));
        let close = self.on_close;
        let dialog = match self.urgent {
            true => rune_headless::Dialog::alert("dialog"),
            false => rune_headless::Dialog::new("dialog").click_outside(false),
        };
        dialog
            .open(true)
            .label(self.title)
            .scrim(el().fill(Color::BLACK.alpha(0.5)))
            .content(panel)
            .on_close_tx(move |shell: &mut Shell<A>, tx| {
                shell.act(tx, |app, ev| close(app, ev));
            })
            .build(&mut b.overlays);
    }
}
