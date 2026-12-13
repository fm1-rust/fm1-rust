//! Independent groups of 32 signed PCM16 samples. Each group uses the
//! smallest signed bit width that represents every sample in it.

const GROUP: u8 = 32;
const PREDICTOR_FRAMES: u8 = 128;

/// A validated mono clip in the PCM1 format. Copies share the encoded bytes.
#[derive(Clone, Copy, Debug)]
pub struct PackedPcm16<'a> {
    data: &'a [u8],
    frames: u32,
}

impl<'a> PackedPcm16<'a> {
    /// Verify the header, every group's width and length, and the end of
    /// the clip. Returns `None` for malformed data. A zero-frame clip is valid.
    /// A generated asset can be validated in a static initializer.
    #[must_use]
    #[allow(
        clippy::arithmetic_side_effects,
        reason = "A group has at most 32 samples of at most 16 bits, and count never exceeds remaining."
    )]
    pub const fn parse(bytes: &'a [u8]) -> Option<Self> {
        let Some((header, data)) = bytes.split_first_chunk::<8>() else {
            return None;
        };
        let [b'P', b'C', b'M', b'1', a, b, c, d] = *header else {
            return None;
        };
        let frames = u32::from_le_bytes([a, b, c, d]);
        let mut remaining = frames;
        let mut tail = data;
        while remaining != 0 {
            let Some((&width, payload)) = tail.split_first() else {
                return None;
            };
            if width == 0 || width > 16 {
                return None;
            }
            let count = if remaining < GROUP as u32 {
                remaining
            } else {
                GROUP as u32
            };
            let len = (count as usize * width as usize).div_ceil(8);
            let Some((_, rest)) = payload.split_at_checked(len) else {
                return None;
            };
            tail = rest;
            remaining -= count;
        }
        if tail.is_empty() {
            Some(Self { data, frames })
        } else {
            None
        }
    }

    /// Number of mono samples.
    #[must_use]
    pub const fn frames(self) -> u32 {
        self.frames
    }

    /// Start an independent decoder at the first frame, in constant time.
    #[must_use]
    pub const fn samples(self) -> Samples<'a> {
        Samples {
            data: self.data,
            remaining: self.frames,
            bits: 0,
            available: 0,
            width: 0,
            group_left: 0,
        }
    }

    /// Decode PCM1 containing second differences with a reset every 128 frames.
    /// The caller must know the encoding. Both forms use the same PCM1 header.
    #[must_use]
    pub const fn delta_samples(self) -> DeltaSamples<'a> {
        DeltaSamples {
            inner: self.samples(),
            sample: 0,
            delta: 0,
            phase: 0,
        }
    }
}

/// PCM samples. Copying a cursor preserves its playback position.
/// [`Iterator::nth`] skips whole groups by reading their widths alone.
#[derive(Clone, Copy, Debug)]
pub struct Samples<'a> {
    data: &'a [u8],
    remaining: u32,
    bits: u32,
    available: u8,
    width: u8,
    group_left: u8,
}

impl Samples<'_> {
    /// Number of samples left in this cursor.
    #[must_use]
    pub const fn remaining(&self) -> u32 {
        self.remaining
    }

    // A successful seek must leave at least one sample for the caller.
    fn checked_skip(&mut self, n: usize) -> Option<u32> {
        let n = u32::try_from(n).unwrap_or(u32::MAX);
        if n >= self.remaining {
            self.remaining = 0;
            return None;
        }
        Some(n)
    }

    #[allow(
        clippy::arithmetic_side_effects,
        clippy::cast_possible_truncation,
        reason = "The target exists. Within a group, offsets fit in 32 frames of at most 16 bits."
    )]
    fn skip_frames(&mut self, mut n: u32) {
        debug_assert!(n < self.remaining);
        self.remaining -= n;
        if n >= u32::from(self.group_left) {
            // Only full groups can precede the target. Each ends on a byte
            // boundary. The reservoir already holds the fractional byte.
            n -= u32::from(self.group_left);
            let tail = usize::from(self.group_left) * usize::from(self.width) / 8;
            self.data = &self.data[tail..];
            self.bits = 0;
            self.available = 0;
            while n >= u32::from(GROUP) {
                let bytes = 1 + 4 * usize::from(self.data[0]);
                self.data = &self.data[bytes..];
                n -= u32::from(GROUP);
            }
            self.width = self.data[0];
            self.data = &self.data[1..];
            self.group_left = GROUP;
        }
        self.group_left -= n as u8;
        let bits = n as usize * usize::from(self.width);
        if bits <= usize::from(self.available) {
            self.bits >>= bits;
            self.available -= bits as u8;
        } else {
            let ahead = bits - usize::from(self.available);
            self.data = &self.data[ahead / 8..];
            self.bits = u32::from(self.data[0]) >> (ahead % 8);
            self.available = 8 - (ahead % 8) as u8;
            self.data = &self.data[1..];
        }
    }
}

impl Iterator for Samples<'_> {
    type Item = i16;

    #[inline]
    fn nth(&mut self, n: usize) -> Option<i16> {
        if n != 0 {
            let n = self.checked_skip(n)?;
            self.skip_frames(n);
        }
        self.next()
    }

    #[inline]
    #[allow(
        clippy::arithmetic_side_effects,
        clippy::cast_possible_truncation,
        reason = "Widths are validated in 1..=16. At most 23 reservoir bits are live; the low 16 contain the sample."
    )]
    fn next(&mut self) -> Option<i16> {
        if self.remaining == 0 {
            return None;
        }
        if self.group_left == 0 {
            let (&width, data) = self.data.split_first()?;
            self.width = width;
            self.data = data;
            self.group_left = GROUP;
        }
        while self.available < self.width {
            let (&byte, data) = self.data.split_first()?;
            self.bits |= u32::from(byte) << self.available;
            self.available += 8;
            self.data = data;
        }
        let shift = 16 - self.width;
        let sample = ((self.bits as u16) << shift).cast_signed() >> shift;
        self.bits >>= self.width;
        self.available -= self.width;
        self.remaining -= 1;
        self.group_left -= 1;
        Some(sample)
    }
}

impl core::iter::FusedIterator for Samples<'_> {}

/// Lossless second-difference decoder. A seek reconstructs at most one
/// 128-frame predictor block, regardless of the number of groups skipped.
#[derive(Clone, Copy, Debug)]
pub struct DeltaSamples<'a> {
    inner: Samples<'a>,
    sample: i16,
    delta: i16,
    phase: u8,
}

impl DeltaSamples<'_> {
    /// Number of samples left in this cursor.
    #[must_use]
    pub const fn remaining(&self) -> u32 {
        self.inner.remaining()
    }
}

impl Iterator for DeltaSamples<'_> {
    type Item = i16;

    #[inline]
    fn next(&mut self) -> Option<i16> {
        let residual = self.inner.next()?;
        if self.phase == 0 {
            self.delta = 0;
            self.sample = 0;
        }
        self.delta = self.delta.wrapping_add(residual);
        self.sample = self.sample.wrapping_add(self.delta);
        self.phase = self.phase.wrapping_add(1) % PREDICTOR_FRAMES;
        Some(self.sample)
    }

    fn nth(&mut self, n: usize) -> Option<i16> {
        let mut steps = self.inner.checked_skip(n)?;
        const BLOCK: u32 = PREDICTOR_FRAMES as u32;
        // Phase never exceeds the number of frames already consumed.
        let target = steps.checked_add(u32::from(self.phase))?;
        if target >= BLOCK {
            let offset = target % BLOCK;
            self.inner.skip_frames(steps.checked_sub(offset)?);
            self.phase = 0;
            steps = offset;
        }
        for _ in 0..steps {
            self.next()?;
        }
        self.next()
    }
}

impl core::iter::FusedIterator for DeltaSamples<'_> {}

/// Encode mono PCM16 on the host. Returns `None` if the count exceeds `u32::MAX`.
/// The encoded bytes include the format identifier and frame count.
#[cfg(all(feature = "encode", not(target_os = "none")))]
#[must_use]
pub fn encode(samples: &[i16]) -> Option<alloc::vec::Vec<u8>> {
    pack(samples, false)
}

/// Encode wrapping second differences, resetting both predictors every 128 frames.
/// Decode with [`PackedPcm16::delta_samples`]. The PCM1 header carries no mode bit.
/// Returns `None` when the sample count exceeds `u32::MAX`.
#[cfg(all(feature = "encode", not(target_os = "none")))]
#[must_use]
pub fn encode_delta(samples: &[i16]) -> Option<alloc::vec::Vec<u8>> {
    pack(samples, true)
}

#[cfg(all(feature = "encode", not(target_os = "none")))]
#[allow(
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    reason = "Widths are 1..=16, the reservoir uses at most 23 bits, and each byte write emits its low eight."
)]
fn pack(samples: &[i16], predictive: bool) -> Option<alloc::vec::Vec<u8>> {
    let frames = u32::try_from(samples.len()).ok()?;
    let mut out = alloc::vec::Vec::from(*b"PCM1");
    out.extend_from_slice(&frames.to_le_bytes());
    for block in samples.chunks(usize::from(PREDICTOR_FRAMES)) {
        let mut residuals = [0_i16; PREDICTOR_FRAMES as usize];
        let mut source = block;
        if predictive {
            let (mut previous, mut slope) = (0_i16, 0_i16);
            for (&sample, residual) in block.iter().zip(&mut residuals) {
                let delta = sample.wrapping_sub(previous);
                *residual = delta.wrapping_sub(slope);
                previous = sample;
                slope = delta;
            }
            source = &residuals[..block.len()];
        }
        for group in source.chunks(usize::from(GROUP)) {
            let width = group
                .iter()
                .map(|&s| 17 - s.leading_ones().max(s.leading_zeros()))
                .max()? as u8;
            out.push(width);
            let mask = (1_u32 << width) - 1;
            let mut bits = 0_u32;
            let mut count = 0_u8;
            for sample in group {
                bits |= (u32::from(sample.cast_unsigned()) & mask) << count;
                count += width;
                while count >= 8 {
                    out.push(bits as u8);
                    bits >>= 8;
                    count -= 8;
                }
            }
            if count > 0 {
                out.push(bits as u8);
            }
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signed_bits_and_short_final_group() {
        // -1, -2, 0, 1 in two-bit two's complement, least-significant bits first.
        let bytes = b"PCM1\x04\0\0\0\x02\x4b";
        let clip = PackedPcm16::parse(bytes).expect("valid clip");
        assert_eq!(clip.frames(), 4);
        assert!(clip.samples().eq([-1, -2, 0, 1]));
        let mut raw = clip.samples();
        assert_eq!(raw.nth(2), Some(0));
        assert_eq!(raw.next(), Some(1));
        assert!(clip.delta_samples().eq([-1, -4, -7, -9]));
        let mut delta = clip.delta_samples();
        assert_eq!(delta.nth(2), Some(-7));
        assert_eq!(delta.next(), Some(-9));
        let mut a = clip.samples();
        assert_eq!(a.next(), Some(-1));
        assert!(a.eq([-2, 0, 1]));
        assert!(clip.samples().eq([-1, -2, 0, 1]));
    }

    #[cfg(all(feature = "encode", not(target_os = "none")))]
    #[test]
    fn predictive_reset_and_wrapping_are_wire_compatible() {
        let mut ramp = [1; 130];
        ramp[1] = i16::MIN;
        ramp[2] = i16::MAX;
        let bytes = encode_delta(&ramp).expect("short clip");
        let clip = PackedPcm16::parse(&bytes).expect("valid");
        // Independent residuals, including overflow in both directions.
        assert!(clip.samples().take(5).eq([1, 32766, -32768, -32765, 32766]));
        assert!(clip.samples().skip(128).eq([1, -1]));
        assert!(clip.delta_samples().eq(ramp));
    }

    #[cfg(all(feature = "encode", not(target_os = "none")))]
    #[test]
    fn seek_across_every_width_from_partial_groups_and_predictor_blocks() {
        let mut pcm = alloc::vec::Vec::new();
        for width in 1..=16 {
            let min = i16::MIN >> (16 - width);
            pcm.extend([min, !min, 0, -1, 1 & !min].into_iter().cycle().take(32));
        }
        pcm.extend([32767, -32768, -42, 1, -1]);
        let raw = encode(&pcm).expect("short clip");
        let delta = encode_delta(&pcm).expect("short clip");
        let mut a = PackedPcm16::parse(&raw).expect("valid").samples();
        let mut b = PackedPcm16::parse(&delta).expect("valid").delta_samples();
        for pos in 0..=pcm.len() {
            let rest = &pcm[pos..];
            for skip in (0..=rest.len()).chain([usize::MAX]) {
                let (mut x, mut y) = (a, b);
                let expected = rest.get(skip).copied();
                assert_eq!(x.nth(skip), expected);
                assert_eq!(y.nth(skip), expected);
                let remaining = rest.len().saturating_sub(skip.saturating_add(1));
                assert_eq!(x.remaining() as usize, remaining);
                assert_eq!(y.remaining() as usize, remaining);
                let following = rest.get(skip.saturating_add(1)).copied();
                assert_eq!(x.next(), following);
                assert_eq!(y.next(), following);
            }
            assert_eq!(a.next(), rest.first().copied());
            assert_eq!(b.next(), rest.first().copied());
        }
    }

    #[test]
    fn malformed_streams_are_rejected() {
        let clip = b"PCM1\x01\0\0\0\x10\xff\x7f";
        for end in 0..clip.len() {
            assert!(PackedPcm16::parse(&clip[..end]).is_none());
        }
        for header in [
            b"PCM0\0\0\0\0".as_slice(),
            b"PCM1\0\0\0\0!",
            b"PCM1\x01\0\0\0\x00",
            b"PCM1\x01\0\0\0\x11",
            b"PCM1\xff\xff\xff\xff",
        ] {
            assert!(PackedPcm16::parse(header).is_none());
        }
        assert!(
            PackedPcm16::parse(b"PCM1\0\0\0\0")
                .expect("empty clip")
                .samples()
                .next()
                .is_none()
        );
    }

    #[cfg(all(feature = "encode", not(target_os = "none")))]
    #[test]
    fn every_width_and_group_boundary_round_trips() {
        let mut pcm = alloc::vec::Vec::new();
        for width in 1..=16 {
            let min = i16::MIN >> (16 - width);
            let max = !min;
            for pattern in [min, max, 0, -1].into_iter().cycle().take(32) {
                pcm.push(pattern);
            }
        }
        for len in [0, 1, 31, 32, 33, 511, 512] {
            let input = &pcm[..len];
            let bytes = encode(input).expect("short clip");
            assert!(
                PackedPcm16::parse(&bytes)
                    .expect("valid")
                    .samples()
                    .eq(input.iter().copied())
            );
        }
    }
}
