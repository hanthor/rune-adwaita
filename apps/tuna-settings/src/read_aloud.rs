//! Read Aloud: the voice, speed and pitch it speaks with, and when it speaks.
//!
//! The voice is also written for libspiel and Orca, as the Speech page of GNOME Settings does in
//! TunaOS, so that the screen reader sounds the same.

use std::collections::BTreeMap;
use std::process::{Child, Command, Stdio};

use adw::prelude::*;
use gio::glib::{self, prelude::*};

use crate::Tuna;
use crate::keys::*;
use crate::panels::{group, switch};
use crate::picker::{Item, Picker};

const SAMPLE: &str = "This is how your computer will sound when it speaks.";

/// Orca's speed scale is 0 to 100 with this in the middle; its pitch scale is 0 to 10.
const NORMAL_SPEED: f64 = 50.0;
const PITCH_SCALE: f64 = 5.0;

/// A voice, as `spiel --list-voices` tells of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Voice {
    /// The provider's bus name.
    provider: String,
    name: String,
    identifier: String,
    languages: String,
}

impl Voice {
    /// `piper` of `ai.piper.Speech.Provider`, which is what `org.tuna.speech` holds.
    fn short_provider(&self) -> String {
        let mut parts = self.provider.split('.');
        let first = parts.next().unwrap_or_default();
        parts.next().unwrap_or(first).to_lowercase()
    }

    fn speaks(&self, language: &str) -> bool {
        let primary = |tag: &str| {
            let tag = tag.split(['-', '_', '.', '@']).next().unwrap_or_default();
            tag.to_lowercase()
        };
        self.languages
            .split(',')
            .any(|l| primary(l) == primary(language))
    }

    fn id(&self) -> String {
        format!("{}\t{}", self.provider, self.identifier)
    }

    fn title(&self) -> String {
        format!("{} · {}", self.name, self.short_provider())
    }
}

#[derive(Default)]
pub struct State {
    voices: Vec<Voice>,
    /// The sample being spoken.
    sample: Option<Child>,
}

/// A header, then NAME LANGUAGES IDENTIFIER PROVIDER. Names have spaces, so read from the right.
fn parse(listing: &str) -> Vec<Voice> {
    let voice = |line: &str| {
        let mut columns = line.split_whitespace().rev();
        let provider = columns.next()?.to_owned();
        let identifier = columns.next()?.to_owned();
        let languages = columns.next()?.to_owned();
        let mut name: Vec<_> = columns.collect();
        name.reverse();
        Some(Voice {
            provider,
            identifier,
            languages,
            name: name.join(" "),
        })
    };
    listing.lines().skip(1).filter_map(voice).collect()
}

pub fn enter(t: &mut Tuna) {
    t.bus.background(
        || {
            let listed = Command::new("spiel").arg("--list-voices").output();
            listed.map_or_else(
                |_| Vec::new(),
                |out| parse(&String::from_utf8_lossy(&out.stdout)),
            )
        },
        |t, voices, _| t.read_aloud.voices = voices,
    );
}

/// Stops the sample.
pub fn leave(t: &mut Tuna) {
    if let Some(mut sample) = t.read_aloud.sample.take() {
        let _ = sample.kill();
        let _ = sample.wait();
    }
}

/// The voice Read Aloud would use now, picked as its service picks it.
fn current<'a>(s: &Settings, voices: &'a [Voice]) -> Option<&'a Voice> {
    let provider = s.string(speech::PROVIDER).to_lowercase();
    let mut wanted = s.string(speech::VOICE);
    if wanted.is_empty()
        && let Some((_, voice)) = s
            .variant(spiel::DEFAULT_VOICE)
            .and_then(|v| v.as_maybe())
            .and_then(|v| v.get::<(String, String)>())
    {
        wanted = voice;
    }
    let ours = |v: &&Voice| v.provider.to_lowercase().contains(&provider);
    let of = |name: &str| {
        let mut ours = voices.iter().filter(ours);
        ours.find(|v| v.provider.contains(name))
    };
    voices
        .iter()
        .find(|v| v.identifier == wanted)
        .or_else(|| {
            voices.iter().filter(ours).find(|v| {
                let id = v.identifier.to_lowercase();
                v.provider.contains("piper") && id.contains("ljspeech") && id.contains("high")
            })
        })
        .or_else(|| of("piper"))
        .or_else(|| of("espeak"))
        .or_else(|| voices.iter().find(ours))
}

/// Saves a voice for Read Aloud, Spiel's other users and Orca. False if Read Aloud's can't be.
fn choose(s: &Settings, voice: &Voice, language: &str) -> bool {
    let saved = s.set_string(speech::PROVIDER, &voice.short_provider())
        && s.set_string(speech::VOICE, &voice.identifier);
    // The others may not be installed.
    let pair = (voice.provider.clone(), voice.identifier.clone());
    s.set_variant(spiel::DEFAULT_VOICE, &Some(pair.clone()).to_variant());
    let mut languages: BTreeMap<String, (String, String)> = s
        .variant(spiel::LANGUAGE_VOICES)
        .and_then(|v| v.get())
        .unwrap_or_default();
    languages.insert(language.to_owned(), pair);
    s.set_variant(spiel::LANGUAGE_VOICES, &languages.to_variant());
    s.set_string(orca_speech::SERVER, "spiel");
    s.set_string(orca_speech::SYNTHESIZER, &voice.provider);
    s.set_string(orca_voice::NAME, &voice.name);
    s.set_string(orca_voice::LANGUAGE, language);
    s.set_bool(orca_voice::ESTABLISHED, true);
    saved
}

/// Spiel's rate for a place on the speed slider, as Orca maps it.
fn rate_for(speed: f64) -> f64 {
    let rate = if speed <= NORMAL_SPEED {
        speed / NORMAL_SPEED
    } else {
        speed / 5.0 - 9.0
    };
    rate.clamp(0.1, 10.0)
}

fn speed_for(rate: f64) -> f64 {
    if rate <= 1.0 {
        rate * NORMAL_SPEED
    } else if rate < 10.0 {
        (rate + 9.0) * 5.0
    } else {
        100.0
    }
}

fn set_speed(s: &Settings, speed: f64) -> bool {
    s.set_number(orca_voice::RATE, speed);
    s.set_bool(orca_voice::ESTABLISHED, true);
    s.set_number(speech::RATE, rate_for(speed))
}

fn set_pitch(s: &Settings, pitch: f64) -> bool {
    s.set_number(orca_voice::PITCH, pitch);
    s.set_bool(orca_voice::ESTABLISHED, true);
    s.set_number(speech::PITCH, (pitch / PITCH_SCALE).clamp(0.5, 2.0))
}

/// What the Test button runs.
fn sample_arguments(s: &Settings, voice: &Voice) -> Vec<String> {
    vec![
        format!("--rate={}", s.number(speech::RATE)),
        format!("--pitch={}", s.number(speech::PITCH)),
        format!("--voice={}", voice.identifier),
        format!("--provider={}", voice.provider),
        "--".to_owned(),
        SAMPLE.to_owned(),
    ]
}

fn test(t: &mut Tuna, ev: &mut Event<'_>) {
    leave(t);
    let Some(voice) = current(&t.settings, &t.read_aloud.voices) else {
        return;
    };
    let spoken = Command::new("spiel")
        .args(sample_arguments(&t.settings, voice))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    match spoken {
        Ok(child) => t.read_aloud.sample = Some(child),
        Err(_) => ev.toast("Couldn’t speak"),
    }
}

fn language() -> String {
    let all = glib::language_names();
    let first = all.first().map_or("en", |l| l.as_str());
    let primary = first.split(['-', '_', '.', '@']).next().unwrap_or("en");
    // The "C" locale names no language.
    if primary == "C" { "en" } else { primary }.to_lowercase()
}

fn voice_row(t: &Tuna) -> NavigationRow<Tuna> {
    let now = current(&t.settings, &t.read_aloud.voices);
    NavigationRow::new("read-aloud-voice", "Voice")
        .value(now.map_or_else(|| "None Found".to_owned(), Voice::title))
        .enabled(now.is_some() && t.settings.is_writable(speech::VOICE))
        .on_activated(|t: &mut Tuna, _| {
            let language = language();
            let voices = &t.read_aloud.voices;
            let any = voices.iter().any(|v| v.speaks(&language));
            let items: Vec<_> = voices
                .iter()
                .filter(|v| !any || v.speaks(&language))
                .map(|v| Item::new(v.id(), v.title()).subtitle(v.languages.clone()))
                .collect();
            let now = current(&t.settings, voices).map_or_else(String::new, Voice::id);
            t.picker = Some(Picker::new("Voice", items, now, move |t, picked, ev| {
                let Some(voice) = t.read_aloud.voices.iter().find(|v| v.id() == picked) else {
                    return;
                };
                if !choose(&t.settings, voice, &language) {
                    ev.toast("Couldn’t save this setting");
                }
            }));
        })
}

pub fn page(t: &Tuna, page: Page<Tuna>) -> Page<Tuna> {
    let s = &t.settings;
    if !s.has(speech::VOICE) {
        let status = StatusPage::new("audio-speakers-symbolic", "No Read Aloud");
        return Page::status(
            "Read Aloud",
            status.description("Read Aloud is part of Tuna Desktop, which isn’t installed."),
        );
    }
    let speed = SliderRow::new("read-aloud-speed", "Speed", 0.0, 100.0)
        .value(speed_for(s.number(speech::RATE)))
        .mark(NORMAL_SPEED)
        .ends("Slow", "Fast")
        .enabled(s.is_writable(speech::RATE))
        .on_change(|t: &mut Tuna, speed, ev| {
            if !set_speed(&t.settings, speed) {
                ev.toast("Couldn’t save this setting");
            }
        });
    // Half to twice the voice's own pitch, which is all Read Aloud takes.
    let pitch = SliderRow::new("read-aloud-pitch", "Pitch", 2.5, 10.0)
        .value(s.number(speech::PITCH) * PITCH_SCALE)
        .mark(PITCH_SCALE)
        .ends("Low", "High")
        .enabled(s.is_writable(speech::PITCH))
        .on_change(|t: &mut Tuna, pitch, ev| {
            if !set_pitch(&t.settings, pitch) {
                ev.toast("Couldn’t save this setting");
            }
        });
    let keys = [read_aloud_keys::SELECTION, read_aloud_keys::WINDOW]
        .map(|k| s.strings(k).first().cloned().unwrap_or_default());
    let which: Vec<_> = keys
        .iter()
        .zip(["for the selection", "for the window"])
        .filter(|(k, _)| !k.is_empty())
        .map(|(k, what)| format!("{} {what}", crate::typing::label(k)))
        .collect();
    page.group(
        PreferencesGroup::new()
            .row(voice_row(t))
            .row(speed)
            .row(pitch)
            .row(
                ButtonRow::new("read-aloud-test", "Test Voice")
                    .enabled(current(s, &t.read_aloud.voices).is_some())
                    .on_activated(test),
            ),
    )
    .group(
        group("When to Read")
            .row(switch(t, speech::SHORTCUTS, "Keyboard Shortcuts").subtitle(which.join(", ")))
            .row(
                NavigationRow::new("read-aloud-shortcuts", "View and Customize Shortcuts")
                    .on_activated(|t: &mut Tuna, ev| t.open("shortcuts", ev)),
            )
            .row(switch(t, speech::NOTIFICATIONS, "Read Notifications"))
            .row(
                switch(t, speech::CLIPBOARD, "Read Copied Text")
                    .subtitle("What you choose in the clipboard history"),
            ),
    )
    .group(
        PreferencesGroup::new()
            .row(switch(t, speech::HIGHLIGHT, "Show What Is Being Read"))
            .row(switch(t, speech::TOGGLE, "Button in Quick Settings")),
    )
}

#[cfg(test)]
pub fn sample(t: &mut Tuna) {
    t.read_aloud.voices = parse(
        "NAME  LANGUAGES  IDENTIFIER PROVIDER\n\
         English (America)  en-us  gmw/en-US  org.espeak.Speech.Provider\n\
         ljspeech  en-us  en_US-ljspeech-high ai.piper.Speech.Provider\n",
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn voices() -> Vec<Voice> {
        parse(
            "NAME                      LANGUAGES  IDENTIFIER PROVIDER\n\
             English (America)         en-us      gmw/en-US  org.espeak.Speech.Provider\n\
             ljspeech                  en-us      en_US-ljspeech-high ai.piper.Speech.Provider\n",
        )
    }

    #[test]
    fn voices_are_listed() {
        let all = voices();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].name, "English (America)");
        assert_eq!(all[0].identifier, "gmw/en-US");
        assert_eq!(all[0].short_provider(), "espeak");
        assert!(all[1].speaks("en_GB") && !all[1].speaks("fr"));
        assert!(parse("").is_empty());
    }

    #[test]
    fn speed_is_mapped_as_orca_maps_it() {
        for (speed, rate) in [
            (0.0, 0.1),
            (25.0, 0.5),
            (50.0, 1.0),
            (60.0, 3.0),
            (100.0, 10.0),
        ] {
            assert!((rate_for(speed) - rate).abs() < 1e-9, "{speed}");
        }
        for rate in [0.5, 1.0, 1.25, 5.0] {
            assert!((rate_for(speed_for(rate)) - rate).abs() < 1e-9, "{rate}");
        }
        assert_eq!(speed_for(10.0), 100.0);
    }

    #[test]
    fn a_chosen_voice_is_saved_and_tested() {
        let s = Settings::memory();
        if !s.has(speech::VOICE) {
            return;
        }
        let all = voices();
        assert_eq!(current(&s, &all), Some(&all[1]), "Piper’s voice by default");
        assert!(choose(&s, &all[0], "en"));
        assert_eq!(s.string(speech::PROVIDER), "espeak");
        assert_eq!(s.string(speech::VOICE), "gmw/en-US");
        assert_eq!(current(&s, &all), Some(&all[0]));
        assert!(set_speed(&s, 60.0) && set_pitch(&s, 10.0));
        assert_eq!(s.number(speech::RATE), 3.0);
        assert_eq!(s.number(speech::PITCH), 2.0);
        let args = sample_arguments(&s, &all[0]);
        assert_eq!(
            args[..4],
            [
                "--rate=3",
                "--pitch=2",
                "--voice=gmw/en-US",
                "--provider=org.espeak.Speech.Provider"
            ]
        );
        if s.has(spiel::DEFAULT_VOICE) {
            let default = s.variant(spiel::DEFAULT_VOICE).and_then(|v| v.as_maybe());
            assert_eq!(
                default.and_then(|v| v.get::<(String, String)>()),
                Some((all[0].provider.clone(), all[0].identifier.clone()))
            );
        }
    }
}
