use crate::{Rgb565, palette};
use core::ops::Range;
use embedded_graphics_core::pixelcolor::{RgbColor, raw::ToBytes};
use fm1::display::{Display, Error, SIZE};

const COLS: usize = TextGrid::COLUMNS;
const ROWS: usize = TextGrid::ROWS;
const CELL_W: u16 = 12;
const CELL_H: u16 = 16;
type CellPixels = [[[u8; 2]; CELL_W as usize]; CELL_H as usize];

// Separate arrays keep the RGB565 values aligned without a padding byte per glyph.
#[derive(Clone, Copy, Debug)]
struct Row {
    chars: [u8; COLS],
    ink: [Rgb565; COLS],
}
const BLANK: Row = Row {
    chars: [b' '; COLS],
    ink: [palette::MUTED; COLS],
};

/// One character to paint, including the top-left pixel of its cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct TextCell {
    /// Horizontal pixel offset from the left edge of the grid.
    pub x: u16,
    /// Vertical pixel offset from the top of the grid.
    pub y: u16,
    /// Original byte with ASCII lowercase letters converted to uppercase.
    pub ch: u8,
    /// Foreground color of this character.
    pub ink: Rgb565,
    /// Background color of the grid.
    pub background: Rgb565,
}

/// Pending repaint of a [`TextGrid`]. Dropping it without calling
/// [`commit`](Self::commit) leaves every changed cell pending for retry.
#[derive(Debug)]
pub struct TextUpdate<'a> {
    grid: &'a mut TextGrid,
}

impl TextUpdate<'_> {
    /// Visit the changed cells from left to right, starting with the top row.
    /// Iteration does not clear any changes.
    pub fn cells(&self) -> impl Iterator<Item = TextCell> {
        let grid = &*self.grid;
        grid.dirty.iter().enumerate().flat_map(move |(row, &mask)| {
            let mut pending = mask;
            core::iter::from_fn(move || {
                if pending == 0 {
                    return None;
                }
                let col = pending.trailing_zeros() as usize;
                pending &= !(1 << col);
                Some(grid.cell(col, row))
            })
        })
    }

    /// Mark the entire update clean. Call only after painting every cell
    /// and successfully flushing the last transfer.
    pub fn commit(self) {
        self.grid.dirty.fill(0);
    }
}

/// A 20 × 15 character grid using the FM-1 dashboards' 5 × 7 font at 2× scale.
/// Each 12 × 16 cell includes a right and bottom margin. Changes stay in RAM
/// until [`paint`](Self::paint) writes their cells to the LCD. Use
/// [`pending`](Self::pending) to draw the changes with a custom renderer.
#[derive(Debug)]
pub struct TextGrid {
    rows: [Row; ROWS],
    dirty: [u32; ROWS],
    background: Rgb565,
}

impl Default for TextGrid {
    fn default() -> Self {
        Self::new()
    }
}

impl TextGrid {
    /// Width of one character cell in pixels, including its right margin.
    pub const CELL_WIDTH: u16 = CELL_W;
    /// Height of one character cell in pixels, including its bottom margin.
    pub const CELL_HEIGHT: u16 = CELL_H;
    /// Number of character columns on the display.
    pub const COLUMNS: usize = (SIZE / CELL_W) as usize;
    /// Number of character rows on the display.
    pub const ROWS: usize = (SIZE / CELL_H) as usize;

    /// Start with a blank, clean grid on a black background.
    #[must_use]
    pub const fn new() -> Self {
        Self::with_background(Rgb565::BLACK)
    }

    /// Start with a blank, clean grid over an existing background of this color.
    #[must_use]
    pub const fn with_background(background: Rgb565) -> Self {
        Self {
            rows: [BLANK; ROWS],
            dirty: [0; ROWS],
            background,
        }
    }

    /// Schedule every cell for repaint, for example after another view covered the grid.
    pub fn invalidate(&mut self) {
        self.dirty.fill((1 << COLS) - 1);
    }

    /// Schedule a rectangle of cells for repaint after removing an overlay.
    /// Both ranges use character coordinates and are clipped to the grid.
    pub fn invalidate_rect(&mut self, columns: Range<usize>, rows: Range<usize>) {
        let end = columns.end.min(COLS);
        if columns.start >= end {
            return;
        }
        let mask = (u32::MAX << columns.start) & !(u32::MAX << end);
        for row in self.dirty.iter_mut().take(rows.end).skip(rows.start) {
            *row |= mask;
        }
    }

    /// Borrow the pending cells for a custom font or display. Returns `None`
    /// if the grid is clean. Call [`TextUpdate::commit`] after a successful flush.
    pub fn pending(&mut self) -> Option<TextUpdate<'_>> {
        (self.dirty != [0; ROWS]).then_some(TextUpdate { grid: self })
    }

    /// Update a row of ASCII text, clipping at the right edge. Coordinates
    /// outside the grid are ignored. ASCII lowercase is converted to uppercase.
    /// The built-in font covers A-Z, digits, space, and `- + # / *`. It draws
    /// a blank for other bytes, which remain available to custom renderers.
    pub fn text(&mut self, x: usize, y: usize, text: impl AsRef<[u8]>, ink: Rgb565) {
        self.write_text(x, y, text.as_ref(), ink);
    }

    // Share one copy of the dirty-cell loop across all literal lengths.
    #[inline(never)]
    fn write_text(&mut self, x: usize, y: usize, text: &[u8], ink: Rgb565) {
        let Some(row) = self.rows.get_mut(y) else {
            return;
        };
        for (column, &ch) in (x..COLS).zip(text) {
            let ch = ch.to_ascii_uppercase();
            if row.chars[column] != ch || row.ink[column] != ink {
                row.chars[column] = ch;
                row.ink[column] = ink;
                self.dirty[y] |= 1 << column;
            }
        }
    }

    /// Write a right-aligned unsigned decimal field, padding with spaces.
    /// Width is capped at the number of columns. Overflow fills the field with stars.
    pub fn number(&mut self, x: usize, y: usize, width: usize, value: u32, ink: Rgb565) {
        self.decimal(x, y, width, value, None, ink);
    }

    /// Write a right-aligned decimal field with an explicit `+` or `-` sign.
    /// Padding and overflow follow [`Self::number`].
    pub fn signed_number(&mut self, x: usize, y: usize, width: usize, value: i32, ink: Rgb565) {
        self.decimal(
            x,
            y,
            width,
            value.unsigned_abs(),
            Some(if value < 0 { b'-' } else { b'+' }),
            ink,
        );
    }

    #[allow(
        clippy::arithmetic_side_effects,
        reason = "Each ASCII digit is in b'0'..=b'9'."
    )]
    #[inline(never)]
    fn decimal(
        &mut self,
        x: usize,
        y: usize,
        width: usize,
        mut n: u32,
        sign: Option<u8>,
        ink: Rgb565,
    ) {
        let mut buf = [b' '; COLS];
        let field = &mut buf[..width.min(COLS)];
        let mut slots = field.iter_mut().rev();
        loop {
            let Some(slot) = slots.next() else {
                field.fill(b'*');
                break;
            };
            *slot = b'0' + (n % 10) as u8;
            n /= 10;
            if n == 0 {
                if let Some(sign) = sign {
                    if let Some(slot) = slots.next() {
                        *slot = sign;
                    } else {
                        field.fill(b'*');
                    }
                }
                break;
            }
        }
        self.write_text(x, y, field, ink);
    }

    /// Draw each changed cell into one address window, then wait for the last
    /// transfer. An unchanged grid sends nothing.
    ///
    /// # Errors
    /// Returns the BSP transfer error. Dirty cells remain pending for a retry.
    pub fn paint(&mut self, lcd: &mut Display) -> Result<(), Error> {
        let Some(update) = self.pending() else {
            return Ok(());
        };
        for cell in update.cells() {
            let pixels = render(cell);
            let bytes = pixels.as_flattened().as_flattened();
            lcd.write_rect_buffered(cell.x, cell.y, CELL_W, CELL_H, bytes)?;
        }
        lcd.flush()?;
        update.commit();
        Ok(())
    }

    /// Paint the same dirty cells as [`Self::paint`], yielding while SPI1 sends
    /// their pixels. Bind the BSP's SPI1 handler and supply an async timer.
    /// An error or cancellation leaves all dirty cells pending for the next paint.
    ///
    /// # Errors
    /// Returns the BSP transfer error.
    #[cfg(feature = "async-display")]
    pub async fn paint_async(
        &mut self,
        lcd: &mut Display,
        delay: &mut impl fm1::embedded_hal_async::delay::DelayNs,
    ) -> Result<(), Error> {
        let Some(update) = self.pending() else {
            return Ok(());
        };
        let mut lcd = lcd.as_async(delay)?;
        for cell in update.cells() {
            let pixels = render(cell);
            let bytes = pixels.as_flattened().as_flattened();
            lcd.write_rect_buffered(cell.x, cell.y, CELL_W, CELL_H, bytes)
                .await?;
        }
        lcd.flush().await?;
        update.commit();
        Ok(())
    }

    #[allow(
        clippy::cast_possible_truncation,
        clippy::arithmetic_side_effects,
        reason = "The 20 by 15 grid fits the 240-pixel panel on both axes."
    )]
    fn cell(&self, col: usize, row: usize) -> TextCell {
        TextCell {
            x: col as u16 * CELL_W,
            y: row as u16 * CELL_H,
            ch: self.rows[row].chars[col],
            ink: self.rows[row].ink[col],
            background: self.background,
        }
    }
}

#[cfg(feature = "embedded-graphics")]
impl embedded_graphics::geometry::OriginDimensions for TextGrid {
    fn size(&self) -> embedded_graphics::geometry::Size {
        embedded_graphics::geometry::Size::new(SIZE.into(), SIZE.into())
    }
}

/// Draw the full grid, including its background. Drawing leaves pending LCD
/// updates intact. Use a translated target to position the grid.
#[cfg(feature = "embedded-graphics")]
impl embedded_graphics::Drawable for TextGrid {
    type Color = Rgb565;
    type Output = ();

    fn draw<D: embedded_graphics::draw_target::DrawTarget<Color = Rgb565>>(
        &self,
        target: &mut D,
    ) -> Result<(), D::Error> {
        use embedded_graphics::{
            geometry::{Point, Size},
            image::{Image, ImageRawBE},
            primitives::Rectangle,
        };

        let bounds = target.bounding_box();
        let cell_size = Size::new(CELL_W.into(), CELL_H.into());
        for row in 0..ROWS {
            for col in 0..COLS {
                let cell = self.cell(col, row);
                let origin = Point::new(cell.x.into(), cell.y.into());
                if Rectangle::new(origin, cell_size)
                    .intersection(&bounds)
                    .is_zero_sized()
                {
                    continue;
                }
                let pixels = render(cell);
                let image = ImageRawBE::new(pixels.as_flattened().as_flattened(), CELL_W.into());
                Image::new(&image, origin).draw(target)?;
            }
        }
        Ok(())
    }
}

fn render(cell: TextCell) -> CellPixels {
    let mut pixels = [[cell.background.to_be_bytes(); CELL_W as usize]; CELL_H as usize];
    let ink = cell.ink.to_be_bytes();
    for ([first, second], bits) in pixels.as_chunks_mut::<2>().0.iter_mut().zip(glyph(cell.ch)) {
        for (col, pixels) in first.as_chunks_mut::<2>().0.iter_mut().take(5).enumerate() {
            if bits & (16 >> col) != 0 {
                pixels.fill(ink);
            }
        }
        *second = *first;
    }
    pixels
}

fn glyph(ch: u8) -> [u8; 7] {
    match ch {
        b'A' => [14, 17, 17, 31, 17, 17, 17],
        b'B' => [30, 17, 17, 30, 17, 17, 30],
        b'C' => [14, 17, 16, 16, 16, 17, 14],
        b'D' => [28, 18, 17, 17, 17, 18, 28],
        b'E' => [31, 16, 16, 30, 16, 16, 31],
        b'F' => [31, 16, 16, 30, 16, 16, 16],
        b'G' => [14, 17, 16, 23, 17, 17, 15],
        b'H' => [17, 17, 17, 31, 17, 17, 17],
        b'I' => [14, 4, 4, 4, 4, 4, 14],
        b'J' => [7, 2, 2, 2, 2, 18, 12],
        b'K' => [17, 18, 20, 24, 20, 18, 17],
        b'L' => [16, 16, 16, 16, 16, 16, 31],
        b'M' => [17, 27, 21, 21, 17, 17, 17],
        b'N' => [17, 25, 25, 21, 19, 19, 17],
        b'O' => [14, 17, 17, 17, 17, 17, 14],
        b'P' => [30, 17, 17, 30, 16, 16, 16],
        b'Q' => [14, 17, 17, 17, 21, 18, 13],
        b'R' => [30, 17, 17, 30, 20, 18, 17],
        b'S' => [15, 16, 16, 14, 1, 1, 30],
        b'T' => [31, 4, 4, 4, 4, 4, 4],
        b'U' => [17, 17, 17, 17, 17, 17, 14],
        b'V' => [17, 17, 17, 17, 17, 10, 4],
        b'W' => [17, 17, 17, 21, 21, 21, 10],
        b'X' => [17, 17, 10, 4, 10, 17, 17],
        b'Y' => [17, 17, 10, 4, 4, 4, 4],
        b'Z' => [31, 1, 2, 4, 8, 16, 31],
        b'0' => [14, 17, 19, 21, 25, 17, 14],
        b'1' => [4, 12, 4, 4, 4, 4, 14],
        b'2' => [14, 17, 1, 2, 4, 8, 31],
        b'3' => [30, 1, 1, 14, 1, 1, 30],
        b'4' => [2, 6, 10, 18, 31, 2, 2],
        b'5' => [31, 16, 16, 30, 1, 1, 30],
        b'6' => [6, 8, 16, 30, 17, 17, 14],
        b'7' => [31, 1, 2, 4, 8, 8, 8],
        b'8' => [14, 17, 17, 14, 17, 17, 14],
        b'9' => [14, 17, 17, 15, 1, 2, 12],
        b'-' => [0, 0, 0, 14, 0, 0, 0],
        b'+' => [0, 4, 4, 31, 4, 4, 0],
        b'#' => [10, 10, 31, 10, 31, 10, 10],
        b'/' => [1, 1, 2, 4, 8, 16, 16],
        b'*' => [0, 21, 14, 31, 14, 21, 0],
        _ => [0; 7],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_store_three_bytes_per_character() {
        assert_eq!(size_of::<Row>(), 3 * COLS);
    }

    #[test]
    fn text_clips_and_only_marks_changed_cells() {
        let mut grid = TextGrid::new();
        assert!(grid.pending().is_none());
        grid.text(usize::MAX, 0, "A", palette::CYAN);
        grid.text(0, usize::MAX, "B", palette::CYAN);
        grid.text(19, 14, "a+", palette::CYAN);
        let update = grid.pending().expect("one changed cell");
        assert!(update.cells().eq([TextCell {
            x: 228,
            y: 224,
            ch: b'A',
            ink: palette::CYAN,
            background: Rgb565::BLACK,
        }]));
        update.commit();
        grid.text(19, 14, "A", palette::CYAN);
        assert!(grid.pending().is_none());
        grid.text(19, 14, "A", palette::RED);
        assert_eq!(grid.dirty[14], 1 << 19);
        grid.invalidate();
        assert_eq!(grid.dirty, [(1 << COLS) - 1; ROWS]);
    }

    #[test]
    fn invalidation_clips_and_merges_overlapping_rectangles_with_edits() {
        let mut grid = TextGrid::with_background(palette::AMBER);
        grid.invalidate_rect(0..0, 0..ROWS);
        grid.invalidate_rect(COLS..usize::MAX, 0..ROWS);
        grid.invalidate_rect(0..COLS, ROWS..usize::MAX);
        assert!(grid.pending().is_none());

        grid.text(0, 13, "?", palette::GREEN);
        grid.invalidate_rect(18..usize::MAX, 13..usize::MAX);
        grid.invalidate_rect(17..19, 14..15);
        let update = grid.pending().expect("overlay removed");
        assert!(update.cells().all(|cell| cell.background == palette::AMBER));
        assert!(update.cells().map(|c| (c.x, c.y, c.ch)).eq([
            (0, 208, b'?'),
            (216, 208, b' '),
            (228, 208, b' '),
            (204, 224, b' '),
            (216, 224, b' '),
            (228, 224, b' '),
        ]));
    }

    #[test]
    fn partial_traversal_leaves_all_dirty_cells_for_retry() {
        let mut grid = TextGrid::new();
        grid.text(19, 14, "C", palette::RED);
        grid.text(7, 2, "B", palette::WHITE);
        grid.text(1, 2, "A", palette::CYAN);

        {
            let update = grid.pending().expect("pending text");
            let first = update.cells().next().expect("first cell");
            assert_eq!((first.x, first.y, first.ch), (12, 32, b'A'));
        }
        let retry = grid.pending().expect("retry");
        assert!(retry.cells().map(|c| (c.x, c.y, c.ch)).eq([
            (12, 32, b'A'),
            (84, 32, b'B'),
            (228, 224, b'C'),
        ]));
        retry.commit();
        assert!(grid.pending().is_none());
    }

    #[test]
    fn cancelling_during_flush_keeps_the_whole_update_pending() {
        use core::{
            future,
            pin::pin,
            task::{Context, Waker},
        };

        let mut grid = TextGrid::new();
        grid.text(0, 0, "abc", palette::GREEN);
        {
            let mut paint = pin!(async {
                let update = grid.pending().expect("pending text");
                assert_eq!(update.cells().count(), 3);
                future::pending::<()>().await;
                update.commit();
            });
            assert!(
                paint
                    .as_mut()
                    .poll(&mut Context::from_waker(Waker::noop()))
                    .is_pending()
            );
        }
        let retry = grid.pending().expect("cancelled before commit");
        assert!(retry.cells().map(|c| c.ch).eq(*b"ABC"));
    }

    #[test]
    fn numeric_fields_pad_clip_and_handle_overflow() {
        let mut grid = TextGrid::new();
        grid.signed_number(0, 0, 3, 0, palette::WHITE);
        grid.signed_number(3, 0, 1, -2, palette::WHITE);
        grid.number(4, 0, 2, 100, palette::WHITE);
        grid.signed_number(6, 0, 11, i32::MIN, palette::WHITE);
        grid.number(17, 0, 2, 9, palette::WHITE);
        grid.number(19, 0, 0, 42, palette::WHITE);
        assert_eq!(grid.rows[0].chars, *b" +0***-2147483648 9 ");
        grid.number(0, 0, usize::MAX, u32::MAX, palette::CYAN);
        assert_eq!(grid.rows[0].chars, *b"          4294967295");
    }

    #[cfg(feature = "bsp-display")]
    #[test]
    fn drawable_renders_clean_cells_and_preserves_pending_lcd_updates() {
        use crate::Framebuffer;
        use embedded_graphics::prelude::*;

        let mut grid = TextGrid::with_background(palette::RED);
        grid.text(1, 0, "A", palette::CYAN);
        let mut strip = Framebuffer::<14, 1>::new();
        grid.draw(&mut strip.translated(Point::new(-2, 0)))
            .expect("infallible");
        assert_eq!(strip.pixel(0, 0), Some(palette::RED));
        assert_eq!(strip.pixel(13, 0), Some(palette::CYAN));
        assert_eq!(grid.dirty[0], 1 << 1);
    }

    #[test]
    fn bitmap_keeps_doubled_pixels_and_blank_margins() {
        let mut grid = TextGrid::with_background(palette::RED);
        grid.text(0, 0, "A", palette::CYAN);
        let pixels = render(grid.cell(0, 0));
        let off = [0xf9, 0xc7];
        let on = [0x5e, 0x9f];
        assert_eq!(
            pixels[0],
            [off, off, on, on, on, on, on, on, off, off, off, off]
        );
        for [top, bottom] in pixels.as_chunks::<2>().0 {
            assert_eq!(top, bottom);
        }
        assert_eq!(pixels[15], [off; CELL_W as usize]);
    }
}
