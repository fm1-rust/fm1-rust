//! CPU0 must drain a late acknowledgment before issuing a fresh request.
//! Keep the diagnostic status values stable for flash-store-cpu1.

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u32)]
pub(super) enum Peer {
    Inactive = 16,
    Parked,
    StaleAck,
    NoAck,
}

impl Peer {
    /// A verified boot reply survives a failed health check. Even if the
    /// controller looks held, CPU0 must still wait for that worker.
    #[inline(always)]
    pub(super) fn acquire(
        live: u32,
        running: impl FnOnce() -> bool,
        mut acknowledged: impl FnMut(bool) -> bool,
        request: impl FnOnce(),
    ) -> Self {
        if live == 0 && !running() {
            return Self::Inactive;
        }
        if !acknowledged(false) {
            return Self::StaleAck;
        }
        request();
        if acknowledged(true) {
            Self::Parked
        } else {
            Self::NoAck
        }
    }

    #[inline(always)]
    pub(super) fn ready(self) -> bool {
        matches!(self, Self::Inactive | Self::Parked)
    }

    // A timeout after publication still requires withdrawing the request.
    #[inline(always)]
    pub(super) fn requested(self) -> bool {
        matches!(self, Self::Parked | Self::NoAck)
    }
}

#[cfg(any(test, kani))]
fn check(live: u32, running: bool, idle: bool, ack: bool) {
    use core::cell::Cell;

    let published = Cell::new(false);
    let mut drained = false;
    let mut waited = false;
    let peer = Peer::acquire(
        live,
        || running,
        |want_ack| {
            assert_eq!(want_ack, drained);
            assert_eq!(want_ack, published.get());
            assert!(!waited);
            if want_ack {
                waited = true;
                ack
            } else {
                drained = true;
                idle
            }
        },
        || assert!(!published.replace(true)),
    );
    let published = published.get();
    let active = live != 0 || running;
    assert_eq!(published, active && idle);
    assert_eq!(peer.requested(), published);
    assert_eq!(peer.ready(), !active || (idle && ack));
    assert_eq!(drained, active);
    assert_eq!(waited, published);
}

#[cfg(test)]
#[test]
fn timeout_and_success_paths() {
    for bits in 0..16 {
        check(bits & 1, bits & 2 != 0, bits & 4 != 0, bits & 8 != 0);
    }
}

#[cfg(kani)]
#[kani::proof]
fn live_peer_requires_a_fresh_ack() {
    check(kani::any(), kani::any(), kani::any(), kani::any());
}
