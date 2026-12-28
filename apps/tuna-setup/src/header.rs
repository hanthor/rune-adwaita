use adw::prelude::*;

use crate::Setup;

pub fn page_header(icon: &str, title: &str, subtitle: &str) -> Container<Setup> {
    let words = vbox::<Setup>(6.0)
        .child(Label::new(title).style(LabelStyle::Title1).centered())
        .child(Label::new(subtitle).centered());
    vbox::<Setup>(18.0)
        .centered()
        .child(Image::new(icon).size(96.0).dimmed())
        .child(words)
}
