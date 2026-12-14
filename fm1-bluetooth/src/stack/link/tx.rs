// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Transmit queues for one connection. Link control traffic takes priority
//! over data, even between fragments of a single L2CAP frame.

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

    pub(super) fn pop(&mut self) -> Option<&[u8]> {
        self.count = self.count.checked_sub(1)?;
        let index = usize::from(self.read);
        self.read = self.read.wrapping_add(1) % CONTROL_SLOTS;
        Some(&self.slots[index][..usize::from(self.lengths[index])])
    }
}

/// Store complete L2CAP frames in a byte ring. Cursors count bytes modulo
/// the machine word. Since 1024 divides that modulus, wrapping the cursor
/// also preserves its physical position in the ring.
pub(super) struct DataQueue {
    ring: [u8; CAPACITY],
    read: usize,
    write: usize,
    offset: usize,
}

impl DataQueue {
    pub(super) const fn new() -> Self {
        Self {
            ring: [0; CAPACITY],
            read: 0,
            write: 0,
            offset: 0,
        }
    }

    pub(super) fn clear(&mut self) {
        self.read = self.write;
        self.offset = 0;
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
        // Reserve both the header and payload before writing any bytes.
        // This includes a zero-length frame, which still needs its header.
        if data.len().saturating_add(HEADER) > self.available() {
            return false;
        }
        let len = u16::try_from(data.len()).expect("frame fits in the 1 KiB ring");
        let header = len.to_le_bytes().into_iter().chain(cid.to_le_bytes());
        for byte in header.chain(data.iter().copied()) {
            self.ring[self.write % CAPACITY] = byte;
            self.write = self.write.wrapping_add(1);
        }
        true
    }

    /// Return the LLID and fragment length. The first fragment carries the
    /// L2CAP header (LLID 2). Continuations use LLID 1. Keep the read cursor
    /// on the header until the final fragment so a new frame cannot reuse it.
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "offset advances by at most the bytes remaining in one complete frame"
    )]
    pub(super) fn fragment(&mut self, out: &mut [u8]) -> Option<(u8, usize)> {
        if self.is_empty() || out.is_empty() {
            return None;
        }
        let length = u16::from_le_bytes([
            self.ring[self.read % CAPACITY],
            self.ring[self.read.wrapping_add(1) % CAPACITY],
        ]);
        let total = usize::from(length) + HEADER;
        let count = out.len().min(total - self.offset);
        let llid = if self.offset == 0 { 2 } else { 1 };
        let start = self.read.wrapping_add(self.offset);
        for (i, byte) in out[..count].iter_mut().enumerate() {
            *byte = self.ring[start.wrapping_add(i) % CAPACITY];
        }
        self.offset += count;
        if self.offset == total {
            self.read = self.read.wrapping_add(total);
            self.offset = 0;
        }
        Some((llid, count))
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
}
