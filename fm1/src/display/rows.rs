//! Render into the half of the SPI1 strip that hardware cannot read.
//! Only the transport knows which half is still in flight. Dropping or
//! forgetting the drawing future changes none of its reservations.

use super::{CHUNK, DMA_BUFFER, Error, Region, Spi1, Transfer};

const BYTES: usize = CHUNK / 2;
pub(super) const PIXELS: usize = BYTES / 2;
const _: () = assert!(2 * BYTES == CHUNK && BYTES.is_multiple_of(4));

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Half {
    First,
    Second,
}

impl Half {
    pub(super) fn offset(self) -> usize {
        match self {
            Self::First => 0,
            Self::Second => BYTES,
        }
    }
}

impl Transfer {
    // Whole-strip users include SD reception. Even a small pending
    // transfer of that kind must exclude both halves.
    fn writable_half(self) -> Result<Half, Error> {
        match self {
            Self::Idle | Self::Pending(_, Region::Half(Half::Second)) => Ok(Half::First),
            Self::Pending(_, Region::Half(Half::First)) => Ok(Half::Second),
            Self::Pending(_, Region::Whole) | Self::Faulted => Err(Error::Timeout),
        }
    }
}

impl Spi1 {
    // Keep the mutable borrow inside a synchronous call. The caller gets
    // a bank identifier and a byte count to carry across the next await.
    pub(super) fn render_half(
        &mut self,
        y: u16,
        width: u16,
        rows: u16,
        render: &mut impl FnMut(u16, &mut [[u8; 2]]),
    ) -> Result<(Half, usize), Error> {
        self.check_panel()?;
        let half = self.transfer.writable_half()?;
        let width = usize::from(width);
        let count = width
            .checked_mul(usize::from(rows))
            .filter(|&n| n != 0 && n <= PIXELS)
            .ok_or(Error::InvalidRegion)?;

        // Derive the pointer directly. Taking a reference to the entire
        // array here would overlap the other half during transmission.
        let ptr = (&raw mut DMA_BUFFER)
            .cast::<u8>()
            .wrapping_add(half.offset())
            .cast::<[u8; 2]>();
        // SAFETY: Staging is a permanent, initialized, four-byte-aligned
        // array. Each half starts on a four-byte boundary and count pairs
        // fit wholly inside it. The sole SPI1 owner excludes other CPU
        // access. writable_half excludes any overlapping DMA, including
        // after cancellation. The ISR cannot submit a transfer. No row
        // borrow can escape the callback or survive to the next submission.
        let pixels = unsafe { core::slice::from_raw_parts_mut(ptr, count) };
        fill_rows(pixels, y, width, rows, render)?;
        Ok((half, size_of_val(pixels)))
    }

    pub(super) fn start_half(&mut self, half: Half, bytes: usize) -> Result<(), Error> {
        self.check_panel()?;
        let len = self.dma_count(bytes)?;
        if bytes > BYTES || !bytes.is_multiple_of(2) {
            return Err(Error::InvalidRegion);
        }
        self.begin(true, true);
        self.submit_tx(len, Region::Half(half));
        Ok(())
    }
}

// Both paths expose the same absolute coordinates and exact row lengths.
// A short rectangle can use the entire idle strip without splitting it.
pub(super) fn fill_rows(
    pixels: &mut [[u8; 2]],
    y: u16,
    width: usize,
    rows: u16,
    render: &mut impl FnMut(u16, &mut [[u8; 2]]),
) -> Result<(), Error> {
    let end = y.checked_add(rows).ok_or(Error::InvalidRegion)?;
    if width == 0 || width.checked_mul(usize::from(rows)) != Some(pixels.len()) {
        return Err(Error::InvalidRegion);
    }
    // The shared staging area can contain a previous card read.
    #[cfg(feature = "m-card")]
    pixels.fill([0; 2]);
    let lines = pixels.chunks_exact_mut(width);
    if lines.len() != usize::from(rows) {
        return Err(Error::InvalidRegion);
    }
    for (row, line) in (y..end).zip(lines) {
        render(row, line);
    }
    Ok(())
}
