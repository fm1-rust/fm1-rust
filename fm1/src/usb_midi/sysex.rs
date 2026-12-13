//! USB-MIDI 1.0 System Exclusive framing on the FM-1's single cable.

use super::EventPacket;

/// Assemble one cable-zero SysEx message in place. Capacity includes F0 and F7.
///
/// Feed every packet in order. A different cable or a separately packetized
/// real-time event leaves a partial message intact. Invalid data, overflow,
/// and other messages on this cable discard it. A new F0 always starts over.
#[derive(Debug)]
pub struct SysEx<const N: usize> {
    bytes: [u8; N],
    len: usize,
}

impl<const N: usize> Default for SysEx<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> SysEx<N> {
    /// Start with an empty receive buffer.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            bytes: [0; N],
            len: 0,
        }
    }

    /// Discard a partial message, for instance when the USB session changes.
    pub fn reset(&mut self) {
        self.len = 0;
    }

    /// Return a complete frame including F0 and F7 on the final packet only.
    pub fn push(&mut self, packet: EventPacket) -> Option<&[u8]> {
        let count = match packet[0] {
            4 | 7 => 3,
            5 => 1,
            6 => 2,
            0x10..=0xff => return None,
            0xf if packet[1] >= 0xf8 => return None,
            _ => {
                self.reset();
                return None;
            }
        };
        // Take the partial length first so every rejection drops the frame.
        let previous = core::mem::take(&mut self.len);
        let data = &packet[1..=count];
        let start = data[0] == 0xf0;
        if !start && previous == 0 {
            return None;
        }
        let offset = if start { 0 } else { previous };
        let end = packet[0] != 4;
        let payload = &data[usize::from(start)..];
        let payload = if end {
            payload.strip_suffix(&[0xf7])?
        } else {
            payload
        };
        if payload.iter().any(|&byte| byte >= 0x80) {
            return None;
        }
        let len = offset.checked_add(data.len())?;
        self.bytes.get_mut(offset..len)?.copy_from_slice(data);
        if end {
            Some(&self.bytes[..len])
        } else {
            self.len = len;
            None
        }
    }
}

/// Hold one outgoing cable-zero SysEx frame across nonblocking USB polls.
///
/// Encode directly into the transmitter's storage with [`Self::try_encode`].
/// Capacity includes F0 and F7. Use [`SysExPackets`] instead when the frame
/// already lives in a buffer that can stay borrowed until the last packet.
#[derive(Debug)]
pub struct SysExTx<const N: usize> {
    bytes: [u8; N],
    start: usize,
    end: usize,
}

impl<const N: usize> Default for SysExTx<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> SysExTx<N> {
    /// Start with an empty transmit buffer.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            bytes: [0; N],
            start: 0,
            end: 0,
        }
    }

    /// Discard any pending reply when the USB session changes.
    pub fn reset(&mut self) {
        self.start = 0;
        self.end = 0;
    }

    /// Is any part of a frame still waiting for the endpoint?
    #[must_use]
    pub fn pending(&self) -> bool {
        self.start < self.end
    }

    /// Has the endpoint accepted F0 but not F7? While true, only real-time
    /// events may interrupt this frame on the same cable.
    #[must_use]
    pub fn frame_open(&self) -> bool {
        self.start != 0 && self.pending()
    }

    /// Queue one frame. The callback writes the complete frame into the
    /// beginning of the buffer and returns its byte count, including F0 and F7.
    ///
    /// Returns false without invoking the callback while a frame is pending.
    /// An excessive count or invalid frame returns false and queues nothing.
    #[must_use]
    pub fn try_encode(&mut self, encode: impl FnOnce(&mut [u8; N]) -> usize) -> bool {
        if self.pending() {
            return false;
        }
        let len = encode(&mut self.bytes);
        if self.bytes.get(..len).and_then(SysExPackets::new).is_none() {
            return false;
        }
        self.start = 0;
        self.end = len;
        true
    }

    /// Offer one batch and advance by the number of packets accepted.
    /// A busy endpoint returns zero. Retry on the next USB service pass.
    pub fn send_with(
        &mut self,
        buffer: &mut [EventPacket],
        send: impl FnOnce(&[EventPacket]) -> usize,
    ) -> usize {
        // The whole frame was validated before its first packet. Only the
        // final packet can be shorter than three MIDI bytes.
        let mut packets = SysExPackets::from_suffix(&self.bytes[self.start..self.end]);
        let sent = packets.send_with(buffer, send);
        self.start = self
            .start
            .saturating_add(sent.saturating_mul(3))
            .min(self.end);
        sent
    }
}

/// Packetize a borrowed cable-zero SysEx frame without allocating.
///
/// Use the iterator for an infallible sink. For a nonblocking USB endpoint,
/// use [`Self::send_with`] to retry exactly the unsent suffix.
#[derive(Clone, Debug)]
pub struct SysExPackets<'a> {
    chunks: core::slice::Chunks<'a, u8>,
}

impl<'a> SysExPackets<'a> {
    /// Validate F0, seven-bit payload bytes, and F7 before emitting any data.
    #[must_use]
    pub fn new(frame: &'a [u8]) -> Option<Self> {
        let payload = frame.strip_prefix(&[0xf0])?.strip_suffix(&[0xf7])?;
        payload
            .iter()
            .all(|&b| b < 128)
            .then(|| Self::from_suffix(frame))
    }

    fn from_suffix(bytes: &'a [u8]) -> Self {
        Self {
            chunks: bytes.chunks(3),
        }
    }

    /// Offer at most one buffer of packets. The callback reports how many
    /// leading packets it accepted. A busy endpoint returns zero. The number
    /// consumed is bounded by the offered count.
    pub fn send_with(
        &mut self,
        buffer: &mut [EventPacket],
        send: impl FnOnce(&[EventPacket]) -> usize,
    ) -> usize {
        let count = self.len().min(buffer.len());
        if count == 0 {
            return 0;
        }
        for (slot, packet) in buffer.iter_mut().zip(self.clone()) {
            *slot = packet;
        }
        let sent = send(&buffer[..count]).min(count);
        if let Some(last) = sent.checked_sub(1) {
            self.chunks.nth(last);
        }
        sent
    }
}

impl Iterator for SysExPackets<'_> {
    type Item = EventPacket;

    fn next(&mut self) -> Option<Self::Item> {
        let chunk = self.chunks.next()?;
        let cin = if self.chunks.len() == 0 {
            [0, 5, 6, 7][chunk.len()]
        } else {
            4
        };
        let mut packet = [cin, 0, 0, 0];
        packet[1..][..chunk.len()].copy_from_slice(chunk);
        Some(packet)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.chunks.size_hint()
    }
}

impl ExactSizeIterator for SysExPackets<'_> {}
impl core::iter::FusedIterator for SysExPackets<'_> {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endings_padding_and_interleaved_cables() {
        for (wire, last) in [
            (&[0xf0, 0xf7][..], [6, 0xf0, 0xf7, 0]),
            (&[0xf0, 1, 0xf7], [7, 0xf0, 1, 0xf7]),
            (&[0xf0, 1, 2, 0xf7], [5, 0xf7, 0, 0]),
            (&[0xf0, 1, 2, 3, 0xf7], [6, 3, 0xf7, 0]),
        ] {
            let mut rx = SysEx::<5>::new();
            let mut packets = SysExPackets::new(wire).expect("valid frame");
            if packets.len() > 1 {
                assert_eq!(rx.push(packets.next().expect("start")), None);
                assert_eq!(rx.push([0xf, 0xf8, 0, 0]), None);
                assert_eq!(rx.push([0x15, 0xf7, 0, 0]), None);
            }
            assert_eq!(packets.next(), Some(last));
            assert_eq!(rx.push(last), Some(wire));
            assert_eq!(packets.next(), None);
        }
    }

    #[test]
    fn discard_partial_invalid_and_oversized_messages() {
        let mut rx = SysEx::<4>::new();
        for invalid in [
            [4, 3, 4, 5],
            [4, 3, 0xf7, 0],
            [9, 0x90, 60, 1],
            [6, 1, 2, 0],
            [7, 0x80, 1, 0xf7],
        ] {
            rx.push([4, 0xf0, 1, 2]);
            assert_eq!(rx.push(invalid), None);
            assert_eq!(rx.push([5, 0xf7, 0, 0]), None);
        }
        rx.push([4, 0xf0, 1, 2]);
        rx.reset();
        assert_eq!(rx.push([5, 0xf7, 0, 0]), None);
        rx.push([4, 0xf0, 1, 2]);
        assert_eq!(rx.push([6, 0xf0, 0xf7, 0]), Some(&[0xf0, 0xf7][..]));
        assert!(SysEx::<0>::new().push([6, 0xf0, 0xf7, 0]).is_none());
        for bad in [
            &[][..],
            &[0xf0],
            &[1, 0xf7],
            &[0xf0, 0x80, 0xf7],
            &[0xf0, 0xf7, 0xf7],
        ] {
            assert!(SysExPackets::new(bad).is_none());
        }
    }

    #[test]
    fn partial_writes_retry_only_unaccepted_packets() {
        let mut wire = [42; 100];
        wire[0] = 0xf0;
        wire[99] = 0xf7;
        let mut tx = SysExPackets::new(&wire).expect("valid frame");
        let mut rx = SysEx::<100>::new();
        let mut buffer = [[0; 4]; 16];
        assert_eq!(tx.send_with(&mut buffer, |_| 0), 0);
        assert_eq!(tx.len(), 34);
        let mut complete = false;
        while tx.len() != 0 {
            tx.send_with(&mut buffer, |packets| {
                let n = packets.len().min(7);
                for &p in &packets[..n] {
                    assert!(!complete);
                    if let Some(frame) = rx.push(p) {
                        assert_eq!(frame, wire);
                        complete = true;
                    }
                }
                n
            });
        }
        assert!(complete);
        assert_eq!(tx.send_with(&mut buffer, |_| unreachable!()), 0);
    }

    #[test]
    fn owned_frame_survives_busy_and_partial_writes() {
        let mut tx = SysExTx::<8>::new();
        let mut batch = [[0; 4]; 2];
        assert!(tx.try_encode(|bytes| {
            *bytes = [0xf0, 1, 2, 3, 4, 5, 6, 0xf7];
            bytes.len()
        }));
        assert!(tx.pending());
        assert_eq!(tx.send_with(&mut [], |_| unreachable!()), 0);
        assert_eq!(tx.send_with(&mut batch, |_| 0), 0);
        assert!(!tx.frame_open());
        assert!(!tx.try_encode(|_| unreachable!()));
        assert_eq!(tx.send_with(&mut batch, |_| 1), 1);
        assert_eq!(batch, [[4, 0xf0, 1, 2], [4, 3, 4, 5]]);
        assert!(tx.frame_open());
        assert!(!tx.try_encode(|_| unreachable!()));
        assert_eq!(tx.send_with(&mut batch, |_| 0), 0);
        assert!(tx.frame_open());
        assert_eq!(tx.send_with(&mut batch[..1], |_| usize::MAX), 1);
        assert_eq!(batch[0], [4, 3, 4, 5]);
        assert!(tx.frame_open());
        assert_eq!(tx.send_with(&mut batch, |_| usize::MAX), 1);
        assert_eq!(batch[0], [6, 6, 0xf7, 0]);
        assert!(!tx.frame_open());
        assert!(!tx.pending());
        assert_eq!(tx.send_with(&mut batch, |_| unreachable!()), 0);
    }

    #[test]
    fn owned_frame_rejects_invalid_data_and_resets_on_disconnect() {
        let mut tx = SysExTx::<4>::default();
        let mut batch = [[0; 4]; 1];
        assert!(!SysExTx::<0>::new().try_encode(|_| 0));
        assert!(!tx.try_encode(|_| usize::MAX));
        assert!(!tx.try_encode(|bytes| {
            *bytes = [0xf0, 0x80, 0, 0xf7];
            bytes.len()
        }));
        assert_eq!(tx.send_with(&mut batch, |_| unreachable!()), 0);
        assert!(tx.try_encode(|bytes| {
            *bytes = [0xf0, 1, 2, 0xf7];
            bytes.len()
        }));
        assert_eq!(tx.send_with(&mut batch, |_| 1), 1);
        assert!(tx.frame_open());
        tx.reset();
        assert!(!tx.pending());
        assert!(!tx.frame_open());
        assert_eq!(tx.send_with(&mut batch, |_| unreachable!()), 0);
        assert!(tx.try_encode(|bytes| {
            bytes[..3].copy_from_slice(&[0xf0, 3, 0xf7]);
            3
        }));
        assert_eq!(tx.send_with(&mut batch, |_| 1), 1);
        assert_eq!(batch[0], [7, 0xf0, 3, 0xf7]);
        assert!(!tx.pending());
    }
}
