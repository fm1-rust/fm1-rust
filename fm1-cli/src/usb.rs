//! Host diagnostics and capture replay.
use crate::{dma_probe, dma_stress, dma_window};
use clap::Subcommand;
use core::time::Duration;
use fm1_usb::{Device, dma_probe::read_log};
use std::{
    io::{self, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(clap::Args)]
pub(super) struct Connection {
    /// Match a unique substring in both MIDI port names.
    #[arg(long, global = true)]
    port: Option<String>,

    /// Seconds to wait for each control or MIDI reply.
    #[arg(long, global = true, default_value = "2", value_parser = parse_timeout, value_name = "SECONDS")]
    timeout: Duration,
}

#[derive(Subcommand)]
pub(super) enum Command {
    /// Read the probe's trial history or the firmware's USB-MIDI log.
    Log,
    /// Read the 25-page rticx-timing report after the LCD shows DONE.
    Timing,
    /// Run USB DMA diagnostics and replay saved captures.
    #[command(subcommand)]
    Dma(DmaCommand),
    /// Verify a saved Feather serial transcript and reconstruct the snapshots.
    FeatherReplay {
        log: PathBuf,
        #[arg(long)]
        board_revision: String,
        /// New directory for the snapshots, transcript and report.
        #[arg(long)]
        out: PathBuf,
    },
}

#[derive(Subcommand)]
pub(super) enum DmaCommand {
    /// Measure EP1 OUT DMA on a board running an rticx-dma image.
    Probe {
        /// Board identification to record with the measurements.
        #[arg(long, required_unless_present = "replay")]
        board_revision: Option<String>,
        /// Inspect one or more saved RXD3 capture directories offline.
        #[arg(long, num_args = 1.., value_name = "DIR", conflicts_with_all = ["board_revision", "out"])]
        replay: Vec<PathBuf>,
        /// New directory for report.json and all 2 KiB snapshots.
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Exercise the 2 KiB EP1 OUT boundary and verify endpoint recovery on RXS1.
    Stress {
        /// Board identification to save with the snapshots.
        #[arg(long, required_unless_present = "replay")]
        board_revision: Option<String>,
        /// Re-evaluate an existing results directory offline, including older RXS1 reports.
        #[arg(long, value_name = "DIR", conflicts_with_all = ["board_revision", "out", "reconnect"])]
        replay: Option<PathBuf>,
        /// Wait for one physical disconnect/reconnect and verify the first bulk packet.
        #[arg(long)]
        reconnect: bool,
        /// New results directory.
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Measure the DMA write boundary on EP0 SETUP and EP1 bulk OUT.
    Window(dma_window::Options),
}

fn parse_timeout(s: &str) -> Result<Duration, &'static str> {
    let seconds = s
        .parse::<f64>()
        .map_err(|_| "expected a positive number of seconds")?;
    Duration::try_from_secs_f64(seconds)
        .ok()
        .filter(|d| !d.is_zero())
        .ok_or("expected a positive, finite duration")
}

fn find_device() -> io::Result<Device> {
    let device = Device::find()?;
    let info = device.info();
    eprintln!(
        "Using {:04x}:{:04x} on bus {}, address {}",
        info.vendor_id(),
        info.product_id(),
        info.bus_id(),
        info.device_address()
    );
    Ok(device)
}

pub(super) fn run(command: Command, args: &Connection) -> io::Result<ExitCode> {
    let text = match command {
        Command::Dma(command) => return run_dma(command, args),
        Command::FeatherReplay {
            log,
            board_revision,
            out,
        } => {
            return crate::feather_replay::run(&log, &out, &board_revision)
                .map(|()| ExitCode::SUCCESS);
        }
        Command::Log => {
            let device = find_device()?;
            let info = device.info();
            let log_ports = || device.log_ports(args.port.as_deref(), args.timeout);
            // Probe history is read only over EP0, even while EP1 is armed.
            let vendor = matches!(
                info.product_string(),
                Some("FM-1 DMA Iso" | "FM-1 DMA Bulk")
            ) || info.interfaces().any(|i| i.class() == 0xff);
            if vendor {
                match read_log(&device, args.timeout)? {
                    Some(history) => history,
                    None => log_ports()?.1,
                }
            } else if info.product_string() == Some("FM-1 Timing") {
                match read_log(&device, args.timeout) {
                    Ok(Some(history)) => history,
                    // Stock timing and MIDI-only installations can still use UsbLog.
                    _ => log_ports()?.1,
                }
            } else {
                let snapshot = log_ports()?.1;
                if snapshot.lines().next() == Some("RXD3 MIDI READY") {
                    read_log(&device, args.timeout)
                        .ok()
                        .flatten()
                        .unwrap_or(snapshot)
                } else {
                    snapshot
                }
            }
        }
        Command::Timing => find_device()?
            .log_ports(args.port.as_deref(), args.timeout)?
            .0
            .connect(|_, _| {})?
            .read_timing(args.timeout)?,
    };
    io::stdout().lock().write_all(text.as_bytes())?;
    Ok(ExitCode::SUCCESS)
}

fn run_dma(command: DmaCommand, args: &Connection) -> io::Result<ExitCode> {
    match command {
        DmaCommand::Probe { replay, .. } if !replay.is_empty() => dma_probe::replay::run(&replay)?,
        DmaCommand::Probe {
            board_revision,
            out,
            ..
        } => {
            let board = board_revision
                .as_deref()
                .ok_or_else(|| io::Error::other("missing --board-revision"))?;
            dma_probe::run(
                &find_device()?,
                board,
                out,
                args.port.as_deref(),
                args.timeout,
            )?;
        }
        DmaCommand::Stress {
            replay: Some(dir), ..
        } => dma_stress::replay(&dir)?,
        DmaCommand::Stress {
            board_revision,
            reconnect,
            out,
            ..
        } => {
            let board = board_revision
                .as_deref()
                .ok_or_else(|| io::Error::other("missing --board-revision"))?;
            let dir = out
                .as_deref()
                .unwrap_or_else(|| Path::new("dma-stress-results"));
            dma_stress::run(&find_device()?, board, dir, args.timeout, reconnect)?;
        }
        DmaCommand::Window(opts) => {
            if !dma_window::run(&opts, args.timeout)? {
                return Ok(ExitCode::from(2));
            }
        }
    }
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Args;
    use clap::Parser;

    #[test]
    fn offline_stress_replay_needs_no_board() {
        assert!(Args::try_parse_from(["fm1", "dma", "stress", "--replay", "saved"]).is_ok());
        assert!(Args::try_parse_from(["fm1", "dma", "stress"]).is_err());
        assert!(
            Args::try_parse_from(["fm1", "dma", "stress", "--replay", "saved", "--reconnect"])
                .is_err()
        );
    }

    #[test]
    fn dma_subcommands_inherit_connection_options() {
        let args = Args::try_parse_from([
            "fm1",
            "--port",
            "Piano",
            "dma",
            "probe",
            "--replay",
            "saved",
            "--timeout",
            "0.25",
        ])
        .expect("valid DMA options");
        assert_eq!(args.connection.port.as_deref(), Some("Piano"));
        assert_eq!(args.connection.timeout, Duration::from_millis(250));
    }

    #[test]
    fn accepts_fractional_timeouts_and_filters_after_subcommand() {
        let args = Args::try_parse_from(["fm1", "log", "--timeout", "0.25", "--port", "Piano"])
            .expect("valid options");
        assert_eq!(args.connection.timeout, Duration::from_millis(250));
        assert_eq!(args.connection.port.as_deref(), Some("Piano"));
        for invalid in ["0", "-1", "nan", "inf", "1e100"] {
            assert!(Args::try_parse_from(["fm1", "timing", "--timeout", invalid]).is_err());
        }
    }
}
