// SPDX-License-Identifier: GPL-3.0-or-later
//! Hardware detection and tier assignment. See `docs/hardware-tiers.md`.
//!
//! Probing only reads `/proc` and `/sys`; it takes milliseconds and never
//! benchmarks anything.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Tier {
    Essential,
    Lite,
    Full,
    Accelerated,
}

impl Tier {
    pub fn as_str(self) -> &'static str {
        match self {
            Tier::Essential => "essential",
            Tier::Lite => "lite",
            Tier::Full => "full",
            Tier::Accelerated => "accelerated",
        }
    }

    pub fn parse(s: &str) -> Option<Tier> {
        match s {
            "essential" => Some(Tier::Essential),
            "lite" => Some(Tier::Lite),
            "full" => Some(Tier::Full),
            "accelerated" => Some(Tier::Accelerated),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct CpuInfo {
    pub model: String,
    pub logical_cpus: usize,
    pub physical_cores: usize,
    pub avx2: bool,
    pub fma: bool,
    pub avx512f: bool,
    pub avx512_vnni: bool,
    pub avx_vnni: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct GpuInfo {
    pub card: String,
    pub vendor: String,
    pub driver: String,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Hardware {
    pub ram_bytes: u64,
    pub cpu: CpuInfo,
    pub gpus: Vec<GpuInfo>,
    /// Device nodes under /dev/accel (Intel NPU, AMD XDNA).
    pub npus: Vec<String>,
    pub has_battery: bool,
    pub home_free_bytes: Option<u64>,
}

impl Hardware {
    pub fn ram_gib(&self) -> f64 {
        self.ram_bytes as f64 / (1u64 << 30) as f64
    }

    /// Tier rules from docs/hardware-tiers.md.
    pub fn tier(&self) -> Tier {
        // MemTotal is a little below the installed size (kernel reservations),
        // so thresholds sit just under 6/12 GiB.
        let ram = self.ram_gib();
        let avx2 = self.cpu.avx2;
        let full = ram >= 11.0 && avx2 && self.cpu.physical_cores >= 4;
        let has_dgpu = self
            .gpus
            .iter()
            .any(|g| matches!(g.vendor.as_str(), "nvidia" | "amd"))
            && self.gpus.len() > 1;
        if full && (!self.npus.is_empty() || has_dgpu) {
            Tier::Accelerated
        } else if full {
            Tier::Full
        } else if ram >= 5.5 && avx2 {
            Tier::Lite
        } else {
            Tier::Essential
        }
    }

    /// Default inference threads: physical cores (measured faster than all
    /// logical CPUs for prompt processing on the reference laptop).
    pub fn default_threads(&self) -> usize {
        self.cpu.physical_cores.max(1)
    }
}

/// Probe the running machine.
pub fn probe() -> Hardware {
    Hardware {
        ram_bytes: read_to_string("/proc/meminfo")
            .and_then(|s| parse_meminfo_total(&s))
            .unwrap_or(0),
        cpu: probe_cpu(),
        gpus: probe_gpus(Path::new("/sys/class/drm")),
        npus: list_dir_names("/dev/accel"),
        has_battery: list_dir_names("/sys/class/power_supply")
            .iter()
            .any(|n| n.starts_with("BAT")),
        home_free_bytes: home_free_bytes(),
    }
}

fn read_to_string(path: impl AsRef<Path>) -> Option<String> {
    fs::read_to_string(path).ok()
}

fn list_dir_names(path: impl AsRef<Path>) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(path)
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

/// `MemTotal:       16222568 kB` → bytes.
pub fn parse_meminfo_total(meminfo: &str) -> Option<u64> {
    meminfo
        .lines()
        .find(|l| l.starts_with("MemTotal:"))?
        .split_whitespace()
        .nth(1)?
        .parse::<u64>()
        .ok()
        .map(|kb| kb * 1024)
}

fn probe_cpu() -> CpuInfo {
    let mut cpu = read_to_string("/proc/cpuinfo")
        .map(|s| parse_cpuinfo(&s))
        .unwrap_or_default();
    if let Some(cores) = physical_cores_from_sysfs(Path::new("/sys/devices/system/cpu")) {
        cpu.physical_cores = cores;
    }
    cpu
}

/// Parse /proc/cpuinfo: model name, logical CPU count, physical cores
/// (from `physical id` + `core id` pairs) and SIMD flags.
pub fn parse_cpuinfo(text: &str) -> CpuInfo {
    let mut info = CpuInfo::default();
    let mut cores: BTreeSet<(String, String)> = BTreeSet::new();
    let mut physical_id = String::from("0");
    for line in text.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let (key, value) = (key.trim(), value.trim());
        match key {
            "processor" => info.logical_cpus += 1,
            "model name" if info.model.is_empty() => info.model = value.to_string(),
            "physical id" => physical_id = value.to_string(),
            "core id" => {
                cores.insert((physical_id.clone(), value.to_string()));
            }
            "flags" if info.logical_cpus <= 1 => {
                let flags: BTreeSet<&str> = value.split_whitespace().collect();
                info.avx2 = flags.contains("avx2");
                info.fma = flags.contains("fma");
                info.avx512f = flags.contains("avx512f");
                info.avx512_vnni = flags.contains("avx512_vnni");
                info.avx_vnni = flags.contains("avx_vnni");
            }
            _ => {}
        }
    }
    info.physical_cores = if cores.is_empty() {
        info.logical_cpus
    } else {
        cores.len()
    };
    info
}

/// Count unique (package, core) pairs from sysfs topology. More reliable than
/// /proc/cpuinfo on hybrid CPUs.
fn physical_cores_from_sysfs(cpu_root: &Path) -> Option<usize> {
    let mut cores = BTreeSet::new();
    for name in list_dir_names(cpu_root) {
        let Some(rest) = name.strip_prefix("cpu") else {
            continue;
        };
        if rest.is_empty() || !rest.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let topo = cpu_root.join(&name).join("topology");
        let pkg = read_to_string(topo.join("physical_package_id"))?;
        let core = read_to_string(topo.join("core_id"))?;
        cores.insert((pkg.trim().to_string(), core.trim().to_string()));
    }
    (!cores.is_empty()).then_some(cores.len())
}

fn probe_gpus(drm: &Path) -> Vec<GpuInfo> {
    list_dir_names(drm)
        .into_iter()
        .filter(|n| n.starts_with("card") && !n.contains('-'))
        .filter_map(|card| {
            let dev = drm.join(&card).join("device");
            let vendor_id = read_to_string(dev.join("vendor"))?;
            let driver = read_to_string(dev.join("uevent"))
                .and_then(|u| {
                    u.lines()
                        .find_map(|l| l.strip_prefix("DRIVER=").map(str::to_string))
                })
                .unwrap_or_default();
            Some(GpuInfo {
                card,
                vendor: vendor_name(vendor_id.trim()).to_string(),
                driver,
            })
        })
        .collect()
}

fn vendor_name(pci_id: &str) -> &'static str {
    match pci_id {
        "0x8086" => "intel",
        "0x1002" => "amd",
        "0x10de" => "nvidia",
        _ => "other",
    }
}

fn home_free_bytes() -> Option<u64> {
    let home = std::env::var_os("HOME")?;
    let st = rustix::fs::statvfs(Path::new(&home)).ok()?;
    Some(st.f_bavail * st.f_frsize)
}

#[cfg(test)]
mod tests {
    use super::*;

    const I5_8250U: &str = "\
processor\t: 0
model name\t: Intel(R) Core(TM) i5-8250U CPU @ 1.60GHz
physical id\t: 0
core id\t\t: 0
flags\t\t: fpu sse sse2 avx avx2 fma f16c
processor\t: 1
physical id\t: 0
core id\t\t: 1
flags\t\t: fpu sse sse2 avx avx2 fma f16c
processor\t: 2
physical id\t: 0
core id\t\t: 0
processor\t: 3
physical id\t: 0
core id\t\t: 1
";

    #[test]
    fn cpuinfo_counts_physical_cores_and_flags() {
        let c = parse_cpuinfo(I5_8250U);
        assert_eq!(c.logical_cpus, 4);
        assert_eq!(c.physical_cores, 2);
        assert!(c.avx2 && c.fma && !c.avx512f);
        assert!(c.model.contains("i5-8250U"));
    }

    #[test]
    fn meminfo_total() {
        let m = "MemTotal:       16222568 kB\nMemFree: 1 kB\n";
        assert_eq!(parse_meminfo_total(m), Some(16222568 * 1024));
    }

    fn hw(ram_gib: f64, avx2: bool, cores: usize) -> Hardware {
        Hardware {
            ram_bytes: (ram_gib * (1u64 << 30) as f64) as u64,
            cpu: CpuInfo {
                avx2,
                physical_cores: cores,
                ..Default::default()
            },
            ..Default::default()
        }
    }

    #[test]
    fn tiers() {
        // Reference laptop: 16 GB (~15.5 GiB visible), 4 cores, AVX2.
        assert_eq!(hw(15.5, true, 4).tier(), Tier::Full);
        // i3-2100 class: 4 GB, no AVX2.
        assert_eq!(hw(3.8, false, 2).tier(), Tier::Essential);
        assert_eq!(hw(7.7, true, 2).tier(), Tier::Lite);
        // Plenty of RAM but no AVX2 stays essential.
        assert_eq!(hw(32.0, false, 8).tier(), Tier::Essential);
        let mut npu = hw(15.5, true, 4);
        npu.npus.push("accel0".into());
        assert_eq!(npu.tier(), Tier::Accelerated);
    }
}
