//! The two equal-priority radio interrupts form one endpoint. The other
//! endpoint is an exclusive CPU0 foreground handle. Both copy one event at
//! a time with IRQs masked, including the link check and queue update.
use super::{EventPacket, Link, ReceiveError, Received, SendError};
use heapless::Deque;

const CAPACITY: usize = 64;

pub(super) struct Queues {
    #[cfg(any(fm1, test))]
    pub idle: Link,
    pub link: Link,
    rx: Deque<Received, CAPACITY>,
    tx: Deque<(EventPacket, u16), CAPACITY>,
    gap: Option<ReceiveError>,
    sysex: bool,
}

impl Queues {
    const fn new() -> Self {
        Self {
            #[cfg(any(fm1, test))]
            idle: Link::Advertising,
            link: Link::Advertising,
            rx: Deque::new(),
            tx: Deque::new(),
            gap: None,
            sysex: false,
        }
    }

    #[cfg(any(fm1, test))]
    fn transition(&mut self, link: Link) {
        if link == self.idle && matches!(self.link, Link::Connected | Link::Ready) {
            self.rx.clear();
            self.gap = Some(ReceiveError::Disconnected);
        }
        if link != Link::Ready {
            self.tx.clear();
            self.sysex = false;
        }
        self.link = link;
    }

    #[cfg(any(fm1, test))]
    fn incoming(&mut self, event: Received) {
        if self.rx.push_back(event).is_err() {
            self.rx.clear();
            self.gap = Some(ReceiveError::Overrun);
        }
    }

    pub fn receive(&mut self) -> Result<Option<Received>, ReceiveError> {
        match self.gap.take() {
            Some(error) => Err(error),
            None => Ok(self.rx.pop_front()),
        }
    }

    pub fn send(&mut self, packet: EventPacket, timestamp_ms: u32) -> Result<(), SendError> {
        if self.link != Link::Ready {
            return Err(SendError::NotReady);
        }
        let next = sysex_after(packet, self.sysex).ok_or(SendError::InvalidPacket)?;
        let [lo, hi, ..] = timestamp_ms.to_le_bytes();
        self.tx
            .push_back((packet, u16::from_le_bytes([lo, hi & 31])))
            .map_err(|_| SendError::Full)?;
        self.sysex = next;
        Ok(())
    }
}

// Validate at enqueue time. Otherwise the native encoder silently consumes
// malformed events. Real-time bytes may interrupt any SysEx fragment.
fn sysex_after([cin, a, b, c]: EventPacket, open: bool) -> Option<bool> {
    let start = a == 0xf0 || (open && a < 0x80);
    match cin {
        0x2 if matches!(a, 0xf1 | 0xf3) && b < 0x80 => Some(false),
        0x3 if a == 0xf2 && (b | c) < 0x80 => Some(false),
        0x4 if start && (b | c) < 0x80 => Some(true),
        0x5 if a == 0xf6 || (open && a == 0xf7) => Some(false),
        0x6 if start && b == 0xf7 => Some(false),
        0x7 if start && b < 0x80 && c == 0xf7 => Some(false),
        0x8..=0xe if a >> 4 == cin && b < 0x80 && (matches!(cin, 0xc | 0xd) || c < 0x80) => {
            Some(false)
        }
        0xf if a >= 0xf8 => Some(open),
        _ => None,
    }
}

#[cfg(fm1)]
pub(super) fn with<R>(f: impl FnOnce(&mut Queues) -> R) -> R {
    use core::cell::UnsafeCell;
    struct Shared(UnsafeCell<Queues>);
    // SAFETY: accessible only in this function on CPU0. Interrupts are
    // masked before borrowing and restored after the borrow ends. All
    // callers are private, non-reentrant operations on Copy data.
    unsafe impl Sync for Shared {}
    static SHARED: Shared = Shared(UnsafeCell::new(Queues::new()));
    unsafe extern "C" {
        fn fm1_ble_irq_save() -> u32;
        fn fm1_set_icfg(saved: u32);
    }
    // SAFETY: both radio vectors and the non-Send handle run on CPU0.
    let saved = unsafe { fm1_ble_irq_save() };
    // SAFETY: exclusive for the duration of this call as described above.
    let result = f(unsafe { &mut *SHARED.0.get() });
    // SAFETY: restore this core's complete prior state, including nested masks.
    unsafe { fm1_set_icfg(saved) };
    result
}

#[cfg(not(fm1))]
pub(super) fn with<R>(f: impl FnOnce(&mut Queues) -> R) -> R {
    // No radio handle can be constructed on a host.
    f(&mut Queues::new())
}

#[cfg(fm1)]
mod callbacks {
    use super::*;

    #[unsafe(no_mangle)]
    fn fm1_ble_link(connected: u32, subscribed: u32, initiating: u32) {
        with(|q| {
            q.transition(match (connected, subscribed, initiating) {
                (0, _, 0) => q.idle,
                (0, _, _) => Link::Connecting,
                (_, 0, _) => Link::Connected,
                _ => Link::Ready,
            })
        });
    }

    #[unsafe(no_mangle)]
    fn fm1_ble_rx(packet: u32, timestamp_ms: u16, last_timestamp_ms: u16) {
        with(|q| {
            q.incoming(Received {
                packet: packet.to_le_bytes(),
                timestamp_ms,
                last_timestamp_ms,
            })
        });
    }

    #[unsafe(no_mangle)]
    unsafe fn fm1_ble_tx_peek(time_ms: *mut u32) -> u32 {
        with(|q| {
            let Some(&(packet, ms)) = q.tx.front() else {
                return 0;
            };
            // SAFETY: ble_app_midi_peek supplies a writable local uint32_t.
            unsafe { time_ms.write(u32::from(ms)) };
            u32::from_le_bytes(packet)
        })
    }

    #[unsafe(no_mangle)]
    fn fm1_ble_tx_pop() {
        with(|q| {
            q.tx.pop_front();
        });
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
        assert_eq!(q.tx.pop_front(), Some((NOTE, 8191)));
        assert_eq!(q.tx.pop_front(), Some((CLOCK, 0)));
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
