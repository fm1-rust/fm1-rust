//! Silicon and m-bootloader identification. These observations are independent.
//! A matching silicon ID or loader tag alone cannot qualify DMA or DSP behavior.

/// Exact eight-byte board tag used by m-bootloader on the FM-1.
pub const FM1_BOARD: [u8; 8] = *b"fm1\0\0\0\0\0";

/// Currently executing hardware core (0 or 1), or `None` on a host.
#[must_use]
pub fn core_id() -> Option<u32> {
    #[cfg(fm1)]
    {
        unsafe extern "C" {
            // The shim reads only the current core number.
            safe fn fm1_core_id() -> u32;
        }
        Some(fm1_core_id())
    }
    #[cfg(not(fm1))]
    None
}

/// Full WL82 CHIP_ID register, or `None` on a host.
#[must_use]
pub fn chip_id() -> Option<u32> {
    #[cfg(fm1)]
    return Some(crate::registers::read(0x0001_0200));
    #[cfg(not(fm1))]
    None
}

/// The 48-byte AC79BLID record from m-bootloader, excluding its magic.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BootloaderId {
    /// Eight-byte NUL-padded board tag. Compare with [`FM1_BOARD`].
    pub board: [u8; 8],
    description: [u8; 32],
}

impl BootloaderId {
    /// Check the signature and lowercase, NUL-padded alphanumeric board tag.
    /// A missing build description does not invalidate the board tag.
    #[must_use]
    pub fn parse(bytes: &[u8; 48]) -> Option<Self> {
        let body = bytes.strip_prefix(b"AC79BLID")?;
        let (board, description) = body.split_first_chunk::<8>()?;
        let end = board.iter().position(|&b| b == 0).unwrap_or(board.len());
        if end == 0
            || !board[..end]
                .iter()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
            || board[end..].iter().any(|&b| b != 0)
        {
            return None;
        }
        Some(Self {
            board: *board,
            description: description.try_into().ok()?,
        })
    }

    /// The loader's printable ASCII version or build description, when present
    /// and NUL-terminated within the 32-byte field.
    #[must_use]
    pub fn version(&self) -> Option<&str> {
        let end = self.description.iter().position(|&b| b == 0)?;
        let text = &self.description[..end];
        if text.is_empty() || !text.iter().all(|b| matches!(b, b' '..=b'~')) {
            return None;
        }
        core::str::from_utf8(text).ok()
    }
}

/// Read the m-bootloader identity saved at startup, before the application
/// reuses the loader's RAM. Returns `None` on a host or for an invalid record.
/// A direct boot can leave a stale record in RAM.
#[must_use]
pub fn bootloader() -> Option<BootloaderId> {
    #[cfg(fm1)]
    {
        unsafe extern "C" {
            static fm1_loader_id: [u8; 48];
        }
        // SAFETY: crt0.S initializes all 48 bytes before entering Rust. The
        // linker reserves this copy outside application buffers and stacks.
        // Neither core writes it again, and every byte pattern is valid.
        BootloaderId::parse(unsafe { &fm1_loader_id })
    }
    #[cfg(not(fm1))]
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reject_bad_signature_or_padding_and_bound_the_description() {
        let mut bytes = [0; 48];
        bytes[..8].copy_from_slice(b"AC79BLID");
        bytes[8..16].copy_from_slice(&FM1_BOARD);
        bytes[16..19].copy_from_slice(b"2.4");
        let id = BootloaderId::parse(&bytes).expect("loader");
        assert_eq!(id.board, FM1_BOARD);
        assert_eq!(id.version(), Some("2.4"));
        for index in [0, 7, 15] {
            let mut bad = bytes;
            bad[index] ^= 1;
            assert!(BootloaderId::parse(&bad).is_none());
        }
        for fill in [0, b'x', 0xff] {
            bytes[16..].fill(fill);
            assert_eq!(BootloaderId::parse(&bytes).expect("board").version(), None);
        }
        assert_eq!(chip_id(), None);
        assert_eq!(bootloader(), None);
    }
}
