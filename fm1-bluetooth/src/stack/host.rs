// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! GAP, L2CAP reassembly, signalling, and dispatch to ATT and SMP.

use super::adapter::ble_app_state;
use super::att::{ble_att_event, ble_att_reset, ble_att_rx};
use super::central::{
    ble_central_connected, ble_central_disconnected, ble_central_event, ble_central_sig,
};
use super::initiator::ble_ll_central;
use super::link::{
    ble_ll_connected, ble_ll_enable, ble_ll_init, ble_ll_interval, ble_ll_send, ble_ll_set_adv_data,
};
use super::midi::MIDI_SERVICE;
use super::security::{ble_smp_connected, ble_smp_reset, ble_smp_rx, ble_smp_stk};

pub(super) const L2CAP_CID_ATT: u32 = 4;
pub(super) const L2CAP_CID_SMP: u32 = 6;
const L2CAP_CID_SIG: u32 = 5;

const NAME_LEN: u8 = 9;
static mut GAP_NAME: [u8; NAME_LEN as usize] = *b"FM-1 0000";

pub(super) unsafe fn ble_gap_name() -> [u8; 9] {
    GAP_NAME
}

pub(super) unsafe fn ble_init(addr: &[u8; 6], addr_random: u8) {
    // The advertising data holds the flags followed by a complete list of
    // 128-bit service UUIDs. Each length includes its type and payload.
    let mut ad = [0; 21];
    ad[..5].copy_from_slice(&[2, 0x01, 0x06, 17, 0x07]);
    ad[5..].copy_from_slice(&MIDI_SERVICE);

    // Display the low two address bytes as four hexadecimal digits.
    // BLE supplies the least significant byte first, so display byte 1 first.
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let high = addr[1];
    let low = addr[0];
    let mut name = *b"FM-1 0000";
    name[5] = HEX[usize::from(high >> 4)];
    name[6] = HEX[usize::from(high & 15)];
    name[7] = HEX[usize::from(low >> 4)];
    name[8] = HEX[usize::from(low & 15)];
    GAP_NAME = name;

    // The scan response and the local GATT attribute return the same name.
    let mut response = [0; NAME_LEN as usize + 2];
    response[..2].copy_from_slice(&[NAME_LEN + 1, 0x09]);
    response[2..].copy_from_slice(&name);
    ble_ll_init(addr, addr_random);
    ble_ll_set_adv_data(&ad, &response);
    ble_att_reset();
}

pub(super) unsafe fn ble_enable(on: i32) {
    ble_ll_enable(on);
}

pub(super) unsafe fn ble_connected() -> i32 {
    ble_ll_connected()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Interval {
    Idle,
    Requested,
    Fallback,
    Done,
}

static mut INTERVAL: Interval = Interval::Idle;
static mut SIG_ID: u8 = 0;

pub(super) unsafe fn ble_host_connected() {
    RX.need = 0;
    INTERVAL = Interval::Idle;
    ble_att_reset();
    ble_smp_connected();
    ble_central_connected();
    ble_app_state();
}

pub(super) unsafe fn ble_host_disconnected(reason: u8) {
    RX.need = 0;
    ble_att_reset();
    ble_smp_reset();
    ble_central_disconnected(reason);
    ble_app_state();
}

unsafe fn sig_send(code: u8, id: u8, data: &[u8]) {
    let mut packet = [0; 12];
    let Some(body) = packet[4..].get_mut(..data.len()) else {
        return;
    };
    body.copy_from_slice(data);
    packet[..4].copy_from_slice(&[code, id, data.len() as u8, 0]);
    ble_ll_send(L2CAP_CID_SIG as u16, &packet[..4 + data.len()]);
}

unsafe fn sig_conn_params(lo: u16, hi: u16, timeout: u16) {
    // The third word is peripheral latency in skipped connection events.
    // Zero latency asks the controller to attend every event.
    let mut data = [0; 8];
    data[..2].copy_from_slice(&lo.to_le_bytes());
    data[2..4].copy_from_slice(&hi.to_le_bytes());
    data[6..].copy_from_slice(&timeout.to_le_bytes());
    SIG_ID = SIG_ID.wrapping_add(1).max(1);
    sig_send(0x12, SIG_ID, &data);
}

pub(super) unsafe fn ble_sig_want_fast() {
    let interval = ble_ll_interval();
    if ble_ll_central() != 0 || !matches!(INTERVAL, Interval::Idle) || interval == 0 {
        return;
    }

    // Connection intervals use units of 1.25 ms, and timeout uses 10 ms.
    // Prefer 7.5 to 11.25 ms between events and one second of supervision.
    if (6..=9).contains(&interval) {
        INTERVAL = Interval::Done;
    } else {
        INTERVAL = Interval::Requested;
        sig_conn_params(6, 9, 100);
    }
}

pub(super) unsafe fn ble_host_audio() -> i32 {
    // The MIDI-only host never enables the original audio mode.
    0
}

fn signal(packet: &[u8]) -> Option<(u8, u8, &[u8])> {
    let &[code, id, lo, hi, ref data @ ..] = packet else {
        return None;
    };
    if id == 0 {
        return None;
    }
    let len = usize::from(u16::from_le_bytes([lo, hi]));
    Some((code, id, data.get(..len)?))
}

unsafe fn sig_rx(packet: &[u8]) {
    let Some((code, id, data)) = signal(packet) else {
        return;
    };
    match code {
        0x13 => {
            let &[lo, hi, ..] = data else { return };
            if id != SIG_ID {
                return;
            }
            // A rejected fast interval gets one fallback request for 15 ms.
            if u16::from_le_bytes([lo, hi]) != 0 && matches!(INTERVAL, Interval::Requested) {
                INTERVAL = Interval::Fallback;
                sig_conn_params(12, 12, 100);
            } else {
                INTERVAL = Interval::Done;
            }
        }
        0x01 => {
            if id == SIG_ID {
                INTERVAL = Interval::Done;
            }
        }
        7 | 21 | 22 | 24 | 26 => (),
        0x12 if ble_ll_central() != 0 => {
            let result = ble_central_sig(data);
            sig_send(0x13, id, &[result, 0]);
        }
        _ => sig_send(1, id, &[0, 0]),
    }
}

// The L2CAP Basic header carries a little-endian payload length followed
// by the channel identifier (Bluetooth Core, Vol 3, Part A, section 3).
// Add the four header octets only after checking the 247-byte payload
// limit so even the maximum 16-bit length cannot wrap into a short frame.
const FRAME_SIZE: usize = 251;

fn frame_len(start: &[u8]) -> Option<usize> {
    let &[lo, hi, ..] = start else { return None };
    let len = usize::from(u16::from_le_bytes([lo, hi]));
    (len <= FRAME_SIZE - 4).then(|| len + 4)
}

struct Reassembly {
    buf: [u8; FRAME_SIZE],
    have: usize,
    need: usize,
}

impl Reassembly {
    const fn new() -> Self {
        Self {
            buf: [0; FRAME_SIZE],
            have: 0,
            need: 0,
        }
    }

    /// A fresh start supersedes an incomplete frame. Setting need to zero
    /// also discards all continuations of an oversized or malformed start.
    fn push(&mut self, bytes: &[u8], start: bool) -> Option<usize> {
        if start {
            self.have = 0;
            self.need = frame_len(bytes).unwrap_or(0);
        }
        if self.need == 0 {
            return None;
        }
        let take = bytes.len().min(self.need - self.have);
        self.buf[self.have..][..take].copy_from_slice(&bytes[..take]);
        self.have += take;
        if self.have != self.need {
            return None;
        }
        self.need = 0;
        Some(self.have)
    }
}

static mut RX: Reassembly = Reassembly::new();

unsafe fn l2cap_frame(frame: &[u8]) {
    let &[_, _, lo, hi, ref data @ ..] = frame else {
        return;
    };
    match u32::from(u16::from_le_bytes([lo, hi])) {
        L2CAP_CID_ATT => ble_att_rx(data),
        L2CAP_CID_SIG => sig_rx(data),
        L2CAP_CID_SMP => ble_smp_rx(data),
        _ => (),
    }
}

// Keep the stack copy off the common unfragmented path. A callback can
// close the link and reset RX, so no borrow of RX may span dispatch.
#[inline(never)]
unsafe fn dispatch_reassembled(len: usize) {
    let frame = RX.buf;
    l2cap_frame(&frame[..len]);
}

pub(super) unsafe fn ble_host_rx(payload: &[u8], start: bool) {
    if start && let Some(frame) = frame_len(payload).and_then(|len| payload.get(..len)) {
        RX.need = 0;
        l2cap_frame(frame);
        return;
    }

    let rx = &raw mut RX;
    // SAFETY: The serialized radio callback exclusively owns the assembly
    // buffer for this copy. push does not call back into the stack.
    let len = unsafe { (*rx).push(payload, start) };
    if let Some(len) = len {
        dispatch_reassembled(len);
    }
}

pub(super) unsafe fn ble_host_event() {
    ble_central_event();
    ble_att_event();
}

#[derive(Clone, Copy)]
struct LinkKey {
    rand: [u8; 8],
    ltk: [u8; 16],
    ediv: u16,
}

static mut KEY: Option<LinkKey> = None;

pub(super) unsafe fn ble_host_set_key(rand: &[u8; 8], ediv: u16, ltk: &[u8; 16]) {
    KEY = Some(LinkKey {
        rand: *rand,
        ediv,
        ltk: *ltk,
    });
}

pub(super) unsafe fn ble_host_ltk(rand: &[u8; 8], ediv: u16, ltk: &mut [u8; 16]) -> i32 {
    if ble_smp_stk(rand, ediv, ltk) != 0 {
        return 1;
    }
    if let Some(key) = KEY
        && key.ediv == ediv
        && key.rand == *rand
    {
        *ltk = key.ltk;
        return 1;
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maximum_frame_can_split_inside_the_channel_identifier() {
        let mut rx = Reassembly::new();
        let mut frame = [0xa5; FRAME_SIZE];
        frame[..4].copy_from_slice(&[247, 0, 4, 0]);
        for split in 2..frame.len() {
            assert_eq!(rx.push(&frame[..split], true), None);
            assert_eq!(rx.push(&frame[split..], false), Some(frame.len()));
            assert_eq!(rx.buf, frame);
            assert_eq!(rx.push(&frame[split..], false), None);
        }
    }

    #[test]
    fn new_start_discards_partial_and_oversized_frames() {
        let mut rx = Reassembly::new();
        for start in [&[][..], &[1], &[248, 0], &[0xff, 0xff], &[0xfc, 0xff]] {
            assert_eq!(rx.push(&[2, 0, 4], true), None);
            assert_eq!(rx.push(start, true), None);
            assert_eq!(rx.push(&[0; FRAME_SIZE], false), None);
            assert_eq!(rx.push(&[0, 0, 4, 0], true), Some(4));
        }
    }

    #[test]
    fn signal_respects_declared_length_and_rejects_reserved_identifier() {
        assert_eq!(signal(&[0x13, 0, 2, 0, 1, 0]), None);
        assert_eq!(signal(&[0x13, 1, 2, 0, 1]), None);
        assert_eq!(
            signal(&[0x13, 1, 2, 0, 1, 0, 2]),
            Some((0x13, 1, &[1, 0][..]))
        );
    }
}
