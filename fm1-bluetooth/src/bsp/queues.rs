//! The two equal-priority radio interrupts form one endpoint. The other
//! endpoint is an exclusive CPU0 foreground handle. The radio driver masks
//! its interrupts while the foreground checks the link and updates a queue.

use super::{EventPacket, Link, ReceiveError, Received, SendError};
use heapless::Deque;

const CAPACITY: usize = 64;

// The whole device is one static. Give its initial state a zero tag so
// empty queues and packet buffers live in BSS without a flash image.
#[derive(Default)]
#[repr(u8)]
enum Gap {
    #[default]
    None,
    Error(ReceiveError),
}

pub(crate) struct Queues {
    pub(crate) idle: Link,
    pub(crate) link: Link,
    rx: Deque<Received, CAPACITY>,
    tx: Deque<(EventPacket, u16), CAPACITY>,
    gap: Gap,
    sysex: bool,
}

impl Queues {
    pub(crate) const fn new() -> Self {
        Self {
            idle: Link::Advertising,
            link: Link::Advertising,
            rx: Deque::new(),
            tx: Deque::new(),
            gap: Gap::None,
            sysex: false,
        }
    }

    pub(crate) fn transition(&mut self, link: Link) {
        if self.link == Link::StopFailed {
            return;
        }
        if (link == self.idle || link == Link::StopFailed)
            && matches!(self.link, Link::Connected | Link::Ready)
        {
            self.rx.clear();
            self.gap = Gap::Error(ReceiveError::Disconnected);
        }
        if link != Link::Ready {
            self.tx.clear();
            self.sysex = false;
        }
        self.link = link;
    }

    pub(crate) fn incoming(&mut self, event: Received) {
        if self.rx.push_back(event).is_err() {
            self.rx.clear();
            self.gap = Gap::Error(ReceiveError::Overrun);
        }
    }

    pub(crate) fn peek(&self) -> Option<(EventPacket, u32)> {
        let &(packet, ms) = self.tx.front()?;
        Some((packet, u32::from(ms)))
    }

    pub(crate) fn pop(&mut self) {
        self.tx.pop_front();
    }

    pub(super) fn receive(&mut self) -> Result<Option<Received>, ReceiveError> {
        match core::mem::take(&mut self.gap) {
            Gap::Error(error) => Err(error),
            Gap::None => Ok(self.rx.pop_front()),
        }
    }

    pub(super) fn send(&mut self, packet: EventPacket, timestamp_ms: u32) -> Result<(), SendError> {
        if self.link != Link::Ready {
            return Err(SendError::NotReady);
        }
        let next = crate::midi::sysex_after(packet, self.sysex).ok_or(SendError::InvalidPacket)?;
        let [lo, hi, ..] = timestamp_ms.to_le_bytes();
        self.tx
            .push_back((packet, u16::from_le_bytes([lo, hi & 31])))
            .map_err(|_| SendError::Full)?;
        self.sysex = next;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOTE: EventPacket = [9, 0x92, 60, 100];
    const CLOCK: EventPacket = [0xf, 0xf8, 0, 0];
    const START: EventPacket = [4, 0xf0, 0x7d, 7];
    const END: EventPacket = [6, 1, 0xf7, 0];
    const EVENT: Received = Received {
        packet: NOTE,
        timestamp_ms: 8191,
        last_timestamp_ms: 2,
    };

    #[test]
    fn central_cancellation_and_link_loss_are_distinct() {
        let mut q = Queues::new();
        q.idle = Link::Scanning;
        q.transition(Link::Scanning);
        q.transition(Link::Connecting);
        q.transition(Link::Scanning);
        assert_eq!(q.receive(), Ok(None));
        q.transition(Link::Connected);
        q.transition(Link::Ready);
        q.incoming(EVENT);
        assert_eq!(q.send(NOTE, 10), Ok(()));
        q.transition(Link::Scanning);
        assert!(q.tx.is_empty());
        assert_eq!(q.receive(), Err(ReceiveError::Disconnected));
        assert_eq!(q.receive(), Ok(None));
    }

    #[test]
    fn failed_stop_discards_both_queues_and_prevents_reconnection() {
        let mut q = Queues::new();
        q.transition(Link::Ready);
        assert_eq!(q.send(START, 10), Ok(()));
        q.incoming(EVENT);
        q.transition(Link::StopFailed);
        assert_eq!(q.peek(), None);
        assert!(!q.sysex);
        assert_eq!(q.receive(), Err(ReceiveError::Disconnected));
        assert_eq!(q.receive(), Ok(None));

        q.transition(Link::Advertising);
        q.transition(Link::Ready);
        assert_eq!(q.link, Link::StopFailed);
        assert_eq!(q.send(NOTE, 11), Err(SendError::NotReady));
    }

    #[test]
    fn subscription_gates_notifications_only() {
        let mut q = Queues::new();
        assert_eq!(q.send(NOTE, 0), Err(SendError::NotReady));
        q.transition(Link::Connected);
        q.incoming(EVENT);
        assert_eq!(q.send(NOTE, 0), Err(SendError::NotReady));
        q.transition(Link::Ready);
        assert_eq!(q.receive(), Ok(Some(EVENT)));
        assert_eq!(q.receive(), Ok(None));
        assert_eq!(q.send(NOTE, u32::MAX), Ok(()));
        assert_eq!(q.send(CLOCK, 8192), Ok(()));
        assert_eq!(q.peek(), Some((NOTE, 8191)));
        assert_eq!(q.peek(), Some((NOTE, 8191)));
        q.pop();
        assert_eq!(q.peek(), Some((CLOCK, 0)));
        q.pop();
        assert_eq!(q.peek(), None);
    }

    #[test]
    fn a_new_subscription_or_link_never_inherits_transmit_data() {
        let mut q = Queues::new();
        q.transition(Link::Ready);
        assert_eq!(q.send(START, 10), Ok(()));
        q.transition(Link::Connected);
        q.transition(Link::Ready);
        assert!(q.tx.is_empty());
        assert_eq!(q.send(END, 11), Err(SendError::InvalidPacket));
        assert_eq!(q.send(NOTE, 12), Ok(()));
        q.incoming(EVENT);
        q.transition(Link::Advertising);
        q.transition(Link::Connected);
        q.incoming(Received {
            packet: CLOCK,
            ..EVENT
        });
        assert!(q.tx.is_empty());
        assert_eq!(q.receive(), Err(ReceiveError::Disconnected));
        assert_eq!(
            q.receive(),
            Ok(Some(Received {
                packet: CLOCK,
                ..EVENT
            }))
        );
        assert_eq!(q.receive(), Ok(None));
    }

    #[test]
    fn report_overrun_before_new_data() {
        let mut q = Queues::new();
        q.transition(Link::Connected);
        for _ in 0..=CAPACITY {
            q.incoming(EVENT);
        }
        q.incoming(EVENT);
        assert_eq!(q.receive(), Err(ReceiveError::Overrun));
        assert_eq!(q.receive(), Ok(Some(EVENT)));
        assert_eq!(q.receive(), Ok(None));
    }

    #[test]
    fn full_queue_does_not_advance_sysex_state() {
        let mut q = Queues::new();
        q.transition(Link::Ready);
        assert_eq!(q.send(START, 0), Ok(()));
        for _ in 1..CAPACITY {
            assert_eq!(q.send(CLOCK, 0), Ok(()));
        }
        assert_eq!(q.send(END, 1), Err(SendError::Full));
        assert_eq!(q.tx.pop_front(), Some((START, 0)));
        assert_eq!(q.send(END, 2), Ok(()));
        assert_eq!(q.tx.back(), Some(&(END, 2)));
        assert_eq!(q.send(END, 3), Err(SendError::InvalidPacket));
    }

    #[test]
    fn reject_invalid_events_before_the_encoder() {
        let mut q = Queues::new();
        q.transition(Link::Ready);
        for invalid in [
            [0; 4],
            [0x19, 0x90, 60, 100],
            [9, 0x80, 60, 100],
            [9, 0x90, 128, 0],
            [0xf, 0x90, 0, 0],
            [4, 0xf0, 1, 0xf7],
            END,
        ] {
            assert_eq!(q.send(invalid, 0), Err(SendError::InvalidPacket));
        }
        assert!(q.tx.is_empty());
        for valid in [
            [2, 0xf1, 0, 0],
            [3, 0xf2, 0, 0],
            [5, 0xf6, 0, 0],
            [0xc, 0xc2, 42, 0],
            [7, 0xf0, 0x7d, 0xf7],
            START,
            CLOCK,
            [4, 1, 2, 3],
            [5, 0xf7, 0, 0],
        ] {
            assert_eq!(q.send(valid, 0), Ok(()));
        }
    }
}
