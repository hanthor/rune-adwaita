#!/usr/bin/env python3
"""Runs a command with made-up hardware, for trying panels without it.

    dev/mock-services.py cargo run -p tuna-settings -- wifi

Starts a private message bus that stands in for both the system and the session bus, with small
imitations of NetworkManager, BlueZ, UPower and others from `services.json`. Property changes and the calls
in the file work; every call is printed. Names in `MOCK_WITHOUT`, with commas between, are left out. Nothing here touches the real system.
"""

import json
import os
import subprocess
import sys
import tempfile

from gi.repository import Gio, GLib

PROPERTIES = "org.freedesktop.DBus.Properties"
MANAGER = "org.freedesktop.DBus.ObjectManager"
BASE = f"""<node>
<interface name="{PROPERTIES}">
<method name="Get"><arg type="s" direction="in"/><arg type="s" direction="in"/><arg type="v" direction="out"/></method>
<method name="GetAll"><arg type="s" direction="in"/><arg type="a{{sv}}" direction="out"/></method>
<method name="Set"><arg type="s" direction="in"/><arg type="s" direction="in"/><arg type="v" direction="in"/></method>
</interface>
<interface name="{MANAGER}">
<method name="GetManagedObjects"><arg type="a{{oa{{sa{{sv}}}}}}" direction="out"/></method>
</interface>
</node>"""


def split(kinds):
    """The types written one after another: "a{sv}(ii)s" is a{sv}, (ii) and s."""
    found, start, depth = [], 0, 0
    for i, c in enumerate(kinds):
        depth += (c in "({") - (c in ")}")
        if depth == 0 and c != "a":
            found.append(kinds[start : i + 1])
            start = i + 1
    return found


def variant(spec):
    """["type", value] as a variant; dictionaries of variants hold specs themselves."""
    kind, value = spec

    def inner(kind, value):
        if kind == "v":
            return variant(value)
        if kind.startswith("a{"):
            return {k: inner(kind[3:-1], v) for k, v in value.items()}
        if kind.startswith("a") and kind != "ay":
            return [inner(kind[1:], v) for v in value]
        if kind == "ay" and isinstance(value, str):
            return list(value.encode())
        if kind.startswith("("):
            return tuple(inner(k, v) for k, v in zip(split(kind[1:-1]), value))
        return value

    return GLib.Variant(kind, inner(kind, value))


class Service:
    def __init__(self, bus, name, spec):
        self.bus, self.name = bus, name
        self.root = spec.get("root")
        # Objects its manager doesn't tell of.
        self.unmanaged = spec.get("unmanaged", [])
        self.methods = spec.get("methods", {})
        self.objects = {
            path: {i: {p: variant(v) for p, v in props.items()} for i, props in interfaces.items()}
            for path, interfaces in spec["objects"].items()
        }
        base = Gio.DBusNodeInfo.new_for_xml(BASE)
        for path in {*self.objects, *([self.root] if self.root else [])}:
            for interface in base.interfaces:
                if interface.name == MANAGER and path != self.root:
                    continue
                bus.register_object(path, interface, self.call, None, None)
            for interface in self.objects.get(path, {}):
                methods = "".join(self.declare(m, s) for m, s in self.methods.get(interface, {}).items())
                node = Gio.DBusNodeInfo.new_for_xml(f'<node><interface name="{interface}">{methods}</interface></node>')
                bus.register_object(path, node.interfaces[0], self.call, None, None)
        Gio.bus_own_name_on_connection(bus, name, Gio.BusNameOwnerFlags.NONE, None, None)

    @staticmethod
    def declare(name, spec):
        def args(kinds, way):
            return "".join(f'<arg type="{k}" direction="{way}"/>' for k in kinds)

        return f'<method name="{name}">{args(spec.get("in", []), "in")}{args(spec.get("out", []), "out")}</method>'

    def change(self, path, interface, props):
        self.objects[path][interface].update(props)
        args = GLib.Variant("(sa{sv}as)", (interface, props, []))
        self.bus.emit_signal(None, path, PROPERTIES, "PropertiesChanged", args)

    def call(self, _bus, _sender, path, interface, method, args, invocation):
        if interface == MANAGER:
            objects = {p: i for p, i in self.objects.items() if p not in self.unmanaged}
            answer = GLib.Variant("(a{oa{sa{sv}}})", (objects,))
            return invocation.return_value(answer)
        if interface == PROPERTIES and method != "Set":
            props = self.objects.get(path, {}).get(args[0], {})
            if method == "GetAll":
                return invocation.return_value(GLib.Variant("(a{sv})", (props,)))
            if args[1] in props:
                return invocation.return_value(GLib.Variant("(v)", (props[args[1]],)))
            return invocation.return_dbus_error("org.freedesktop.DBus.Error.UnknownProperty", args[1])
        print(f"mock: {path} {interface}.{method} {args.print_(False)}", file=sys.stderr, flush=True)
        if method == "Set":
            name = args.get_child_value(1).get_string()
            value = args.get_child_value(2).get_variant()
            self.change(path, args.get_child_value(0).get_string(), {name: value})
            return invocation.return_value(None)
        spec = self.methods[interface][method]
        # Shows spinners, as real hardware would.
        GLib.timeout_add(spec.get("delay", 0), self.finish, path, spec, invocation)

    def finish(self, path, spec, invocation):
        for at, interface, props in spec.get("then", []):
            at = path if at == "self" else at
            self.change(at, interface, {p: variant(v) for p, v in props.items()})
        out = spec.get("answers", {}).get(path, spec.get("answer"))
        kinds = "".join(spec.get("out", []))
        if out is None or not kinds:
            invocation.return_value(None)
        else:
            whole = [variant([k, v]) for k, v in zip(spec["out"], out)]
            invocation.return_value(GLib.Variant.new_tuple(*whole))
        return GLib.SOURCE_REMOVE


def main():
    with tempfile.TemporaryDirectory() as run:
        address = f"unix:path={run}/bus"
        daemon = subprocess.Popen(
            ["dbus-daemon", "--session", "--nofork", "--nopidfile", f"--address={address}", "--print-address"],
            stdout=subprocess.PIPE,
        )
        daemon.stdout.readline()
        try:
            flags = Gio.DBusConnectionFlags.AUTHENTICATION_CLIENT | Gio.DBusConnectionFlags.MESSAGE_BUS_CONNECTION
            with open(os.path.join(os.path.dirname(__file__), "services.json")) as file:
                specs = json.load(file)
            keep = []
            for name, spec in specs.items():
                if name in os.environ.get("MOCK_WITHOUT", "").split(","):
                    continue
                # One connection each: several services have an object at the same path.
                bus = Gio.DBusConnection.new_for_address_sync(address, flags, None, None)
                keep.append(Service(bus, name, spec))
            loop = GLib.MainLoop()
            env = {**os.environ, "DBUS_SYSTEM_BUS_ADDRESS": address, "DBUS_SESSION_BUS_ADDRESS": address}
            child = subprocess.Popen(sys.argv[1:], env=env)
            code = []
            GLib.child_watch_add(GLib.PRIORITY_DEFAULT, child.pid, lambda _pid, status: (code.append(status), loop.quit()))
            loop.run()
            return os.waitstatus_to_exitcode(code[0])
        finally:
            daemon.terminate()


if __name__ == "__main__":
    sys.exit(main())
