// SPDX-License-Identifier: GPL-3.0-or-later
//! The tuning of each output device: an EasyEffects preset per device, an
//! autoload so EasyEffects uses it whenever that device plays, and the goal
//! chosen for it (or `custom`, tuned by hand in Advanced).
//!
//! Every preset is the same chain: a low cut, an equalizer, a bass enhancer
//! and, last, a limiter, so nothing reaches the device clipped.
//!
//! Files: presets in `~/.local/share/easyeffects/output/`, autoloads in
//! `…/autoload/output/`, the goals in `~/.local/state/lishkara/sound.json`.

use std::collections::BTreeMap;
use std::io::BufRead;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};

use crate::device::{self, Class, Device};
use crate::profile;

/// Hand-made tuning: what Advanced shows and changes, and what a goal is.
#[derive(Debug, Clone, PartialEq)]
pub struct Tuning {
    /// The low cut, in Hz: the device gets nothing below it.
    pub low_cut: f32,
    /// The equalizer bands after the low cut: (frequency in Hz, gain in dB).
    pub bands: Vec<(f32, f32)>,
    /// The bass enhancer's amount; 0 turns it off.
    pub bass: f32,
    /// Extra level into the limiter, in dB (loudness).
    pub boost: f32,
    /// The limiter's ceiling, in dB below full level.
    pub ceiling: f32,
}

/// The limits every tuning keeps to, so no setting can harm the device.
/// The low cut's lowest is per kind of device ([`low_cut_range`]).
pub const BAND_GAIN: (f32, f32) = (-6.0, 6.0);
pub const BASS: (f32, f32) = (0.0, 10.0);
pub const BOOST: (f32, f32) = (0.0, 9.0);
pub const CEILING: (f32, f32) = (-12.0, -0.5);

pub fn low_cut_range(class: Class) -> (f32, f32) {
    match class {
        // Small speakers strain on deep bass.
        Class::Speakers => (80.0, 250.0),
        _ => (20.0, 250.0),
    }
}

fn data_dir() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_default()
}

fn state_path() -> PathBuf {
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))
        .unwrap_or_default()
        .join("lishkara/sound.json")
}

/// The goal set by earlier versions (one, for the speakers).
fn old_goal() -> Option<String> {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    let goal = std::fs::read_to_string(config.join("lishkara/sound-goal")).ok()?;
    Some(goal.trim().to_string()).filter(|g| profile::GOALS.contains(&g.as_str()))
}

/// The preset's name for a device.
pub fn preset_name(d: &Device) -> String {
    match d.class {
        Class::Speakers => "Lishkara Speakers".into(),
        _ => {
            let name: String = d
                .description
                .chars()
                .filter(|c| c.is_alphanumeric() || " -_().".contains(*c))
                .collect();
            format!("Lishkara - {}", name.trim())
        }
    }
}

pub fn preset_path(d: &Device) -> PathBuf {
    data_dir().join(format!("easyeffects/output/{}.json", preset_name(d)))
}

/// The goal chosen for each device, and the last one chosen for each kind
/// (what a new device of that kind starts with).
#[derive(Default)]
struct State(BTreeMap<String, String>);

impl State {
    fn load() -> Self {
        let map = std::fs::read_to_string(state_path())
            .ok()
            .and_then(|t| serde_json::from_str::<BTreeMap<String, String>>(&t).ok())
            .unwrap_or_default();
        State(map)
    }

    fn save(&self) -> Result<()> {
        let path = state_path();
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(&path, serde_json::to_string_pretty(&self.0)? + "\n")?;
        Ok(())
    }

    fn goal(&self, d: &Device) -> String {
        let goal = self
            .0
            .get(&d.key())
            .or_else(|| self.0.get(&format!("kind:{}", d.class.id())))
            .cloned()
            .or_else(|| (d.class == Class::Speakers).then(old_goal).flatten());
        match goal.as_deref() {
            Some("custom") => "custom".into(),
            Some(g) => profile::fit(d.class, g).unwrap_or("quality").into(),
            None => "quality".into(),
        }
    }

    fn set(&mut self, d: &Device, goal: &str) {
        self.0.insert(d.key(), goal.to_string());
        if goal != "custom" {
            self.0
                .insert(format!("kind:{}", d.class.id()), goal.to_string());
        }
    }
}

/// The goal of the device playing now (`custom` when tuned by hand).
pub fn goal(d: &Device) -> String {
    State::load().goal(d)
}

/// Tune `d` for `goal` (its saved goal when `None`), and have EasyEffects
/// use that whenever `d` plays; now too, if it's playing.
pub fn apply(d: &Device, goal: Option<&str>) -> Result<String> {
    let mut state = State::load();
    let goal = goal.map_or_else(|| state.goal(d), str::to_string);
    let goal = if goal == "custom" {
        goal
    } else {
        match profile::fit(d.class, &goal) {
            Some(g) => g.to_string(),
            None => bail!(
                "no goal called {goal} for {} ({})",
                d.name(),
                profile::goals(d.class).join(", ")
            ),
        }
    };
    let path = preset_path(d);
    // Custom keeps the hand-made preset, if there is one.
    if goal != "custom" || !path.exists() {
        let base = if goal == "custom" { "quality" } else { &goal };
        write_preset(d, &profile::tuning(d, base))?;
    }
    write_autoload(d)?;
    state.set(d, &goal);
    state.save()?;
    reload(d);
    Ok(goal)
}

/// Save hand-made tuning for `d` (goal `custom`) and use it now.
pub fn save_custom(d: &Device, t: &Tuning) -> Result<()> {
    write_preset(d, t)?;
    write_autoload(d)?;
    let mut state = State::load();
    state.set(d, "custom");
    state.save()?;
    reload(d);
    Ok(())
}

/// Read `d`'s tuning from its preset.
pub fn load(d: &Device) -> Result<Tuning> {
    let path = preset_path(d);
    let text = std::fs::read_to_string(&path)
        .with_context(|| format!("no tuning yet ({})", path.display()))?;
    from_preset(&serde_json::from_str(&text)?)
}

fn write_preset(d: &Device, t: &Tuning) -> Result<()> {
    let path = preset_path(d);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.new");
    std::fs::write(
        &tmp,
        serde_json::to_string_pretty(&to_preset(t, d.class))? + "\n",
    )?;
    std::fs::rename(&tmp, &path)?;
    Ok(())
}

/// EasyEffects loads the preset whenever this device plays.
fn write_autoload(d: &Device) -> Result<()> {
    let dir = data_dir().join("easyeffects/autoload/output");
    std::fs::create_dir_all(&dir)?;
    let autoload = json!({
        "device": d.sink,
        "device-description": d.description,
        "device-profile": d.route,
        "preset-name": preset_name(d),
    });
    std::fs::write(
        dir.join(format!("{}.json", d.key())),
        serde_json::to_string_pretty(&autoload)? + "\n",
    )?;
    Ok(())
}

/// Have a running EasyEffects load `d`'s preset now. Only when it's
/// listening: any easyeffects command would otherwise start a new one.
fn reload(d: &Device) {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
    if !runtime.is_some_and(|r| r.join("EasyEffectsServer").exists()) {
        return;
    }
    let _ = Command::new("easyeffects")
        .args(["-l", &preset_name(d)])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// Keep the tuning for the device playing: whenever the output changes
/// (another default, headphones plugged in, Bluetooth connected), tune for
/// the new one. Runs until `pactl subscribe` ends.
pub fn watch() -> Result<()> {
    let mut last = String::new();
    let check = |last: &mut String| {
        if let Some(d) = device::current()
            && d.key() != *last
        {
            match apply(&d, None) {
                Ok(goal) => eprintln!("{}: {goal} ({})", d.name(), profile::basis(&d)),
                Err(e) => eprintln!("{}: {e:#}", d.name()),
            }
            *last = d.key();
        }
    };
    check(&mut last);
    let mut child = Command::new("pactl")
        .env("LC_ALL", "C")
        .arg("subscribe")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .context("cannot run pactl")?;
    let out = std::io::BufReader::new(child.stdout.take().context("no output")?);
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in out.lines().map_while(Result::ok) {
            // The default changing, sinks and cards coming and going, a port
            // switching (headphones plugged in) are events on these.
            if (line.contains(" on server")
                || line.contains(" on sink ")
                || line.contains(" on card "))
                && tx.send(()).is_err()
            {
                break;
            }
        }
    });
    // Volume changes are sink events too: wait for a quiet 300 ms, then look.
    while rx.recv().is_ok() {
        while rx.recv_timeout(Duration::from_millis(300)).is_ok() {}
        check(&mut last);
    }
    let _ = child.wait();
    bail!("pactl subscribe ended")
}

fn from_preset(preset: &Value) -> Result<Tuning> {
    let o = &preset["output"];
    let eq = &o["equalizer#0"]["left"];
    let num = |v: &Value| v.as_f64().map(|x| x as f32);
    let low_cut = num(&eq["band0"]["frequency"]).context("the preset has no low cut")?;
    let count = o["equalizer#0"]["num-bands"].as_u64().unwrap_or(8) as usize;
    let bands = (1..count)
        .filter_map(|i| {
            let b = &eq[format!("band{i}")];
            Some((num(&b["frequency"])?, num(&b["gain"])?))
        })
        .collect();
    let be = &o["bass_enhancer#0"];
    let bass = if be["bypass"].as_bool().unwrap_or(false) {
        0.0
    } else {
        num(&be["amount"]).unwrap_or(0.0)
    };
    let lim = &o["limiter#0"];
    Ok(Tuning {
        low_cut,
        bands,
        bass,
        boost: num(&lim["input-gain"]).unwrap_or(0.0),
        ceiling: num(&lim["threshold"]).unwrap_or(-1.0),
    })
}

/// The EasyEffects preset for `t` (kept inside the limits). The equalizer's
/// input is lowered by its biggest boost, so the boosts can't clip.
fn to_preset(t: &Tuning, class: Class) -> Value {
    let clamp = |v: f32, (lo, hi): (f32, f32)| f64::from(v.clamp(lo, hi));
    let low_cut = clamp(t.low_cut, low_cut_range(class));
    let band = |kind: &str, freq: f64, gain: f64, q: f64, slope: &str| {
        json!({
            "type": kind, "mode": "RLC (BT)", "slope": slope, "solo": false,
            "mute": false, "gain": gain, "frequency": freq, "q": q, "width": 4.0,
        })
    };
    let mut side = serde_json::Map::new();
    side.insert("band0".into(), band("Hi-pass", low_cut, 0.0, 0.707, "x2"));
    for (i, (freq, gain)) in t.bands.iter().enumerate() {
        side.insert(
            format!("band{}", i + 1),
            band(
                "Bell",
                f64::from(*freq),
                clamp(*gain, BAND_GAIN),
                1.41,
                "x1",
            ),
        );
    }
    let top = t.bands.iter().map(|b| b.1).fold(0.0_f32, f32::max);
    let input = if top > 0.0 {
        -(f64::from(top.min(6.0)) + 1.0)
    } else {
        0.0
    };
    let bass = clamp(t.bass, BASS);
    json!({
        "output": {
            "blocklist": [],
            "plugins_order": ["equalizer#0", "bass_enhancer#0", "limiter#0"],
            "equalizer#0": {
                "bypass": false, "input-gain": input, "output-gain": 0.0,
                "mode": "IIR", "decramp": "Off", "split-channels": false,
                "balance": 0.0, "pitch-left": 0.0, "pitch-right": 0.0,
                "num-bands": t.bands.len() + 1,
                "left": Value::Object(side.clone()),
                "right": Value::Object(side),
            },
            "bass_enhancer#0": {
                "bypass": bass <= 0.0, "input-gain": 0.0, "output-gain": 0.0,
                "amount": bass.max(0.1), "harmonics": 8.5, "scope": low_cut,
                "floor": 20.0, "blend": 0.0, "floor-active": false,
            },
            "limiter#0": {
                "bypass": false, "input-gain": clamp(t.boost, BOOST), "output-gain": 0.0,
                "mode": "Herm Thin", "oversampling": "Half x2/24 bit", "dithering": "None",
                "sidechain-type": "Internal", "lookahead": 5.0, "attack": 5.0,
                "release": 20.0, "threshold": clamp(t.ceiling, CEILING),
                "gain-boost": false, "sidechain-preamp": 0.0, "stereo-link": 100.0,
                "alr": false, "alr-attack": 5.0, "alr-release": 50.0,
                "alr-knee": 0.0, "alr-knee-smooth": -5.0,
            },
        }
    })
}

/// Run `lishkara-sound ARGS`; its output, trimmed.
pub fn lishkara_sound(args: &[&str]) -> Result<String> {
    let out = Command::new("lishkara-sound")
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .context("lishkara-sound isn't installed")?;
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if !out.status.success() && args.first() != Some(&"status") {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        bail!("{}", if err.is_empty() { text } else { err });
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_round_trip_within_limits() {
        let t = Tuning {
            low_cut: 40.0,
            bands: vec![(250.0, 5.0), (1000.0, -9.0)],
            bass: 0.0,
            boost: 12.0,
            ceiling: 0.0,
        };
        let speakers = to_preset(&t, Class::Speakers);
        let back = from_preset(&speakers).unwrap();
        assert_eq!(back.low_cut, 80.0);
        assert_eq!(back.bands, vec![(250.0, 5.0), (1000.0, -6.0)]);
        assert_eq!((back.bass, back.boost, back.ceiling), (0.0, 9.0, -0.5));
        assert_eq!(speakers["output"]["equalizer#0"]["input-gain"], json!(-6.0));
        assert_eq!(speakers["output"]["limiter#0"]["gain-boost"], json!(false));
        // Headphones may go lower.
        let phones = from_preset(&to_preset(&t, Class::Headphones)).unwrap();
        assert_eq!(phones.low_cut, 40.0);
    }
}
