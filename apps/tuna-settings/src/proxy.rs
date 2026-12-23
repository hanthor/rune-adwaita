//! The network proxy, inside the Network panel.

use adw::prelude::*;

use crate::Tuna;
use crate::keys::{proxy, proxy_ftp, proxy_http, proxy_https, proxy_socks};
use crate::panels::id;

/// What the Network panel says about it.
pub fn state(t: &Tuna) -> &'static str {
    match t.settings.string(proxy::MODE).as_str() {
        "auto" => "Automatic",
        "manual" => "Manual",
        _ => "Off",
    }
}

pub fn page(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let s = &t.settings;
    let mode = s.string(proxy::MODE);
    let on = mode == "auto" || mode == "manual";
    let manual = mode == "manual";
    let page = page
        .group(
            PreferencesGroup::new().row(
                SwitchRow::new("proxy-on", "Network Proxy")
                    .visible(s.has(proxy::MODE))
                    .enabled(s.is_writable(proxy::MODE))
                    .active(on)
                    .on_toggle(|t: &mut Tuna, on, ev| {
                        // Manual again if its servers are still there.
                        let known = !t.settings.string(proxy_http::HOST).is_empty();
                        let mode = match (on, known) {
                            (false, _) => "none",
                            (true, true) => "manual",
                            (true, false) => "auto",
                        };
                        t.set(ev, |s| s.set_string(proxy::MODE, mode));
                    }),
            ),
        )
        .group(
            PreferencesGroup::new().enabled(on).row(
                ComboRow::new(
                    id(proxy::MODE),
                    "Configuration",
                    [("auto", "Automatic"), ("manual", "Manual")],
                )
                .bind(s, proxy::MODE)
                .selected(if manual { "manual" } else { "auto" }),
            ),
        );
    match manual {
        false => page.group(
            PreferencesGroup::new()
                .enabled(on)
                .row(EntryRow::new(id(proxy::URL), "Configuration URL").bind(s, proxy::URL))
                .widget(vbox(0.0).margin(0.0, 6.0).child(
                    Label::new(
                        "Web Proxy Autodiscovery is used when a Configuration URL is not provided. \
                         This is not recommended for untrusted public networks.",
                    )
                    .dimmed(),
                )),
        ),
        true => {
            let servers = [
                ("HTTP Proxy", proxy_http::HOST, proxy_http::PORT),
                ("HTTPS Proxy", proxy_https::HOST, proxy_https::PORT),
                ("FTP Proxy", proxy_ftp::HOST, proxy_ftp::PORT),
                ("SOCKS Proxy", proxy_socks::HOST, proxy_socks::PORT),
            ];
            let page = servers.into_iter().fold(page, |page, (title, host, port)| {
                page.group(
                    PreferencesGroup::new()
                        .title(title)
                        .row(EntryRow::new(id(host), "Host").bind(s, host))
                        .row(SpinRow::new(id(port), "Port", 0.0, 65535.0).bind(s, port)),
                )
            });
            page.group(
                PreferencesGroup::new().row(
                    EntryRow::new(id(proxy::IGNORE), "Ignored Hosts")
                        .visible(s.has(proxy::IGNORE))
                        .enabled(s.is_writable(proxy::IGNORE))
                        .text(s.strings(proxy::IGNORE).join(", "))
                        .on_apply(|t: &mut Tuna, text, ev| {
                            let hosts = text.split([',', ' ']).filter(|h| !h.is_empty());
                            let hosts: Vec<_> = hosts.map(str::to_owned).collect();
                            t.set(ev, |s| s.set_strings(proxy::IGNORE, &hosts));
                        }),
                ),
            )
        }
    }
}
