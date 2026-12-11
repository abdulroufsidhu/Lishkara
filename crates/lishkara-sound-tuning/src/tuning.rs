// SPDX-License-Identifier: GPL-3.0-or-later
//! The laptop speakers' tuning: the goals `lishkara-sound` sets up, and the
//! hand-made ("custom") tuning, which is the same EasyEffects preset with
//! its values changed.
//!
//! The preset, `~/.local/share/easyeffects/output/Lishkara Speakers.json`, is
//! the one place the tuning lives: Advanced reads it and writes it back.

use std::path::PathBuf;
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};

pub const PRESET: &str = "Lishkara Speakers";

/// The goals, as `lishkara-sound goal` names them, their names and what each
/// is for.
pub const GOALS: [(&str, &str, &str); 4] = [
    (
        "bass",
        "Max bass",
        "Fuller, deeper sound: adds the bass the speakers can't play.",
    ),
    (
        "quality",
        "Max quality",
        "Clear and balanced: as close to the recording as the speakers allow.",
    ),
    (
        "loud",
        "Max volume",
        "About as loud as 150% volume, with the peaks held under the limit.",
    ),
    (
        "life",
        "Max speaker life",
        "Gentlest on the speakers: no bass boost, the most headroom.",
    ),
];

/// Hand-made tuning: what Advanced shows and changes.
#[derive(Debug, Clone, PartialEq)]
pub struct Tuning {
    /// The low cut, in Hz: the speakers get nothing below it.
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

/// The limits Advanced keeps to, so no setting can harm the speakers.
pub const LOW_CUT: (f32, f32) = (80.0, 250.0);
pub const BAND_GAIN: (f32, f32) = (-6.0, 6.0);
pub const BASS: (f32, f32) = (0.0, 10.0);
pub const BOOST: (f32, f32) = (0.0, 9.0);
pub const CEILING: (f32, f32) = (-6.0, -0.5);

fn data_dir() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_default()
}

fn config_dir() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_default()
}

pub fn preset_path() -> PathBuf {
    data_dir().join(format!("easyeffects/output/{PRESET}.json"))
}

fn goal_path() -> PathBuf {
    config_dir().join("lishkara/sound-goal")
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

/// The goal in use: one of [`GOALS`], `custom`, or `None` when the speakers
/// aren't set up.
pub fn current_goal() -> Option<String> {
    lishkara_sound(&["goal"]).ok().filter(|g| !g.is_empty())
}

/// Read the tuning from the preset.
pub fn load() -> Result<Tuning> {
    let path = preset_path();
    let text = std::fs::read_to_string(&path)
        .with_context(|| format!("no tuning yet ({})", path.display()))?;
    from_preset(&serde_json::from_str(&text)?)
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

/// `preset` with `t`'s values (kept inside the limits). The equalizer's
/// input is lowered by its biggest boost, so the boosts can't clip.
fn into_preset(preset: &mut Value, t: &Tuning) {
    let clamp = |v: f32, (lo, hi): (f32, f32)| f64::from(v.clamp(lo, hi));
    let o = &mut preset["output"];
    let top = t.bands.iter().map(|b| b.1).fold(0.0_f32, f32::max);
    o["equalizer#0"]["input-gain"] = json!(-(f64::from(top.clamp(0.0, 6.0)) + 1.0));
    for side in ["left", "right"] {
        let eq = &mut o["equalizer#0"][side];
        eq["band0"]["frequency"] = json!(clamp(t.low_cut, LOW_CUT));
        for (i, (_, gain)) in t.bands.iter().enumerate() {
            eq[format!("band{}", i + 1)]["gain"] = json!(clamp(*gain, BAND_GAIN));
        }
    }
    let be = &mut o["bass_enhancer#0"];
    be["bypass"] = json!(t.bass <= 0.0);
    be["amount"] = json!(clamp(t.bass.max(0.1), BASS));
    be["scope"] = json!(clamp(t.low_cut, LOW_CUT));
    let lim = &mut o["limiter#0"];
    lim["bypass"] = json!(false);
    lim["gain-boost"] = json!(false);
    lim["input-gain"] = json!(clamp(t.boost, BOOST));
    lim["threshold"] = json!(clamp(t.ceiling, CEILING));
}

/// Save `t` as the speakers' tuning (goal "custom") and have EasyEffects
/// use it now.
pub fn save(t: &Tuning) -> Result<()> {
    let path = preset_path();
    let mut preset: Value = serde_json::from_str(&std::fs::read_to_string(&path)?)?;
    into_preset(&mut preset, t);
    let tmp = path.with_extension("json.new");
    std::fs::write(&tmp, serde_json::to_string_pretty(&preset)? + "\n")?;
    std::fs::rename(&tmp, &path)?;
    let goal = goal_path();
    if let Some(dir) = goal.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(goal, "custom\n")?;
    reload();
    Ok(())
}

/// Have a running EasyEffects load the preset again. Only when it's
/// listening: any easyeffects command would otherwise start a new one.
pub fn reload() {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
    if !runtime.is_some_and(|r| r.join("EasyEffectsServer").exists()) {
        return;
    }
    let _ = Command::new("easyeffects")
        .args(["-l", PRESET])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// What the speakers were tuned for: "ThinkPad T480s · laptop".
pub fn device() -> String {
    let read = |f: &str| {
        std::fs::read_to_string(format!("/sys/class/dmi/id/{f}"))
            .map(|s| s.trim().to_string())
            .unwrap_or_default()
    };
    // Lenovo keeps the model's name in product_version.
    let mut model = read("product_version");
    if model.is_empty() || model.chars().all(|c| c.is_ascii_digit()) || model == "None" {
        model = format!("{} {}", read("sys_vendor"), read("product_name"))
            .trim()
            .to_string();
    }
    let kind = match read("chassis_type").as_str() {
        "30" => "tablet",
        "31" => "convertible",
        "32" => "detachable",
        "13" => "all-in-one",
        "8" | "9" | "10" | "14" => "laptop",
        _ => "computer",
    };
    if model.is_empty() {
        kind.to_string()
    } else {
        format!("{model} · {kind}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn preset() -> Value {
        let text = include_str!("../../../data/audio/easyeffects/quality.json")
            .replace("@HIPASS@", "120.0");
        serde_json::from_str(&text).unwrap()
    }

    #[test]
    fn reads_and_writes_the_preset() {
        let mut p = preset();
        let t = from_preset(&p).unwrap();
        assert_eq!(t.low_cut, 120.0);
        assert_eq!(t.bands.len(), 7);
        assert_eq!(t.bands[0], (250.0, 2.0));
        assert_eq!((t.bass, t.boost, t.ceiling), (4.0, 0.0, -1.0));

        let mut changed = t.clone();
        changed.low_cut = 40.0; // below the limit
        changed.bands[0].1 = 5.0;
        changed.bass = 0.0;
        changed.ceiling = 0.0; // above the limit
        into_preset(&mut p, &changed);
        let back = from_preset(&p).unwrap();
        assert_eq!(back.low_cut, LOW_CUT.0);
        assert_eq!(back.bands[0], (250.0, 5.0));
        assert_eq!(back.bass, 0.0);
        assert_eq!(back.ceiling, CEILING.1);
        assert_eq!(p["output"]["equalizer#0"]["input-gain"], json!(-6.0));
        assert_eq!(
            p["output"]["equalizer#0"]["right"]["band1"]["gain"],
            json!(5.0)
        );
    }
}
