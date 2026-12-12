// SPDX-License-Identifier: GPL-3.0-or-later
//! What each goal means for a device: tuned to the kind of device, and for
//! built-in speakers to the computer's model, its kind and whether it has a
//! woofer.
//!
//! Nothing here is measured: speakers' real limits need a microphone. The
//! model table holds tunings made by ear on that model; for other models
//! the kind of computer and the sound chip decide.

use crate::device::{Class, Device};
use crate::tuning::Tuning;

/// The goals, as `lishkara-sound goal` names them.
pub const GOALS: [&str; 5] = ["bass", "quality", "loud", "life", "ears"];

/// The goals offered for a kind of device: headphones have no speakers to
/// spare, so no Max speaker life.
pub fn goals(class: Class) -> &'static [&'static str] {
    match class {
        Class::Headphones => &["bass", "quality", "loud", "ears"],
        _ => &GOALS,
    }
}

/// `goal` as it applies to a kind of device: headphones' old "life" (Max
/// hearing safety) is now Safest for ears. `None` if there's no such goal.
pub fn fit(class: Class, goal: &str) -> Option<&'static str> {
    let goal = if class == Class::Headphones && goal == "life" {
        "ears"
    } else {
        goal
    };
    goals(class).iter().copied().find(|g| *g == goal)
}

/// Built-in speakers tuned by ear on that model: (model name, Max quality's
/// low cut in Hz). Matched against the start of the model's name.
const SPEAKER_MODELS: &[(&str, f32)] = &[("ThinkPad T480s", 120.0)];

/// A goal's name and what it does, for this kind of device.
pub fn goal_text(class: Class, goal: &str) -> (&'static str, &'static str) {
    match (class, goal) {
        (Class::Headphones, "bass") => ("Max bass", "More low end, still clean."),
        (Class::Headphones, "quality") => (
            "Max quality",
            "Untouched, as recorded, with only a safety limiter.",
        ),
        (Class::Headphones, "loud") => (
            "Max volume",
            "About as loud as 150% volume, with the peaks held under the limit.",
        ),
        (Class::Headphones, _) => (
            "Safest for ears",
            "Sudden loud sounds held far down, and the sharp highs that tire \
             the ear softened.",
        ),
        (_, "ears") => (
            "Safest for ears",
            "Loud peaks held down and harsh highs softened, for long listening.",
        ),
        (_, "bass") => (
            "Max bass",
            "Fuller, deeper sound: the most bass the speakers can play cleanly.",
        ),
        (_, "quality") => (
            "Max quality",
            "Clear and balanced: as close to the recording as the speakers allow.",
        ),
        (_, "loud") => (
            "Max volume",
            "About as loud as 150% volume, with the peaks held under the limit.",
        ),
        _ => (
            "Max speaker life",
            "Gentlest on the speakers: no bass boost, the most headroom.",
        ),
    }
}

/// Max quality's low cut for built-in speakers, and what it's based on.
fn speaker_cut(d: &Device) -> (f32, String) {
    let parts = |mut cut: f32, mut basis: String| {
        if d.woofer {
            // A woofer plays lower than the small speakers alone.
            cut -= 30.0;
            basis.push_str(", with a woofer");
        }
        (cut.max(80.0), basis)
    };
    if let Some((model, cut)) = SPEAKER_MODELS.iter().find(|(m, _)| d.model.starts_with(m)) {
        return parts(*cut, format!("Lishkara's profile for the {model}"));
    }
    let (cut, kind) = match d.chassis {
        // Smaller speakers.
        "tablet" | "convertible" | "detachable" => (160.0, d.chassis),
        // Bigger speakers.
        "all-in-one" | "desktop" => (100.0, d.chassis),
        _ => (120.0, "laptop"),
    };
    let chip = if d.codec.is_empty() {
        String::new()
    } else {
        format!(", {}", d.codec)
    };
    parts(cut, format!("a typical {kind}'s speakers{chip}"))
}

/// What the tuning of `d` is based on, in a few words.
pub fn basis(d: &Device) -> String {
    match d.class {
        Class::Speakers => speaker_cut(d).1,
        Class::Headphones => "headphones in general".into(),
        Class::External => "external speakers in general".into(),
    }
}

/// `goal`'s tuning for `d`.
pub fn tuning(d: &Device, goal: &str) -> Tuning {
    match d.class {
        Class::Speakers => speakers(speaker_cut(d).0, goal),
        Class::Headphones => headphones(goal),
        Class::External => external(goal),
    }
}

fn bands(freqs: &[f32], gains: &[f32]) -> Vec<(f32, f32)> {
    freqs.iter().copied().zip(gains.iter().copied()).collect()
}

const SPEAKER_BANDS: [f32; 7] = [250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0];
const FULL_BANDS: [f32; 10] = [
    32.0, 64.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0,
];

fn speakers(cut: f32, goal: &str) -> Tuning {
    let quality = [2.0, 1.0, -1.0, 0.0, 1.0, 1.5, 1.0];
    match goal {
        "bass" => Tuning {
            low_cut: cut - 10.0,
            bands: bands(
                &[180.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0],
                &[3.5, 1.5, -1.0, 0.0, 1.0, 1.5, 1.0],
            ),
            bass: 4.0,
            boost: 0.0,
            ceiling: -1.0,
        },
        "loud" => Tuning {
            low_cut: cut + 20.0,
            bands: bands(&SPEAKER_BANDS, &quality),
            bass: 2.0,
            boost: 6.0,
            ceiling: -1.0,
        },
        // The ear is most sensitive, and tires first, around 2 to 5 kHz.
        "ears" => Tuning {
            low_cut: cut + 20.0,
            bands: bands(&SPEAKER_BANDS, &[1.0, 0.5, -0.5, -1.5, -2.5, -1.0, 0.0]),
            bass: 1.0,
            boost: 0.0,
            ceiling: -6.0,
        },
        "life" => Tuning {
            low_cut: cut + 40.0,
            bands: bands(&SPEAKER_BANDS, &[0.0, 0.0, -1.0, 0.0, 1.0, 1.5, 1.0]),
            bass: 0.0,
            boost: 0.0,
            ceiling: -3.0,
        },
        _ => Tuning {
            low_cut: cut,
            bands: bands(&SPEAKER_BANDS, &quality),
            bass: 2.0,
            boost: 0.0,
            ceiling: -1.0,
        },
    }
}

fn headphones(goal: &str) -> Tuning {
    let flat = [0.0; 10];
    let (gains, boost, ceiling) = match goal {
        "bass" => (
            [3.0, 4.0, 2.5, 0.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            0.0,
            -1.0,
        ),
        "loud" => (flat, 6.0, -1.0),
        // Right at the ear: peaks held lowest, and less of 2 to 8 kHz.
        "ears" | "life" => (
            [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, -1.5, -3.0, -1.5, 0.0],
            0.0,
            -12.0,
        ),
        _ => (flat, 0.0, -1.0),
    };
    Tuning {
        // Headphones play the lowest bass; only what nobody hears goes.
        low_cut: 20.0,
        bands: bands(&FULL_BANDS, &gains),
        bass: 0.0,
        boost,
        ceiling,
    }
}

fn external(goal: &str) -> Tuning {
    let flat = [0.0; 10];
    let (low_cut, gains, boost, ceiling) = match goal {
        "bass" => (
            40.0,
            [0.0, 3.0, 2.0, 0.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            0.0,
            -1.0,
        ),
        "loud" => (40.0, flat, 6.0, -1.0),
        "life" => (80.0, flat, 0.0, -3.0),
        "ears" => (
            40.0,
            [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, -1.0, -2.5, -1.0, 0.0],
            0.0,
            -8.0,
        ),
        _ => (40.0, flat, 0.0, -1.0),
    };
    Tuning {
        low_cut,
        bands: bands(&FULL_BANDS, &gains),
        bass: 0.0,
        boost,
        ceiling,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn speakers_of(model: &str, chassis: &'static str, woofer: bool) -> Device {
        Device {
            sink: "s".into(),
            description: "Built-in Audio".into(),
            route: "Speakers".into(),
            class: Class::Speakers,
            model: model.into(),
            chassis,
            codec: "Realtek ALC257".into(),
            woofer,
        }
    }

    #[test]
    fn tunes_to_the_speakers() {
        let t480s = speakers_of("ThinkPad T480s", "laptop", false);
        assert_eq!(tuning(&t480s, "quality").low_cut, 120.0);
        assert_eq!(tuning(&t480s, "life").low_cut, 160.0);
        assert!(basis(&t480s).contains("profile for the ThinkPad T480s"));
        let tablet = speakers_of("Some Tablet", "tablet", false);
        assert_eq!(tuning(&tablet, "quality").low_cut, 160.0);
        assert!(basis(&tablet).contains("tablet"));
        let woofer = speakers_of("Other", "laptop", true);
        assert_eq!(tuning(&woofer, "quality").low_cut, 90.0);
        assert_eq!(tuning(&woofer, "bass").low_cut, 80.0);
        // Every goal keeps a limiter at or under -1 dB.
        for goal in GOALS {
            for d in [&t480s, &tablet, &woofer] {
                assert!(tuning(d, goal).ceiling <= -1.0);
            }
        }
    }

    #[test]
    fn headphones_are_left_flat_for_quality() {
        let mut d = speakers_of("", "", false);
        d.class = Class::Headphones;
        let t = tuning(&d, "quality");
        assert!(t.bands.iter().all(|b| b.1 == 0.0) && t.bass == 0.0 && t.low_cut == 20.0);
        assert_eq!(fit(Class::Headphones, "life"), Some("ears"));
        assert_eq!(goal_text(Class::Headphones, "ears").0, "Safest for ears");
    }

    #[test]
    fn safest_for_ears_is_tuned_to_the_device() {
        let speakers = speakers_of("ThinkPad T480s", "laptop", false);
        let mut phones = speakers.clone();
        phones.class = Class::Headphones;
        let s = tuning(&speakers, "ears");
        let h = tuning(&phones, "ears");
        // Headphones are at the ear: held lower than speakers.
        assert!(h.ceiling < s.ceiling && s.ceiling <= -6.0);
        // The speakers stay protected: a cut above Max quality's.
        assert_eq!(s.low_cut, 140.0);
        // Less of the range the ear tires in, on both.
        for t in [&s, &h] {
            assert!(t.bands.iter().any(|b| b.0 == 4000.0 && b.1 <= -2.5));
        }
    }
}
