use adw::ui::Ui;

use crate::i18n;

const FILES: [&str; 29] = [
    include_str!("../data/ui/tuna-setup.blp"),
    include_str!("../data/ui/shims.blp"),
    include_str!("../data/ui/network.blp"),
    include_str!("../data/ui/account.blp"),
    include_str!("../data/ui/gis-page-header.ui"),
    include_str!("../data/ui/gis-welcome-page.ui"),
    include_str!("../data/ui/gis-language-page.ui"),
    include_str!("../data/ui/gis-welcome-widget.ui"),
    include_str!("../data/ui/language-chooser.ui"),
    include_str!("../data/ui/gis-keyboard-page.ui"),
    include_str!("../data/ui/input-chooser.ui"),
    include_str!("../data/ui/gis-network-page.ui"),
    include_str!("../data/ui/gis-privacy-page.ui"),
    include_str!("../data/ui/gis-timezone-page.ui"),
    include_str!("../data/ui/gis-bubble-widget.ui"),
    include_str!("../data/ui/gis-software-page.ui"),
    include_str!("../data/ui/gis-account-page.ui"),
    include_str!("../data/ui/gis-account-page-local.ui"),
    include_str!("../data/ui/gis-account-page-enterprise.ui"),
    include_str!("../data/ui/gis-account-avatar-chooser.ui"),
    include_str!("../data/ui/gis-password-page.ui"),
    include_str!("../data/ui/gis-parental-controls-page.ui"),
    include_str!("../data/ui/gis-online-accounts-page.ui"),
    include_str!("../data/ui/gis-ai-assistant-page.ui"),
    include_str!("../data/ui/gis-summary-page.ui"),
    include_str!("../data/ui/offline.blp"),
    include_str!("../data/ui/tailscale.blp"),
    include_str!("../data/ui/phone.blp"),
    include_str!("../data/ui/overlay.blp"),
];

pub fn load() -> Ui {
    let mut ui = Ui::parse(FILES).expect("the interface files are part of the app");
    ui.translate(|text| Some(i18n::tr(text)).filter(|found| found != text));
    fill_page_headers(&mut ui);
    ui
}

/// GisPageHeader's C code copies its properties into the labels and icon of its template.
pub fn fill_page_headers(ui: &mut Ui) {
    for header in ui.instances("GisPageHeader") {
        let title = i18n::tr(&ui.string(&header, "title"));
        let subtitle = i18n::tr(&ui.string(&header, "subtitle"));
        let icon = ui.string(&header, "icon-name");
        let show_icon = !icon.is_empty() && ui.get(&header, "show-icon") != Some(false.into());
        ui.set(&format!("{header}/title"), "label", title);
        ui.set(&format!("{header}/subtitle"), "label", subtitle.clone());
        ui.set(
            &format!("{header}/subtitle"),
            "visible",
            !subtitle.is_empty(),
        );
        ui.set(&format!("{header}/icon"), "icon-name", icon);
        ui.set(&format!("{header}/icon"), "visible", show_icon);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_class_is_drawn() {
        let ui = super::load()
            .painter("CcTimezoneMap", |_| adw::rune::el())
            .painter("GisBubbleWidget", |_| adw::rune::el())
            .painter("QrCode", |_| adw::rune::el());
        assert!(ui.unsupported().is_empty(), "{:?}", ui.unsupported());
    }

    #[test]
    fn page_headers_show_their_titles() {
        let ui = super::load();
        assert_eq!(ui.string("privacy/header/title", "label"), "Privacy");
    }
}
