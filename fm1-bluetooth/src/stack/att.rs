// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Attribute server, local service database, and MIDI delivery for both roles.
//!
//! Requests arrive as complete ATT PDUs after L2CAP reassembly. Discovery
//! and reads use an immutable database and a snapshot of the few values
//! that change during a connection (Bluetooth Core, Vol 3, Part F, 3.4).

use super::adapter::{ble_app_midi_in, ble_app_midi_peek, ble_app_midi_pop, ble_app_state};
use super::gatt::{ble_gattc_midi, ble_gattc_rx};
use super::host::{L2CAP_CID_ATT, ble_gap_name, ble_sig_want_fast};
use super::initiator::ble_ll_central;
use super::link::{ble_ll_connected, ble_ll_send, ble_ll_tx_room};
use super::midi::{Decoder, Encode, Encoder, MIDI_IO, MIDI_SERVICE, last_timestamp};

const MAX_MTU: u16 = 247;
const ATT_ERR_HANDLE: u8 = 1;
const ATT_ERR_READ: u8 = 2;
const ATT_ERR_WRITE: u8 = 3;
const ATT_ERR_PDU: u8 = 4;
const ATT_ERR_NOT_SUPP: u8 = 6;
const ATT_ERR_OFFSET: u8 = 7;
const ATT_ERR_NOT_FOUND: u8 = 10;
const ATT_ERR_VAL_LEN: u8 = 13;
const ATT_ERR_GROUP: u8 = 16;

const H_NAME: u16 = 3;
const H_SC: u16 = 10;
const H_SC_CCC: u16 = 11;
const H_MIDI_IO: u16 = 14;
const H_MIDI_CCC: u16 = 15;
const H_LAST: u16 = H_MIDI_CCC;

const A_R: u8 = 1;
const A_W: u8 = 2;
const A_SVC: u8 = 4;
const A_128: u8 = 8;

struct Attribute {
    uuid: u16,
    flags: u8,
    value: &'static [u8],
}

impl Attribute {
    const fn new(uuid: u16, flags: u8, value: &'static [u8]) -> Self {
        Self { uuid, flags, value }
    }

    fn matches(&self, uuid: &[u8]) -> bool {
        if self.flags & A_128 != 0 {
            uuid == MIDI_IO
        } else {
            uuid16(uuid) == Some(self.uuid)
        }
    }
}

const V_SC: [u8; 4] = [1, 0, 0xff, 0xff];
const V_MIDI_D: [u8; 19] = {
    // Read, write without response, and notify on the MIDI I/O handle.
    let mut declaration = [0; 19];
    declaration[0] = 0x16;
    declaration[1] = H_MIDI_IO as u8;
    let mut i = 0;
    while i < 16 {
        declaration[3 + i] = MIDI_IO[i];
        i += 1;
    }
    declaration
};

// A handle is an index into this table. Handle zero is reserved. For
// dynamic attributes the snapshot below supplies the value at read time.
static ATT_DB: [Attribute; H_LAST as usize + 1] = [
    Attribute::new(0, 0, &[]),
    // Generic Access. Preferred intervals are 6..=9 units of 1.25 ms,
    // zero latency, and a supervision timeout of 100 units of 10 ms.
    Attribute::new(0x2800, A_R | A_SVC, &[0, 0x18]),
    Attribute::new(0x2803, A_R, &[2, H_NAME as u8, 0, 0, 0x2a]),
    Attribute::new(0x2a00, A_R, &[]),
    Attribute::new(0x2803, A_R, &[2, 5, 0, 1, 0x2a]),
    Attribute::new(0x2a01, A_R, &[0, 0]),
    Attribute::new(0x2803, A_R, &[2, 7, 0, 4, 0x2a]),
    Attribute::new(0x2a04, A_R, &[6, 0, 9, 0, 0, 0, 100, 0]),
    // Generic Attribute, Service Changed, and its client configuration.
    Attribute::new(0x2800, A_R | A_SVC, &[1, 0x18]),
    Attribute::new(0x2803, A_R, &[0x20, H_SC as u8, 0, 5, 0x2a]),
    Attribute::new(0x2a05, 0, &V_SC),
    Attribute::new(0x2902, A_R | A_W, &[]),
    // MIDI service, characteristic declaration, I/O, and subscription.
    Attribute::new(0x2800, A_R | A_SVC, &MIDI_SERVICE),
    Attribute::new(0x2803, A_R, &V_MIDI_D),
    Attribute::new(0, A_R | A_W | A_128, &[]),
    Attribute::new(0x2902, A_R | A_W, &[]),
];

struct Values {
    name: [u8; 9],
    service_changed: [u8; 2],
    midi: [u8; 2],
}

impl Values {
    fn get(&self, handle: u16) -> &[u8] {
        match handle {
            H_NAME => &self.name,
            H_SC_CCC => &self.service_changed,
            H_MIDI_CCC => &self.midi,
            _ => ATT_DB[usize::from(handle)].value,
        }
    }
}

struct AttState {
    mtu: u16,
    ccc_sc: u8,
    ccc_midi: u8,
    sc_due: bool,
    ind_wait: bool,
    enc: Encoder,
    dec: Decoder,
    buf: [u8; MAX_MTU as usize],
}

static mut batt: AttState = AttState {
    mtu: 23,
    ccc_sc: 0,
    ccc_midi: 0,
    sc_due: false,
    ind_wait: false,
    enc: Encoder::new(),
    dec: Decoder::new(),
    buf: [0; MAX_MTU as usize],
};

pub(super) unsafe fn ble_att_reset() {
    batt.mtu = 23;
    batt.ind_wait = false;
    batt.sc_due = false;
    batt.ccc_midi = 0;
    batt.ccc_sc = 0;
    batt.enc = Encoder::new();
    batt.dec = Decoder::new();
}

pub(super) unsafe fn ble_midi_ready() -> i32 {
    i32::from(if ble_ll_central() != 0 {
        ble_gattc_midi() != 0
    } else {
        ble_ll_connected() != 0 && batt.ccc_midi & 1 != 0
    })
}

pub(super) unsafe fn ble_att_set_mtu(client_mtu: u16) {
    batt.mtu = client_mtu.clamp(23, MAX_MTU);
}

unsafe fn att_send(bytes: &[u8]) {
    ble_ll_send(L2CAP_CID_ATT as u16, bytes);
}

unsafe fn att_error(op: u8, handle: u16, err: u8) {
    let [lo, hi] = handle.to_le_bytes();
    att_send(&[1, op, lo, hi, err]);
}

// A 16-bit UUID can also be sent embedded in the Bluetooth Base UUID.
// The low word of the 32-bit short form occupies wire bytes 12 and 13.
fn uuid16(uuid: &[u8]) -> Option<u16> {
    const BASE: [u8; 12] = [0xfb, 0x34, 0x9b, 0x5f, 0x80, 0, 0, 0x80, 0, 0x10, 0, 0];
    match *uuid {
        [lo, hi] => Some(u16::from_le_bytes([lo, hi])),
        [ref prefix @ .., lo, hi, 0, 0] if prefix == BASE => Some(u16::from_le_bytes([lo, hi])),
        _ => None,
    }
}

fn group_end(mut handle: u16) -> u16 {
    while handle < H_LAST && ATT_DB[usize::from(handle + 1)].flags & A_SVC == 0 {
        handle += 1;
    }
    handle
}

type Reply = Result<usize, (u16, u8)>;

fn read(pdu: &[u8], values: &Values, out: &mut [u8]) -> Reply {
    // Only Read Blob carries an offset. Check that the request includes
    // both octets of each field before inspecting the attribute table.
    let (handle, offset) = match *pdu {
        [0x0a, a, b, ..] => (u16::from_le_bytes([a, b]), 0),
        [0x0c, a, b, c, d, ..] => (u16::from_le_bytes([a, b]), u16::from_le_bytes([c, d])),
        _ => return Err((0, ATT_ERR_PDU)),
    };
    if !(1..=H_LAST).contains(&handle) {
        return Err((handle, ATT_ERR_HANDLE));
    }
    if ATT_DB[usize::from(handle)].flags & A_R == 0 {
        return Err((handle, ATT_ERR_READ));
    }
    let value = values
        .get(handle)
        .get(usize::from(offset)..)
        .ok_or((handle, ATT_ERR_OFFSET))?;
    let len = value.len().min(out.len() - 1);
    out[0] = pdu[0] + 1;
    out[1..][..len].copy_from_slice(&value[..len]);
    Ok(1 + len)
}

fn discover(pdu: &[u8], values: &Values, out: &mut [u8]) -> Reply {
    let &[op, a, b, c, d, ref args @ ..] = pdu else {
        return Err((0, ATT_ERR_PDU));
    };
    match op {
        0x04 if args.is_empty() => (),
        0x06 if args.len() >= 2 => (),
        0x08 | 0x10 if matches!(args.len(), 2 | 16) => (),
        _ => return Err((0, ATT_ERR_PDU)),
    }
    let start = u16::from_le_bytes([a, b]);
    let end = u16::from_le_bytes([c, d]);
    if start == 0 || start > end {
        return Err((start, ATT_ERR_HANDLE));
    }
    if op == 0x10 && !matches!(uuid16(args), Some(0x2800 | 0x2801)) {
        return Err((start, ATT_ERR_GROUP));
    }

    // Responses to Find Information, Read By Type, and Read By Group
    // have one shared format or record length. End the response when
    // that would change, so the client can continue at the next handle.
    let header = if op == 0x06 { 1 } else { 2 };
    out[0] = op + 1;
    let mut pos = header;
    for handle in start..=end.min(H_LAST) {
        let attribute = &ATT_DB[usize::from(handle)];
        match op {
            0x04 => {
                let short = attribute.uuid.to_le_bytes();
                let (format, uuid): (u8, &[u8]) = if attribute.flags & A_128 != 0 {
                    (2, &MIDI_IO)
                } else {
                    (1, &short)
                };
                if pos != header && out[1] != format {
                    break;
                }
                out[1] = format;
                let Some(entry) = out[pos..].get_mut(..2 + uuid.len()) else {
                    break;
                };
                entry[..2].copy_from_slice(&handle.to_le_bytes());
                entry[2..].copy_from_slice(uuid);
                pos += entry.len();
            }
            0x06 => {
                // Find By Type Value carries a 16-bit type, then a value.
                if attribute.flags & A_128 != 0
                    || attribute.uuid.to_le_bytes() != args[..2]
                    || values.get(handle) != &args[2..]
                {
                    continue;
                }
                let Some(entry) = out[pos..].get_mut(..4) else {
                    break;
                };
                let last = if attribute.flags & A_SVC != 0 {
                    group_end(handle)
                } else {
                    handle
                };
                entry[..2].copy_from_slice(&handle.to_le_bytes());
                entry[2..].copy_from_slice(&last.to_le_bytes());
                pos += entry.len();
            }
            _ => {
                if !attribute.matches(args) {
                    continue;
                }
                if attribute.flags & A_R == 0 {
                    if pos == header {
                        return Err((handle, ATT_ERR_READ));
                    }
                    break;
                }

                // Read By Group adds the end handle to each record.
                // Truncate long values to what would fit in one record.
                let prefix = if op == 0x10 { 4 } else { 2 };
                let value = values.get(handle);
                let value = &value[..value.len().min(out.len() - header - prefix)];
                let len = prefix + value.len();
                if pos != header && usize::from(out[1]) != len {
                    break;
                }
                out[1] = len as u8;
                let Some(entry) = out[pos..].get_mut(..len) else {
                    break;
                };
                entry[..2].copy_from_slice(&handle.to_le_bytes());
                if prefix == 4 {
                    entry[2..4].copy_from_slice(&group_end(handle).to_le_bytes());
                }
                entry[prefix..].copy_from_slice(value);
                pos += len;
            }
        }
    }
    if pos == header {
        Err((start, ATT_ERR_NOT_FOUND))
    } else {
        Ok(pos)
    }
}

pub(super) unsafe fn ble_att_midi_packet(value: &[u8]) {
    let last = last_timestamp(value);
    // SAFETY: Radio handlers run serially. The sink only queues events,
    // so it cannot access the decoder during this synchronous call.
    let decoder = unsafe { &mut *(&raw mut batt.dec) };
    decoder.decode(value, |packet, time| {
        ble_app_midi_in(u32::from_le_bytes(packet), time, last);
    });
}

unsafe fn att_write(handle: u16, value: &[u8]) -> Result<(), u8> {
    if !(1..=H_LAST).contains(&handle) {
        return Err(ATT_ERR_HANDLE);
    }
    if ATT_DB[usize::from(handle)].flags & A_W == 0 {
        return Err(ATT_ERR_WRITE);
    }
    if handle == H_MIDI_IO {
        ble_att_midi_packet(value);
        return Ok(());
    }
    let &[flags, _] = value else {
        return Err(ATT_ERR_VAL_LEN);
    };
    if handle == H_SC_CCC {
        batt.ccc_sc = flags & 2;
        // This configuration never sends a Service Changed indication.
        batt.sc_due = false;
    } else {
        let was = batt.ccc_midi;
        batt.ccc_midi = flags & 1;
        if batt.ccc_midi != was {
            if batt.ccc_midi != 0 {
                batt.enc = Encoder::new();
                ble_sig_want_fast();
            }
            ble_app_state();
        }
    }
    Ok(())
}

pub(super) unsafe fn ble_att_rx(pdu: &[u8]) {
    let Some(&op) = pdu.first() else { return };
    if ble_ll_central() != 0 && ble_gattc_rx(pdu) {
        return;
    }
    match *pdu {
        [2, a, b] => {
            ble_att_set_mtu(u16::from_le_bytes([a, b]));
            att_send(&[3, MAX_MTU as u8, 0]);
        }
        [0x04 | 0x06 | 0x08 | 0x0a | 0x0c | 0x10, ..] => {
            let values = Values {
                name: ble_gap_name(),
                service_changed: [batt.ccc_sc, 0],
                midi: [batt.ccc_midi, 0],
            };
            // SAFETY: The current handler owns the response buffer.
            // The link layer copies the result before returning.
            let out = unsafe { &mut *(&raw mut batt.buf) };
            let out = &mut out[..usize::from(batt.mtu)];
            let result = if matches!(op, 0x0a | 0x0c) {
                read(pdu, &values, out)
            } else {
                discover(pdu, &values, out)
            };
            match result {
                Ok(len) => att_send(&out[..len]),
                Err((handle, error)) => att_error(op, handle, error),
            }
        }
        [0x12 | 0x52, a, b, ref value @ ..] => {
            let handle = u16::from_le_bytes([a, b]);
            let result = att_write(handle, value);
            // A Write Command has no response, even on an invalid handle.
            if op == 0x12 {
                match result {
                    Ok(()) => att_send(&[0x13]),
                    Err(error) => att_error(op, handle, error),
                }
            }
        }
        [0x1e, ..] => batt.ind_wait = false,
        [2 | 0x12 | 0x52, ..] => att_error(op, 0, ATT_ERR_PDU),
        _ if op & 0x41 == 0 => att_error(op, 0, ATT_ERR_NOT_SUPP),
        _ => (),
    }
}

unsafe fn att_midi_out() {
    // The central writes to the discovered handle. A peripheral sends
    // notifications only while its peer has a subscription.
    let (op, handle) = if ble_ll_central() != 0 {
        (0x52, ble_gattc_midi())
    } else {
        (0x1b, if batt.ccc_midi & 1 != 0 { H_MIDI_IO } else { 0 })
    };
    if handle == 0 {
        while ble_app_midi_peek().is_some() {
            ble_app_midi_pop();
        }
        return;
    }
    for _ in 0..2 {
        let mtu = batt.mtu;
        if ble_app_midi_peek().is_none() || ble_ll_tx_room() < u32::from(mtu) + 255 {
            return;
        }

        // SAFETY: This event exclusively owns the encoder and buffer.
        // The queue callbacks do not reenter ATT. The first three bytes
        // are reserved for the opcode and little-endian handle.
        let (enc, buf) = unsafe { (&mut *(&raw mut batt.enc), &mut *(&raw mut batt.buf)) };
        let mut packet = enc.begin(&mut buf[3..usize::from(mtu)]);
        while let Some((event, time)) = ble_app_midi_peek() {
            if packet.add(event.to_le_bytes(), time) == Encode::Deferred {
                break;
            }
            ble_app_midi_pop();
        }
        let len = packet.len();
        if len == 0 {
            return;
        }
        buf[0] = op;
        buf[1..3].copy_from_slice(&handle.to_le_bytes());
        att_send(&buf[..3 + len]);
    }
}

pub(super) unsafe fn ble_att_event() {
    if batt.sc_due && !batt.ind_wait && ble_ll_tx_room() >= 7 + 255 {
        let mut indication = [0x1d, H_SC as u8, 0, 0, 0, 0, 0];
        indication[3..].copy_from_slice(&V_SC);
        att_send(&indication);
        batt.sc_due = false;
        batt.ind_wait = true;
    }
    att_midi_out();
}

#[cfg(test)]
mod tests {
    use super::ble_att_event;
    use crate::stack::host::ble_enable;
    use crate::stack::link::{LL_ADV, ble_ll_hw_connect_ind, ble_ll_hw_event_end, bll};
    use crate::stack::radio::{Event, Peer};

    fn connect(peer: &mut Peer) {
        // SAFETY: The peer owns the stack lock. Copy both advertising packets
        // while the simulated radio is idle so no borrow of link state escapes.
        let (state, adv, adv_len, scan, scan_len) = unsafe {
            ble_enable(1);
            (bll.state, bll.adv, bll.adv_len, bll.sr, bll.sr_len)
        };
        assert_eq!(u32::from(state), LL_ADV);
        // The advertisement lists the 128-bit MIDI service in wire order.
        // The scan response carries a complete name derived from the address.
        assert_eq!(
            &adv[11..usize::from(adv_len)],
            &[
                17, 7, 0, 0xc7, 0xc4, 0x4e, 0xe3, 0x6c, 0x51, 0xa7, 0x33, 0x4b, 0xe8, 0xed, 0x5a,
                0x0e, 0xb8, 3
            ]
        );
        assert_eq!(&scan[8..usize::from(scan_len)], b"\x0a\x09FM-1 ABCD");

        let request: [u8; 36] = [
            0xc5, 34, 1, 2, 3, 4, 5, 0xc0, 0xcd, 0xab, 3, 4, 5, 0xc0, 0x6b, 0x4a, 0x65, 0x50, 0x56,
            0x34, 0x12, 2, 0, 0, 6, 0, 0, 0, 72, 0, 255, 255, 255, 255, 31, 7,
        ];
        // SAFETY: The peer serializes connection setup with all radio events.
        assert_eq!(unsafe { ble_ll_hw_connect_ind(&request) }, 1);
        assert_eq!(peer.events(), [Event::Link(1, 0, 0)]);
    }

    #[test]
    fn a_fragmented_midi_write_is_delivered_once_when_complete() {
        let mut peer = Peer::new();
        connect(&mut peer);

        // Split a write after the timestamp, in the middle of the MIDI
        // value. A continuation without a preceding L2CAP header is ignored.
        let tail = [1, 3, 0x90, 60, 100];
        peer.rx(&tail);
        peer.rx(&[2, 9, 8, 0, 4, 0, 0x52, 14, 0, 0x80, 0x81]);
        assert!(peer.events().is_empty());
        peer.rx(&tail);
        peer.rx(&tail);
        assert_eq!(peer.events(), [Event::Midi([9, 0x90, 60, 100], 1, 1)]);
    }

    #[test]
    fn peripheral_receives_writes_and_notifies_after_subscription() {
        let mut peer = Peer::new();
        connect(&mut peer);

        // One write to handle 14 carries two controller changes under running
        // status. The 13-bit clock wraps, so both report a final time of zero.
        peer.rx(&[
            2, 15, 11, 0, 4, 0, 0x52, 14, 0, 0xbf, 0xff, 0xb0, 7, 64, 0x80, 7, 127,
        ]);
        assert_eq!(
            peer.events(),
            [
                Event::Midi([11, 0xb0, 7, 64], 8191, 0),
                Event::Midi([11, 0xb0, 7, 127], 0, 0)
            ]
        );

        // Enable notifications through the client configuration at handle 15.
        peer.rx(&[2, 9, 5, 0, 4, 0, 0x12, 15, 0, 1, 0]);
        assert_eq!(peer.events(), [Event::Link(1, 1, 0)]);
        peer.send([9, 0x90, 60, 100], 8191);
        // SAFETY: The peer serializes this ATT event with all radio callbacks.
        unsafe { ble_att_event() };

        // The write response sets the link's More Data bit because the MIDI
        // notification follows it in the transmit queue.
        assert_eq!(peer.tx(), [0x12, 5, 1, 0, 4, 0, 0x13]);
        assert_eq!(
            peer.tx(),
            [2, 12, 8, 0, 4, 0, 0x1b, 14, 0, 0xbf, 0xff, 0x90, 60, 100]
        );

        peer.rx(&[3, 2, 2, 0x13]);
        // SAFETY: The peer still holds the lock as the radio ends this event.
        let state = unsafe {
            ble_ll_hw_event_end(0, 1);
            bll.state
        };
        assert_eq!(peer.events(), [Event::Link(0, 0, 0)]);
        assert_eq!(u32::from(state), LL_ADV);
    }

    /// Read the first handle beyond the service database, as in [fm1-base].
    ///
    /// [fm1-base]: https://github.com/charlesvestal/fm1-base/blob/a62027dd80f663e1bec8e22662c8343872d76cb8/tests/bt/ble_stack_test.c#L633-L634
    #[test]
    fn invalid_handle_error_echoes_the_read_opcode_and_handle() {
        let mut peer = Peer::new();
        connect(&mut peer);
        peer.rx(&[2, 7, 3, 0, 4, 0, 0x0a, 16, 0]);
        assert_eq!(peer.tx(), [2, 9, 5, 0, 4, 0, 0x01, 0x0a, 16, 0, 0x01]);
        assert!(peer.events().is_empty());
    }

    #[test]
    fn truncated_reads_report_invalid_pdu_before_inspecting_the_handle() {
        let mut peer = Peer::new();
        connect(&mut peer);
        for request in [&[0x0a][..], &[0x0a, 3], &[0x0c, 3, 0, 4]] {
            let mut packet = [2, 0, 0, 0, 4, 0, 0, 0, 0, 0];
            packet[1] = (request.len() + 4) as u8;
            packet[2] = request.len() as u8;
            packet[6..][..request.len()].copy_from_slice(request);
            peer.rx(&packet[..6 + request.len()]);
            assert_eq!(peer.tx(), [2, 9, 5, 0, 4, 0, 1, request[0], 0, 0, 4]);
        }
    }

    #[test]
    fn service_discovery_stops_at_a_change_in_uuid_width() {
        let mut peer = Peer::new();
        connect(&mut peer);

        // The first two primary services use 16-bit UUIDs. ATT requires
        // one record length per response, so MIDI starts another page.
        peer.rx(&[2, 11, 7, 0, 4, 0, 0x10, 1, 0, 0xff, 0xff, 0, 0x28]);
        assert_eq!(
            peer.tx(),
            [
                2, 18, 14, 0, 4, 0, 0x11, 6, 1, 0, 7, 0, 0, 0x18, 8, 0, 11, 0, 1, 0x18
            ]
        );

        // This 128-bit UUID plus two handles and the response header
        // fit in the default 23-byte MTU with one byte to spare.
        peer.rx(&[2, 11, 7, 0, 4, 0, 0x10, 12, 0, 0xff, 0xff, 0, 0x28]);
        let response = peer.tx();
        assert_eq!(response[..12], [2, 26, 22, 0, 4, 0, 0x11, 20, 12, 0, 15, 0]);
        assert_eq!(response[12..], super::MIDI_SERVICE);
    }
}
