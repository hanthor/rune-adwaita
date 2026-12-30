use gio::glib::{self, Variant, prelude::*};

const TIMEOUT_MS: i32 = 5_000;

#[derive(Clone, Copy)]
pub enum Side {
    System,
    Session,
}

pub struct Call<'a> {
    pub side: Side,
    pub name: &'a str,
    pub path: &'a str,
    pub interface: &'a str,
    pub method: &'a str,
}

fn connection(side: Side) -> Result<gio::DBusConnection, glib::Error> {
    let bus = match side {
        Side::System => gio::BusType::System,
        Side::Session => gio::BusType::Session,
    };
    gio::bus_get_sync(bus, gio::Cancellable::NONE)
}

pub fn call(call: &Call<'_>, args: Option<&Variant>) -> Result<Variant, String> {
    call_within(call, args, TIMEOUT_MS, None).map_err(|e| e.message().to_owned())
}

/// [`call`] for what takes its time: it can be given up, and its error tells what kind it is.
pub fn call_within(
    call: &Call<'_>,
    args: Option<&Variant>,
    timeout_ms: i32,
    cancellable: Option<&gio::Cancellable>,
) -> Result<Variant, glib::Error> {
    connection(call.side)?.call_sync(
        Some(call.name),
        call.path,
        call.interface,
        call.method,
        args,
        None,
        gio::DBusCallFlags::NONE,
        timeout_ms,
        cancellable,
    )
}

pub fn property<T: glib::variant::FromVariant>(
    side: Side,
    name: &str,
    path: &str,
    interface: &str,
    property: &str,
) -> Option<T> {
    let get = Call {
        side,
        name,
        path,
        interface: "org.freedesktop.DBus.Properties",
        method: "Get",
    };
    let answer = call(&get, Some(&(interface, property).to_variant())).ok()?;
    answer.try_child_value(0)?.as_variant()?.get()
}

pub fn has_owner(side: Side, name: &str) -> bool {
    let ask = Call {
        side,
        name: "org.freedesktop.DBus",
        path: "/org/freedesktop/DBus",
        interface: "org.freedesktop.DBus",
        method: "NameHasOwner",
    };
    call(&ask, Some(&(name,).to_variant()))
        .ok()
        .and_then(|a| a.try_child_value(0)?.get::<bool>())
        .unwrap_or(false)
}
