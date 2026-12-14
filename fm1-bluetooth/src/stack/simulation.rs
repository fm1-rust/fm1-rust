//! Synchronous peer at the link layer boundary, following the fake baseband
//! in fm1-base's tests/bt/ble_central_test.c and ble_stack_test.c.
//!
//! The real stack still handles connection state, L2CAP, ATT, and MIDI.
//! Only the radio, time source, and foreground callbacks are simulated.

use super::{baseband::*, gatt, host, link, scan};
use alloc::vec::Vec;
use core::cell::{Cell, RefCell};
use std::sync::{Mutex, MutexGuard};

#[derive(Debug, PartialEq)]
pub(super) enum Event {
    Link(u32, u32, u32),
    Midi([u8; 4], u16, u16),
}

std::thread_local! {
    static EVENTS: RefCell<Vec<Event>> = const { RefCell::new(Vec::new()) };
    static OUTGOING: Cell<Option<(u32, u32)>> = const { Cell::new(None) };
}

// A thread-local event log alone would still leave the stack globals shared.
// Hold the lock from initialization through the final callback of each test.
pub(super) struct Peer(MutexGuard<'static, ()>);

impl Peer {
    pub(super) fn new() -> Self {
        static RADIO: Mutex<()> = Mutex::new(());
        let guard = RADIO.lock().expect("another radio test panicked");
        EVENTS.take();
        OUTGOING.set(None);
        let address = [0xcd, 0xab, 3, 4, 5, 0xc0];
        // SAFETY: Only this peer can access the stack. Initialization copies
        // the six address bytes and no interrupt can run on the host.
        unsafe {
            scan::bscan.r = 0;
            scan::bscan.w = 0;
            gatt::ble_gattc_reset();
            host::ble_init(address.as_ptr(), 1);
        }
        Self(guard)
    }

    pub(super) fn rx(&mut self, packet: &[u8]) {
        assert!(packet.len() >= 2);
        let len = u16::try_from(packet.len()).expect("link packet length");
        // SAFETY: The input includes the header and remains live until the
        // synchronous receiver returns. The peer owns the stack.
        unsafe { link::ble_ll_hw_rx(packet.as_ptr(), len) };
    }

    pub(super) fn tx(&mut self) -> Vec<u8> {
        // Two link header octets plus at most 255 payload and MIC octets.
        let mut packet = [0; 257];
        // SAFETY: The peer owns the stack and provides a full output buffer.
        let n = unsafe { link::ble_ll_hw_tx(packet.as_mut_ptr()) };
        if n != 0 {
            // SAFETY: Acknowledge this packet exactly once before the next.
            unsafe { link::ble_ll_hw_tx_acked() };
        }
        packet[..usize::from(n)].to_vec()
    }

    pub(super) fn events(&mut self) -> Vec<Event> {
        EVENTS.take()
    }

    pub(super) fn send(&mut self, message: [u8; 4], timestamp_ms: u32) {
        assert!(OUTGOING.get().is_none());
        OUTGOING.set(Some((u32::from_le_bytes(message), timestamp_ms)));
    }
}

pub(crate) fn fm1_ble_link(connected: u32, subscribed: u32, initiating: u32) {
    EVENTS.with_borrow_mut(|events| events.push(Event::Link(connected, subscribed, initiating)));
}

pub(crate) fn fm1_ble_rx(packet: u32, time_ms: u16, last_ms: u16) {
    EVENTS
        .with_borrow_mut(|events| events.push(Event::Midi(packet.to_le_bytes(), time_ms, last_ms)));
}

pub(crate) unsafe fn fm1_ble_tx_peek(time: *mut u32) -> u32 {
    let Some((packet, timestamp)) = OUTGOING.get() else {
        return 0;
    };
    // SAFETY: ble_app_midi_peek passes a live output slot for the timestamp.
    unsafe { time.write(timestamp) };
    packet
}

pub(crate) fn fm1_ble_tx_pop() {
    assert!(OUTGOING.take().is_some());
}

pub(crate) fn fm1_ble_pairing_allowed() -> i32 {
    0
}

pub(super) fn ble_hw_time_us() -> u32 {
    1_000_000
}

pub(super) unsafe fn ble_hw_rand(out: *mut u8, len: u8) {
    // Use a fixed valid access address for repeatable connection requests.
    let bytes = 0x5065_4a6b_u32.to_le_bytes();
    for i in 0..usize::from(len) {
        // SAFETY: The caller provides len writable bytes.
        unsafe { out.add(i).write(bytes[i % bytes.len()]) };
    }
}

// Connection events are delivered explicitly by the peer. No hardware
// register writes or asynchronous callbacks run during these requests.
pub(super) fn ble_hw_adv_start(_: *const ble_hw_adv) {}
pub(super) fn ble_hw_adv_stop() {}
pub(super) fn ble_hw_scan_start(_: *const ble_hw_scan) {}
pub(super) fn ble_hw_scan_stop() {}
pub(super) fn ble_hw_init_start(_: *const ble_hw_init) {}
pub(super) fn ble_hw_init_stop() {}
pub(super) fn ble_hw_conn_start(_: *const ble_hw_conn) {}
pub(super) fn ble_hw_conn_stop() {}
pub(super) fn ble_hw_conn_update(_: *const ble_hw_conn_upd) {}
pub(super) fn ble_hw_chmap_update(_: *const u8, _: u16) {}
pub(super) fn ble_hw_set_lengths(_: u8, _: u8) {}
pub(super) fn ble_hw_tx_kick() {}
