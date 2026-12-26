// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! CPU-only state owned by the radio. No part of this module is visible to DMA.

#![forbid(unsafe_code)]

use super::connection::Pending;
use super::initiating::Attempt;
use super::registers::CYCLES_PER_US;
use super::scanning::Backoff;
use core::cell::Cell;
use heapless::Vec;

// Retain both packets across rejected connection attempts. These are CPU
// copies, so only the bytes supplied by the caller need to be initialized.
// A legacy PDU has a two-byte header, six address bytes, and up to 31 data
// bytes. A single byte holds its length.
type LegacyPdu = Vec<u8, 39, u8>;

pub(super) struct Advertising {
    pub(super) packet: LegacyPdu,
    pub(super) scan_rsp: LegacyPdu,
    pub(super) interval: u16,
}

impl Advertising {
    pub(super) fn new(adv: &[u8], scan_rsp: &[u8], interval: u16) -> Self {
        fn packet(bytes: &[u8]) -> LegacyPdu {
            assert!(bytes.len() >= 8, "missing advertising header or address");
            LegacyPdu::from_slice(bytes).expect("legacy advertising PDU fits in 39 bytes")
        }

        Self {
            packet: packet(adv),
            scan_rsp: packet(scan_rsp),
            interval,
        }
    }
}

// Advertising can advance RXTOG without setting a filled bit. Track the
// latest transition for each slot independently of when its flag arrives.
#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum AdvertisingRx {
    Idle,
    Pending,
    // A complete unflagged SCAN_REQ cannot be a connection request.
    Scanned,
    // A delayed filled bit for this transition only requires cleanup.
    Consumed,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Mode {
    Off,
    // Neither a late interrupt nor a new role can reclaim the DMA arena.
    StopFailed,
    Advertising,
    Connected,
    Scanning,
    Initiating,
}

#[derive(Default)]
pub(super) struct Stats {
    pub(super) events: u32,
    pub(super) rx: u32,
    pub(super) rx_repeat: u32,
    pub(super) rx_error: u32,
    pub(super) tx: u32,
    pub(super) acked: u32,
    pub(super) connects: u32,
    pub(super) late_instant: u32,
    pub(super) isr_max_ticks: u32,
}

// Only time_us needs to update the clock through a shared radio borrow.
// CPU0 serializes foreground and interrupt access in the adapter.
#[derive(Default)]
pub(super) struct Timing {
    clock: Cell<(u32, u32)>,
}

impl Timing {
    pub(super) fn start(&mut self, now: u32) {
        self.clock.set((now, 0));
    }

    pub(super) fn time_us(&self, now: u32) -> u32 {
        let (base, us) = self.clock.get();
        let next = advance_clock(base, us, now);
        self.clock.set(next);
        next.1
    }
}

// Advance by whole microseconds only. Moving the base all the way to
// 'now' would discard up to 23 crystal cycles at each radio event.
fn advance_clock(base: u32, us: u32, now: u32) -> (u32, u32) {
    let delta = now.wrapping_sub(base) / CYCLES_PER_US;
    (
        base.wrapping_add(delta.wrapping_mul(CYCLES_PER_US)),
        us.wrapping_add(delta),
    )
}

/// CPU bookkeeping for one connected TX slot. Only the hardware ownership
/// flag can tell us when to refill it. These states record whether we owe
/// the stack an acknowledgement and whether we already set More Data.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum TxSlot {
    Idle,
    Queued,
    QueuedMore,
}

impl TxSlot {
    /// Retire the previous submission before a callback can restart the link.
    pub(super) fn take_ack(&mut self) -> bool {
        core::mem::replace(self, Self::Idle) != Self::Idle
    }
}

// A slot can finish discovery after the new link resets RXTOG. Track the
// boundary independently for each slot, including unobserved discovery RX.
#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum RxOrigin {
    // No filled flag returned for this slot during handoff.
    Inherited,
    // Returned before the toggle reset. The first slot is still zero.
    Returned,
    // Returned after the reset. The first slot may now be ambiguous.
    Late,
    Connected,
}

// Discovery can leave the first connected slot ambiguous. Track ring
// order separately from per-slot ownership and the peer's sequence bit.
#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum RxOrder {
    Initial,
    // An initial error could belong to either side of the handoff.
    Uncertain,
    Single,
    NeedPair,
    // The slot opposite rx_next already advanced SN. Keep it filled
    // until the other slot tells us whether it was a predecessor.
    Accepted,
    Ordered,
}

pub(super) struct DriverState {
    pub(super) mode: Mode,
    // A callback can stop and restart the same mode. The mode alone cannot
    // tell us whether a DMA slot still belongs to this interrupt.
    pub(super) reconfigured: bool,
    pub(super) in_ble_irq: bool,

    pub(super) adv: Advertising,
    pub(super) adv_rx: [AdvertisingRx; 2],
    pub(super) accepting_request: bool,
    pub(super) rx_origin: [RxOrigin; 2],
    pub(super) scan_ch: u8,
    pub(super) scan_active: bool,
    pub(super) backoff: Backoff,
    pub(super) scan_evts: u32,

    pub(super) attempt: Option<Attempt>,
    pub(super) matched_at: u32,

    pub(super) rx_next: u8,
    pub(super) rx_order: RxOrder,
    pub(super) rx_sn: u8,
    // An event consumes rx_seen. A descriptor may outlive that event, so
    // its contribution stays recorded until the slot returns to the radio.
    pub(super) rx_credited: [bool; 2],
    pub(super) rx_seen: bool,
    pub(super) tx: [TxSlot; 2],

    pub(super) master: bool,
    pub(super) win_wide: bool,
    pub(super) pending: Pending,
    pub(super) sca: u8,
    pub(super) interval: u16,
    pub(super) last_evt: u16,
    pub(super) wide_from: u16,
    pub(super) widening: u16,
}

impl DriverState {
    /// Invalidate the interrupted event even if a callback fails to stop
    /// its link. A later role switch must not retry or reuse the slots.
    pub(super) fn stop(&mut self, request: impl FnOnce() -> bool) {
        self.reconfigured = true;
        self.rx_credited = [false; 2];
        self.rx_seen = false;
        self.accepting_request = false;
        self.attempt = None;
        if self.mode != Mode::StopFailed {
            self.mode = if request() {
                Mode::Off
            } else {
                Mode::StopFailed
            };
        }
    }

    pub(super) const fn new() -> Self {
        Self {
            mode: Mode::Off,
            reconfigured: false,
            in_ble_irq: false,
            rx_next: 0,
            rx_order: RxOrder::Initial,
            rx_sn: 0,
            rx_credited: [false; 2],
            rx_seen: false,
            win_wide: false,
            pending: Pending::new(),
            sca: 0,
            interval: 0,
            last_evt: 0,
            wide_from: 0,
            widening: 0,
            adv: Advertising {
                packet: LegacyPdu::new(),
                scan_rsp: LegacyPdu::new(),
                interval: 0,
            },
            adv_rx: [AdvertisingRx::Idle; 2],
            accepting_request: false,
            rx_origin: [RxOrigin::Inherited; 2],
            tx: [TxSlot::Idle; 2],
            scan_ch: 0,
            scan_active: false,
            backoff: Backoff::new(),
            scan_evts: 0,
            master: false,
            attempt: None,
            matched_at: 0,
        }
    }
}

#[test]
fn each_submitted_packet_is_acknowledged_once_even_with_more_data() {
    let mut slots = [TxSlot::Queued, TxSlot::QueuedMore];
    for slot in &mut slots {
        assert!(slot.take_ack());
        assert_eq!(*slot, TxSlot::Idle);
        assert!(!slot.take_ack());
    }
}

#[test]
fn failed_stop_invalidates_the_event_and_blocks_every_restart() {
    for mode in [
        Mode::Off,
        Mode::Advertising,
        Mode::Scanning,
        Mode::Initiating,
        Mode::Connected,
    ] {
        let mut state = DriverState::new();
        state.mode = mode;
        state.stop(|| false);
        assert_eq!(state.mode, Mode::StopFailed);
        assert!(state.reconfigured);
        state.reconfigured = false;
        let mut retried = false;
        state.stop(|| {
            retried = true;
            true
        });
        assert!(!retried);
        assert_eq!(state.mode, Mode::StopFailed);
        assert!(state.reconfigured);
    }
}

#[test]
fn successful_stop_allows_the_next_role() {
    let mut state = DriverState::new();
    state.mode = Mode::Scanning;
    state.stop(|| true);
    assert_eq!(state.mode, Mode::Off);
    assert!(state.reconfigured);
    state.stop(|| false);
    assert_eq!(state.mode, Mode::StopFailed);
}

#[test]
fn radio_clock_carries_submicrosecond_cycles_across_both_wraps() {
    // The first 23 cycles straddle TIMER4 wrap. The next cycle must
    // complete a microsecond even when the software counter wraps too.
    let base = u32::MAX - 11;
    let (start, us) = advance_clock(base, u32::MAX, 11);
    assert_eq!((start, us), (base, u32::MAX));
    let (start, us) = advance_clock(start, us, 12);
    assert_eq!((start, us), (12, 0));
    assert_eq!(advance_clock(start, us, 71), (60, 2));
}
