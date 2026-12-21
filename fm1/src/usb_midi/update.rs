//! Firmware Hub identity discovery and M-UPGRADE loader handoff on USB cable zero.

#[cfg(fm1)]
mod flash;
#[cfg(fm1)]
mod native;
#[cfg(any(fm1, test))]
mod stage;
mod wire;

use super::{EventPacket, MidiDevice, PacketBuffer, SysEx, SysExPackets};
use crate::storage::StoragePort;
use core::convert::Infallible;

const ID: &str = env!("FM1_PRODUCT_ID");
const QUERY: &[u8] = &[0xf0, 0, 0x32, 0x45, 0, 0, 0, 0x40, 0x7f, 0xf7];
const FULL: &[u8] = &[0xf0, 0, 0x32, 0x45, 8, 0, 0, 0x40, 0, 0x7e, 1, 0xf7];
const START: &[u8] = &[0xf0, 0x22, 0x24, 0x35, 0x7f, 0xf7];

fn identity(out: &mut PacketBuffer) -> &[EventPacket] {
    let packets = SysExPackets::new(&wire::IDENTITY).expect("seven-bit identity frame");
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
    /// -17 means CPU1 did not acknowledge the final hold. The idle callback
    /// can feed the application's watchdog.
    ///
    /// # Safety
    /// Authorize the attached host to install executable firmware. Stop audio
    /// and other XIP-dependent DMA before calling. Uphold the system-wide
    /// exclusion and SRAM initialization contract of [`StoragePort::open`],
    /// reserve physical 0xe0000..0xe5000 for staging, and allow the BSP to use
    /// the loader mailbox at reset. A live CPU1 must poll the storage checkpoint.
    /// Keep CPU1 control and debug registers exclusive to the BSP on CPU0,
    /// and leave worker storage reserved through reset.
    /// Idle code must preserve these conditions and may not reenter USB or NOR.
    ///
    /// # Errors
    /// Returns on disconnect, an invalid package, a flash error, or a timeout.
    // Keep the receive frame and UFW scratch off the caller's normal path.
    #[inline(never)]
    pub unsafe fn install(
        &mut self,
        usb: &mut MidiDevice,
        flash: &mut StoragePort,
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
            // Keep the exact, unterminated release ID in the ELF only when
            // this installer is linked and the build supplied an explicit ID.
            #[cfg(fm1_package_id)]
            {
                // SAFETY: fm1.ld places this read-only marker in flash.
                #[unsafe(link_section = ".fm1_product_id")]
                static PRODUCT: [u8; ID.len()] =
                    *ID.as_bytes().first_chunk().expect("exact ID size");
                core::hint::black_box(&PRODUCT);
            }
            // SAFETY: The caller establishes the SRAM, DMA, CPU1, and
            // reset conditions for the duration of both exclusive borrows.
            let mut staging = unsafe { flash.staging() }.map_err(|_| -15)?;
            stage::install(&mut native::Link::new(usb, &mut idle), &mut staging)
        }
        #[cfg(not(fm1))]
        {
            let _ = (flash, &mut idle);
            Err(-15)
        }
    }
}

// M-UPGRADE permits 640 bytes between the two SysEx delimiters.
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
