//! Offline compatibility checks for archived diagnostics.
#![cfg(feature = "usb")]

use serde_json::{Value, json};
use std::{
    fs,
    io::{self, Write},
    path::Path,
    process::{Command, Output},
};

fn fm1(dir: &Path, args: &[&str]) -> io::Result<Output> {
    Command::new(env!("CARGO_BIN_EXE_fm1"))
        .current_dir(dir)
        .args(args)
        .output()
}

#[test]
fn rxd3_checks_snapshot_footprints_and_paired_payloads() -> io::Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path();
    let mut arena = [0xa5; 2048];
    arena[..64].fill(0x80);
    arena[64..66].copy_from_slice(&[1, 2]);
    let mut wire = vec![0x10; 64];
    wire.extend([0x80; 64]);
    let report = json!({"protocol":"RXD3","arena_bytes":2048,"first_out_of_bounds_offset":68,"board_revision":"test","profile":"bulk","completed":true,"trials":[{
        "trial":1,"snapshot":"trial-001.bin","pipe":"Bulk","bytes":128,"pair":true,"sentinel":165,"highest_changed":65,"first_guard_change":null,"expected_wire_bytes":wire}]});
    fs::write(path.join("report.json"), serde_json::to_vec(&report)?)?;
    fs::write(path.join("trial-001.bin"), arena)?;
    let args = ["dma", "probe", "--replay", "."];
    let result = fm1(path, &args)?;
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(
        String::from_utf8_lossy(&result.stdout)
            .contains("high=65 guard=- payload_prefix=64/64 tail=01 02")
    );
    arena[68] ^= 1;
    fs::write(path.join("trial-001.bin"), arena)?;
    assert!(!fm1(path, &args)?.status.success());
    Ok(())
}

#[test]
fn feather_replay_retains_completed_trials_on_a_stale_page() -> io::Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path();
    let mut log = fs::File::create(path.join("saved.log"))?;
    writeln!(log, "BEGIN FM1-RXS1-FEATHER 1")?;
    let fields = "max=ff fill=a5 length=0 bad_crc=0 recover=0 ready=0 count=0 irq=0 high=-1 first_guard=-1 prefix=0 observed";
    writeln!(log, "TRIAL 1 {fields}")?;
    let fill = "a5".repeat(64);
    for off in (0..8192).step_by(64) {
        writeln!(log, "PAGE 1 {off} {fill}")?;
    }
    writeln!(log, "TRIAL 2 {fields}\nPAGE 1 0 {fill}")?;
    drop(log);
    let result = fm1(
        path,
        &[
            "feather-replay",
            "saved.log",
            "--out",
            "replay",
            "--board-revision",
            "test",
        ],
    )?;
    assert!(!result.status.success());
    let report: Value = serde_json::from_slice(&fs::read(path.join("replay/report.json"))?)?;
    assert_eq!(report["trials"][0]["snapshot"], "trial-001.bin");
    assert!(
        report["error"]
            .as_str()
            .is_some_and(|e| e.contains("stale snapshot"))
    );
    assert_eq!(fs::read(path.join("replay/trial-001.bin"))?, [0xa5; 8192]);
    assert_eq!(
        fs::read(path.join("replay/serial.log"))?,
        fs::read(path.join("saved.log"))?
    );
    Ok(())
}
