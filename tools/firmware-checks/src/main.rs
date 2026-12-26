//! Checks on the linked pi32v2 instructions and flash-off relocations.
#![forbid(unsafe_code)]

mod board_claim;
mod cpu1_audio;
mod cpu1_hold;
mod critical_section;
mod loader_identity;
mod machine;
mod mixer;
mod storage;

use elf::{ElfBytes, endian::LittleEndian};
use std::{env, error::Error, fs};

type Elf<'a> = ElfBytes<'a, LittleEndian>;
type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn symbol(elf: &Elf<'_>, name: &str) -> Result<u32> {
    let (symbols, names) = elf.symbol_table()?.ok_or("missing ELF symbols")?;
    for sym in symbols {
        if names.get(sym.st_name as usize)? == name {
            return Ok(sym.st_value.try_into()?);
        }
    }
    Err(format!("missing symbol {name}").into())
}

fn main() -> Result<()> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let [check, path] = args.as_slice() else {
        return Err(
            "usage: fm1-firmware-checks storage|checkpoint|mixer|fir|fir-ram|critical-section|loader-identity|cpu1-audio|cpu1-hold|cpu1-stack|cpu1-board|board-claim ELF".into(),
        );
    };
    let bytes = fs::read(path)?;
    let elf = Elf::minimal_parse(&bytes)?;
    match check.to_str() {
        Some("storage") => storage::image(&elf),
        Some("checkpoint") => storage::checkpoint(&elf),
        Some("mixer") => mixer::check(&elf),
        Some("fir") => mixer::fir(&elf, false),
        Some("fir-ram") => mixer::fir(&elf, true),
        Some("critical-section") => critical_section::check(&elf),
        Some("loader-identity") => loader_identity::check(&elf),
        Some("cpu1-audio") => cpu1_audio::check(&elf),
        Some("cpu1-hold") => cpu1_hold::check(&elf, false),
        Some("cpu1-stack") => cpu1_hold::check(&elf, true),
        Some("cpu1-board") => cpu1_hold::board::check(&elf),
        Some("board-claim") => board_claim::check(&elf),
        _ => Err("unknown firmware check".into()),
    }
}
