//! Answers BlueZ's questions while a device is paired: codes to show, compare or type.

use std::cell::RefCell;

use adw::prelude::*;
use gio::glib::{self, Variant, prelude::*};

use crate::Tuna;
use crate::bus::{BLUEZ, Bus, Call, path};

pub const PATH: &str = "/org/tunaos/Settings/BluetoothAgent";
const MANAGER: &str = "org.bluez.AgentManager1";
const INTERFACE: &str = r#"<node><interface name="org.bluez.Agent1">
<method name="Release"/>
<method name="RequestPinCode"><arg type="o" direction="in"/><arg type="s" direction="out"/></method>
<method name="DisplayPinCode"><arg type="o" direction="in"/><arg type="s" direction="in"/></method>
<method name="RequestPasskey"><arg type="o" direction="in"/><arg type="u" direction="out"/></method>
<method name="DisplayPasskey"><arg type="o" direction="in"/><arg type="u" direction="in"/><arg type="q" direction="in"/></method>
<method name="RequestConfirmation"><arg type="o" direction="in"/><arg type="u" direction="in"/></method>
<method name="RequestAuthorization"><arg type="o" direction="in"/></method>
<method name="AuthorizeService"><arg type="o" direction="in"/><arg type="s" direction="in"/></method>
<method name="Cancel"/>
</interface></node>"#;

/// A question about the device being paired.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// The device shows a code: is it this one?
    Confirm(String),
    /// Type this code on the device.
    Show(String),
    /// Type the code the device shows or comes with.
    Pin(String),
    /// The same, but only a number will do.
    Passkey(String),
    /// Pair at all?
    Allow,
}

thread_local! {
    /// The question BlueZ is waiting on. Lives on the bus thread.
    static WAITING: RefCell<Option<gio::DBusMethodInvocation>> = const { RefCell::new(None) };
}

/// Answers the waiting question; none refuses. Runs on the bus thread.
pub fn reply(answer: Option<Option<Variant>>) {
    if let Some(waiting) = WAITING.take() {
        match answer {
            Some(value) => waiting.return_value(value.as_ref()),
            None => waiting.return_dbus_error("org.bluez.Error.Rejected", "Refused"),
        }
    }
}

/// What BlueZ calls.
pub fn serve(
    bus: &gio::DBusConnection,
    handle: &Handle<Tuna>,
) -> Result<gio::RegistrationId, glib::Error> {
    let node = gio::DBusNodeInfo::for_xml(INTERFACE)?;
    let interface = node
        .lookup_interface("org.bluez.Agent1")
        .expect("it is in the text above");
    let handle = handle.clone();
    bus.register_object(PATH, &interface)
        .method_call(move |_, _, _, _, method, args, call| {
            let ask = read(method, &args);
            if waits(&ask) {
                reply(None);
                WAITING.set(Some(call));
            } else {
                call.return_value(None);
            }
            handle.update(move |t, _| t.bluetooth.ask = ask);
        })
        .build()
}

/// Whether BlueZ waits for an answer, rather than for the code to be typed on the device.
fn waits(ask: &Option<Ask>) -> bool {
    !matches!(ask, None | Some(Ask::Show(_)))
}

fn read(method: &str, args: &Variant) -> Option<Ask> {
    let number = || Some(format!("{:06}", args.try_child_value(1)?.get::<u32>()?));
    match method {
        "RequestPinCode" => Some(Ask::Pin(String::new())),
        "RequestPasskey" => Some(Ask::Passkey(String::new())),
        "DisplayPinCode" => Some(Ask::Show(args.try_child_value(1)?.get()?)),
        "DisplayPasskey" => Some(Ask::Show(number()?)),
        "RequestConfirmation" => Some(Ask::Confirm(number()?)),
        "RequestAuthorization" | "AuthorizeService" => Some(Ask::Allow),
        _ => None,
    }
}

/// Makes BlueZ ask this app about what it pairs.
pub fn register(bus: &Bus) {
    let call = Call::new(BLUEZ, "/org/bluez", MANAGER, "RegisterAgent");
    // It refuses a second time, and then the first still holds.
    bus.call(call.args((path(PATH), "KeyboardDisplay")), |_, _, _| {});
}

/// The question, as a dialog about `device`.
pub fn dialog(ask: &Ask, device: &str) -> Dialog<Tuna> {
    fn end(t: &mut Tuna, answer: Option<Option<Variant>>) {
        t.bluetooth.ask = None;
        t.bus.answer(answer);
    }
    let code =
        |code: &str| PreferencesGroup::new().row(ActionRow::new("pair-code", "Code").value(code));
    let yes = |label: &str, on: bool, answer: Option<Variant>| {
        PreferencesGroup::new().row(
            ButtonRow::new("pair-yes", label)
                .enabled(on)
                .on_activated(move |t: &mut Tuna, _| end(t, Some(answer.clone()))),
        )
    };
    let field = |text: &str| {
        EntryRow::new("pair-pin", "PIN")
            .text(text)
            .on_change(|t: &mut Tuna, typed, _| {
                if let Some(Ask::Pin(text) | Ask::Passkey(text)) = &mut t.bluetooth.ask {
                    *text = typed;
                }
            })
    };
    let about = |text: String| PreferencesGroup::new().description(text);
    let groups = match ask {
        Ask::Confirm(number) => vec![
            about(format!("Check that “{device}” shows the same code.")),
            code(number),
            yes("The Codes Match", true, None),
        ],
        Ask::Show(number) => vec![
            about(format!(
                "Type this code on “{device}”, then press Enter there."
            )),
            code(number),
        ],
        Ask::Pin(text) => vec![
            about(format!(
                "Type the PIN that “{device}” shows or came with. It is often 0000."
            )),
            PreferencesGroup::new().row(field(text)),
            yes(
                "Pair",
                !text.is_empty(),
                Some((text.as_str(),).to_variant()),
            ),
        ],
        Ask::Passkey(text) => {
            let number = text.parse::<u32>().ok().filter(|n| *n <= 999_999);
            vec![
                about(format!("Type the number that “{device}” shows.")),
                PreferencesGroup::new().row(field(text)),
                yes("Pair", number.is_some(), number.map(|n| (n,).to_variant())),
            ]
        }
        Ask::Allow => vec![
            about(format!("“{device}” wants to pair.")),
            yes("Pair", true, None),
        ],
    };
    Dialog::preferences("Pair Bluetooth Device", groups)
        .size(420.0, 0.0)
        .on_close(|t: &mut Tuna, _| end(t, None))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn questions_are_understood() {
        let device = path("/org/bluez/hci0/dev_2");
        let ask = |method, args: Variant| read(method, &args);
        let confirm = ask("RequestConfirmation", (device.clone(), 42u32).to_variant());
        assert_eq!(confirm, Some(Ask::Confirm("000042".into())));
        let typed = ask(
            "DisplayPasskey",
            (device.clone(), 123_456u32, 0u16).to_variant(),
        );
        assert!(!waits(&typed), "that is typed on the device");
        assert_eq!(typed, Some(Ask::Show("123456".into())));
        assert_eq!(ask("Cancel", ().to_variant()), None);
        assert!(waits(&ask("RequestPinCode", (device,).to_variant())));
        assert!(gio::DBusNodeInfo::for_xml(INTERFACE).is_ok());
    }
}
