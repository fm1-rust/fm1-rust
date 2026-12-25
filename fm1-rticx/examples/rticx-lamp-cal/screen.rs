//! Show the selected minimum, not the changing brightness during a fade.

use super::calibration::View;
use fm1_graphics::{TextGrid, palette};

const GREEN: u16 = 0x67ac;
const TRACK: u16 = 0x2124;

// Read clockwise from the top, then the middle bar. Each rectangle is
// disjoint, so clearing a bar never erases part of a neighboring stroke.
const STROKES: [(u16, u16, u16, u16); 7] = [
    (6, 0, 26, 6),
    (32, 6, 6, 23),
    (32, 35, 6, 23),
    (6, 58, 26, 6),
    (0, 35, 6, 23),
    (0, 6, 6, 23),
    (6, 29, 26, 6),
];
const DIGITS: [u8; 10] = [0x3f, 0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f, 0x6f];

fn digits(value: u8) -> [u8; 3] {
    [value / 100, value / 10 % 10, value % 10].map(|d| DIGITS[usize::from(d)])
}

pub(super) fn draw(
    view: View,
    previous: Option<View>,
    grid: &mut TextGrid,
    mut fill: impl FnMut(u16, u16, u16, u16, u16),
) {
    if previous.is_none() {
        grid.text(1, 1, b"LED FLOOR", palette::WHITE);
        grid.text(14, 6, b"/ 128", palette::MUTED);
        grid.text(1, 10, b"OCT-", palette::WHITE);
        grid.text(7, 10, b"DIMMER", palette::MUTED);
        grid.text(1, 11, b"OCT+", palette::WHITE);
        grid.text(7, 11, b"BRIGHTER", palette::MUTED);
        grid.text(1, 12, b"SEL", palette::WHITE);
        grid.text(1, 13, b"HOME", palette::WHITE);
        grid.text(7, 13, b"HOLD 2S EXIT", palette::MUTED);
        fill(12, 40, 216, 1, TRACK);
        fill(12, 134, 216, 6, TRACK);
    }
    if view.fade {
        grid.text(13, 1, b"  FADE", palette::CYAN);
        grid.text(7, 12, b"HOLD LEVEL", palette::CYAN);
    } else {
        grid.text(13, 1, b"STEADY", palette::GREEN);
        grid.text(7, 12, b"TEST FADE ", palette::CYAN);
    }

    // Send only changed segments. A held OCT button must not cause
    // a blank frame between values while the player judges flicker.
    let old = previous.map_or([0; 3], |v| digits(v.floor));
    for ((x, before), after) in [14_u16, 63, 112]
        .into_iter()
        .zip(old)
        .zip(digits(view.floor))
    {
        for (i, (dx, dy, w, h)) in STROKES.into_iter().enumerate() {
            let bit = 1 << i;
            if (before ^ after) & bit != 0 {
                let color = if after & bit == 0 { 0 } else { GREEN };
                fill(x.saturating_add(dx), 54_u16.saturating_add(dy), w, h, color);
            }
        }
    }
    let width = |value| u16::from(value).saturating_mul(216).saturating_add(64) / 128;
    let from = previous.map_or(0, |v| width(v.floor));
    let to = width(view.floor);
    if from != to {
        let ink = if to > from { GREEN } else { TRACK };
        fill(
            12_u16.saturating_add(from.min(to)),
            134,
            from.abs_diff(to),
            6,
            ink,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_readouts_fit_and_repainting_a_stable_value_is_free() {
        let mut grid = TextGrid::new();
        let mut previous = None;
        for floor in (0..=128).chain((0..=128).rev()) {
            let view = View {
                floor,
                fade: floor & 1 == 1,
            };
            draw(view, previous, &mut grid, |x, y, w, h, _| {
                assert!(w > 0 && h > 0);
                assert!(x.saturating_add(w) <= 240);
                assert!(y.saturating_add(h) <= 240);
            });
            if let Some(update) = grid.pending() {
                update.commit();
            }
            let mut rectangles = 0_u32;
            draw(view, Some(view), &mut grid, |_, _, _, _, _| {
                rectangles = rectangles.saturating_add(1);
            });
            assert_eq!(rectangles, 0);
            assert!(grid.pending().is_none());
            previous = Some(view);
        }
    }
}
