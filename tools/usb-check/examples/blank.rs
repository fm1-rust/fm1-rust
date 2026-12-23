//! Create the blank recording file on the computer without replacing a take.
#![forbid(unsafe_code)]

use std::{
    fs::File,
    io::{self, Write},
};

#[path = "../src/stick/media/wave.rs"]
mod wave;

fn main() -> io::Result<()> {
    let mut file = File::create_new("FM1TAKE.WAV")?;
    file.write_all(&wave::reserved_header())?;
    file.set_len(wave::length(wave::SECTORS))?;
    file.sync_all()
}
