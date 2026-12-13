//! Firmware Hub identity discovery and M-UPGRADE loader handoff on USB cable zero.

use super::{EventPacket, MidiDevice, PacketBuffer, SysEx, SysExPackets};
use crate::storage::StoragePort;
use core::convert::Infallible;

const ID: &str = env!("FM1_PRODUCT_ID");
const QUERY: &[u8] = &[0xf0, 0, 0x32, 0x45, 0, 0, 0, 0x40, 0x7f, 0xf7];
const FULL: &[u8] = &[0xf0, 0, 0x32, 0x45, 8, 0, 0, 0x40, 0, 0x7e, 1, 0xf7];
const START: &[u8] = &[0xf0, 0x22, 0x24, 0x35, 0x7f, 0xf7];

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
    let packets = SysExPackets::new(&wire).expect("seven-bit identity frame");
    let count = packets.len();
    for (slot, packet) in out.iter_mut().zip(packets) {
        *slot = packet;
    }
    &out[..count]
}

/// Feed every received batch to this service alongside the instrument's MIDI parser.
#[derive(Debug)]
pub struct FirmwareUpdate {
    command: SysEx<12>,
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
            command: SysEx::new(),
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

// Felucca's ota_frame_get accepts 640 bytes between F0 and F7.
#[cfg(any(fm1, test))]
type OtaFrame = SysEx<{ 640 + 2 }>;

#[cfg(any(fm1, test))]
fn ota_payload(frame: &mut OtaFrame, packet: EventPacket) -> Option<&[u8]> {
    let [0xf0, payload @ .., 0xf7] = frame.push(packet)? else {
        return None;
    };
    Some(payload)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ota_receives_the_entire_payload_without_wire_delimiters() {
        let mut rx = OtaFrame::new();
        let mut wire = [0x55; 643];
        wire[0] = 0xf0;
        wire[642] = 0xf7;
        for p in SysExPackets::new(&wire).expect("oversized frame") {
            assert!(ota_payload(&mut rx, p).is_none());
        }
        wire[641] = 0xf7;
        let mut packets = SysExPackets::new(&wire[..642]).expect("maximum frame");
        while packets.len() > 1 {
            assert!(ota_payload(&mut rx, packets.next().expect("data")).is_none());
        }
        assert_eq!(
            ota_payload(&mut rx, packets.next().expect("end")),
            Some(&wire[1..641])
        );
    }

    #[test]
    fn upgrade_requires_one_complete_cable_zero_frame() {
        let mut cmd = SysEx::<12>::new();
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
        let mut rx = SysEx::<41>::new();
        let mut encoded = None;
        for &p in identity(&mut reply) {
            if let Some([0xf0, data @ .., 0xf7]) = rx.push(p) {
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
