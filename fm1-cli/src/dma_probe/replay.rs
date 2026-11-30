//! Recompute RXD3 footprints from saved reports and SRAM bytes.
use crate::dma_stress::crc16_usb;
use fm1_usb::dma_probe::{ARENA, BOUND};
use serde::Deserialize;
use serde_json::Value;
use std::{
    fs, io,
    path::{Path, PathBuf},
};

#[derive(Deserialize)]
struct Report {
    protocol: String,
    arena_bytes: usize,
    first_out_of_bounds_offset: usize,
    board_revision: String,
    profile: String,
    completed: bool,
    trials: Vec<Value>,
}

#[derive(Deserialize)]
struct Snapshot {
    trial: usize,
    snapshot: String,
    pipe: String,
    bytes: usize,
    pair: bool,
    sentinel: u8,
    highest_changed: Option<usize>,
    first_guard_change: Option<usize>,
    expected_wire_bytes: Vec<u8>,
}

fn inspect(dir: &Path) -> io::Result<bool> {
    let report: Report = serde_json::from_reader(fs::File::open(dir.join("report.json"))?)?;
    if report.protocol != "RXD3"
        || (report.arena_bytes, report.first_out_of_bounds_offset) != (ARENA, BOUND)
    {
        return Err(io::Error::other("unexpected RXD3 format or guard boundary"));
    }
    println!(
        "{} ({}, {})",
        dir.display(),
        report.board_revision,
        report.profile
    );
    let mut complete = report.completed;
    for row in report.trials {
        if row.get("snapshot").is_none() {
            println!(
                "{:03} missing snapshot: {}",
                row["trial"]
                    .as_u64()
                    .ok_or_else(|| io::Error::other("missing trial number"))?,
                row.get("error")
                    .or_else(|| row.get("reason"))
                    .and_then(Value::as_str)
                    .unwrap_or("unknown")
            );
            complete = false;
            continue;
        }
        if row.get("highest_changed").is_none() || row.get("first_guard_change").is_none() {
            return Err(io::Error::other("missing footprint in report"));
        }
        let s: Snapshot = serde_json::from_value(row)?;
        let name = format!("trial-{:03}.bin", s.trial);
        if s.snapshot != name {
            return Err(io::Error::other("unexpected snapshot name"));
        }
        let arena: [u8; ARENA] = fs::read(dir.join(&name))?
            .try_into()
            .map_err(|_| io::Error::other("invalid snapshot size"))?;
        let high = arena.iter().rposition(|&b| b != s.sentinel);
        let guard = arena
            .iter()
            .enumerate()
            .skip(BOUND)
            .find(|&(_, &b)| b != s.sentinel)
            .map(|(i, _)| i);
        if (high, guard) != (s.highest_changed, s.first_guard_change) {
            return Err(io::Error::other(format!(
                "{name}: snapshot and report disagree on footprint"
            )));
        }
        let data = s.expected_wire_bytes;
        if data.len() != s.bytes || data.len() > 1023 || s.pair && data.len() != 128 {
            return Err(io::Error::other(format!(
                "{name}: inconsistent stimulus length"
            )));
        }
        let payload = if s.pair { &data[64..] } else { &data };
        let first = guard.map_or_else(|| "-".into(), |i| format!("{i}={:02x}", arena[i]));
        let high = high.map_or_else(|| "None".into(), |i| i.to_string());
        print!(
            "{:03} {} bytes={} high={high} guard={first}",
            s.trial, s.pipe, s.bytes
        );
        if !payload.is_empty() {
            let prefix = payload
                .iter()
                .zip(&arena)
                .take_while(|(a, b)| a == b)
                .count();
            let [lo, hi] = crc16_usb(payload).to_le_bytes();
            let [a, b, ..] = arena[payload.len()..] else {
                unreachable!("payload limited to 1023")
            };
            print!(
                " payload_prefix={prefix}/{} tail={a:02x} {b:02x} expected_crc={lo:02x} {hi:02x}",
                payload.len()
            );
        }
        println!();
    }
    Ok(complete)
}

pub(crate) fn run(directories: &[PathBuf]) -> io::Result<()> {
    let mut complete = true;
    for dir in directories {
        match inspect(dir) {
            Ok(ok) => complete &= ok,
            Err(e) => {
                eprintln!("{}: {e}", dir.display());
                complete = false;
            }
        }
    }
    if complete {
        Ok(())
    } else {
        Err(io::Error::other("incomplete or invalid RXD3 captures"))
    }
}
