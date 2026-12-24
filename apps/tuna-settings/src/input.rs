//! Which pointing devices there are.

use std::fs;
use std::path::Path;

/// The kinds of devices settings depend on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Devices {
    pub mouse: bool,
    pub touchpad: bool,
    pub touchscreen: bool,
    pub stick: bool,
    pub tablet: bool,
}

impl Devices {
    /// Asks udev's database about each input device.
    pub fn plugged_in() -> Self {
        let mut all = Self::default();
        for device in fs::read_dir("/sys/class/input")
            .into_iter()
            .flatten()
            .flatten()
        {
            let name = device.file_name();
            if name.to_string_lossy().starts_with("event") {
                all.add(&properties(&device.path()));
            }
        }
        all
    }

    fn add(&mut self, properties: &str) {
        let has = |name: &str| {
            properties.lines().any(|line| {
                line.trim_start_matches("E:")
                    .strip_prefix(name)
                    .is_some_and(|v| v == "=1")
            })
        };
        // A pointing stick says that it is a mouse too.
        let stick = has("ID_INPUT_POINTINGSTICK");
        self.stick |= stick;
        self.mouse |= has("ID_INPUT_MOUSE") && !stick;
        self.touchpad |= has("ID_INPUT_TOUCHPAD");
        self.touchscreen |= has("ID_INPUT_TOUCHSCREEN");
        self.tablet |= has("ID_INPUT_TABLET");
    }
}

fn properties(device: &Path) -> String {
    let read = |path: &Path| fs::read_to_string(path).unwrap_or_default();
    let number = read(&device.join("dev"));
    let database = read(Path::new(&format!("/run/udev/data/c{}", number.trim())));
    // Where there is no database, as in tests, the device itself may say.
    database + "\n" + &read(&device.join("uevent"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sticks_are_not_mice() {
        let mut all = Devices::default();
        all.add("I:123\nE:ID_INPUT=1\nE:ID_INPUT_MOUSE=1\nE:ID_INPUT_POINTINGSTICK=1");
        assert!(all.stick && !all.mouse);
        all.add("ID_INPUT_MOUSE=1\nID_INPUT_TOUCHPAD=0");
        assert!(all.mouse && !all.touchpad);
    }
}
