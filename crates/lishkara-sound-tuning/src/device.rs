// SPDX-License-Identifier: GPL-3.0-or-later
//! The output device the sound is going to, and what can be learned about
//! it: what kind it is (built-in speakers, headphones or something else),
//! the computer's model, the sound chip and whether there's a woofer.

use std::process::{Command, Stdio};

use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    /// The computer's own speakers.
    Speakers,
    /// Wired, USB or Bluetooth headphones and headsets.
    Headphones,
    /// Anything else: HDMI, a USB sound card, Bluetooth or desk speakers.
    External,
}

impl Class {
    pub fn id(self) -> &'static str {
        match self {
            Class::Speakers => "speakers",
            Class::Headphones => "headphones",
            Class::External => "external",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Device {
    /// The PipeWire/PulseAudio sink.
    pub sink: String,
    /// Its name as the system shows it ("Built-in Audio Analog Stereo").
    pub description: String,
    /// The active port's name ("Speakers", "Headphones"); a device is the
    /// sink and this.
    pub route: String,
    pub class: Class,
    /// For built-in speakers: the computer's model ("ThinkPad T480s").
    pub model: String,
    /// For built-in speakers: the kind of computer ("laptop", "tablet", …).
    pub chassis: &'static str,
    /// The sound chip ("Realtek ALC257"), when known.
    pub codec: String,
    /// The speakers include a woofer ("Bass Speaker" on the sound chip).
    pub woofer: bool,
}

impl Device {
    /// The device's key in Lishkara's state: the sink and its port.
    pub fn key(&self) -> String {
        format!("{}:{}", self.sink, self.route.replace('/', "_"))
    }

    /// The name people know it by.
    pub fn name(&self) -> String {
        match self.class {
            Class::Speakers if !self.model.is_empty() => format!("{} speakers", self.model),
            Class::Speakers => "Built-in speakers".into(),
            _ => self.description.clone(),
        }
    }
}

/// `pactl` with C messages, as JSON.
fn pactl_json(args: &[&str]) -> Option<Value> {
    let out = Command::new("pactl")
        .env("LC_ALL", "C")
        .arg("--format=json")
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    serde_json::from_slice(&out.stdout).ok()
}

fn default_sink() -> Option<String> {
    let out = Command::new("pactl")
        .arg("get-default-sink")
        .stderr(Stdio::null())
        .output()
        .ok()?;
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string()).filter(|s| !s.is_empty())
}

/// The device the sound goes to now: the default output (or, if that's an
/// effects input, Lishkara's or EasyEffects', the device playing).
pub fn current() -> Option<Device> {
    let sinks = pactl_json(&["list", "sinks"])?;
    let sinks = sinks.as_array()?;
    let real = |s: &&Value| {
        !matches!(
            s["name"].as_str(),
            Some(crate::tuning::ENGINE_NODE | "easyeffects_sink")
        )
    };
    let default = default_sink();
    let chosen = sinks
        .iter()
        .filter(real)
        .find(|s| s["name"].as_str() == default.as_deref())
        .or_else(|| {
            sinks
                .iter()
                .filter(real)
                .find(|s| s["state"].as_str() == Some("RUNNING"))
        })
        .or_else(|| sinks.iter().find(real))?;
    Some(describe(chosen))
}

fn describe(sink: &Value) -> Device {
    let props = &sink["properties"];
    let prop = |k: &str| props[k].as_str().unwrap_or("").to_string();
    let port = sink["active_port"].as_str().unwrap_or("");
    let route = sink["ports"]
        .as_array()
        .and_then(|ports| ports.iter().find(|p| p["name"].as_str() == Some(port)))
        .and_then(|p| p["description"].as_str())
        .unwrap_or("")
        .to_string();
    let bus = prop("device.bus");
    let form = prop("device.form_factor");
    let class = if port.contains("speaker") && (form == "internal" || bus == "pci") {
        Class::Speakers
    } else if port.contains("headphone")
        || port.contains("headset")
        || matches!(
            form.as_str(),
            "headphone" | "headset" | "hands-free" | "handset"
        )
    {
        Class::Headphones
    } else {
        Class::External
    };
    let mut device = Device {
        sink: sink["name"].as_str().unwrap_or("").to_string(),
        description: sink["description"].as_str().unwrap_or("").to_string(),
        route,
        class,
        model: String::new(),
        chassis: "",
        codec: String::new(),
        woofer: false,
    };
    if class == Class::Speakers {
        (device.model, device.chassis) = computer();
        (device.codec, device.woofer) = codec(&prop("alsa.card"));
    }
    device
}

/// The computer's model and kind, from its firmware (SMBIOS).
pub fn computer() -> (String, &'static str) {
    let read = |f: &str| {
        std::fs::read_to_string(format!("/sys/class/dmi/id/{f}"))
            .map(|s| s.trim().to_string())
            .unwrap_or_default()
    };
    // Lenovo keeps the model's name in product_version.
    let mut model = read("product_version");
    if model.is_empty()
        || model.chars().all(|c| c.is_ascii_digit() || c == '.')
        || model.eq_ignore_ascii_case("none")
    {
        model = format!("{} {}", read("sys_vendor"), read("product_name"))
            .trim()
            .to_string();
    }
    let chassis = match read("chassis_type").as_str() {
        "30" => "tablet",
        "31" => "convertible",
        "32" => "detachable",
        "13" => "all-in-one",
        "8" | "9" | "10" | "14" => "laptop",
        "3" | "4" | "5" | "6" | "7" | "15" | "16" => "desktop",
        _ => "computer",
    };
    (model, chassis)
}

/// The sound chip of ALSA card `card`, and whether it drives a woofer.
fn codec(card: &str) -> (String, bool) {
    let mut name = String::new();
    let mut woofer = false;
    let Ok(dir) = std::fs::read_dir(format!("/proc/asound/card{card}")) else {
        return (name, woofer);
    };
    for entry in dir.flatten() {
        if !entry.file_name().to_string_lossy().starts_with("codec#") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(entry.path()) else {
            continue;
        };
        if name.is_empty()
            && let Some(codec) = text.lines().find_map(|l| l.strip_prefix("Codec: "))
            && !codec.contains("HDMI")
        {
            name = codec.trim().to_string();
        }
        woofer |= text.contains("name=\"Bass Speaker");
    }
    (name, woofer)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sink(port: &str, bus: &str, form: &str) -> Value {
        json!({
            "name": "s", "description": "Thing",
            "active_port": port,
            "ports": [{"name": port, "description": "Port"}],
            "properties": {"device.bus": bus, "device.form_factor": form},
        })
    }

    #[test]
    fn tells_devices_apart() {
        let class = |s: Value| describe(&s).class;
        assert_eq!(
            class(sink("analog-output-speaker", "pci", "internal")),
            Class::Speakers
        );
        assert_eq!(
            class(sink("analog-output-headphones", "pci", "internal")),
            Class::Headphones
        );
        assert_eq!(
            class(sink("headphone-output", "bluetooth", "headphone")),
            Class::Headphones
        );
        assert_eq!(
            class(sink("speaker-output", "bluetooth", "speaker")),
            Class::External
        );
        assert_eq!(class(sink("hdmi-output-0", "pci", "")), Class::External);
        let d = describe(&sink("analog-output-headphones", "pci", "internal"));
        assert_eq!(d.key(), "s:Port");
    }
}
