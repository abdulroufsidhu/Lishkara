// SPDX-License-Identifier: GPL-3.0-or-later
//! The tuning of each output device, and the engine that plays it.
//!
//! The engine is PipeWire's own filter-chain, in a small process of its own
//! (`lishkara-sound-engine.service`, `pipewire -c ~/.local/state/lishkara/
//! sound-chain.conf`): a "smart filter" that WirePlumber puts in front of
//! whatever output is the default, so the default stays the real device and
//! the chain follows it. The chain: headroom, a low cut, a bass shelf, ten
//! equalizer bands and, last, a limiter (swh-plugins' fast lookahead
//! limiter), so nothing reaches the device clipped. Its shape never changes:
//! another device's tuning, or a slider in Advanced, is set live
//! (`pw-cli set-param`), without a gap in the sound.
//!
//! Each device keeps its goal (or `custom`, tuned by hand in Advanced):
//! `~/.local/state/lishkara/sound.json`; hand-made tunings in
//! `sound-custom.json` beside it.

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
    /// A bass shelf just above the low cut, in dB; 0 leaves the bass as is.
    pub bass: f32,
    /// Extra level into the limiter, in dB (loudness).
    pub boost: f32,
    /// The limiter's ceiling, in dB below full level.
    pub ceiling: f32,
}

/// The limits every tuning keeps to, so no setting can harm the device.
/// The low cut's lowest is per kind of device ([`low_cut_range`]).
pub const BAND_GAIN: (f32, f32) = (-6.0, 6.0);
pub const BASS: (f32, f32) = (0.0, 6.0);
pub const BOOST: (f32, f32) = (0.0, 9.0);
pub const CEILING: (f32, f32) = (-12.0, -0.5);

pub fn low_cut_range(class: Class) -> (f32, f32) {
    match class {
        // Small speakers strain on deep bass.
        Class::Speakers => (80.0, 250.0),
        _ => (20.0, 250.0),
    }
}

fn state_dir() -> PathBuf {
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))
        .unwrap_or_default()
        .join("lishkara")
}

fn state_path() -> PathBuf {
    state_dir().join("sound.json")
}

fn custom_path() -> PathBuf {
    state_dir().join("sound-custom.json")
}

/// The engine's PipeWire configuration (`lishkara-sound-engine.service`).
pub fn chain_path() -> PathBuf {
    state_dir().join("sound-chain.conf")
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

/// Tune `d` for `goal` (its saved goal when `None`), and play it now.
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
    state.set(d, &goal);
    state.save()?;
    play(d, &tuning_for(d, &goal))?;
    Ok(goal)
}

/// Save hand-made tuning for `d` (goal `custom`) and play it now.
pub fn save_custom(d: &Device, t: &Tuning) -> Result<()> {
    let mut customs = load_customs();
    customs.insert(d.key(), to_json(t));
    write_atomic(
        &custom_path(),
        &(serde_json::to_string_pretty(&customs)? + "\n"),
    )?;
    let mut state = State::load();
    state.set(d, "custom");
    state.save()?;
    play(d, t)
}

/// `d`'s tuning now: its hand-made one, or its goal's.
pub fn load(d: &Device) -> Result<Tuning> {
    Ok(tuning_for(d, &State::load().goal(d)))
}

fn tuning_for(d: &Device, goal: &str) -> Tuning {
    if goal == "custom"
        && let Some(t) = load_customs().get(&d.key()).and_then(from_json)
    {
        return t;
    }
    let base = if goal == "custom" { "quality" } else { goal };
    profile::tuning(d, base)
}

fn load_customs() -> BTreeMap<String, Value> {
    std::fs::read_to_string(custom_path())
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn write_atomic(path: &std::path::Path, text: &str) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("new");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

fn to_json(t: &Tuning) -> Value {
    json!({
        "low_cut": t.low_cut, "bands": t.bands, "bass": t.bass,
        "boost": t.boost, "ceiling": t.ceiling,
    })
}

fn from_json(v: &Value) -> Option<Tuning> {
    let num = |v: &Value| v.as_f64().map(|x| x as f32);
    Some(Tuning {
        low_cut: num(&v["low_cut"])?,
        bands: v["bands"]
            .as_array()?
            .iter()
            .filter_map(|b| Some((num(&b[0])?, num(&b[1])?)))
            .collect(),
        bass: num(&v["bass"]).unwrap_or(0.0),
        boost: num(&v["boost"]).unwrap_or(0.0),
        ceiling: num(&v["ceiling"]).unwrap_or(-1.0),
    })
}

/// The engine's input, as the apps see it.
pub const ENGINE_NODE: &str = "lishkara_sound";
/// Equalizer bands in the chain: the most any tuning has; unused ones flat.
const BANDS: usize = 10;

/// Play `t` for `d`: write it into the engine's configuration (what it
/// starts with), and set it in the running engine, live.
fn play(d: &Device, t: &Tuning) -> Result<()> {
    let controls = controls(t, d.class);
    write_atomic(&chain_path(), &chain_conf(&controls))?;
    if let Some(id) = engine_node() {
        let params: Vec<String> = controls
            .iter()
            .map(|(name, value)| format!("\"{name}\" {value}"))
            .collect();
        let _ = Command::new("pw-cli")
            .args([
                "set-param",
                &id.to_string(),
                "Props",
                &format!("{{ params = [ {} ] }}", params.join(" ")),
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    Ok(())
}

/// The running engine's node id, if it's running.
fn engine_node() -> Option<u32> {
    let out = Command::new("pw-dump")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let objects: Vec<Value> = serde_json::from_slice(&out.stdout).ok()?;
    objects.iter().find_map(|o| {
        let node = o["type"] == "PipeWire:Interface:Node"
            && o["info"]["props"]["node.name"] == ENGINE_NODE;
        if node {
            o["id"].as_u64().map(|id| id as u32)
        } else {
            None
        }
    })
}

/// Every setting of the chain for `t` (kept inside the limits), by the
/// chain's control names; both channels alike.
fn controls(t: &Tuning, class: Class) -> Vec<(String, f32)> {
    let (lo, hi) = low_cut_range(class);
    let low_cut = t.low_cut.clamp(lo, hi);
    let bass = t.bass.clamp(BASS.0, BASS.1);
    let bands: Vec<(f32, f32)> = (0..BANDS)
        .map(|i| {
            t.bands.get(i).map_or((1000.0, 0.0), |b| {
                (b.0, b.1.clamp(BAND_GAIN.0, BAND_GAIN.1))
            })
        })
        .collect();
    // Headroom: lower the level by the biggest boost first, so none clips.
    let top = bands.iter().map(|b| b.1).fold(bass, f32::max);
    let head = if top > 0.0 {
        10_f32.powf(-(top + 1.0) / 20.0)
    } else {
        1.0
    };
    let mut c = Vec::new();
    for ch in ["l", "r"] {
        c.push((format!("{ch}_head:Mult"), head));
        c.push((format!("{ch}_cut1:Freq"), low_cut));
        c.push((format!("{ch}_cut2:Freq"), low_cut));
        c.push((format!("{ch}_bass:Freq"), low_cut * 1.6));
        c.push((format!("{ch}_bass:Gain"), bass));
        for (i, (freq, gain)) in bands.iter().enumerate() {
            c.push((format!("{ch}_b{i}:Freq"), *freq));
            c.push((format!("{ch}_b{i}:Gain"), *gain));
        }
    }
    c.push((
        "limit:Input gain (dB)".into(),
        t.boost.clamp(BOOST.0, BOOST.1),
    ));
    c.push((
        "limit:Limit (dB)".into(),
        t.ceiling.clamp(CEILING.0, CEILING.1),
    ));
    c
}

/// The engine's PipeWire configuration, starting with `controls`.
fn chain_conf(controls: &[(String, f32)]) -> String {
    let value = |name: &str| {
        controls
            .iter()
            .find(|(n, _)| n == name)
            .map_or(0.0, |(_, v)| *v)
    };
    let mut nodes = String::new();
    let mut links = String::new();
    for ch in ["l", "r"] {
        let node = |name: &str, label: &str, controls: String| {
            format!(
                "            {{ type = builtin name = {ch}_{name} label = {label} control = {{ {controls} }} }}\n"
            )
        };
        nodes += &node(
            "head",
            "linear",
            format!("\"Mult\" = {}", value(&format!("{ch}_head:Mult"))),
        );
        for cut in ["cut1", "cut2"] {
            nodes += &node(
                cut,
                "bq_highpass",
                format!(
                    "\"Freq\" = {} \"Q\" = 0.707",
                    value(&format!("{ch}_{cut}:Freq"))
                ),
            );
        }
        nodes += &node(
            "bass",
            "bq_lowshelf",
            format!(
                "\"Freq\" = {} \"Q\" = 0.707 \"Gain\" = {}",
                value(&format!("{ch}_bass:Freq")),
                value(&format!("{ch}_bass:Gain"))
            ),
        );
        let mut chain: Vec<String> = ["head", "cut1", "cut2", "bass"].map(String::from).to_vec();
        for i in 0..BANDS {
            nodes += &node(
                &format!("b{i}"),
                "bq_peaking",
                format!(
                    "\"Freq\" = {} \"Q\" = 1.41 \"Gain\" = {}",
                    value(&format!("{ch}_b{i}:Freq")),
                    value(&format!("{ch}_b{i}:Gain"))
                ),
            );
            chain.push(format!("b{i}"));
        }
        for pair in chain.windows(2) {
            links += &format!(
                "            {{ output = \"{ch}_{}:Out\" input = \"{ch}_{}:In\" }}\n",
                pair[0], pair[1]
            );
        }
        let last = chain.last().map_or("", String::as_str);
        let port = if ch == "l" { 1 } else { 2 };
        links += &format!(
            "            {{ output = \"{ch}_{last}:Out\" input = \"limit:Input {port}\" }}\n"
        );
    }
    format!(
        r#"# Lishkara Sound Tuning's engine: written by lishkara-sound-tuning, which
# replaces changes made here. Run by lishkara-sound-engine.service.
context.properties = {{ log.level = 1 }}
context.spa-libs = {{
    audio.convert.* = audioconvert/libspa-audioconvert
    support.*       = support/libspa-support
}}
context.modules = [
    {{ name = libpipewire-module-rt flags = [ ifexists nofail ] }}
    {{ name = libpipewire-module-protocol-native }}
    {{ name = libpipewire-module-client-node }}
    {{ name = libpipewire-module-adapter }}
    {{ name = libpipewire-module-filter-chain
      args = {{
        node.description = "Lishkara Sound Tuning"
        media.name = "Lishkara Sound Tuning"
        filter.graph = {{
          nodes = [
{nodes}            {{ type = ladspa name = limit plugin = fast_lookahead_limiter_1913 label = fastLookaheadLimiter
              control = {{ "Input gain (dB)" = {boost} "Limit (dB)" = {ceiling} "Release time (s)" = 0.05 }} }}
          ]
          links = [
{links}          ]
          inputs = [ "l_head:In" "r_head:In" ]
          outputs = [ "limit:Output 1" "limit:Output 2" ]
        }}
        audio.channels = 2
        audio.position = [ FL FR ]
        capture.props = {{
          node.name = "{ENGINE_NODE}"
          media.class = Audio/Sink
          # In front of whatever output is the default, following it.
          filter.smart = true
          filter.smart.name = "lishkara-sound"
        }}
        playback.props = {{
          node.name = "{ENGINE_NODE}.out"
          node.passive = true
        }}
      }}
    }}
]
"#,
        boost = value("limit:Input gain (dB)"),
        ceiling = value("limit:Limit (dB)"),
    )
}

/// Earlier versions ran EasyEffects (100 to 250 MB) for the sound effects;
/// the engine took its place. Where Lishkara started EasyEffects (its
/// autostart entry) and it's running, it hands over: the entry goes,
/// EasyEffects quits and the engine starts, so an update needs no setup.
/// Once: an EasyEffects started by hand afterwards is left alone.
fn hand_over() {
    let done = state_dir().join("sound-handed-over");
    if done.exists() {
        return;
    }
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_default();
    let auto = config.join("autostart/com.github.wwmm.easyeffects.desktop");
    let ours = std::fs::read_to_string(&auto).is_ok_and(|t| {
        t.lines()
            .any(|l| l == "Exec=easyeffects --hide-window --service-mode")
    });
    if ours {
        let _ = std::fs::remove_file(&auto);
    }
    let quiet = |cmd: &mut Command| {
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    };
    let running = quiet(Command::new("pgrep").args(["-x", "easyeffects"]));
    let limiter = std::path::Path::new("/usr/lib/ladspa/fast_lookahead_limiter_1913.so").exists();
    if !(ours || running) || !limiter {
        return;
    }
    let engine = quiet(Command::new("systemctl").args([
        "--user",
        "is-active",
        "-q",
        "lishkara-sound-engine.service",
    ]));
    if engine {
        let _ = std::fs::write(&done, "");
        return;
    }
    if running {
        quiet(Command::new("easyeffects").arg("-q"));
    }
    if let Some(d) = device::current() {
        let _ = apply(&d, None);
    }
    quiet(Command::new("systemctl").args([
        "--user",
        "enable",
        "--now",
        "lishkara-sound-engine.service",
    ]));
    let _ = std::fs::write(&done, "");
    eprintln!("EasyEffects handed over to Lishkara's sound engine");
}

/// Keep the tuning for the device playing: whenever the output changes
/// (another default, headphones plugged in, Bluetooth connected), tune for
/// the new one. Runs until `pactl subscribe` ends.
pub fn watch() -> Result<()> {
    let mut last = String::new();
    let check = |last: &mut String| {
        hand_over();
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
    fn controls_keep_to_the_limits() {
        let t = Tuning {
            low_cut: 40.0,
            bands: vec![(250.0, 5.0), (1000.0, -9.0)],
            bass: 0.0,
            boost: 12.0,
            ceiling: 0.0,
        };
        let c: BTreeMap<String, f32> = controls(&t, Class::Speakers).into_iter().collect();
        assert_eq!(c["l_cut1:Freq"], 80.0);
        assert_eq!(c["r_b0:Gain"], 5.0);
        assert_eq!(c["l_b1:Gain"], -6.0);
        // Unused bands are flat.
        assert_eq!(c["l_b9:Gain"], 0.0);
        assert_eq!(c["limit:Input gain (dB)"], 9.0);
        assert_eq!(c["limit:Limit (dB)"], -0.5);
        // 6 dB of headroom for a 5 dB boost.
        assert!((c["l_head:Mult"] - 10_f32.powf(-6.0 / 20.0)).abs() < 1e-6);
        // Headphones may go lower.
        let phones: BTreeMap<String, f32> = controls(&t, Class::Headphones).into_iter().collect();
        assert_eq!(phones["l_cut1:Freq"], 40.0);
    }

    #[test]
    fn the_chain_has_every_control() {
        let t = Tuning {
            low_cut: 120.0,
            bands: vec![(4000.0, -2.5)],
            bass: 2.0,
            boost: 0.0,
            ceiling: -6.0,
        };
        let conf = chain_conf(&controls(&t, Class::Speakers));
        assert!(conf.contains("name = r_b9 label = bq_peaking"));
        assert!(conf.contains(r#"output = "l_b9:Out" input = "limit:Input 1""#));
        assert!(conf.contains(r#""Limit (dB)" = -6"#));
        assert!(conf.contains("filter.smart = true"));
    }

    #[test]
    fn hand_made_tunings_round_trip() {
        let t = Tuning {
            low_cut: 130.0,
            bands: vec![(250.0, 1.5)],
            bass: 2.0,
            boost: 3.0,
            ceiling: -2.0,
        };
        assert_eq!(from_json(&to_json(&t)), Some(t));
    }
}
