//! Refresh the panel only between trials so SPI stays out of the timings.

use fm1::display::graphics::embedded_graphics::{
    mono_font::{MonoTextStyle, ascii::FONT_9X18_BOLD},
    pixelcolor::Rgb565,
    prelude::*,
    text::{Baseline, Text},
};
use heapless::format;

#[derive(Clone, Copy, Debug)]
pub(crate) enum State<'a> {
    Start,
    Testing(&'a str),
    Failed {
        stage: &'a str,
        reason: &'a str,
        status: u32,
        length: usize,
    },
    Passed(&'a crate::bench::Rows),
}

pub(crate) fn show<D: DrawTarget<Color = Rgb565>>(
    lcd: &mut D,
    state: State<'_>,
) -> Result<(), D::Error> {
    lcd.clear(Rgb565::BLACK)?;
    // Keep all 23 columns at least 16 pixels from either edge.
    let mut line = |y, color, text: &str| {
        Text::with_baseline(
            text,
            Point::new(16, y),
            MonoTextStyle::new(&FONT_9X18_BOLD, color),
            Baseline::Top,
        )
        .draw(lcd)
        .map(|_| ())
    };
    line(2, Rgb565::WHITE, "WL82 AES-CCM")?;
    match state {
        State::Start => {
            line(50, Rgb565::CYAN, "RustCrypto CCM")?;
            line(74, Rgb565::WHITE, "Software vs hardware")?;
            line(98, Rgb565::WHITE, "Radio idle")?;
            return line(218, Rgb565::GREEN, "PLAY to run");
        }
        State::Testing(stage) => {
            line(50, Rgb565::CYAN, "Testing")?;
            return line(74, Rgb565::WHITE, stage);
        }
        State::Failed {
            stage,
            reason,
            status,
            length,
        } => {
            line(24, Rgb565::RED, "CHECK FAILED")?;
            line(56, Rgb565::WHITE, stage)?;
            line(78, Rgb565::YELLOW, reason)?;
            let size = format!(23; "Bytes {length}");
            let con = format!(23; "CON 0x{status:08X}");
            line(118, Rgb565::WHITE, size.as_deref().unwrap_or("Bytes ?"))?;
            line(140, Rgb565::WHITE, con.as_deref().unwrap_or("CON ?"))?;
        }
        State::Passed(rows) => {
            line(20, Rgb565::GREEN, "PASS    MAX OF 16")?;
            line(38, Rgb565::CYAN, "       TX        RX")?;
            line(56, Rgb565::CYAN, "  B   SW   HW   SW   HW")?;
            for ((length, values), y) in crate::LENGTHS
                .into_iter()
                .zip(rows)
                .zip([74, 92, 110, 128, 146, 164, 182])
            {
                let cells = values.map(|us| format!(4; "{us:4}"));
                let [st, ht, sr, hr] = cells
                    .each_ref()
                    .map(|cell| cell.as_deref().unwrap_or("OVFL"));
                let row = format!(23; "{length:3} {st} {ht} {sr} {hr}");
                line(y, Rgb565::WHITE, row.as_deref().unwrap_or("Row overflow"))?;
            }
            line(200, Rgb565::WHITE, "us SW cached HW + setup")?;
        }
    }
    line(218, Rgb565::CYAN, "PLAY to exit")
}
