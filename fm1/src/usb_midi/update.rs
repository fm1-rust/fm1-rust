//! Firmware Hub identity discovery and M-UPGRADE loader handoff on USB cable zero.

use super::{EventPacket, MidiDevice, PacketBuffer};
use crate::storage::StoragePort;
use core::convert::Infallible;

const ID: &str = env!("FM1_PRODUCT_ID");
const QUERY: &[u8] = &[0, 0x32, 0x45, 0, 0, 0, 0x40, 0x7f];
const FULL: &[u8] = &[0, 0x32, 0x45, 8, 0, 0, 0x40, 0, 0x7e, 1];
const START: &[u8] = &[0x22, 0x24, 0x35, 0x7f];

#[derive(Debug)]
struct Frame<const N: usize> {
    bytes: [u8; N],
    len: usize,
    active: bool,
}

impl<const N: usize> Frame<N> {
    const fn new() -> Self {
        Self {
            bytes: [0; N],
            len: 0,
            active: false,
        }
    }

    // Consume whole cable-zero USB-MIDI packets. Ignore separately packetized
    // real-time events; a replacement F0 starts over after truncation or overflow.
    fn push(&mut self, packet: EventPacket) -> Option<&[u8]> {
        let [cin, a, b, c] = packet;
        let data = [a, b, c];
        let n = match cin {
            4 | 7 => 3,
            5 => 1,
            6 => 2,
            // Other cables and interleaved real-time bytes do not interrupt a frame.
            0x10..=0xff => return None,
            0xf if a >= 0xf8 => return None,
            _ => {
                self.active = false;
                return None;
            }
        };
        if a == 0xf0 {
            self.len = 0;
            self.active = true;
        }
        if !self.active {
            return None;
        }
        let mut payload = &data[usize::from(a == 0xf0)..n];
        let end = cin != 4;
        if end {
            self.active = false;
            payload = payload.strip_suffix(&[0xf7])?;
        }
        if payload.iter().any(|b| *b > 0x7f) || payload.len() > N.saturating_sub(self.len) {
            self.active = false;
            return None;
        }
        self.bytes[self.len..][..payload.len()].copy_from_slice(payload);
        self.len = self.len.saturating_add(payload.len());
        end.then_some(&self.bytes[..self.len])
    }
}

#[expect(
    clippy::arithmetic_side_effects,
    reason = "At most 16 three-byte USB events."
)]
fn packets<'a>(wire: &[u8], out: &'a mut PacketBuffer) -> &'a [EventPacket] {
    for (index, (chunk, p)) in wire.chunks(3).zip(out.iter_mut()).enumerate() {
        let last = index + 1 == wire.len().div_ceil(3);
        *p = [if last { [0, 5, 6, 7][chunk.len()] } else { 4 }, 0, 0, 0];
        p[1..][..chunk.len()].copy_from_slice(chunk);
    }
    &out[..wire.len().div_ceil(3)]
}

#[expect(
    clippy::arithmetic_side_effects,
    reason = "A 34-byte message occupies exactly 39 seven-bit groups."
)]
fn identity(out: &mut PacketBuffer) -> &[EventPacket] {
    let mut message = [0u8; 34];
    message[..6].copy_from_slice(&[0, 0x59, 0x11, 27, 0, 0]);
    message[6..][..ID.len()].copy_from_slice(ID.as_bytes());
    message[33] = !ID.bytes().fold(0u8, u8::wrapping_add);
    // 34 bytes, split little-endian into 39 seven-bit groups.
    let mut wire = [0; 41];
    wire[0] = 0xf0;
    wire[40] = 0xf7;
    for (i, b) in message.into_iter().enumerate() {
        let bit = i * 8;
        let value = u16::from(b) << (bit % 7);
        wire[1 + bit / 7] |= value.to_le_bytes()[0] & 127;
        wire[2 + bit / 7] |= (value >> 7).to_le_bytes()[0];
    }
    packets(&wire, out)
}

/// Feed every received batch to this service alongside the instrument's MIDI parser.
#[derive(Debug)]
pub struct FirmwareUpdate {
    command: Frame<10>,
    session: Option<u32>,
    reply: bool,
    start: bool,
}

impl Default for FirmwareUpdate {
    fn default() -> Self {
        Self::new()
    }
}

impl FirmwareUpdate {
    /// Start with no pending requests.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            command: Frame::new(),
            session: None,
            reply: false,
            start: false,
        }
    }

    /// Call after polling USB, including when the received batch is empty, to
    /// retry a busy identity reply. Returns true while this session requests an install.
    pub fn service(&mut self, usb: &mut MidiDevice, received: &[EventPacket]) -> bool {
        let session = usb.session();
        if session != self.session {
            *self = Self::new();
            self.session = session;
        }
        if session.is_none() {
            return false;
        }
        for &p in received {
            match self.command.push(p) {
                Some(QUERY | FULL) => self.reply = true,
                Some(START) => self.start = true,
                _ => (),
            }
        }
        if self.reply {
            let mut buffer = PacketBuffer::default();
            let response = identity(&mut buffer);
            self.reply = usb.send(response) != response.len();
        }
        self.start
    }

    /// Stage the host package's update loader and reboot. A failure returns
    /// the Felucca stage-one error code. -15 means the NOR probe failed and
    /// -16 means the original USB session is gone or never requested an update.
    /// The idle callback can feed the application's watchdog.
    ///
    /// # Safety
    /// Authorize the attached host to install executable firmware. Stop audio
    /// and other XIP-dependent DMA before calling. Uphold the system-wide
    /// exclusion and SRAM initialization contract of [`StoragePort::open`],
    /// reserve physical 0xe0000..0xe5000 for staging and allow the BSP to use
    /// the loader mailbox at reset. A live CPU1 must poll the storage checkpoint.
    /// Idle code must preserve these conditions and may not reenter USB or NOR.
    ///
    /// # Errors
    /// Returns on disconnect, an invalid package, a flash error or a timeout.
    pub unsafe fn install(
        &mut self,
        usb: &mut MidiDevice,
        _flash: &mut StoragePort,
        mut idle: impl FnMut(),
    ) -> Result<Infallible, i32> {
        if !core::mem::take(&mut self.start)
            || self.session.is_none()
            || usb.session() != self.session
        {
            return Err(-16);
        }
        #[cfg(fm1)]
        {
            let mut link = native::Link::new(usb, &mut idle);
            // SAFETY: the exclusive flash and USB borrows serialize the native
            // session. Its callbacks borrow link only until this call returns.
            Err(unsafe { native::fm1_update_session((&raw mut link).cast()) })
        }
        #[cfg(not(fm1))]
        {
            let _ = &mut idle;
            Err(-15)
        }
    }
}

#[cfg(fm1)]
mod native;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn upgrade_requires_one_complete_cable_zero_frame() {
        let mut cmd = Frame::<10>::new();
        assert_eq!(cmd.push([4, 0xf0, 0x22, 0x24]), None);
        assert_eq!(cmd.push([0xf, 0xf8, 0, 0]), None);
        assert_eq!(cmd.push([0x17, 0x35, 0x7f, 0xf7]), None);
        assert_eq!(cmd.push([7, 0x35, 0x7f, 0xf7]), Some(START));
        for interrupt in [[9, 0x90, 60, 100], [6, 0x35, 0x36, 0], [4, 1, 0x80, 2]] {
            cmd.push([4, 0xf0, 0x22, 0x24]);
            cmd.push(interrupt);
            assert_eq!(cmd.push([7, 0x35, 0x7f, 0xf7]), None);
        }
        cmd.push([4, 0xf0, 1, 2]);
        for _ in 0..4 {
            cmd.push([4, 1, 2, 3]);
        }
        assert_eq!(cmd.push([5, 0xf7, 0, 0]), None);
    }

    #[test]
    fn identity_reply_is_a_zero_padded_full_id_with_checksum() {
        let mut reply = PacketBuffer::default();
        let mut rx = Frame::<39>::new();
        let mut encoded = None;
        for &p in identity(&mut reply) {
            if let Some(data) = rx.push(p) {
                encoded = <[u8; 39]>::try_from(data).ok();
            }
        }
        let groups = encoded.expect("complete USB-MIDI SysEx");
        let mut decoded = [0u8; 34];
        let (mut bits, mut count, mut dst) = (0u16, 0, decoded.iter_mut());
        for group in groups {
            bits |= u16::from(group) << count;
            count += 7;
            if count >= 8 {
                *dst.next().expect("one more decoded byte") = bits.to_le_bytes()[0];
                bits >>= 8;
                count -= 8;
            }
        }
        assert_eq!(&decoded[..6], &[0, 0x59, 0x11, 27, 0, 0]);
        assert!(decoded[6..33].starts_with(ID.as_bytes()));
        assert!(decoded[6..33][ID.len()..].iter().all(|&b| b == 0));
        assert_eq!(
            decoded[6..].iter().copied().fold(0u8, u8::wrapping_add),
            255
        );
    }
}
