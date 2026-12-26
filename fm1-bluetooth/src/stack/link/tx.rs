// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Transmit queues for one connection. Link control traffic takes priority
//! over data, even between fragments of a single L2CAP frame.

#[cfg(feature = "hci")]
use super::super::controller::{ACL_COUNT, ACL_SIZE};

const CONTROL_SLOTS: u8 = 4;
const CONTROL_SIZE: usize = 24;
const CAPACITY: usize = 1024;
const HEADER: usize = 4;

/// Control PDUs fit in a single link packet. Store the opcode with the
/// payload so retransmission never needs to reconstruct a request.
pub(super) struct ControlQueue {
    slots: [[u8; CONTROL_SIZE]; CONTROL_SLOTS as usize],
    lengths: [u8; CONTROL_SLOTS as usize],
    read: u8,
    count: u8,
}

impl ControlQueue {
    pub(super) const fn new() -> Self {
        Self {
            slots: [[0; CONTROL_SIZE]; CONTROL_SLOTS as usize],
            lengths: [0; CONTROL_SLOTS as usize],
            read: 0,
            count: 0,
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.count == 0
    }

    pub(super) fn clear(&mut self) {
        self.count = 0;
    }

    pub(super) fn push(&mut self, opcode: u8, payload: &[u8]) -> bool {
        if self.count == CONTROL_SLOTS || payload.len() >= CONTROL_SIZE {
            return false;
        }

        // The write slot follows the occupied slots modulo the queue size.
        let index = usize::from(self.read.wrapping_add(self.count) % CONTROL_SLOTS);
        let slot = &mut self.slots[index];
        slot[0] = opcode;
        slot[1..][..payload.len()].copy_from_slice(payload);
        self.lengths[index] = u8::try_from(payload.len())
            .expect("control payload fits in 23 bytes")
            .wrapping_add(1);
        self.count = self.count.wrapping_add(1);
        true
    }

    pub(super) fn peek(&self) -> Option<&[u8]> {
        let index = usize::from(self.read);
        (!self.is_empty()).then(|| &self.slots[index][..usize::from(self.lengths[index])])
    }

    pub(super) fn pop(&mut self) -> Option<&[u8]> {
        self.count = self.count.checked_sub(1)?;
        let index = usize::from(self.read);
        self.read = self.read.wrapping_add(1) % CONTROL_SLOTS;
        Some(&self.slots[index][..usize::from(self.lengths[index])])
    }
}

// The built-in host queues complete L2CAP frames. An HCI host can split
// a single frame across multiple ACL packets, so its packet boundaries
// and start flags must be kept independently of the L2CAP length field.
#[cfg(feature = "hci")]
#[derive(Clone, Copy)]
#[repr(u8)]
enum Acl {
    Free = 0, // Keep the idle queue zero-initialized in BSS.
    Queued { start: bool, len: u8 },
    Handed(u8),
}

#[cfg(feature = "hci")]
const _: () = assert!(ACL_COUNT as usize * ACL_SIZE as usize <= CAPACITY);

/// Store one host's packets in a byte ring. Cursors count bytes modulo
/// the machine word. Since 1024 divides that modulus, wrapping the cursor
/// also preserves its physical position in the ring.
pub(super) struct DataQueue {
    ring: [u8; CAPACITY],
    read: usize,
    write: usize,
    offset: usize,
    #[cfg(feature = "hci")]
    acl: [Acl; ACL_COUNT as usize],
}

impl DataQueue {
    pub(super) const fn new() -> Self {
        Self {
            ring: [0; CAPACITY],
            read: 0,
            write: 0,
            offset: 0,
            #[cfg(feature = "hci")]
            acl: [Acl::Free; ACL_COUNT as usize],
        }
    }

    pub(super) fn clear(&mut self) {
        self.read = self.write;
        self.offset = 0;
        #[cfg(feature = "hci")]
        self.acl.fill(Acl::Free);
    }

    pub(super) fn is_empty(&self) -> bool {
        self.read == self.write
    }

    // The outstanding byte count is always in 0..=CAPACITY, including
    // when the free-running write cursor has wrapped before the reader.
    fn available(&self) -> usize {
        CAPACITY.wrapping_sub(self.write.wrapping_sub(self.read))
    }

    pub(super) fn room(&self) -> usize {
        self.available().saturating_sub(HEADER)
    }

    pub(super) fn push(&mut self, cid: u16, data: &[u8]) -> bool {
        #[cfg(feature = "hci")]
        if !matches!(self.acl[0], Acl::Free) {
            return false;
        }

        // Reserve both the header and payload before writing any bytes.
        // This includes a zero-length frame, which still needs its header.
        if data.len().saturating_add(HEADER) > self.available() {
            return false;
        }
        let len = u16::try_from(data.len()).expect("frame fits in the 1 KiB ring");
        let header = len.to_le_bytes().into_iter().chain(cid.to_le_bytes());
        self.append(header.chain(data.iter().copied()));
        true
    }

    fn append(&mut self, bytes: impl Iterator<Item = u8>) {
        for byte in bytes {
            self.ring[self.write % CAPACITY] = byte;
            self.write = self.write.wrapping_add(1);
        }
    }

    fn front(&self) -> (bool, usize) {
        #[cfg(feature = "hci")]
        if let Some(Acl::Queued { start, len }) =
            self.acl.iter().find(|p| matches!(p, Acl::Queued { .. }))
        {
            return (*start, usize::from(*len));
        }

        // A complete L2CAP frame always starts with a four-octet header.
        let length = u16::from_le_bytes([
            self.ring[self.read % CAPACITY],
            self.ring[self.read.wrapping_add(1) % CAPACITY],
        ]);
        (true, usize::from(length) + HEADER)
    }

    /// LLID 2 starts an L2CAP frame. Subsequent fragments and all bytes of
    /// an ACL continuation use LLID 1. Keep the read cursor on the first
    /// byte of the packet until the final fragment.
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "offset advances by at most the bytes remaining in one complete frame"
    )]
    pub(super) fn preview(&self, out: &mut [u8]) -> Option<(u8, usize)> {
        if self.is_empty() || out.is_empty() {
            return None;
        }
        let (first, total) = self.front();
        let count = out.len().min(total - self.offset);
        let llid = if first && self.offset == 0 { 2 } else { 1 };
        let start = self.read.wrapping_add(self.offset);
        for (i, byte) in out[..count].iter_mut().enumerate() {
            *byte = self.ring[start.wrapping_add(i) % CAPACITY];
        }
        Some((llid, count))
    }

    pub(super) fn commit(&mut self, count: usize) {
        let (_, total) = self.front();
        self.offset = self.offset.wrapping_add(count);
        if self.offset == total {
            self.read = self.read.wrapping_add(total);
            self.offset = 0;
        }
    }

    #[cfg(test)]
    fn fragment(&mut self, out: &mut [u8]) -> Option<(u8, usize)> {
        let (llid, count) = self.preview(out)?;
        self.commit(count);
        Some((llid, count))
    }
}

#[cfg(feature = "hci")]
impl DataQueue {
    pub(super) fn push_acl(&mut self, start: bool, payload: &[u8]) -> bool {
        // A connection has one host. Never interpret an existing MIDI
        // frame as the payload of a newly queued ACL packet.
        if payload.is_empty()
            || payload.len() > usize::from(ACL_SIZE)
            || (!self.is_empty() && matches!(self.acl[0], Acl::Free))
        {
            return false;
        }
        let Some(slot) = self.acl.iter_mut().find(|p| matches!(p, Acl::Free)) else {
            return false;
        };
        // One slot reserves a full ACL_SIZE bytes in the shared ring.
        *slot = Acl::Queued {
            start,
            len: u8::try_from(payload.len()).expect("ACL packets fit in 251 bytes"),
        };
        self.append(payload.iter().copied());
        true
    }

    // The WL82 can take two packets before acknowledging either one.
    // Keep each final fragment's position in the link's handoff sequence,
    // which also counts control packets and non-final data fragments.
    pub(super) fn handed(&mut self, sequence: u8) {
        if self.offset == 0
            && let Some(slot) = self
                .acl
                .iter_mut()
                .find(|p| matches!(p, Acl::Queued { .. }))
        {
            *slot = Acl::Handed(sequence);
        }
    }

    pub(super) fn acknowledged(&mut self, sequence: u8) -> bool {
        if !matches!(self.acl[0], Acl::Handed(n) if n == sequence) {
            return false;
        }
        self.acl[0] = Acl::Free;
        self.acl.rotate_left(1);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn control_packets_keep_fifo_order_across_wrap_and_rejection() {
        let mut queue = ControlQueue::new();
        assert!(!queue.push(42, &[0; CONTROL_SIZE]));
        for opcode in 1..=4 {
            assert!(queue.push(opcode, &[]));
        }
        assert!(!queue.push(5, &[]));
        assert_eq!(queue.pop(), Some([1].as_slice()));
        assert!(queue.push(6, &[7, 8]));
        for opcode in 2..=4 {
            assert_eq!(queue.pop(), Some([opcode].as_slice()));
        }
        assert_eq!(queue.pop(), Some([6, 7, 8].as_slice()));
        assert_eq!(queue.pop(), None);
    }

    #[test]
    fn data_fragments_survive_header_and_cursor_wrap() {
        let mut queue = DataQueue::new();
        queue.write = usize::MAX;
        queue.clear();
        assert!(queue.push(0x1234, &[5, 6]));
        assert_eq!(queue.write, 5);
        let mut out = [0; 5];
        assert_eq!(queue.fragment(&mut out), Some((2, 5)));
        assert_eq!(out, [2, 0, 0x34, 0x12, 5]);
        assert_eq!(queue.room(), 1014);
        assert!(queue.push(4, &[]));
        assert_eq!(queue.fragment(&mut out), Some((1, 1)));
        assert_eq!(out[0], 6);
        assert_eq!(queue.fragment(&mut out), Some((2, 4)));
        assert_eq!(&out[..4], &[0, 0, 4, 0]);
        assert_eq!(queue.fragment(&mut out), None);
    }

    #[test]
    fn even_empty_frames_require_a_free_header() {
        let mut queue = DataQueue::new();
        assert!(queue.push(4, &[0; 1015]));
        assert_eq!(queue.room(), 1);
        assert!(!queue.push(4, &[0; 2]));
        assert!(queue.push(4, &[0]));
        assert_eq!(queue.room(), 0);
        assert!(!queue.push(4, &[]));
        let mut out = [0; 27];
        assert_eq!(queue.fragment(&mut out), Some((2, 27)));
        assert_eq!(&out[..4], &[0xf7, 3, 4, 0]);
        queue.clear();
        assert!(queue.push(6, &[0x05]));
        assert_eq!(queue.fragment(&mut out), Some((2, 5)));
        assert_eq!(&out[..5], &[1, 0, 6, 0, 5]);
    }

    #[cfg(feature = "hci")]
    #[test]
    fn acl_slots_survive_wrap_and_retire_in_order() {
        let mut queue = DataQueue::new();
        queue.write = usize::MAX;
        queue.clear();
        assert!(!queue.push_acl(true, &[]));
        assert!(!queue.push_acl(true, &[0; 252]));
        for i in 0..ACL_COUNT {
            assert!(queue.push_acl(true, &[i; 251]));
        }
        assert!(!queue.push_acl(true, &[4]));
        assert!(!queue.push(4, &[]));

        // Both DMA slots are in flight across sequence-number wrap.
        let mut out = [0; 251];
        for (seq, byte) in [(255, 0), (0, 1)] {
            assert_eq!(queue.fragment(&mut out), Some((2, 251)));
            assert_eq!(out, [byte; 251]);
            queue.handed(seq);
        }
        assert!(!queue.push_acl(true, &[4]));
        assert!(!queue.acknowledged(0));
        assert!(queue.acknowledged(255));
        assert!(queue.push_acl(true, &[4; 251]));
        assert!(!queue.push_acl(true, &[5]));
        assert!(!queue.acknowledged(255));
        assert!(queue.acknowledged(0));

        assert_eq!(queue.fragment(&mut out), Some((2, 251)));
        assert_eq!(out, [2; 251]);
        queue.handed(1);
        queue.clear();
        assert!(!queue.acknowledged(1));
        assert!(queue.push(4, &[1]));
        assert!(!queue.push_acl(true, &[4]));
    }
}
