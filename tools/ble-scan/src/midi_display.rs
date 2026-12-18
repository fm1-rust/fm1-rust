// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! LCD rows for the foreground MIDI monitor.
use super::{Rgb565, RgbColor, Round, Rows, String, Write};

fn kind(cin: u8) -> &'static str {
    match cin {
        8 => "NOTE OFF",
        9 => "NOTE ON",
        10 => "POLY AT",
        11 => "CC",
        12 => "PROGRAM",
        13 => "PRESSURE",
        14 => "BEND",
        _ => "SYSTEM",
    }
}

pub(super) fn draw(rows: &mut Rows, round: &Round) {
    let input = &round.input;
    rows.push(84, "DJControl Mix Ultra", Rgb565::WHITE);
    let mut text = String::<48>::new();
    let _ = write!(text, "MTU {:<5}", round.mtu.unwrap_or(23));
    if let Some(code) = input.att_error {
        let _ = write!(text, "ATT ERR {code:02X}");
    } else if let Some(handle) = input.handle {
        let _ = write!(text, "MIDI IO {handle:04X}");
    }
    rows.push(118, &text, Rgb565::WHITE);
    text.clear();
    let _ = write!(
        text,
        "NTF {:<8} BAD {}",
        input.notifications, input.bad_headers
    );
    rows.push(140, &text, Rgb565::WHITE);
    text.clear();
    let _ = write!(text, "EVENTS {}", input.events);
    #[cfg(feature = "encrypted")]
    let _ = write!(text, " MISS {}", round.retries.misses);
    rows.push(162, &text, Rgb565::GREEN);
    text.clear();
    if let Some(event) = input.last {
        let [cin, status, a, b] = event.packet;
        let _ = write!(text, "{:<9} {status:02X} {a:02X} {b:02X}", kind(cin));
    } else if input.handle.is_some() {
        let _ = text.push_str("MOVE A CONTROL");
    }
    rows.push(182, &text, Rgb565::CYAN);
}
