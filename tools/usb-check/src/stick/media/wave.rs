//! On-disk format shared by the recorder and the desktop blank file generator.
#![forbid(unsafe_code)]

// At 128 stereo PCM16 frames per sector this is 524,288 frames, about
// 11.9 seconds. The on-disk rate is nominal, like the USB recording input.
pub(crate) const SECTORS: u32 = 4096;

/// RIFF/WAVE PCM with an ignorable JUNK chunk. Its eight-byte header
/// and 460-byte payload extend the usual 44-byte prefix to one sector.
/// Updating the lengths cannot overwrite the first sector of audio.
pub(super) fn header(sectors: u32) -> [u8; 512] {
    let bytes = sectors * 512;
    let mut h = [0; 512];
    h[..4].copy_from_slice(b"RIFF");
    h[4..8].copy_from_slice(&(504 + bytes).to_le_bytes());
    h[8..16].copy_from_slice(b"WAVEfmt ");
    h[16..20].copy_from_slice(&16u32.to_le_bytes());
    h[20..24].copy_from_slice(&[1, 0, 2, 0]); // PCM, stereo
    h[24..28].copy_from_slice(&44100u32.to_le_bytes());
    h[28..32].copy_from_slice(&(44100u32 * 4).to_le_bytes());
    h[32..36].copy_from_slice(&[4, 0, 16, 0]); // bytes per frame, bits per sample
    h[36..40].copy_from_slice(b"JUNK");
    h[40..44].copy_from_slice(&460u32.to_le_bytes());
    h[44..60].copy_from_slice(b"FM1 USB CHECK 01");
    h[504..508].copy_from_slice(b"data");
    h[508..].copy_from_slice(&bytes.to_le_bytes());
    h
}

// A pre-sized file contains a prefix of tones and zero-filled space.
// Give it its own JUNK signature. An older unfinished take must still
// match every sample, even if it happens to end in a silent sector.
pub(super) fn reserved_header() -> [u8; 512] {
    let mut h = header(0);
    h[44..60].copy_from_slice(b"FM1 USB CHECK 02");
    h
}

pub(super) fn length(sectors: u32) -> u64 {
    (u64::from(sectors) + 1) * 512
}
