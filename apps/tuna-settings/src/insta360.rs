//! What Insta360 Link cameras offer beyond the standard controls, through the vendor's UVC
//! extension unit. The selectors and values are those of Link Studio (MIT, see NOTICE.md).

use std::ffi::{c_int, c_ulong};
use std::fs::{File, OpenOptions};
use std::io;
use std::os::fd::AsRawFd;
use std::time::Duration;

use crate::webcam::{Control, Kind};

/// Marks the names of the controls handled here.
pub const PREFIX: &str = "insta_";

const UNIT: u8 = 9;
const SET: u8 = 0x01;
const GET: u8 = 0x81;
const LENGTH: u8 = 0x85;

const MODE: u8 = 0x02;
const MICROPHONE: u8 = 0x07;
const EXPOSURE_COMPENSATION: u8 = 0x09;
const FRAMING: u8 = 0x13;
const ISO: u8 = 0x19;
const FEATURES: u8 = 0x1b;
const SHUTTER: u8 = 0x1d;
const AUTO_EXPOSURE: u8 = 0x1e;

/// The modes, and the second byte each is asked for with.
const MODES: &[(i64, u8, &str)] = &[
    (0, 0x00, "Normal"),
    (1, 0x00, "AI Tracking"),
    (4, 0x01, "Whiteboard"),
    (5, 0x03, "Overhead"),
    (6, 0x10, "Desk View"),
];

/// Shutter speeds, as the fraction of a second the camera counts in.
const SHUTTERS: &[i64] = &[30, 50, 60, 100, 120, 250, 500, 1000];

#[repr(C)]
struct Query {
    unit: u8,
    selector: u8,
    query: u8,
    size: u16,
    data: *mut u8,
}

/// `UVCIOC_CTRL_QUERY`, which is `_IOWR('u', 0x21, struct uvc_xu_control_query)`.
const CTRL_QUERY: c_ulong =
    (3 << 30) | ((size_of::<Query>() as c_ulong) << 16) | ((b'u' as c_ulong) << 8) | 0x21;

unsafe extern "C" {
    fn ioctl(fd: c_int, request: c_ulong, ...) -> c_int;
}

struct Unit(File);

impl Unit {
    fn open(path: &str) -> io::Result<Self> {
        OpenOptions::new()
            .read(true)
            .write(true)
            .open(path)
            .map(Self)
    }

    fn query(&self, selector: u8, query: u8, data: &mut [u8]) -> io::Result<()> {
        let mut request = Query {
            unit: UNIT,
            selector,
            query,
            size: u16::try_from(data.len()).map_err(io::Error::other)?,
            data: data.as_mut_ptr(),
        };
        // SAFETY: the request is laid out as the kernel's, and `data` outlives the call with
        // the length given.
        let done = unsafe { ioctl(self.0.as_raw_fd(), CTRL_QUERY, &raw mut request) };
        if done < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    fn get(&self, selector: u8) -> io::Result<Vec<u8>> {
        let mut length = [0; 2];
        self.query(selector, LENGTH, &mut length)?;
        let mut data = vec![0; u16::from_le_bytes(length).into()];
        self.query(selector, GET, &mut data)?;
        Ok(data)
    }

    fn number(&self, selector: u8) -> io::Result<i64> {
        let data = self.get(selector)?;
        let mut low = [0; 2];
        for (to, from) in low.iter_mut().zip(&data) {
            *to = *from;
        }
        Ok(u16::from_le_bytes(low).into())
    }

    fn put(&self, selector: u8, mut data: Vec<u8>) -> io::Result<()> {
        self.query(selector, SET, &mut data)
    }
}

fn control(name: &str, title: &'static str, kind: Kind, default: i64, value: i64) -> Control {
    Control {
        name: format!("{PREFIX}{name}"),
        title,
        kind,
        default,
        value,
        inactive: false,
    }
}

fn choices(from: &[(i64, &str)]) -> Kind {
    Kind::Choice(
        from.iter()
            .map(|&(i, label)| (i, label.to_owned()))
            .collect(),
    )
}

/// The shutter speed offered that is closest to what the camera says, which is often one off.
fn nearest_shutter(value: i64) -> i64 {
    let closest = SHUTTERS.iter().min_by_key(|s| (**s - value).abs());
    closest.copied().unwrap_or(60)
}

/// The vendor's controls on this camera; none if it doesn't answer to them.
pub fn controls(path: &str) -> Vec<Control> {
    read(path).unwrap_or_default()
}

fn read(path: &str) -> io::Result<Vec<Control>> {
    let unit = Unit::open(path)?;
    let features = unit.number(FEATURES)?;
    let feature = |bit: u8| i64::from(features >> bit & 1 == 1);
    let auto = unit.number(AUTO_EXPOSURE)? == 2;
    let mode = unit.get(MODE)?.first().map_or(0, |&m| i64::from(m));
    let mode = if MODES.iter().any(|m| m.0 == mode) {
        mode
    } else {
        0
    };
    let modes: Vec<_> = MODES.iter().map(|&(i, _, label)| (i, label)).collect();
    let compensation = unit.number(EXPOSURE_COMPENSATION)? as u16 as i16;
    let shutters = SHUTTERS.iter().map(|&s| (s, format!("1/{s} s"))).collect();
    let mut all = vec![
        control("mode", "Camera Mode", choices(&modes), 0, mode),
        control(
            "framing",
            "Framing",
            choices(&[(1, "Head"), (2, "Half Body"), (3, "Whole Body")]),
            1,
            unit.number(FRAMING)?,
        ),
        control("hdr", "HDR", Kind::Switch, 0, feature(2)),
        control("mirror", "Mirror Picture", Kind::Switch, 0, feature(3)),
        control("gesture_zoom", "Gesture Zoom", Kind::Switch, 0, feature(4)),
        control(
            "auto_exposure",
            "Automatic Exposure",
            Kind::Switch,
            1,
            auto.into(),
        ),
        control(
            "exposure_compensation",
            "Exposure Compensation",
            Kind::Range {
                min: 0,
                max: 100,
                step: 1,
            },
            50,
            (i64::from(compensation) / 6 + 50).clamp(0, 100),
        ),
        control(
            "iso",
            "ISO",
            Kind::Range {
                min: 100,
                max: 3200,
                step: 100,
            },
            100,
            unit.number(ISO)?.clamp(100, 3200),
        ),
        control(
            "shutter",
            "Shutter Speed",
            Kind::Choice(shutters),
            60,
            nearest_shutter(unit.number(SHUTTER)?),
        ),
        control(
            "microphone",
            "Microphone",
            choices(&[
                (1, "Voice Focus"),
                (2, "Voice Suppression"),
                (0, "Music Balance"),
            ]),
            1,
            unit.number(MICROPHONE)?,
        ),
    ];
    for c in &mut all {
        c.inactive = auto && [format!("{PREFIX}iso"), format!("{PREFIX}shutter")].contains(&c.name);
    }
    Ok(all)
}

/// Sets one of the controls, then gives the camera a moment: writes in quick succession can
/// wedge it.
pub fn set(path: &str, name: &str, value: i64) -> io::Result<()> {
    let unit = Unit::open(path)?;
    let byte = u8::try_from(value).map_err(io::Error::other);
    let word = u16::try_from(value).map(|v| v.to_le_bytes().to_vec());
    let word = word.map_err(io::Error::other);
    match name.strip_prefix(PREFIX).unwrap_or(name) {
        "mode" => set_mode(&unit, byte?)?,
        "framing" => unit.put(FRAMING, vec![byte?])?,
        "microphone" => unit.put(MICROPHONE, vec![byte?])?,
        "auto_exposure" => unit.put(AUTO_EXPOSURE, vec![if value != 0 { 2 } else { 1 }])?,
        "exposure_compensation" => {
            let wire = i16::try_from((value - 50) * 6).map_err(io::Error::other)?;
            unit.put(EXPOSURE_COMPENSATION, wire.to_le_bytes().to_vec())?;
        }
        "iso" => unit.put(ISO, word?)?,
        "shutter" => unit.put(SHUTTER, word?)?,
        feature @ ("hdr" | "mirror" | "gesture_zoom") => {
            let bit = match feature {
                "hdr" => 2,
                "mirror" => 3,
                _ => 4,
            };
            let now = u16::try_from(unit.number(FEATURES)?).map_err(io::Error::other)?;
            let new = if value != 0 {
                now | 1 << bit
            } else {
                now & !(1 << bit)
            };
            unit.put(FEATURES, new.to_le_bytes().to_vec())?;
        }
        other => return Err(io::Error::other(format!("no control called {other}"))),
    }
    std::thread::sleep(Duration::from_millis(200));
    Ok(())
}

/// The camera only takes a mode while it is streaming, and after being told to stop the last.
fn set_mode(unit: &Unit, mode: u8) -> io::Result<()> {
    let second = MODES.iter().find(|m| m.0 == i64::from(mode)).map(|m| m.1);
    let second = second.ok_or_else(|| io::Error::other("no such mode"))?;
    let length = unit.get(MODE)?.len().max(2);
    unit.put(MODE, vec![0; length])?;
    if mode != 0 {
        std::thread::sleep(Duration::from_millis(600));
        let mut data = vec![0; length];
        data[..2].copy_from_slice(&[mode, second]);
        unit.put(MODE, data)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_query_is_the_kernels() {
        assert_eq!(CTRL_QUERY, 0xc010_7521);
    }

    #[test]
    fn shutter_speeds_are_rounded_to_those_offered() {
        assert_eq!(nearest_shutter(29), 30);
        assert_eq!(nearest_shutter(59), 60);
        assert_eq!(nearest_shutter(8000), 1000);
    }

    #[test]
    fn a_camera_that_isnt_there_has_no_controls() {
        assert!(controls("/dev/no-such-camera").is_empty());
    }
}
