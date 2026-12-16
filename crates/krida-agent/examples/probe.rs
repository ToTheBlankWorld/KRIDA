//! Diagnostic probe: prints what the agent sees on this machine.
//!
//! Run with `cargo run -p krida-agent --example probe`. It is the manual
//! verification procedure for the Windows platform layer: it lists the raw
//! device nodes, the assembled peripheral inventory, the enumeration timings,
//! and then runs the monitor itself so the presence decisions it prints are the
//! ones the service would report.
//!
//! The binary deliberately prints to stdout: it is a diagnostic tool, not a
//! service, and stdout is where a probe reads them.
#![allow(clippy::print_stdout)]

use std::time::Duration;

use krida_agent::monitor::{Monitor, MonitorEventKind};
use krida_agent::{inventory, platform};
use krida_core::timestamp;

fn main() {
    let mut source = match platform::native_source() {
        Ok(source) => source,
        Err(error) => {
            println!("no native device source: {error}");
            return;
        }
    };
    println!("source: {}", source.name());

    let enumeration_started = std::time::Instant::now();
    let snapshot = match source.snapshot() {
        Ok(snapshot) => snapshot,
        Err(error) => {
            println!("enumeration failed: {error}");
            return;
        }
    };
    println!(
        "raw nodes: {} (enumerated in {:.1} ms)",
        snapshot.devices.len(),
        enumeration_started.elapsed().as_secs_f64() * 1000.0
    );
    println!("dropped notifications: {}", snapshot.dropped_notifications);

    let assembly_started = std::time::Instant::now();
    let assembled = inventory::assemble(&snapshot.devices);
    println!(
        "peripherals: {} (infrastructure dropped: {}, assembled in {:.2} ms)",
        assembled.entries.len(),
        assembled.infrastructure_count,
        assembly_started.elapsed().as_secs_f64() * 1000.0
    );
    for entry in &assembled.entries {
        println!(
            "  {:24} {:14} {:14} present={} receiver={} parent={} name={}",
            entry.key,
            entry.tier.prefix(),
            entry.category.label(),
            !entry.instances.is_empty(),
            entry.is_receiver,
            entry.parent.as_deref().unwrap_or("-"),
            entry.name
        );
        for instance in &entry.instances {
            println!("      instance {instance}");
        }
    }

    // The first enumeration pays for driver metadata the operating system loads
    // once; an agent runs warm for hours, so a warm figure is the one that
    // matters. Best of three, because a single sample on a desktop is noise.
    let mut warm = f64::MAX;
    for _ in 0..3 {
        let started = std::time::Instant::now();
        if source.snapshot().is_ok() {
            warm = warm.min(started.elapsed().as_secs_f64() * 1000.0);
        }
    }
    println!("warm enumeration: {warm:.1} ms (best of 3)");

    let seconds = std::env::var("KRIDA_PROBE_SECONDS")
        .ok()
        .and_then(|value| value.trim().parse::<u64>().ok())
        .filter(|value| *value > 0 && *value <= 900)
        .unwrap_or(8);
    println!("watching {seconds} s for presence decisions (plug, unplug or disable something)...");

    // The probe observes through the same monitor the service runs, not through
    // the raw source, so what it prints is what the agent would report: an
    // arrival after `ARRIVAL_SETTLE`, a removal only after its debounce. A
    // notification is a hint; the decision is the product.
    let mut monitor = match Monitor::with_defaults(source, timestamp::now()) {
        Ok(monitor) => monitor,
        Err(error) => {
            println!("monitor failed to open: {error}");
            return;
        }
    };

    let deadline = std::time::Instant::now() + Duration::from_secs(seconds);
    let mut arrivals = 0usize;
    let mut removals = 0usize;
    while std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(500));
        let step = monitor.step(timestamp::now());
        if step.notifications > 0 {
            println!("  notifications: {}", step.notifications);
        }
        if step.resynced {
            println!(
                "  resync: {} peripherals",
                monitor.inventory().entries.len()
            );
        }
        for event in &step.events {
            match event.kind {
                MonitorEventKind::Arrived => {
                    arrivals += 1;
                    println!(
                        "  arrived {} ({})",
                        event.device.key,
                        event.device.category.label()
                    );
                }
                MonitorEventKind::Removed => {
                    removals += 1;
                    println!(
                        "  removed {} ({})",
                        event.device.key,
                        event.reason.map_or("unknown", |reason| reason.code())
                    );
                }
            }
        }
        // A dropped notification explains a change the probe did not act on;
        // printing it separates "Windows did not tell us" from "we threw it
        // away". The next resync covers it either way.
        if step.dropped_notifications > 0 {
            println!("  dropped: {}", step.dropped_notifications);
        }
        if let Some(error) = &step.snapshot_error {
            println!("  re-enumeration failed: {error}");
        }
    }
    println!("presence decisions: {arrivals} arrived, {removals} removed");
}
