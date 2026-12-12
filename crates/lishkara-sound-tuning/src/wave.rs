// SPDX-License-Identifier: GPL-3.0-or-later
//! The live sound, for the before/after waves (always in view): what the apps
//! play (the monitor of the engine's input, `lishkara_sound`) and what
//! reaches the device after the tuning (the device's monitor).
//!
//! Each is read with `parec` (from libpulse, which PipeWire answers), small
//! and mono, and kept as the loudness of each 1/50 s for the last 4 s. Only
//! while the window is open; nothing is stored. With the effects off both are
//! the device.

use std::collections::VecDeque;
use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

/// How many slices are kept (50 a second).
pub const SLICES: usize = 200;
const RATE: usize = 8000;
const PER_SLICE: usize = RATE / 50;

pub struct Wave {
    child: Child,
    peaks: Arc<Mutex<VecDeque<f32>>>,
}

impl Wave {
    /// Start listening to `sink`'s monitor.
    pub fn start(sink: &str) -> Option<Self> {
        let mut child = Command::new("parec")
            .args([
                "--raw",
                "--format=s16le",
                "--channels=1",
                &format!("--rate={RATE}"),
                "--latency-msec=20",
                &format!("--device={sink}.monitor"),
                "--client-name=Lishkara Sound Tuning",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let mut out = child.stdout.take()?;
        let peaks = Arc::new(Mutex::new(VecDeque::from(vec![0.0; SLICES])));
        let shared = peaks.clone();
        std::thread::spawn(move || {
            let mut buf = vec![0u8; PER_SLICE * 2];
            while out.read_exact(&mut buf).is_ok() {
                let peak = buf
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|b| i16::from_le_bytes(*b).unsigned_abs())
                    .max()
                    .unwrap_or(0);
                let mut p = shared.lock().unwrap();
                p.pop_front();
                p.push_back(f32::from(peak) / 32768.0);
            }
        });
        Some(Self { child, peaks })
    }

    /// The last 4 s, oldest first, 0–1.
    pub fn peaks(&self) -> Vec<f32> {
        self.peaks.lock().unwrap().iter().copied().collect()
    }
}

impl Drop for Wave {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
