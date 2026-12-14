use super::{BleMidi, Link};
use heapless::Vec;

/// Address from a scan report. A private address can change between scans.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Peer {
    /// Device address, least significant octet first.
    pub address: [u8; 6],
    /// True for a random address, false for a public one.
    pub random: bool,
}

/// One advertisement or scan response. A peripheral may put the MIDI
/// service and local name in separate reports with the same [`Peer`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Report {
    /// Use this address for [`MidiCentral::connect`].
    pub peer: Peer,
    /// True for a scan response, false for a connectable advertisement.
    pub scan_response: bool,
    /// Local name bytes, empty if absent. May be shortened or invalid UTF-8.
    pub name: Vec<u8, 29>,
    /// The BLE MIDI UUID was in a service list in this report.
    pub midi: bool,
}

#[cfg(any(fm1, test))]
const MIDI: [u8; 16] = 0x03b80e5aede84b33_a7516ce34ec4c700_u128.to_le_bytes();

#[cfg(any(fm1, test))]
impl Report {
    fn parse(pdu: &[u8]) -> Option<Self> {
        let mut fields = pdu.get(8..)?;
        if usize::from(pdu[1]) + 2 != pdu.len() || fields.len() > 31 {
            return None;
        }
        let mut report = Self {
            peer: Peer {
                address: pdu[2..8].try_into().ok()?,
                random: pdu[0] & 0x40 != 0,
            },
            scan_response: match pdu[0] & 15 {
                0 => false,
                4 => true,
                _ => return None,
            },
            name: Vec::new(),
            midi: false,
        };
        while let Some((&len, rest)) = fields.split_first() {
            if len == 0 {
                break;
            }
            let (field, tail) = rest.split_at_checked(usize::from(len))?;
            let (&kind, data) = field.split_first()?;
            match kind {
                6 | 7 => report.midi |= data.as_chunks::<16>().0.contains(&MIDI),
                8 if report.name.is_empty() => report.name = Vec::from_slice(data).ok()?,
                9 => report.name = Vec::from_slice(data).ok()?,
                _ => {}
            }
            fields = tail;
        }
        Some(report)
    }
}

/// Last connection failure, retained until the next attempt.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum Failure {
    /// Remote disconnect, local termination, or supervision timeout, with LL reason.
    Disconnected(u8),
    /// MIDI service, characteristic, or notification descriptor absent.
    NoMidi,
    /// Peer requested pairing or encryption with `pairing` off.
    PairingRequired,
    /// Pairing, authentication, or key exchange failed, with the peer or stack code.
    Pairing(u8),
    /// Link-layer reason for a disconnect during pairing.
    PairingDisconnected(u8),
    /// Discovery or subscription failed, with ATT error code if available.
    Discovery(u8),
}

/// A single-link MIDI client. While scanning, drain [`Self::try_scan`]
/// regularly. The radio resumes scanning after a disconnect. Choose a fresh
/// report before reconnecting, since the peer's address may have changed.
#[derive(Debug)]
pub struct MidiCentral(pub(super) BleMidi);

impl MidiCentral {
    /// Access the bidirectional packet queues and local address.
    pub fn midi(&mut self) -> &mut BleMidi {
        &mut self.0
    }

    /// Current scan, connection, or notification state.
    #[must_use]
    pub fn link(&self) -> Link {
        self.0.link()
    }

    /// Take one report without blocking. Returns `None` for no report or a
    /// malformed one. Reports can repeat and are dropped if the ring fills.
    pub fn try_scan(&mut self) -> Option<Report> {
        #[cfg(fm1)]
        {
            let mut pdu = [0; 39];
            // SAFETY: the stack copies at most one 39-byte PDU synchronously.
            let len = unsafe { fm1_ble_report(&mut pdu) };
            Report::parse(&pdu[..len])
        }
        #[cfg(not(fm1))]
        None
    }

    /// Start connecting to this peripheral. Returns false if already busy.
    /// Stopping the scan can wait for the end of a radio window (up to
    /// 40 ms). Call this from foreground code, outside the audio callback.
    /// GATT discovery and subscription run in the radio interrupts. Call
    /// [`Self::cancel`] if the peer stops advertising while connecting.
    #[must_use]
    pub fn connect(&mut self, peer: Peer) -> bool {
        #[cfg(fm1)]
        {
            // SAFETY: CPU0 owns the radio. The driver copies the address
            // before returning and masks both radio vectors during setup.
            unsafe {
                fm1_ble_connect(
                    &peer.address,
                    peer.random,
                    cfg!(feature = "proactive-pairing"),
                )
            }
        }
        #[cfg(not(fm1))]
        {
            let _ = peer;
            false
        }
    }

    /// Cancel initiation or request disconnection. Stopping initiation may
    /// take up to one radio window (40 ms). An established connection
    /// closes asynchronously. Wait for [`Link::Scanning`] before retrying.
    pub fn cancel(&mut self) {
        #[cfg(fm1)]
        // SAFETY: CPU0 owns the radio and the driver masks both vectors.
        unsafe {
            fm1_ble_cancel()
        }
    }

    /// Passkey for a peer with a keyboard. Display all six digits, including
    /// leading zeros, only while present. Just Works and builds without
    /// `pairing` have no passkey.
    #[must_use]
    pub fn passkey(&self) -> Option<u32> {
        #[cfg(all(fm1, feature = "pairing"))]
        {
            // SAFETY: snapshot on the owning CPU with radio IRQs masked.
            let key = unsafe { fm1_ble_passkey() };
            (key < 1_000_000).then_some(key)
        }
        #[cfg(not(all(fm1, feature = "pairing")))]
        None
    }

    /// Why the previous connection ended, if known.
    #[must_use]
    pub fn failure(&self) -> Option<Failure> {
        #[cfg(fm1)]
        {
            // SAFETY: the driver snapshots both bytes with radio IRQs masked.
            let [failure, code, ..] = unsafe { fm1_ble_failure() }.to_le_bytes();
            // BLE_CF_* in vendor/ble/ble.h.
            match failure {
                0 => None,
                1 => Some(Failure::Disconnected(code)),
                2 => Some(Failure::NoMidi),
                3 | 4 | 6 | 7 => Some(Failure::Pairing(code)),
                8 => Some(Failure::PairingRequired),
                9 => Some(Failure::PairingDisconnected(code)),
                _ => Some(Failure::Discovery(code)),
            }
        }
        #[cfg(not(fm1))]
        None
    }
}

#[cfg(all(fm1, feature = "pairing"))]
use crate::raw::fm1_ble_passkey;
#[cfg(fm1)]
use crate::raw::{fm1_ble_cancel, fm1_ble_connect, fm1_ble_failure, fm1_ble_report};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn name_and_uuid_can_arrive_separately() {
        let mut adv = [0; 26];
        adv[..10].copy_from_slice(&[0x40, 24, 1, 2, 3, 4, 5, 6, 17, 7]);
        adv[10..].copy_from_slice(&MIDI);
        let name = b"\x44\x1b\x01\x02\x03\x04\x05\x06\x14\x09Generic MIDI Device";
        let adv = Report::parse(&adv).expect("advertisement");
        let response = Report::parse(name).expect("scan response");
        assert!(adv.midi && adv.peer.random && adv.name.is_empty());
        assert_eq!(adv.peer, response.peer);
        assert!(response.scan_response && !response.midi);
        assert_eq!(response.name.as_slice(), b"Generic MIDI Device");
    }

    #[test]
    fn reject_truncated_reports_and_fields() {
        let pdu = [0, 9, 1, 2, 3, 4, 5, 6, 2, 8, 0xff];
        for len in 0..pdu.len() {
            assert!(Report::parse(&pdu[..len]).is_none());
        }
        assert_eq!(
            Report::parse(&pdu).expect("short name").name.as_slice(),
            &[0xff]
        );
        let mut malformed = pdu;
        malformed[8] = 3;
        assert!(Report::parse(&malformed).is_none());
    }
}
