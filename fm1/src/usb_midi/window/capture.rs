//! WND3 layout and capture rules. The host independently checks the summary
//! against the complete retained arena, including the prefix before the DMA.

pub(super) const ARENA: usize = 8192;
pub(super) const HEADER: usize = 128;
pub(super) const NONE: u32 = u32::MAX;
const _: () = assert!(HEADER + ARENA == super::PAGES as usize * 64);

pub(super) struct Trial {
    pub ep0: bool,
    pub guarded: bool,
    pub prefix: usize,
    pub fill: u8,
    pub cut: u32,
}

impl Trial {
    pub fn new(case: u8) -> Self {
        let ep0 = case & 4 != 0;
        let mode = case & 3;
        // Shift the destination along with the paint pattern to distinguish
        // stale addresses. Both starts stay 64-byte aligned inside the arena.
        let (prefix, fill) = if case & 8 == 0 {
            (64, 0xa5)
        } else {
            (128, 0x5a)
        };
        let cut = match (mode, ep0) {
            (1, _) => 128,  // entire scheduled transfer fits
            (3, true) => 5, // one byte past the aligned case
            (3, false) => 33,
            (_, true) => 4,
            (_, false) => 32,
        };
        Self {
            ep0,
            guarded: mode != 0,
            prefix,
            fill,
            cut,
        }
    }

    /// Return first change at or past the cut, byte at cut, and last change.
    /// Positions on the wire are relative to the requested DMA destination.
    pub fn freeze(
        &self,
        drained: bool,
        mut load: impl FnMut(usize) -> u8,
        mut store: impl FnMut(usize, u8),
    ) -> (u32, u32, u32) {
        let (mut first, mut at_cut, mut last) = (NONE, 0, NONE);
        for i in 0..ARENA {
            // A failed drain leaves the entire arena off limits to CPU0.
            let byte = if drained { load(i) } else { 0 };
            store(i, byte);
            let Some(offset) = i.checked_sub(self.prefix) else {
                continue;
            };
            #[allow(clippy::cast_possible_truncation, reason = "The arena is 8192 bytes.")]
            let offset = offset as u32;
            if offset == self.cut {
                at_cut = u32::from(byte);
            }
            if byte != self.fill {
                last = offset;
                if offset >= self.cut && first == NONE {
                    first = offset;
                }
            }
        }
        (first, at_cut, last)
    }
}

// WND3 uses 32-bit FNV-1a (RFC 9923, section 2). Start at the offset basis
// and XOR each byte before multiplying by the FNV prime modulo 2^32.
// Include header words 1..31 and every frozen byte, skipping the commit
// tag and the hash word itself, as in the archived captures.
pub(super) fn checksum(mut load: impl FnMut(usize) -> u8) -> u32 {
    (4..HEADER - 4)
        .chain(HEADER..HEADER + ARENA)
        .fold(2_166_136_261u32, |hash, i| {
            (hash ^ u32::from(load(i))).wrapping_mul(16_777_619)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_ignores_the_prefix_and_includes_the_final_byte() {
        let t = Trial::new(15);
        let mut src = [t.fill; ARENA];
        src[127] = 0;
        assert_eq!(t.freeze(true, |i| src[i], |_, _| {}), (NONE, 0x5a, NONE));
        src[8191] = 0;
        assert_eq!(t.freeze(true, |i| src[i], |_, _| {}), (8063, 0x5a, 8063));
    }

    #[test]
    fn all_cases_preserve_the_prefix_and_report_relative_offsets() {
        for case in 0..16 {
            let t = Trial::new(case);
            assert_eq!(t.ep0, (case / 4) % 2 == 1);
            assert_eq!(t.guarded, case % 4 != 0);
            assert_eq!(t.prefix, if case < 8 { 64 } else { 128 });
            assert_eq!(t.fill, if case < 8 { 0xa5 } else { 0x5a });
            assert_eq!(
                t.cut,
                [32, 128, 32, 33, 4, 128, 4, 5][usize::from(case % 8)]
            );
            let mut src = [t.fill; ARENA];
            src[0] = 7;
            src[t.prefix] = 8;
            src[t.prefix.wrapping_add(t.cut as usize)] = 9;
            src[t.prefix.wrapping_add(140)] = 10;
            let mut dst = [0; ARENA];
            assert_eq!(
                t.freeze(true, |i| src[i], |i, b| dst[i] = b),
                (t.cut, 9, 140)
            );
            assert_eq!(src, dst);
        }
    }

    #[test]
    fn failed_drain_never_reads_dma_storage() {
        let mut dst = [1; ARENA];
        Trial::new(1).freeze(false, |_| unreachable!(), |i, b| dst[i] = b);
        assert_eq!(dst, [0; ARENA]);
    }

    #[test]
    fn checksum_matches_the_black_fm1_capture() {
        // docs/usb-dma/black-fm1/window-runs.json, window-r4, ep1-0-quiet_off.bin.
        // The original arena is entirely 0xa5. The tag and checksum are
        // already populated on the wire and excluded from the calculation.
        #[rustfmt::skip]
        let header: [u32; 32] = [
            u32::from_le_bytes(*b"WND3"), 17672, 0, 1, 29636544, 32, 165, NONE,
            165, NONE, 0, 175, 21, 1023, 0, 0,
            25014853, 101233182, 361, 0, 0, 0, 0, 0,
            0, 0, 29636480, 0, 0, 1, 24000003, 1772748319,
        ];
        let mut record = [0xa5; HEADER + ARENA];
        record[..HEADER].copy_from_slice(header.map(u32::to_le_bytes).as_flattened());
        assert_eq!(checksum(|i| record[i]), header[31]);
        record[8319] ^= 1;
        assert_ne!(checksum(|i| record[i]), header[31]);
    }
}
