//! Package FM-1 firmware and read device diagnostics.
#![forbid(unsafe_code)]

#[cfg(feature = "usb")]
mod dma_probe;
#[cfg(feature = "usb")]
mod dma_stress;
#[cfg(feature = "usb")]
mod dma_window;
#[cfg(feature = "usb")]
mod feather_replay;
mod package;
#[cfg(feature = "usb")]
mod usb;

use clap::{Parser, Subcommand};
use std::{io, path::PathBuf, process::ExitCode};

#[derive(Parser)]
#[command(name = "fm1", version, about)]
struct Args {
    #[cfg(feature = "usb")]
    #[command(flatten)]
    connection: usb::Connection,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Package a linked firmware ELF for M-Flasher and the emulator.
    Package {
        elf: PathBuf,
        /// Firmware identity in the .fwsc header (FM-1_ and 3 to 8 decimal digits).
        #[arg(long)]
        product_id: Option<String>,
        /// Include a Firmware Hub loader built from the pinned felucca-bsp Git checkout.
        #[arg(long, value_name = "FELUCCA_BSP")]
        firmware_hub: Option<PathBuf>,
        /// Use the stock application-only layout from fm1.ld.
        #[arg(long)]
        app_only: bool,
        /// Install a separate high resource at 0xED000. Can replace stock sounds.
        #[arg(long, conflicts_with_all = ["app_only", "firmware_hub"])]
        high_assets: bool,
        /// Seed consecutive writable slots, starting at slot 0, from file-only ELF sections.
        #[arg(long, value_name = "OWNER:SECTION")]
        storage_seed: Vec<package::StorageSeed>,
    },
    /// Verify an FM-1 package and extract its app.bin record.
    Unpack { package: PathBuf, output: PathBuf },
    #[cfg(feature = "usb")]
    #[command(flatten)]
    Usb(usb::Command),
}

fn run(args: Args) -> io::Result<ExitCode> {
    match args.command {
        Command::Package {
            elf,
            product_id,
            firmware_hub,
            app_only,
            high_assets,
            storage_seed,
        } => package::run(
            &elf,
            product_id.as_deref(),
            firmware_hub.as_deref(),
            app_only,
            high_assets,
            &storage_seed,
        )?,
        Command::Unpack { package, output } => package::unpack(&package, &output)?,
        #[cfg(feature = "usb")]
        Command::Usb(command) => return usb::run(command, &args.connection),
    }
    Ok(ExitCode::SUCCESS)
}

fn main() -> ExitCode {
    match run(Args::parse()) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("fm1: {e}");
            ExitCode::FAILURE
        }
    }
}
