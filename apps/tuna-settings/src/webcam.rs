//! Webcams, through `v4l2-ctl`.
//!
//! Cameras forget their settings when unplugged, so what is changed here is kept in
//! `tuna/cameras.toml` and set again by `tuna-settings camera-watch`. What wasn't changed is
//! left automatic.

use std::collections::{BTreeMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use adw::prelude::*;
use adw::{Build, Row};
use rune::{El, GesturePhase, Pixels, SurfaceFit, el};

use crate::Tuna;
use crate::insta360;
use crate::keys::privacy::NO_CAMERA;

/// What `tuna-settings` is started with to set cameras up as they appear.
pub const WATCH: &str = "camera-watch";

/// What it is started with to set one of a camera's own controls.
pub const SET: &str = "camera-set";

/// The USB vendor whose cameras have controls of their own.
const INSTA360: &str = "2e1a:";

/// Modes only take while the camera streams, so they are not set again on their own.
const NOT_KEPT: &str = "insta_mode";

/// The controls offered, in the order they are shown and set: what turns an automatic
/// mode off comes before what it frees.
const OFFERED: &[(&str, &str)] = &[
    ("zoom_absolute", "Zoom"),
    ("pan_absolute", "Pan"),
    ("tilt_absolute", "Tilt"),
    ("focus_automatic_continuous", "Automatic Focus"),
    ("focus_absolute", "Focus"),
    ("auto_exposure", "Exposure Mode"),
    ("exposure_time_absolute", "Exposure Time"),
    ("exposure_dynamic_framerate", "Slow Down in Low Light"),
    ("backlight_compensation", "Backlight Compensation"),
    ("brightness", "Brightness"),
    ("contrast", "Contrast"),
    ("saturation", "Saturation"),
    ("sharpness", "Sharpness"),
    ("hue", "Hue"),
    ("gamma", "Gamma"),
    ("white_balance_automatic", "Automatic White Balance"),
    ("white_balance_temperature", "Color Temperature"),
    ("power_line_frequency", "Anti-Flicker"),
];

const ANTI_FLICKER: &str = "power_line_frequency";

/// Countries whose mains run at 60 Hz. Japan has both, and is left at 50.
const SIXTY_HERTZ: &[&str] = &[
    "BR", "CA", "CO", "CR", "CU", "DO", "EC", "GT", "HN", "HT", "KR", "MX", "NI", "PA", "PE", "PH",
    "PR", "SA", "SV", "TW", "US", "VE",
];

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Switch,
    Choice(Vec<(i64, String)>),
    Range { min: i64, max: i64, step: i64 },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Control {
    pub(crate) name: String,
    pub(crate) title: &'static str,
    pub(crate) kind: Kind,
    pub(crate) default: i64,
    pub(crate) value: i64,
    /// Held by an automatic mode.
    pub(crate) inactive: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Camera {
    /// The same for this camera wherever it is plugged in.
    id: String,
    name: String,
    path: String,
    controls: Vec<Control>,
}

/// What was changed by hand, by camera and control.
type Saved = BTreeMap<String, BTreeMap<String, i64>>;

/// The controls shown without being asked for, in the order they are.
const COMMON: &[&str] = &[
    "insta_mode",
    "insta_framing",
    "zoom_absolute",
    "brightness",
    "insta_hdr",
    "insta_mirror",
    "insta_microphone",
];

/// What a control does, where its name doesn't say.
fn help(name: &str) -> &'static str {
    match name {
        "insta_mode" => "Follow you, or show a whiteboard or your desk",
        "insta_framing" => "How much of you AI Tracking keeps in view",
        "zoom_absolute" => "You can also pinch the preview",
        "pan_absolute" | "tilt_absolute" => "Only has an effect when zoomed in",
        "insta_hdr" => "Keeps detail in bright windows and dark corners",
        "insta_mirror" => "Flips left and right for every app",
        "insta_microphone" => "How the camera’s own microphone filters sound",
        "insta_gesture_zoom" => "Zoom with a hand sign",
        "insta_exposure_compensation" => "Makes automatic exposure darker or brighter",
        "insta_iso" => "Higher is brighter and grainier",
        "insta_shutter" => "Longer is brighter and blurs movement",
        "exposure_dynamic_framerate" => "Brighter video, at fewer frames a second",
        "backlight_compensation" => "For when there is a window behind you",
        "power_line_frequency" => "Stops lights from flickering on video",
        "white_balance_temperature" => "Lower is bluer, higher is warmer",
        "gamma" => "Lightens or darkens the middle tones",
        _ => "",
    }
}

/// Rows go into a group, or into the row that opens to show more.
trait Holds {
    fn hold(self, row: impl Row<Tuna> + 'static) -> Self;
}

impl Holds for PreferencesGroup<Tuna> {
    fn hold(self, row: impl Row<Tuna> + 'static) -> Self {
        self.row(row)
    }
}

impl Holds for ExpanderRow<Tuna> {
    fn hold(self, row: impl Row<Tuna> + 'static) -> Self {
        self.row(row)
    }
}

fn add<H: Holds>(to: H, control: &Control) -> H {
    let key = format!("webcam-{}", control.name);
    let name = control.name.clone();
    let help = help(&control.name);
    match &control.kind {
        Kind::Switch => to.hold(
            SwitchRow::new(key, control.title)
                .subtitle(help)
                .active(control.value != 0)
                .on_toggle(move |t: &mut Tuna, on, ev| choose(t, &name, on.into(), ev)),
        ),
        Kind::Choice(choices) => {
            let choices = choices
                .iter()
                .map(|(i, label)| Choice::new(i.to_string(), label.clone()));
            to.hold(
                ComboRow::new(key, control.title, choices)
                    .subtitle(help)
                    .enabled(!control.inactive)
                    .selected(control.value.to_string())
                    .on_select(move |t: &mut Tuna, id: String, ev| {
                        if let Ok(value) = id.parse() {
                            choose(t, &name, value, ev);
                        }
                    }),
            )
        }
        Kind::Range { min, max, step } => to.hold(
            SliderRow::new(key, control.title, *min as f64, *max as f64)
                .subtitle(help)
                .value(control.value as f64)
                .step(*step as f64)
                .enabled(!control.inactive)
                .on_change(move |t: &mut Tuna, value, ev| {
                    choose(t, &name, value.round() as i64, ev)
                }),
        ),
    }
}

/// Zooms the camera by a pinch, or by Ctrl with the wheel.
fn pinch(t: &mut Tuna, delta: f32, ended: bool, ev: &mut Event<'_>) {
    let Some(zoom) =
        selected(&t.webcam).and_then(|c| c.controls.iter().find(|c| c.name == "zoom_absolute"))
    else {
        return;
    };
    let Kind::Range { min, max, .. } = zoom.kind else {
        return;
    };
    let now = zoom.value;
    // Fractions are carried over, or small movements would never add up to a step.
    let from = t.webcam.pinched.unwrap_or(now as f64);
    let to = (from * (1.0 + f64::from(delta))).clamp(min as f64, max as f64);
    t.webcam.pinched = (!ended).then_some(to);
    let value = to.round() as i64;
    if value != now {
        choose(t, "zoom_absolute", value, ev);
    }
}

#[derive(Default)]
pub struct State {
    /// The zoom a pinch has reached, while it lasts.
    pinched: Option<f64>,
    cameras: Vec<Camera>,
    selected: Option<String>,
    saved: Saved,
    preview: Option<Preview>,
}

/// The size of the preview's frames.
const FRAME: (u32, u32) = (640, 360);

/// A program that reads the camera while its page is open.
struct Preview {
    path: String,
    child: Option<Child>,
    frame: Option<Pixels>,
    /// It ended by itself, mostly because another app has the camera.
    failed: bool,
    /// Tells the frames of this preview from those of the one before.
    alive: Arc<AtomicBool>,
}

impl Drop for Preview {
    fn drop(&mut self) {
        self.alive.store(false, Ordering::Relaxed);
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// Reads the output of `v4l2-ctl --list-ctrls-menus`.
fn parse(listing: &str) -> Vec<Control> {
    let mut found: Vec<Control> = Vec::new();
    // Menu entries belong to the control above them, if that one is offered.
    let mut in_menu = false;
    for line in listing.lines() {
        let line = line.trim();
        if let Some((index, label)) = line.split_once(": ")
            && let Ok(index) = index.parse::<i64>()
        {
            if in_menu
                && let Some(Control {
                    kind: Kind::Choice(choices),
                    ..
                }) = found.last_mut()
            {
                choices.push((index, label.to_owned()));
            }
            continue;
        }
        in_menu = false;
        let Some((head, tail)) = line.split_once(" : ") else {
            continue;
        };
        let mut head = head.split_whitespace();
        let name = head.next().unwrap_or_default();
        let kind = head.last().unwrap_or_default();
        let Some(&(_, title)) = OFFERED.iter().find(|(n, _)| *n == name) else {
            continue;
        };
        let number = |key: &str| {
            tail.split_whitespace()
                .find_map(|word| word.strip_prefix(key)?.strip_prefix('=')?.parse().ok())
        };
        let kind = match kind {
            "(bool)" => Kind::Switch,
            "(menu)" => {
                in_menu = true;
                Kind::Choice(Vec::new())
            }
            "(int)" => Kind::Range {
                min: number("min").unwrap_or(0),
                max: number("max").unwrap_or(0),
                step: number("step").unwrap_or(1).max(1),
            },
            _ => continue,
        };
        let default = number("default").unwrap_or(0);
        let mut value = number("value").unwrap_or(default);
        // Some cameras report values far outside their own range.
        if let Kind::Range { min, max, .. } = kind
            && !(min..=max).contains(&value)
        {
            value = default;
        }
        found.push(Control {
            name: name.to_owned(),
            title,
            kind,
            default,
            value,
            inactive: tail.contains("inactive"),
        });
    }
    found.sort_by_key(|c| OFFERED.iter().position(|(n, _)| *n == c.name));
    found
}

/// The anti-flicker choice for a time zone, such as `America/New_York`.
fn mains(zone: &str, table: &str) -> i64 {
    let country = table
        .lines()
        .filter(|line| !line.starts_with('#'))
        .find_map(|line| {
            let mut columns = line.split('\t');
            let countries = columns.next()?;
            (columns.nth(1)? == zone).then(|| countries.split(',').next())?
        });
    match country {
        Some(c) if SIXTY_HERTZ.contains(&c) => 2,
        _ => 1,
    }
}

fn local_mains() -> i64 {
    let link = std::fs::read_link("/etc/localtime").unwrap_or_default();
    let link = link.to_string_lossy();
    let zone = link.split_once("zoneinfo/").map_or("", |(_, zone)| zone);
    let table = std::fs::read_to_string("/usr/share/zoneinfo/zone1970.tab").unwrap_or_default();
    mains(zone, &table)
}

/// What a control should be when nothing was chosen by hand, if it is set at all.
fn automatic(control: &Control, mains: i64) -> Option<i64> {
    let wanted = match control.name.as_str() {
        ANTI_FLICKER => mains,
        "white_balance_automatic" | "focus_automatic_continuous" => 1,
        // Aperture priority, which is what webcams call automatic.
        "auto_exposure" => 3,
        "insta_auto_exposure" => 1,
        _ => return None,
    };
    match &control.kind {
        Kind::Choice(choices) if !choices.iter().any(|c| c.0 == wanted) => None,
        _ => Some(wanted),
    }
}

/// What to set on a camera, in order.
fn wanted(camera: &Camera, saved: &Saved, mains: i64) -> Vec<(String, i64)> {
    let mine = saved.get(&camera.id);
    camera
        .controls
        .iter()
        .filter_map(|c| {
            let chosen = mine.and_then(|m| m.get(&c.name)).copied();
            let value = chosen.or_else(|| automatic(c, mains))?;
            Some((c.name.clone(), value))
        })
        .collect()
}

fn set_command(path: &str, name: &str, value: i64) -> Vec<String> {
    if name.starts_with(insta360::PREFIX) {
        // Through this program, so that it is run in turn with the others, the newest value
        // of those waiting. The value goes last for that.
        let program = std::env::current_exe().unwrap_or_else(|_| "tuna-settings".into());
        let program = program.to_string_lossy().into_owned();
        return vec![
            program,
            SET.into(),
            path.into(),
            name.into(),
            value.to_string(),
        ];
    }
    let set = format!("{name}={value}");
    ["v4l2-ctl", "-d", path, "-c", &set]
        .map(str::to_owned)
        .into()
}

/// The video devices there are, with an id that survives replugging.
fn nodes() -> Vec<(String, String, String)> {
    let Ok(entries) = std::fs::read_dir("/sys/class/video4linux") else {
        return Vec::new();
    };
    let mut nodes: Vec<_> = entries
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let node = entry.file_name().into_string().ok()?;
            let read = |p: PathBuf| std::fs::read_to_string(p).unwrap_or_default();
            let name = read(entry.path().join("name")).trim().to_owned();
            let usb = entry.path().join("device").join("..");
            let [vendor, product, serial] =
                ["idVendor", "idProduct", "serial"].map(|f| read(usb.join(f)).trim().to_owned());
            let id = if vendor.is_empty() {
                name.clone()
            } else {
                format!("{vendor}:{product}:{serial}")
            };
            Some((format!("/dev/{node}"), id, name))
        })
        .collect();
    nodes.sort();
    nodes
}

/// The camera at a video device, unless there is nothing to adjust there: a camera also has
/// devices for metadata and for infrared.
fn open(path: String, id: String, name: String) -> Option<Camera> {
    let listing = Command::new("v4l2-ctl")
        .args(["-d", &path, "--list-ctrls-menus"])
        .output()
        .ok()?;
    let mut controls = parse(&String::from_utf8_lossy(&listing.stdout));
    if !controls.is_empty() && id.starts_with(INSTA360) {
        controls.extend(insta360::controls(&path));
    }
    // Sysfs repeats the name, cut short, after a colon.
    let name = name.split(':').next().unwrap_or_default().to_owned();
    (!controls.is_empty()).then_some(Camera {
        id,
        name,
        path,
        controls,
    })
}

fn file() -> PathBuf {
    gio::glib::user_config_dir().join("tuna/cameras.toml")
}

fn load(path: &Path) -> Saved {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    toml::from_str(&text).unwrap_or_default()
}

fn store(path: &Path, saved: &Saved) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let text = toml::to_string(saved).map_err(std::io::Error::other)?;
    std::fs::write(path, text)
}

/// `camera-set PATH NAME VALUE`, for a control of the camera's own.
pub fn set(mut args: impl Iterator<Item = String>) {
    let [Some(path), Some(name), Some(value)] = [args.next(), args.next(), args.next()] else {
        std::process::exit(2);
    };
    let set = value
        .parse()
        .map_err(std::io::Error::other)
        .and_then(|value| insta360::set(&path, &name, value));
    if let Err(error) = set {
        eprintln!("Couldn’t set {name}: {error}");
        std::process::exit(1);
    }
}

/// Sets cameras up as they appear, until the session ends.
pub fn watch() {
    let mut seen = HashSet::new();
    loop {
        let now: HashSet<_> = nodes().into_iter().collect();
        for (path, id, name) in now.difference(&seen) {
            let Some(camera) = open(path.clone(), id.clone(), name.clone()) else {
                continue;
            };
            for (control, value) in wanted(&camera, &load(&file()), local_mains()) {
                if control.starts_with(insta360::PREFIX) {
                    let _ = insta360::set(&camera.path, &control, value);
                    continue;
                }
                let command = set_command(&camera.path, &control, value);
                // One the camera refuses doesn't hold up the others.
                let _ = Command::new(&command[0]).args(&command[1..]).status();
            }
        }
        seen = now;
        std::thread::sleep(Duration::from_secs(2));
    }
}

/// Writes the camera's picture to standard output as frames of `FRAME` RGBA pixels.
fn pipeline(path: &str) -> Vec<String> {
    let (width, height) = FRAME;
    let device = format!("device={path}");
    let frames =
        format!("video/x-raw,format=RGBA,width={width},height={height},pixel-aspect-ratio=1/1");
    let parts = [
        "-q",
        "v4l2src",
        &device,
        "!",
        "decodebin",
        "!",
        "videorate",
        "drop-only=true",
        "!",
        "video/x-raw,framerate=[1/1,20/1]",
        "!",
        "videoconvert",
        "!",
        "videoscale",
        "add-borders=true",
        "!",
        &frames,
        "!",
        "fdsink",
        "fd=1",
    ];
    parts.map(str::to_owned).into()
}

/// Shows the selected camera, unless apps may not use cameras at all.
fn start_preview(t: &mut Tuna) {
    let path = selected(&t.webcam).map(|c| c.path.clone());
    let Some(path) = path.filter(|_| !t.settings.bool(NO_CAMERA)) else {
        t.webcam.preview = None;
        return;
    };
    if t.webcam.preview.as_ref().is_some_and(|p| p.path == path) {
        return;
    }
    // The one before lets go of its camera first.
    t.webcam.preview = None;
    let Some(handle) = t.bus.handle() else {
        return;
    };
    let alive = Arc::new(AtomicBool::new(true));
    let mut child = Command::new("gst-launch-1.0")
        .args(pipeline(&path))
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok();
    let output = child.as_mut().and_then(|c| c.stdout.take());
    let failed = output.is_none();
    if let Some(mut output) = output {
        let alive = alive.clone();
        std::thread::spawn(move || {
            let (width, height) = FRAME;
            // Frames that arrive while one is still waiting to be drawn are dropped.
            let drawing = Arc::new(AtomicBool::new(false));
            let mut frame = vec![0; (width * height * 4) as usize];
            while output.read_exact(&mut frame).is_ok() {
                if !alive.load(Ordering::Relaxed) || drawing.swap(true, Ordering::Relaxed) {
                    continue;
                }
                let pixels = Pixels::from_rgba(width, height, frame.clone());
                let (alive, drawing) = (alive.clone(), drawing.clone());
                handle.update(move |t, _| {
                    drawing.store(false, Ordering::Relaxed);
                    if alive.load(Ordering::Relaxed)
                        && let Some(preview) = &mut t.webcam.preview
                    {
                        preview.frame = Some(pixels);
                    }
                });
            }
            if alive.load(Ordering::Relaxed) {
                handle.update(move |t, _| {
                    if let Some(preview) = &mut t.webcam.preview {
                        preview.failed = true;
                    }
                });
            }
        });
    }
    t.webcam.preview = Some(Preview {
        path,
        child,
        frame: None,
        failed,
        alive,
    });
}

/// Lets go of the camera.
pub fn leave(t: &mut Tuna) {
    t.webcam.preview = None;
}

/// The camera's picture, or why there is none.
struct View {
    frame: Option<Pixels>,
    message: &'static str,
}

impl Row<Tuna> for View {
    fn info(&self) -> adw::RowInfo {
        adw::RowInfo {
            key: "webcam-preview".into(),
            title: "Preview".into(),
            subtitle: None,
            visible: true,
        }
    }

    fn build(self: Box<Self>, b: &mut Build<'_, Tuna>) -> El {
        let (width, height) = (FRAME.0 as f32, FRAME.1 as f32);
        // As large as the card has room for, and no larger than the frames.
        let e = el()
            .aspect_fit(width / height)
            .max_w(width)
            .max_h(height)
            .clip_rounded(8.0);
        let e = match &self.frame {
            Some(frame) => e.pixels_fit(frame, SurfaceFit::Fill),
            None => {
                let text = rune::text(self.message).font(b.style.body());
                e.center().child(text.color(b.style.dimmed()))
            }
        };
        let e = e.on_magnify(b.magnify(|t: &mut Tuna, pinched, ev| {
            // A turn of the wheel is all there is of it; a pinch goes on until lifted.
            let ended = pinched.wheel || pinched.phase == GesturePhase::Ended;
            pinch(t, pinched.delta, ended, ev)
        }));
        rune::col()
            .w_full()
            .min_w(0.0)
            .items_center()
            .px(12.0)
            .py(12.0)
            .child(e)
    }
}

pub fn enter(t: &mut Tuna) {
    // Tests use made-up cameras.
    if cfg!(test) {
        return;
    }
    t.webcam.cameras = nodes()
        .into_iter()
        .filter_map(|(path, id, name)| open(path, id, name))
        .collect();
    t.webcam.saved = load(&file());
    start_preview(t);
}

fn selected(state: &State) -> Option<&Camera> {
    let chosen = state
        .cameras
        .iter()
        .find(|c| Some(&c.path) == state.selected.as_ref());
    chosen.or_else(|| state.cameras.first())
}

/// Puts a value on the selected camera and into what is shown.
fn apply(t: &mut Tuna, name: &str, value: i64) {
    let Some(path) = selected(&t.webcam).map(|c| c.path.clone()) else {
        return;
    };
    t.bus.run(set_command(&path, name, value));
    let Some(camera) = t.webcam.cameras.iter_mut().find(|c| c.path == path) else {
        return;
    };
    for control in &mut camera.controls {
        if control.name == name {
            control.value = value;
        }
        let held = match (name, control.name.as_str()) {
            ("white_balance_automatic", "white_balance_temperature")
            | ("focus_automatic_continuous", "focus_absolute") => value != 0,
            ("auto_exposure", "exposure_time_absolute") => value != 1,
            ("insta_auto_exposure", "insta_iso" | "insta_shutter") => value != 0,
            _ => continue,
        };
        control.inactive = held;
    }
}

/// A change made by hand, which is remembered.
fn choose(t: &mut Tuna, name: &str, value: i64, ev: &mut Event<'_>) {
    let Some(id) = selected(&t.webcam).map(|c| c.id.clone()) else {
        return;
    };
    apply(t, name, value);
    if name != NOT_KEPT {
        t.webcam
            .saved
            .entry(id)
            .or_default()
            .insert(name.to_owned(), value);
        save(t, ev);
    }
}

/// Forgets what was changed on the selected camera and puts it back as it came.
fn reset(t: &mut Tuna, ev: &mut Event<'_>) {
    let Some(camera) = selected(&t.webcam).cloned() else {
        return;
    };
    t.webcam.saved.remove(&camera.id);
    let mains = local_mains();
    for control in &camera.controls {
        let value = automatic(control, mains).unwrap_or(control.default);
        apply(t, &control.name, value);
    }
    save(t, ev);
}

fn save(t: &mut Tuna, ev: &mut Event<'_>) {
    if !cfg!(test) && store(&file(), &t.webcam.saved).is_err() {
        ev.toast("Couldn’t save the camera’s settings");
    }
}

pub fn panel(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let Some(camera) = selected(&t.webcam) else {
        let status = StatusPage::new("camera-web-symbolic", "No Camera");
        return Page::status(
            "Webcam",
            status.description("Connect a camera to adjust it"),
        );
    };
    let mut chooser = PreferencesGroup::new();
    if t.webcam.cameras.len() > 1 {
        for other in &t.webcam.cameras {
            let path = other.path.clone();
            let key = format!("webcam-camera-{path}");
            chooser = chooser.row(
                RadioRow::new(key, other.name.clone())
                    .active(other.path == camera.path)
                    .on_activated(move |t: &mut Tuna, _| {
                        t.webcam.selected = Some(path.clone());
                        start_preview(t);
                    }),
            );
        }
    }
    let mut group = PreferencesGroup::new();
    for name in COMMON {
        if let Some(control) = camera.controls.iter().find(|c| c.name == *name) {
            group = add(group, control);
        }
    }
    let mut advanced = ExpanderRow::new("webcam-advanced", "Advanced")
        .subtitle("Exposure, focus, colour and more");
    for control in &camera.controls {
        if !COMMON.contains(&control.name.as_str()) {
            advanced = add(advanced, control);
        }
    }
    let preview = t.webcam.preview.as_ref();
    let view = View {
        frame: preview.and_then(|p| p.frame.clone()),
        message: match preview {
            _ if t.settings.bool(NO_CAMERA) => "Camera access is turned off",
            Some(p) if p.failed => "No preview. Another app may be using the camera.",
            _ => "Starting the camera…",
        },
    };
    let reset = ButtonRow::new("webcam-reset", "Reset to Automatic")
        .on_activated(|t: &mut Tuna, ev| reset(t, ev));
    page.description("Changes apply to every app, and are kept for this camera.")
        .group(chooser)
        .group(PreferencesGroup::new().row(view))
        .group(group)
        .group(PreferencesGroup::new().row(advanced))
        .group(PreferencesGroup::new().row(reset))
}

#[cfg(test)]
mod tests {
    use super::*;

    const LISTING: &str = "
User Controls

                     brightness 0x00980900 (int)    : min=0 max=255 step=1 default=128 value=140 flags=has-min-max
        white_balance_automatic 0x0098090c (bool)   : default=1 value=1
      white_balance_temperature 0x0098091a (int)    : min=2000 max=10000 step=1 default=6400 value=5500 flags=inactive, has-min-max
           power_line_frequency 0x00980918 (menu)   : min=0 max=2 default=3 value=3
\t\t\t\t0: Disabled
\t\t\t\t1: 50 Hz
\t\t\t\t2: 60 Hz
   region_of_interest_rectangle 0x00981ae1 (rect)   : value=(0,0)/1920x1080 flags=has-payload

Camera Controls

                   pan_absolute 0x009a0908 (int)    : min=-522000 max=522000 step=3600 default=0 value=-1014199712 flags=has-min-max
";

    const ZONES: &str = "# comment\nUS\t+404251-0740023\tAmerica/New_York\tEastern\nDE,DK\t+5230+01322\tEurope/Berlin\n";

    fn camera() -> Camera {
        Camera {
            id: "1234:5678:".into(),
            name: "Test Camera".into(),
            path: "/dev/video9".into(),
            controls: parse(LISTING),
        }
    }

    #[test]
    fn listing_is_read() {
        let controls = parse(LISTING);
        let names: Vec<_> = controls.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "pan_absolute",
                "brightness",
                "white_balance_automatic",
                "white_balance_temperature",
                ANTI_FLICKER
            ]
        );
        // Out of range, as the Insta360 Link 2C reports it.
        assert_eq!(controls[0].value, 0);
        assert!(controls[3].inactive);
        assert!(matches!(&controls[4].kind, Kind::Choice(c) if c.len() == 3));
    }

    #[test]
    fn mains_follows_the_time_zone() {
        assert_eq!(mains("America/New_York", ZONES), 2);
        assert_eq!(mains("Europe/Berlin", ZONES), 1);
        assert_eq!(mains("", ZONES), 1);
    }

    #[test]
    fn choices_by_hand_win_over_automatic_ones() {
        let mut saved = Saved::new();
        assert_eq!(
            wanted(&camera(), &saved, 2),
            [
                ("white_balance_automatic".to_owned(), 1),
                (ANTI_FLICKER.to_owned(), 2)
            ]
        );
        let mine = saved.entry("1234:5678:".into()).or_default();
        mine.insert("white_balance_automatic".into(), 0);
        mine.insert("white_balance_temperature".into(), 4000);
        assert_eq!(
            wanted(&camera(), &saved, 2),
            [
                ("white_balance_automatic".to_owned(), 0),
                ("white_balance_temperature".to_owned(), 4000),
                (ANTI_FLICKER.to_owned(), 2)
            ]
        );
    }

    #[test]
    fn saved_choices_survive_the_file() {
        let dir = std::env::temp_dir().join(format!("tuna-cameras-{}", std::process::id()));
        let path = dir.join("cameras.toml");
        let mut saved = Saved::new();
        let mine = saved.entry("046d:0825:AB".into()).or_default();
        mine.insert("brightness".into(), 7);
        store(&path, &saved).unwrap();
        assert_eq!(load(&path), saved);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_switch_frees_the_slider_and_runs_v4l2() {
        let mut t = Tuna::new(
            adw::prelude::Settings::memory(),
            crate::Bus::fake(),
            Some("webcam"),
        );
        t.webcam.cameras = vec![camera()];
        apply(&mut t, "white_balance_automatic", 0);
        assert!(!t.webcam.cameras[0].controls[3].inactive);
        assert_eq!(
            t.bus.ran(),
            [set_command("/dev/video9", "white_balance_automatic", 0)]
        );
    }

    #[test]
    fn a_pinch_on_the_preview_zooms() {
        let mut app = Tuna::new(
            adw::prelude::Settings::memory(),
            crate::Bus::fake(),
            Some("webcam"),
        );
        let mut camera = camera();
        camera.controls = parse(
            "zoom_absolute 0x009a090d (int)    : min=100 max=400 step=1 default=100 value=100",
        );
        app.webcam.cameras = vec![camera];
        let mut t = adw::testing::Tester::new(app, (980.0, 900.0));
        t.settle();
        for y in (80..900).step_by(20) {
            let pinch = rune::MagnifyEvent::new(0.5).at(600.0, y as f32);
            t.runtime().magnify_event(pinch);
            t.settle();
        }
        let zoom = t.app().webcam.cameras[0].controls[0].value;
        assert!(zoom > 100, "no pinch arrived: {zoom}");
    }
}
