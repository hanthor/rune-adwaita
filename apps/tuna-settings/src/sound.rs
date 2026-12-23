//! The Sound panel, on PipeWire through its own tools: `pw-dump` tells what there is and
//! `pw-cli` and `wpctl` change it.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use adw::prelude::*;
use serde_json::{Value, json};

use crate::Tuna;
use crate::keys::{audio_devices, sound as keys};
use crate::panels::{id, switch};

/// What the panel remembers between frames.
#[derive(Default)]
pub struct State {
    graph: Graph,
    /// Hears changes while a sound panel is open.
    monitor: Option<Monitor>,
    /// Shows the speakers to test.
    testing: bool,
}

/// Which way sound goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Way {
    Output,
    Input,
}

impl Way {
    fn name(self) -> &'static str {
        match self {
            Self::Output => "Output",
            Self::Input => "Input",
        }
    }

    fn has(self, class: &str) -> bool {
        match self {
            Self::Output => class == "Audio/Sink" || class == "Audio/Duplex",
            Self::Input => class == "Audio/Source" || class.starts_with("Audio/Source/"),
        }
    }

    fn default_key(self) -> &'static str {
        match self {
            Self::Output => "default.audio.sink",
            Self::Input => "default.audio.source",
        }
    }
}

/// PipeWire's objects by their number, as `pw-dump` writes them.
#[derive(Default)]
struct Graph {
    objects: BTreeMap<u64, Value>,
    /// Volumes set here moments ago: what PipeWire says about older ones arrives late.
    written: HashMap<u64, Instant>,
    /// The balance of what was turned down to nothing.
    balances: HashMap<u64, f64>,
}

const SETTLES: Duration = Duration::from_millis(300);

/// A number, which some properties write as text.
fn number(v: &Value) -> Option<u64> {
    v.as_u64().or_else(|| v.as_str()?.parse().ok())
}

fn prop<'a>(object: &'a Value, name: &str) -> &'a str {
    object["info"]["props"][name].as_str().unwrap_or("")
}

/// A place sound goes to or comes from: a port of a device, or a whole device.
#[derive(Clone, Debug, PartialEq)]
struct Port {
    node: u64,
    /// The device, its port, and which of its parts that belongs to.
    route: Option<Route>,
    name: String,
    selected: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Route {
    device: u64,
    index: u64,
    part: u64,
}

impl Port {
    fn id(&self) -> String {
        format!("{}-{}", self.node, self.route.map_or(0, |r| r.index))
    }
}

/// How loud each channel is, from 0 to 1 and a little above, as people hear it.
#[derive(Clone, Debug, PartialEq)]
struct Volume {
    channels: Vec<f64>,
    muted: bool,
}

impl Volume {
    fn level(&self) -> f64 {
        self.channels.iter().copied().fold(0.0, f64::max)
    }

    /// From -1, only left, to 1, only right.
    fn balance(&self) -> f64 {
        match self.channels[..] {
            [left, right, ..] if left > right => right / left - 1.0,
            [left, right, ..] if right > left => 1.0 - left / right,
            _ => 0.0,
        }
    }

    /// Every channel at `level`, with a balance between left and right ones.
    fn set(&mut self, level: f64, balance: f64) {
        for (i, channel) in self.channels.iter_mut().enumerate() {
            let side = if i % 2 == 0 { -balance } else { balance };
            *channel = level * (1.0 + side.min(0.0));
        }
    }
}

/// A way a sound card can be used: its index, name, and whether it is in use.
type Profile = (u64, String, bool);

impl Graph {
    /// Takes what `pw-dump` says has changed.
    fn apply(&mut self, batch: Vec<Value>) {
        for mut object in batch {
            let Some(id) = object["id"].as_u64() else {
                continue;
            };
            if object.get("info").is_some_and(Value::is_null) {
                self.objects.remove(&id);
                self.balances.remove(&id);
                continue;
            }
            if let Some(old) = self.objects.get(&id) {
                if object["type"]
                    .as_str()
                    .is_some_and(|t| t.ends_with(":Metadata"))
                {
                    // Only the entries that changed are told.
                    let mut entries = old["metadata"].as_array().cloned().unwrap_or_default();
                    for new in object["metadata"].as_array().into_iter().flatten() {
                        entries
                            .retain(|e| e["subject"] != new["subject"] || e["key"] != new["key"]);
                        if !new["value"].is_null() {
                            entries.push(new.clone());
                        }
                    }
                    object["metadata"] = entries.into();
                }
                if self
                    .written
                    .get(&id)
                    .is_some_and(|at| at.elapsed() < SETTLES)
                {
                    object["info"]["params"]["Props"] = old["info"]["params"]["Props"].clone();
                }
            }
            self.objects.insert(id, object);
        }
    }

    /// The name of the node that is used unless an app says otherwise.
    fn default_name(&self, way: Way) -> Option<String> {
        let mut all = self
            .objects
            .values()
            .filter(|o| o["props"]["metadata.name"] == "default");
        let entry = all.find_map(|o| {
            let mut entries = o["metadata"].as_array()?.iter();
            entries.find(|e| e["subject"] == 0 && e["key"] == way.default_key())
        })?;
        // Old versions write the value as text.
        let value = match entry["value"].as_str() {
            Some(text) => serde_json::from_str(text).ok()?,
            None => entry["value"].clone(),
        };
        Some(value["name"].as_str()?.to_owned())
    }

    fn in_use(&self, way: Way) -> Option<u64> {
        let name = self.default_name(way)?;
        let mut all = self.objects.iter();
        let (id, _) =
            all.find(|(_, o)| way.has(prop(o, "media.class")) && prop(o, "node.name") == name)?;
        Some(*id)
    }

    /// The device a node belongs to, and which part of it the node is.
    fn device(&self, node: u64) -> Option<(u64, u64)> {
        let props = &self.objects.get(&node)?["info"]["props"];
        Some((
            number(&props["device.id"])?,
            number(&props["card.profile.device"])?,
        ))
    }

    fn params(&self, id: u64, name: &str) -> &[Value] {
        let params = self.objects.get(&id).map(|o| &o["info"]["params"][name]);
        params.and_then(Value::as_array).map_or(&[], Vec::as_slice)
    }

    /// The port in use of a node.
    fn route(&self, node: u64) -> Option<Route> {
        let (device, part) = self.device(node)?;
        let routes = self.params(device, "Route").iter();
        let mut routes = routes.filter(|r| number(&r["device"]) == Some(part));
        let index = number(&routes.next()?["index"])?;
        Some(Route {
            device,
            index,
            part,
        })
    }

    fn ports(&self, way: Way) -> Vec<Port> {
        let default = self.in_use(way);
        let mut all = Vec::new();
        for (&node, object) in &self.objects {
            if !way.has(prop(object, "media.class")) {
                continue;
            }
            // The same names as in Tuna's quick settings, which stores them.
            let name = ["node.description", "node.nick", "node.name"].map(|n| prop(object, n));
            let name = name.into_iter().find(|n| !n.is_empty()).unwrap_or("Audio");
            let before = all.len();
            if let Some((device, part)) = self.device(node) {
                let now = self.route(node);
                for route in self.params(device, "EnumRoute") {
                    let parts = route["devices"].as_array();
                    let here = parts.is_some_and(|p| p.iter().any(|p| number(p) == Some(part)));
                    if route["direction"] != way.name() || route["available"] == "no" || !here {
                        continue;
                    }
                    let Some(index) = number(&route["index"]) else {
                        continue;
                    };
                    let port = route["description"].as_str().or(route["name"].as_str());
                    let route = Route {
                        device,
                        index,
                        part,
                    };
                    all.push(Port {
                        node,
                        route: Some(route),
                        name: format!("{} – {name}", port.unwrap_or(way.name())),
                        selected: default == Some(node) && now == Some(route),
                    });
                }
            }
            if all.len() == before {
                all.push(Port {
                    node,
                    route: None,
                    name: name.to_owned(),
                    selected: default == Some(node),
                });
            }
        }
        all
    }

    fn volume(&self, node: u64) -> Option<Volume> {
        let props = self.params(node, "Props");
        let props = props.iter().find(|p| p["channelVolumes"].is_array())?;
        let channels = props["channelVolumes"].as_array()?.iter();
        Some(Volume {
            // PipeWire counts power, people hear its cube root.
            channels: channels.map(|v| v.as_f64().unwrap_or(0.0).cbrt()).collect(),
            muted: props["mute"] == true,
        })
    }

    /// Sets a node's volume here, and returns the command that does so for real.
    fn set_volume(&mut self, node: u64, volume: &Volume) -> Vec<String> {
        let channels: Vec<f64> = volume.channels.iter().map(|c| c.powi(3)).collect();
        let new = json!({ "channelVolumes": channels, "mute": volume.muted });
        let route = self.route(node);
        self.written.insert(node, Instant::now());
        if let Some(object) = self.objects.get_mut(&node)
            && let Some(all) = object["info"]["params"]["Props"].as_array_mut()
            && let Some(props) = all.iter_mut().find(|p| p["channelVolumes"].is_array())
        {
            props["channelVolumes"] = new["channelVolumes"].clone();
            props["mute"] = new["mute"].clone();
        }
        let set = |id: u64, param: &str, value: Value| {
            [
                "pw-cli",
                "set-param",
                &id.to_string(),
                param,
                &value.to_string(),
            ]
            .map(String::from)
            .to_vec()
        };
        match route {
            // A device remembers the volume of each port and would undo a node's own.
            Some(r) => set(
                r.device,
                "Route",
                json!({ "index": r.index, "device": r.part, "props": new, "save": true }),
            ),
            None => set(node, "Props", new),
        }
    }

    /// What plays or records, by app.
    fn streams(&self, class: &str) -> Vec<(u64, String, String)> {
        let of_class = self
            .objects
            .iter()
            .filter(|(_, o)| prop(o, "media.class") == class);
        let mut all: Vec<_> = of_class
            .map(|(id, o)| {
                let app = ["application.name", "node.description", "node.name"].map(|n| prop(o, n));
                let app = app.into_iter().find(|n| !n.is_empty()).unwrap_or("App");
                let media = prop(o, "media.name");
                let media = if media == app { "" } else { media };
                (*id, app.to_owned(), media.to_owned())
            })
            .collect();
        all.sort_by_key(|(id, app, _)| (app.to_lowercase(), *id));
        all
    }

    /// The ways the device of a node can be used: number, name, and whether it is in use.
    fn profiles(&self, node: u64) -> Option<(u64, Vec<Profile>)> {
        let (device, _) = self.device(node)?;
        let now = self
            .params(device, "Profile")
            .first()
            .and_then(|p| number(&p["index"]));
        let all = self.params(device, "EnumProfile").iter();
        let all = all.filter(|p| p["available"] != "no" && p["name"] != "off");
        let all = all.filter_map(|p| {
            let index = number(&p["index"])?;
            Some((
                index,
                p["description"].as_str()?.to_owned(),
                now == Some(index),
            ))
        });
        Some((device, all.collect()))
    }

    fn channels(&self, node: u64) -> Vec<String> {
        let props = self
            .params(node, "Props")
            .iter()
            .find(|p| p["channelMap"].is_array());
        let map = props
            .and_then(|p| p["channelMap"].as_array())
            .into_iter()
            .flatten();
        map.filter_map(|c| c.as_str().map(str::to_owned)).collect()
    }
}

/// A running `pw-dump`, stopped when dropped.
struct Monitor(Arc<Mutex<Watch>>);

#[derive(Default)]
struct Watch {
    stopped: bool,
    child: Option<Child>,
}

impl Drop for Monitor {
    fn drop(&mut self) {
        let mut watch = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        watch.stopped = true;
        if let Some(child) = &mut watch.child {
            let _ = child.kill();
        }
    }
}

impl Monitor {
    fn start(handle: Handle<Tuna>) -> Self {
        let shared = Arc::new(Mutex::new(Watch::default()));
        let watch = shared.clone();
        std::thread::spawn(move || {
            loop {
                let mut command = Command::new("pw-dump");
                command
                    .args(["--monitor", "--no-colors"])
                    .stdin(Stdio::null());
                command.stdout(Stdio::piped()).stderr(Stdio::null());
                let output = {
                    let mut watch = watch.lock().unwrap_or_else(PoisonError::into_inner);
                    if watch.stopped {
                        return;
                    }
                    // Waiting for it once it is replaced or done leaves no zombie.
                    let Ok(mut child) = command.spawn() else {
                        return eprintln!("tuna-settings: pw-dump isn't installed");
                    };
                    let output = child.stdout.take();
                    watch.child = Some(child);
                    output
                };
                handle.update(|t, _| t.sound.graph = Graph::default());
                let reader = output.map(std::io::BufReader::new);
                let batches = reader
                    .map(|r| serde_json::Deserializer::from_reader(r).into_iter::<Vec<Value>>());
                for batch in batches.into_iter().flatten().map_while(Result::ok) {
                    handle.update(move |t, _| t.sound.graph.apply(batch));
                }
                let mut watch = watch.lock().unwrap_or_else(PoisonError::into_inner);
                if let Some(mut child) = watch.child.take() {
                    let _ = child.kill();
                    let _ = child.wait();
                }
                drop(watch);
                // PipeWire stopped, or hasn't started.
                std::thread::sleep(Duration::from_secs(1));
            }
        });
        Self(shared)
    }
}

/// Starts hearing about sound, for as long as one of its panels is open.
pub fn enter(t: &mut Tuna) {
    if t.sound.monitor.is_none() {
        t.sound.monitor = t.bus.handle().map(Monitor::start);
    }
}

pub fn leave(t: &mut Tuna) {
    t.sound.monitor = None;
    t.sound.testing = false;
}

fn change(t: &mut Tuna, node: u64, f: impl FnOnce(&mut Volume, f64)) {
    let Some(mut volume) = t.sound.graph.volume(node) else {
        return;
    };
    let balances = &mut t.sound.graph.balances;
    let balance = if volume.level() > 0.0 {
        volume.balance()
    } else {
        balances.get(&node).copied().unwrap_or(0.0)
    };
    f(&mut volume, balance);
    if volume.level() > 0.0 {
        balances.remove(&node);
    } else {
        balances.insert(node, balance);
    }
    let command = t.sound.graph.set_volume(node, &volume);
    t.bus.run(command);
}

fn select(t: &mut Tuna, port: &Port) {
    if let Some(r) = port.route {
        let value = json!({ "index": r.index, "device": r.part, "save": true }).to_string();
        let device = r.device.to_string();
        t.bus.run(
            ["pw-cli", "set-param", &device, "Route", &value]
                .map(String::from)
                .to_vec(),
        );
    }
    t.bus.run(vec![
        "wpctl".into(),
        "set-default".into(),
        port.node.to_string(),
    ]);
}

/// A slider for how loud a node is, with a button that silences it.
fn volume_rows(
    t: &Tuna,
    group: PreferencesGroup<Tuna>,
    key: &str,
    title: &str,
    subtitle: &str,
    node: u64,
) -> PreferencesGroup<Tuna> {
    let Some(volume) = t.sound.graph.volume(node) else {
        return group;
    };
    let louder = t.settings.bool(keys::LOUDER);
    let most = if louder { 150.0 } else { 100.0 };
    let level = (volume.level() * 100.0).round();
    let muted = volume.muted;
    let icon = match level {
        _ if muted => "audio-volume-muted-symbolic",
        l if l <= 0.0 => "audio-volume-muted-symbolic",
        l if l < 34.0 => "audio-volume-low-symbolic",
        l if l < 67.0 => "audio-volume-medium-symbolic",
        _ => "audio-volume-high-symbolic",
    };
    let mute = Button::icon(
        format!("{key}-mute"),
        icon,
        if muted { "Unmute" } else { "Mute" },
    )
    .style(ButtonStyle::Flat)
    .on_press(move |t: &mut Tuna, _| change(t, node, |v, _| v.muted = !v.muted));
    group.row(
        SliderRow::new(format!("{key}-volume"), title, 0.0, most)
            .subtitle(subtitle)
            .value(level.min(most))
            .step(1.0)
            .suffix(mute)
            .on_change(move |t: &mut Tuna, value, _| {
                change(t, node, |v, balance| {
                    v.set(value / 100.0, balance);
                    // Moving it means wanting to hear it.
                    v.muted = v.muted && value <= 0.0;
                });
            }),
    )
}

fn way_group(t: &Tuna, way: Way) -> PreferencesGroup<Tuna> {
    let graph = &t.sound.graph;
    let key = if way == Way::Output {
        "output"
    } else {
        "input"
    };
    let group = PreferencesGroup::new().title(way.name());
    let ports = graph.ports(way);
    if ports.is_empty() {
        return group.row(
            ActionRow::new(format!("{key}-none"), format!("No {} Devices", way.name())).subtitle(
                if graph.objects.is_empty() {
                    "The sound service isn’t running"
                } else {
                    ""
                },
            ),
        );
    }
    let title = format!("{} Device", way.name());
    let choices = ports.iter().map(|p| Choice::new(p.id(), p.name.clone()));
    let now = ports.iter().find(|p| p.selected);
    let row = ComboRow::new(format!("{key}-device"), title, choices)
        .selected(now.map(Port::id).unwrap_or_default())
        .on_select(move |t: &mut Tuna, id, _| {
            if let Some(port) = t.sound.graph.ports(way).into_iter().find(|p| p.id() == id) {
                select(t, &port);
            }
        });
    let group = group.row(row);
    let Some(node) = graph.in_use(way) else {
        return group;
    };
    let group = match graph.profiles(node) {
        Some((device, all)) if all.len() > 1 => {
            let now = all.iter().find(|p| p.2).map(|p| p.0.to_string());
            let choices = all
                .into_iter()
                .map(|(index, name, _)| Choice::new(index.to_string(), name));
            group.row(
                ComboRow::new(format!("{key}-profile"), "Configuration", choices)
                    .selected(now.unwrap_or_default())
                    .on_select(move |t: &mut Tuna, index, _| {
                        t.bus.run(vec![
                            "wpctl".into(),
                            "set-profile".into(),
                            device.to_string(),
                            index,
                        ]);
                    }),
            )
        }
        _ => group,
    };
    let title = format!("{} Volume", way.name());
    let group = volume_rows(t, group, key, &title, "", node);
    if way == Way::Input {
        return group;
    }
    let volume = graph.volume(node).filter(|v| v.channels.len() > 1);
    let balance = volume.map(|v| {
        let kept = graph.balances.get(&node).copied();
        let now = if v.level() > 0.0 {
            v.balance()
        } else {
            kept.unwrap_or(0.0)
        };
        SliderRow::new("balance", "Balance", -100.0, 100.0)
            .value((now * 100.0).round())
            .step(5.0)
            .ends("Left", "Right")
            .on_change(move |t: &mut Tuna, value, _| {
                change(t, node, |v, _| v.set(v.level(), value / 100.0));
            })
    });
    let group = match balance {
        Some(row) => group.row(row),
        None => group,
    };
    group
        .row(
            NavigationRow::new("test-speakers", "Test Speakers")
                .on_activated(|t: &mut Tuna, _| t.sound.testing = true),
        )
        .row(
            switch(t, keys::LOUDER, "Overamplification")
                .subtitle("Allow volumes above 100 %, with less quality"),
        )
}

pub fn panel(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let go = |id: &'static str, title: &str, about: &str| {
        NavigationRow::new(format!("open-{id}"), title)
            .subtitle(about)
            .on_activated(move |t: &mut Tuna, ev| t.open(id, ev))
    };
    page.group(way_group(t, Way::Output))
        .group(way_group(t, Way::Input))
        .group(
            group_named("Sounds")
                .row(go("volume-levels", "Volume Levels", "How loud each app is"))
                .row(
                    go("alert-sound", "Alert Sound", "")
                        .value(alert_name(t))
                        .visible(t.settings.has(keys::EVENTS)),
                )
                .row(
                    go(
                        "sound-menu",
                        "Devices in Quick Settings",
                        "Hide and rename them",
                    )
                    .visible(t.settings.has(audio_devices::HIDDEN)),
                ),
        )
}

fn group_named(title: &str) -> PreferencesGroup<Tuna> {
    PreferencesGroup::new().title(title)
}

pub fn levels(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let graph = &t.sound.graph;
    let all = graph.streams("Stream/Output/Audio");
    if all.is_empty() {
        let status = StatusPage::new("audio-volume-high-symbolic", "Nothing Is Playing")
            .description("Apps are listed here while they play sound.");
        return Page::status("Volume Levels", status);
    }
    page.group(
        all.iter()
            .fold(PreferencesGroup::new(), |group, (node, app, media)| {
                volume_rows(t, group, &format!("stream{node}"), app, media, *node)
            }),
    )
}

/// Hides and renames outputs in Tuna's quick settings.
pub fn menu(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let s = &t.settings;
    let hidden = s.strings(audio_devices::HIDDEN);
    let names = s.map(audio_devices::NAMES);
    let mut known: Vec<_> = t
        .sound
        .graph
        .ports(Way::Output)
        .into_iter()
        .map(|p| p.name)
        .collect();
    // Ones that aren't connected now, but have been changed.
    known.extend(hidden.iter().chain(names.keys()).cloned());
    known.sort();
    known.dedup();
    let about = PreferencesGroup::new().description("The device in use is always shown.");
    known.into_iter().fold(page.group(about), |page, name| {
        let (shown, renamed) = (name.clone(), name.clone());
        page.group(
            group_named(&name)
                .row(
                    SwitchRow::new(format!("shown-{name}"), "Show in Quick Settings")
                        .active(!hidden.contains(&name))
                        .enabled(s.is_writable(audio_devices::HIDDEN))
                        .on_toggle(move |t: &mut Tuna, on, ev| {
                            let mut all = t.settings.strings(audio_devices::HIDDEN);
                            all.retain(|n| *n != shown);
                            if !on {
                                all.push(shown.clone());
                            }
                            t.set(ev, |s| s.set_strings(audio_devices::HIDDEN, &all));
                        }),
                )
                .row(
                    EntryRow::new(format!("name-{name}"), "Name")
                        .text(names.get(&name).cloned().unwrap_or_default())
                        .enabled(s.is_writable(audio_devices::NAMES))
                        .on_apply(move |t: &mut Tuna, text, ev| {
                            let mut all = t.settings.map(audio_devices::NAMES);
                            match text.trim() {
                                "" => all.remove(&renamed),
                                text => all.insert(renamed.clone(), text.into()),
                            };
                            t.set(ev, |s| s.set_map(audio_devices::NAMES, &all));
                        }),
                ),
        )
    })
}

pub fn dialog(t: &Tuna) -> Option<Dialog<Tuna>> {
    if !t.sound.testing {
        return None;
    }
    let node = t.sound.graph.in_use(Way::Output)?;
    let rows = t
        .sound
        .graph
        .channels(node)
        .into_iter()
        .filter_map(|channel| {
            let (title, file) = speaker(&channel)?;
            Some(
                ButtonRow::new(format!("test-{channel}"), title).on_activated(
                    move |t: &mut Tuna, ev| {
                        let path = format!(
                            "/usr/share/sounds/freedesktop/stereo/audio-channel-{file}.oga"
                        );
                        if !Path::new(&path).exists() {
                            return ev.toast("The test sounds aren’t installed");
                        }
                        t.bus.run(vec![
                            "pw-play".into(),
                            format!("--target={node}"),
                            format!("--channel-map={channel}"),
                            path,
                        ]);
                    },
                ),
            )
        });
    let group = PreferencesGroup::new()
        .description("Press one to hear it.")
        .rows(rows);
    Some(
        Dialog::preferences("Test Speakers", [group])
            .size(360.0, 0.0)
            .on_close(|t: &mut Tuna, _| t.sound.testing = false),
    )
}

fn speaker(channel: &str) -> Option<(&'static str, &'static str)> {
    Some(match channel {
        "FL" => ("Front Left", "front-left"),
        "FR" => ("Front Right", "front-right"),
        "FC" | "MONO" => ("Front Center", "front-center"),
        "RL" => ("Rear Left", "rear-left"),
        "RR" => ("Rear Right", "rear-right"),
        "RC" => ("Rear Center", "rear-center"),
        "SL" => ("Side Left", "side-left"),
        "SR" => ("Side Right", "side-right"),
        _ => return None,
    })
}

const ALERTS: [(&str, &str); 4] = [
    ("click", "Click"),
    ("string", "String"),
    ("swing", "Swing"),
    ("hum", "Hum"),
];
/// The theme that only holds the chosen sound. GNOME's settings use it too.
const CUSTOM: &str = "__custom";

fn themes() -> PathBuf {
    gio::glib::user_data_dir().join("sounds")
}

/// The sound chosen; none when it is the theme's own.
fn alert() -> Option<String> {
    let link = std::fs::read_link(themes().join(CUSTOM).join("bell-terminal.ogg")).ok()?;
    Some(link.file_stem()?.to_str()?.to_owned())
}

fn alert_name(t: &Tuna) -> String {
    if !t.settings.bool(keys::EVENTS) {
        return "None".into();
    }
    let custom = t.settings.string(keys::THEME) == CUSTOM;
    let chosen = custom.then(alert).flatten();
    let known = ALERTS.iter().find(|(id, _)| Some(*id) == chosen.as_deref());
    known.map_or_else(|| "Default".into(), |(_, name)| (*name).into())
}

/// Writes the theme with only this sound, on top of `under`.
fn write_theme(themes: &Path, name: &str, under: &str) -> std::io::Result<()> {
    let dir = themes.join(CUSTOM);
    std::fs::create_dir_all(&dir)?;
    // The sound daemon looks again when the folder changes, so the links are always made anew.
    let sound = format!("/usr/share/sounds/gnome/default/alerts/{name}.ogg");
    for event in ["bell-terminal.ogg", "bell-window-system.ogg"] {
        match std::fs::remove_file(dir.join(event)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
            _ => std::os::unix::fs::symlink(&sound, dir.join(event))?,
        }
    }
    let theme = format!("[Sound Theme]\nName=Custom\nInherits={under}\nDirectories=.\n");
    std::fs::write(dir.join("index.theme"), theme)?;
    std::fs::File::open(themes)?.set_modified(std::time::SystemTime::now())
}

pub fn alerts(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let now = alert_name(t);
    let none = RadioRow::new("alert-none", "None")
        .active(now == "None")
        .on_activated(|t: &mut Tuna, ev| t.set(ev, |s| s.set_bool(keys::EVENTS, false)));
    let rows = ALERTS.iter().map(|&(name, title)| {
        RadioRow::new(format!("alert-{name}"), title)
            .active(now == title)
            .on_activated(move |t: &mut Tuna, ev| {
                if let Err(e) = write_theme(&themes(), name, "freedesktop") {
                    eprintln!("tuna-settings: alert sound: {e}");
                    return ev.toast("Couldn’t save the sound");
                }
                t.set(ev, |s| {
                    s.set_bool(keys::EVENTS, true) && s.set_string(keys::THEME, CUSTOM)
                });
                t.bus.run(vec![
                    "pw-play".into(),
                    format!("/usr/share/sounds/gnome/default/alerts/{name}.ogg"),
                ]);
            })
    });
    let bell = crate::keys::wm_preferences::AUDIBLE_BELL;
    page.group(PreferencesGroup::new().row(none).rows(rows))
        .group(
            PreferencesGroup::new().row(
                SwitchRow::new(id(bell), "System Bell")
                    .subtitle("Lets apps beep")
                    .bind(&t.settings, bell),
            ),
        )
}

#[cfg(test)]
pub fn sample(t: &mut Tuna) {
    let props =
        |v: [f64; 2]| json!([{ "channelVolumes": v, "channelMap": ["FL", "FR"], "mute": false }]);
    let batch = json!([
        {"id": 20, "type": "PipeWire:Interface:Metadata", "props": {"metadata.name": "default"}, "metadata": [
            {"subject": 0, "key": "default.audio.sink", "value": {"name": "card"}}]},
        {"id": 40, "info": {"params": {
            "EnumRoute": [
                {"index": 1, "direction": "Output", "description": "Speakers", "devices": [0]},
                {"index": 2, "direction": "Output", "description": "Headphones", "devices": [0]},
                {"index": 3, "direction": "Output", "description": "HDMI", "available": "no", "devices": [0]}],
            "Route": [{"index": 1, "device": 0}]}}},
        {"id": 48, "info": {"props": {"media.class": "Audio/Sink", "node.name": "card", "node.description": "Built-in",
            "device.id": "40", "card.profile.device": 0}, "params": {"Props": props([0.125, 0.125])}}},
        {"id": 60, "info": {"props": {"media.class": "Stream/Output/Audio", "application.name": "Music"},
            "params": {"Props": props([1.0, 1.0])}}},
    ]);
    t.sound
        .graph
        .apply(batch.as_array().cloned().unwrap_or_default());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn graph() -> Graph {
        let mut t = Tuna::new(Settings::memory(), crate::Bus::fake(), Some("sound"));
        sample(&mut t);
        std::mem::take(&mut t.sound.graph)
    }

    #[test]
    fn ports_are_named_as_in_quick_settings() {
        let ports = graph().ports(Way::Output);
        let names: Vec<_> = ports
            .iter()
            .map(|p| (p.name.as_str(), p.selected))
            .collect();
        assert_eq!(
            names,
            [
                ("Speakers – Built-in", true),
                ("Headphones – Built-in", false)
            ]
        );
    }

    #[test]
    fn volumes_go_to_the_port() {
        let mut g = graph();
        let mut volume = g.volume(48).expect("a volume");
        assert_eq!(volume.level(), 0.5);
        volume.set(1.0, -0.5);
        assert!((volume.balance() + 0.5).abs() < 1e-9);
        let command = g.set_volume(48, &volume);
        assert_eq!(command[..4], ["pw-cli", "set-param", "40", "Route"]);
        assert!(command[4].contains("[1.0,0.125]"), "{}", command[4]);
        assert_eq!(g.volume(48), Some(volume.clone()));
        // What was true before doesn't move the slider back.
        let late =
            json!({"id": 48, "info": {"params": {"Props": [{"channelVolumes": [0.0, 0.0]}]}}});
        g.apply(vec![late]);
        assert_eq!(g.volume(48), Some(volume));
    }

    #[test]
    fn metadata_adds_up() {
        let mut g = graph();
        g.apply(vec![json!({"id": 20, "type": "PipeWire:Interface:Metadata", "props": {"metadata.name": "default"},
            "metadata": [{"subject": 0, "key": "default.audio.source", "value": "{\"name\":\"mic\"}"}]})]);
        assert_eq!(g.default_name(Way::Input).as_deref(), Some("mic"));
        assert_eq!(g.in_use(Way::Output), Some(48));
        g.apply(vec![json!({"id": 48, "info": null})]);
        assert_eq!(g.in_use(Way::Output), None);
    }

    #[test]
    fn alert_themes() {
        let dir = std::env::temp_dir().join(format!("tuna-sounds-{}", std::process::id()));
        write_theme(&dir, "hum", "freedesktop").expect("a theme");
        write_theme(&dir, "swing", "freedesktop").expect("another one");
        let link = std::fs::read_link(dir.join(CUSTOM).join("bell-terminal.ogg")).expect("a link");
        assert!(link.ends_with("swing.ogg"));
        std::fs::remove_dir_all(dir).expect("cleaned up");
    }
}
