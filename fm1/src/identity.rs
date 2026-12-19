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
    /// Check the signature and the board tag of one to eight lowercase
    /// ASCII letters or digits. Unused bytes in the tag must be NUL.
    /// A missing build description does not invalidate the board tag.
    #[must_use]
    pub fn parse(bytes: &[u8; 48]) -> Option<Self> {
        let body = bytes.strip_prefix(b"AC79BLID")?;
        let (board, description) = body.split_first_chunk::<8>()?;
        if board[0] == 0 {
            return None;
        }
        let mut padding = false;
        for &byte in board {
            match byte {
                0 => padding = true,
                b'a'..=b'z' | b'0'..=b'9' if !padding => (),
                _ => return None,
            }
        }
        Some(Self {
            board: *board,
            description: description.try_into().ok()?,
        })
    }

    /// The loader's printable ASCII version or build description, when present
    /// and NUL-terminated within the 32-byte field. Ignore bytes after the NUL.
    #[must_use]
    pub fn version(&self) -> Option<&str> {
        core::str::from_utf8(self.version_bytes()?).ok()
    }

    fn version_bytes(&self) -> Option<&[u8]> {
        for (end, &byte) in self.description.iter().enumerate() {
            match byte {
                0 if end != 0 => return self.description.get(..end),
                b' '..=b'~' => (),
                _ => return None,
            }
        }
        None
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
    fn board_can_fill_the_field_or_use_a_single_byte() {
        let mut bytes = [0xff; 48];
        bytes[..8].copy_from_slice(b"AC79BLID");
        for tag in [*b"a0z9g7b3", *b"0\0\0\0\0\0\0\0"] {
            bytes[8..16].copy_from_slice(&tag);
            assert_eq!(BootloaderId::parse(&bytes).expect("valid tag").board, tag);
        }
        for tag in [
            [0; 8],
            *b"fm\0x\0\0\0\0",
            *b"FM1\0\0\0\0\0",
            *b"fm-1\0\0\0\0",
        ] {
            bytes[8..16].copy_from_slice(&tag);
            assert!(BootloaderId::parse(&bytes).is_none());
        }
    }

    #[test]
    fn version_requires_a_terminator_but_ignores_trailing_bytes() {
        let mut id = BootloaderId {
            board: FM1_BOARD,
            description: [b'~'; 32],
        };
        assert_eq!(id.version(), None);
        id.description[31] = 0;
        assert_eq!(id.version().map(str::len), Some(31));
        id.description[..4].copy_from_slice(b" ~\0\xff");
        assert_eq!(id.version(), Some(" ~"));
        for byte in [0, 0x1f, 0x7f, 0x80, 0xff] {
            id.description[0] = byte;
            assert_eq!(id.version(), None);
        }
    }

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

#[cfg(kani)]
mod proofs {
    use super::*;

    #[kani::proof]
    #[kani::unwind(10)]
    fn loader_record_accepts_exactly_well_formed_tags() {
        let bytes = kani::any::<[u8; 48]>();
        let parsed = BootloaderId::parse(&bytes);

        // A valid tag has a nonempty alphanumeric prefix, then only zeroes.
        let tag = &bytes[8..16];
        let end = tag.iter().position(|&b| b == 0).unwrap_or(tag.len());
        let valid = &bytes[..8] == b"AC79BLID"
            && end != 0
            && tag[..end]
                .iter()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
            && tag[end..].iter().all(|&b| b == 0);
        assert_eq!(parsed.is_some(), valid);
        if let Some(id) = parsed {
            assert_eq!(id.board, tag);
            // Check every description byte with one arbitrary position
            // so the bound only needs to cover the eight-byte tag.
            let index = usize::from(kani::any::<u8>() & 31);
            assert_eq!(id.description[index], bytes[16 + index]);
        }
    }

    #[kani::proof]
    #[kani::unwind(34)]
    fn loader_version_bytes_match_the_printable_prefix() {
        let id = BootloaderId {
            board: FM1_BOARD,
            description: kani::any(),
        };
        let version = id.version_bytes();

        // Find the first NUL independently of the character checks.
        let end = id.description.iter().position(|&b| b == 0);
        let valid = end.is_some_and(|n| {
            n != 0
                && id.description[..n]
                    .iter()
                    .all(|&b| b.is_ascii_graphic() || b == b' ')
        });
        assert_eq!(version.is_some(), valid);
        if let Some(text) = version {
            assert_eq!(Some(text.len()), end);
            assert_eq!(text.as_ptr(), id.description.as_ptr());
        }
    }
}
