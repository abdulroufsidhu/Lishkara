// SPDX-License-Identifier: GPL-3.0-or-later
//! `lishkara-hwprobe [--json]`: print detected hardware and the assigned tier.

fn main() {
    let hw = lishkara_hwprobe::probe();
    if std::env::args().any(|a| a == "--json") {
        let mut v = serde_json::to_value(&hw).expect("serializable");
        v["tier"] = hw.tier().as_str().into();
        v["default_threads"] = hw.default_threads().into();
        println!(
            "{}",
            serde_json::to_string_pretty(&v).expect("serializable")
        );
        return;
    }
    let c = &hw.cpu;
    let flags: Vec<&str> = [
        ("avx2", c.avx2),
        ("fma", c.fma),
        ("avx512f", c.avx512f),
        ("avx512_vnni", c.avx512_vnni),
        ("avx_vnni", c.avx_vnni),
    ]
    .into_iter()
    .filter_map(|(n, on)| on.then_some(n))
    .collect();
    println!("CPU      {}", c.model);
    println!(
        "         {} cores / {} threads, flags: {}",
        c.physical_cores,
        c.logical_cpus,
        if flags.is_empty() {
            "none".into()
        } else {
            flags.join(" ")
        }
    );
    println!("RAM      {:.1} GiB", hw.ram_gib());
    for g in &hw.gpus {
        println!("GPU      {} ({}, driver {})", g.card, g.vendor, g.driver);
    }
    println!(
        "NPU      {}",
        if hw.npus.is_empty() {
            "none".into()
        } else {
            hw.npus.join(", ")
        }
    );
    println!("Battery  {}", if hw.has_battery { "yes" } else { "no" });
    if let Some(free) = hw.home_free_bytes {
        println!(
            "Disk     {:.1} GiB free in $HOME",
            free as f64 / (1u64 << 30) as f64
        );
    }
    println!();
    println!(
        "Tier     {}  (inference threads: {})",
        hw.tier().as_str(),
        hw.default_threads()
    );
}
