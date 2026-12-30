use rune::text::fonts;
use rune::{Color, El, Tx, col, el, row, text};

use crate::icon::{symbolic, use_theme};
use crate::style::{HEADER_HEIGHT, Style};
use crate::{App, Application, Build, Shell};

/// Starts an app with elementary's fonts and the header bar of [`window`]. `id` is a reverse-DNS
/// name matching the app's desktop file.
pub fn application<A: App>(id: impl Into<String>, title: impl Into<String>) -> Application<A> {
    use_theme();
    add_bold();
    Application::new(id, title)
        .families("Inter", "Roboto Mono, DejaVu Sans Mono, ui-monospace")
        .titlebar(HEADER_HEIGHT)
}

/// Rune comes with Inter, but not in bold. Takes that from the installed font.
fn add_bold() {
    let files = fonts::system_fonts::installed_family_files("Inter");
    let bold = files
        .iter()
        .find(|f| f.file_stem().is_some_and(|name| name == "Inter-Bold"));
    if let Some(font) = bold.and_then(|file| std::fs::read(file).ok()) {
        rune::text::add_font(font);
    }
}

/// The whole window: a header bar with `title`, then `content`, then what was put in
/// [`Build::overlays`]. An app's `view` returns this.
pub fn window<A: App>(b: &mut Build<'_, A>, title: &str, content: El) -> El {
    use_theme();
    let s = Style::new(b.look);
    b.foreground(s.fg);
    b.focus_ring(2.0, 0.0, s.focus());
    b.press_on_return();
    let content = col().w_full().grow(1.0).shrink().min_h(0.0).child(content);
    col()
        .w_full()
        .h_full()
        .fill(s.background)
        .child(header(b, &s, title))
        .child(content)
}

fn header<A: App>(b: &Build<'_, A>, s: &Style, title: &str) -> El {
    // The light under dark ink, or the dark under light ink.
    let etched = match s.look.dark {
        true => Color::BLACK.alpha(0.67),
        false => Color::WHITE.alpha(0.5),
    };
    let ink = if b.focused { s.fg } else { s.dim() };
    let button = |key: &'static str, icon: &str, label: &'static str| {
        let shade = symbolic(icon, 16.0, etched).absolute(5.0, 6.0);
        row()
            .key(key)
            .size(HEADER_HEIGHT, HEADER_HEIGHT)
            .center()
            .role("button")
            .label(label)
            .hover(s.tint(0.05))
            .press(s.tint(0.1))
            .child(shade)
            .child(symbolic(icon, 16.0, ink))
    };
    let close = button("window-close", "window-close-symbolic", "Close").on_press(b.close());
    let (icon, label) = match b.maximized {
        true => ("window-restore-symbolic", "Restore"),
        false => ("window-maximize-symbolic", "Maximize"),
    };
    let maximize = button("window-maximize", icon, label)
        .on_press(|_: &mut Shell<A>, tx: &mut Tx| tx.toggle_maximized());
    // GTK rounds the place of a text down, and Rune up.
    let title = text(title.to_owned())
        .font(s.bold())
        .color(ink)
        .text_shadow(0.0, 1.0, 0.0, etched)
        .truncate()
        .offset(0.0, -1.0);
    let title = row()
        .pin(Some(38.0), Some(0.0), Some(38.0), Some(0.0))
        .center()
        .child(title);
    let bar = el()
        .w_full()
        .h(HEADER_HEIGHT)
        .fill(s.titlebar)
        .window_drag()
        .child(title)
        .child(close.absolute(0.0, 0.0))
        .child(maximize.pin(None, Some(0.0), Some(0.0), None));
    s.lit(bar)
}

#[cfg(test)]
mod tests {
    use crate::rune::{El, col};
    use crate::testing::Tester;
    use crate::{App, Build, Event, window};

    /// Says no to closing, and counts how often it was asked.
    struct Busy(u32);

    impl App for Busy {
        fn view(&self, b: &mut Build<'_, Self>) -> El {
            window(b, "Busy", col())
        }

        fn may_close(&mut self, _: &mut Event<'_>) -> bool {
            self.0 += 1;
            false
        }
    }

    #[test]
    fn the_close_button_asks_the_app() {
        let mut t = Tester::new(Busy(0), (600.0, 400.0));
        assert!(t.reads("Busy"));
        t.click("window-close");
        assert_eq!(t.app().0, 1);
    }
}
