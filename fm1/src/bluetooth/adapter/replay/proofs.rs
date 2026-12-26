// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Bounded BLE receive histories over the real RAM descriptors and callbacks.
//!
//! The producer finishes a slot before publishing it and never overwrites
//! a held slot. It alternates slots, so a full ring points to the oldest
//! completion. Only the producer runs between drains. These harnesses do
//! not model concurrent DMA, RF timing, or whether the peer observed an ACK.
//!
//! Each drain has at most two reports and one final empty selection.
//! Compare at most two bytes at a time to keep the same unwind bound.
//! No harness calls the channel programmer or the advertising poll loop.

use super::*;
use crate::bluetooth::connection::take_event;
use crate::bluetooth::state::{AdvertisingRx, RxOrder, RxOrigin};

// Begin at the reachable boundary immediately after a good SN 0 and
// an inherited error. A second SN 0 is now a repeat. The real drain
// must credit it even though the peer may never send the partner.
#[kani::proof]
#[kani::stub(dma::rx_pdu, proof_pdu)]
#[kani::unwind(3)]
fn rx_event_accounting() {
    run(|radio, device| {
        connected(radio);
        radio.state.rx_order = RxOrder::NeedPair;
        radio.state.rx_origin = [RxOrigin::Connected; 2];
        radio.state.rx_sn = 1;
        let previous: u16 = kani::any();
        radio.state.last_evt = previous;
        let mut counter = previous.wrapping_add(1);
        history_fill(0, 1, 0, 1);
        history_publish(radio, device, 0);
        assert!(radio.state.rx_seen);
        assert_eq!(radio.state.rx_credited, [true, false]);

        // Interrupts with the old counter cannot consume new activity.
        // Allow the partner to arrive in this event or a later one.
        assert_eq!(take_event(&mut radio.state, counter), None);
        let boundary: bool = kani::any();
        if boundary {
            let next = counter.wrapping_add(1);
            assert_eq!(take_event(&mut radio.state, next), Some((counter, true)));
            counter = next;
        }

        // A second drain sees the identical filled slot. It must neither
        // lose the first credit nor create a second one after retirement.
        // SAFETY: run holds the unchanged fixture through the quiet IRQ.
        unsafe { dma::receive(radio, device) };
        assert_eq!(radio.state.rx_seen, !boundary);
        let partner: bool = kani::any();
        if partner {
            history_fill(1, 9, 0, 4);
            history_publish(radio, device, 1);
            assert_eq!(radio.state.rx_credited, [false; 2]);
            assert_eq!((radio.stats.rx_repeat, radio.stats.rx_error), (1, 1));
        }
        let next = counter.wrapping_add(1);
        assert_eq!(
            take_event(&mut radio.state, next),
            Some((counter, !boundary))
        );
        assert_eq!(take_event(&mut radio.state, next), None);
        assert_eq!(
            take_event(&mut radio.state, next.wrapping_add(1)),
            Some((next, false))
        );
        assert_eq!(radio.state.rx_sn, 1);
        assert!(device.stack.data.is_empty());
        kani::cover!(boundary && !partner);
        kani::cover!(boundary && partner && previous == u16::MAX);
        kani::cover!(!boundary && partner);
    });
}

// A lone matching SN 1 is deliverable even if slot 1 hides an older
// completion. The callback can replace both slots. In that case the
// old drain must neither release them nor scan them for event credit.
#[kani::proof]
#[kani::stub(dma::rx_pdu, proof_pdu)]
#[kani::unwind(3)]
fn rx_callback_restart() {
    run(|radio, device| {
        connected(radio);
        radio.state.rx_order = RxOrder::NeedPair;
        radio.state.rx_origin = [RxOrigin::Connected; 2];
        radio.state.rx_sn = 1;
        let byte: u8 = kani::any();
        let restart: bool = kani::any();
        if restart {
            device.stack.action = Action::RestartOnReceive;
        }
        history_fill(0, 0x010a, byte, 1);
        history_publish(radio, device, 0);
        assert_eq!(device.stack.first_bytes.as_slice(), &[byte]);
        assert_eq!(radio.state.reconfigured, restart);
        // SAFETY: The sole producer remains idle after callback return.
        assert_eq!(unsafe { BB.block.cb.rxbufcntl }, [1, u8::from(restart)]);
        assert_eq!(radio.state.rx_credited, [!restart, false]);
        assert_eq!(radio.state.rx_seen, !restart);
        kani::cover!(restart);
        kani::cover!(!restart);
    });
}

// An already delivered copy in 0 can be older or younger than its
// partner. If the partner repeats it, the pair owes one repeat, no
// second callback, and credit only for the newly visible descriptor.
fn accepted_retirement(earlier: bool, damaged: bool) {
    run(|radio, device| {
        connected(radio);
        radio.state.rx_order = RxOrder::Accepted;
        radio.state.rx_origin = [RxOrigin::Connected; 2];
        radio.state.rx_next = 1;
        radio.state.rx_sn = 1;
        radio.state.rx_credited = [true, false];
        let byte: u8 = kani::any();
        history_fill(0, 0x0102, byte, 1);
        history_fill(1, 0x0102, byte, if damaged { 4 } else { 1 });
        // SAFETY: Initialize the two stable reports before calling the
        // driver. RXTOG names the oldest slot in this full ring.
        unsafe {
            BB.block.cb.rxtog = u16::from(earlier);
            BB.block.cb.rxbufcntl = [1, 1];
            dma::receive(radio, device);
            assert_eq!({ BB.block.cb.rxbufcntl }, [0, 0]);
        }
        assert_eq!(radio.state.rx_credited, [false; 2]);
        assert_eq!(radio.state.rx_seen, !damaged);
        assert_eq!(radio.stats.rx_error, u32::from(damaged));
        assert_eq!(radio.stats.rx_repeat, u32::from(!damaged));
        assert_eq!(radio.state.rx_next, u8::from(earlier));
        assert_eq!(radio.state.rx_sn, 1);
        assert!(device.stack.data.is_empty());
        kani::cover!(radio.state.rx_order == RxOrder::Ordered);
    });
}

// Start immediately after connection setup. The host replays exercise
// the setup itself. Both flags are clear and neither slot was returned.
// A peripheral saw a good unflagged CONNECT_IND in 0, with no warning
// about a possible error in 1. The central has no advertising history.
fn connected(radio: &mut Radio) {
    radio.state.mode = Mode::Connected;
    radio.state.master = kani::any();
    if !radio.state.master {
        radio.state.adv_rx[0] = AdvertisingRx::Consumed;
    }
    assert!(radio.state.rx_origin == [RxOrigin::Inherited; 2]);
    assert_eq!((radio.state.rx_next, radio.state.rx_sn), (0, 0));
}

// Set at least one hardware error bit. The rest of RXSTAT, including
// the apparent success bit, and the entire damaged header are arbitrary.
fn bad_status() -> u16 {
    let bit = if kani::any() { 4 } else { 8 };
    kani::any::<u16>() | bit
}

// Prove the error classification with arbitrary damage in a single
// drain. For longer histories CI uses a fixed error bit, including a
// misleading success bit. The extended run varies every status bit.
#[kani::proof]
#[kani::stub(dma::rx_pdu, proof_pdu)]
#[kani::unwind(3)]
fn rx_damaged_report() {
    run(|radio, device| {
        connected(radio);
        let status = bad_status();
        history_fill(0, kani::any(), 99, status);
        history_publish(radio, device, 0);
        finished(radio, device, &[], 1, 0);
        assert!(!radio.state.rx_seen);
        assert_eq!(radio.state.rx_credited, [false; 2]);
        kani::cover!(status & 15 == 5);
        kani::cover!(status & 15 == 9);
    });
}

fn history_error(bit: u16) -> u16 {
    if cfg!(fm1_kani_rx_extended) {
        bad_status()
    } else {
        0x9401 | bit
    }
}

fn finished(radio: &Radio, device: &Device<Recorder>, bytes: &[u8], errors: u32, repeats: u32) {
    // Two short comparisons keep the memcmp bound at the same three
    // iterations as a two-descriptor drain and its terminating check.
    let mid = bytes.len().min(2);
    let (first, rest) = device.stack.first_bytes.split_at(mid);
    assert_eq!(first, &bytes[..mid]);
    assert_eq!(rest, &bytes[mid..]);
    assert_eq!(device.stack.data.len(), bytes.len());
    assert_eq!(radio.stats.rx as usize, bytes.len());
    assert_eq!(
        (radio.stats.rx_error, radio.stats.rx_repeat),
        (errors, repeats)
    );
    assert_eq!(usize::from(radio.state.rx_sn), bytes.len() & 1);
    // SAFETY: The last drain returned to the sole producer in run.
    assert_eq!(unsafe { BB.block.cb.rxbufcntl }, [0, 0]);
}

// Partition by the physical slot and publication order. Keeping those
// addresses constant avoids a symbolic choice between whole DMA arenas
// at every access. The role and damaged headers remain symbolic.
macro_rules! replay {
    ($name:ident, $call:expr) => {
        #[kani::proof]
        #[kani::stub(dma::rx_pdu, proof_pdu)]
        #[kani::unwind(3)]
        fn $name() {
            $call;
        }
    };
}

replay!(rx_accepted_earlier_repeat, accepted_retirement(true, false));
replay!(rx_accepted_earlier_error, accepted_retirement(true, true));
replay!(rx_accepted_later_repeat, accepted_retirement(false, false));
replay!(rx_accepted_later_error, accepted_retirement(false, true));

replay!(ble_rx_stale_error_zero, stale_error(0, false));
replay!(ble_rx_stale_error_one_early, stale_error(1, false));
replay!(ble_rx_stale_error_one_late, stale_error(1, true));

fn stale_error(stale: usize, after_first: bool) {
    run(|radio, device| {
        connected(radio);
        // Slot 0 must be free before the first data write. Slot 1 can
        // publish on either side of the first connected callback.
        history_fill(stale, kani::any(), 99, history_error(4));
        // SAFETY: The producer owns the arena before publication.
        // Discovery completed before setup cleared the toggle.
        unsafe { BB.block.cb.rxtog = 0 };
        if !after_first {
            history_publish(radio, device, stale);
            assert!(!radio.state.rx_seen);
            assert_eq!(radio.state.rx_sn, 0);
            assert!(device.stack.data.is_empty());
        }

        history_fill(0, 0x0102, 11, 1);
        history_publish(radio, device, 0);
        if after_first {
            history_publish(radio, device, stale);
        }
        assert_eq!(device.stack.first_bytes.as_slice(), &[11]);
        assert_eq!((radio.state.rx_sn, radio.stats.rx_error), (1, 1));

        // Cross a sequence wrap. A wrong cursor can drop 33 as a repeat
        // and leave 44 held even if the first two callbacks were correct.
        history_fill(1, 0x010a, 22, 1);
        history_publish(radio, device, 1);
        history_fill(0, 0x0102, 33, 1);
        history_publish(radio, device, 0);
        history_fill(1, 0x010a, 44, 1);
        history_publish(radio, device, 1);
        finished(radio, device, &[11, 22, 33, 44], 1, 0);
        kani::cover!(radio.stats.rx == 4);
    });
}

replay!(ble_rx_wrapped_error, wrapped_error(false, false));
replay!(ble_rx_wrapped_error_refill, wrapped_error(false, true));
replay!(ble_rx_wrapped_errors, wrapped_error(true, false));
replay!(ble_rx_wrapped_errors_refill, wrapped_error(true, true));

fn wrapped_error(two_errors: bool, refill_first: bool) {
    run(|radio, device| {
        connected(radio);
        // A full lap leaves RXTOG at zero, exactly as in the stale case.
        // Slot 1 is complete, but its flag is still hidden.
        history_fill(0, kani::any(), 99, history_error(8));
        if two_errors {
            history_fill(1, kani::any(), 98, history_error(4));
        } else {
            history_fill(1, 0x0102, 22, 1);
        }
        history_publish(radio, device, 0);
        assert_eq!(radio.stats.rx_error, 1);
        assert_eq!(radio.state.rx_sn, 0);
        assert!(!radio.state.rx_seen);
        assert!(device.stack.data.is_empty());
        if !refill_first {
            history_publish(radio, device, 1);
        }

        // Only accepted data consumes SN. If slot 1 carried 22, the
        // refill is SN 1 and must wait for that earlier SN 0.
        let (header, byte) = if two_errors {
            (0x0102, 22)
        } else {
            (0x010a, 33)
        };
        history_fill(0, header, byte, 1);
        history_publish(radio, device, 0);
        if refill_first {
            if !two_errors {
                assert!(device.stack.data.is_empty());
                // SAFETY: No hardware accesses the arena between calls.
                assert_eq!(unsafe { BB.block.cb.rxbufcntl }, [1, 0]);
            }
            history_publish(radio, device, 1);
        }

        if two_errors {
            history_fill(1, 0x010a, 33, 1);
            history_publish(radio, device, 1);
            // An error published after the refill can require a pair.
            history_fill(0, 0x0102, 44, 1);
            history_publish(radio, device, 0);
        } else {
            history_fill(1, 0x0102, 44, 1);
            history_publish(radio, device, 1);
        }
        let errors = if two_errors { 2 } else { 1 };
        finished(radio, device, &[22, 33, 44], errors, 0);
        kani::cover!(radio.stats.rx == 3);
    });
}

// The two completions are already in SRAM. Their flags can appear
// together, or one at a time in either order.
#[cfg(fm1_kani_rx_extended)]
fn publication() -> [u8; 2] {
    if kani::any() {
        [1, 1]
    } else if kani::any() {
        [1, 0]
    } else {
        [0, 1]
    }
}

// For each starting slot, cover a retry, damage before new data, and
// damage after new data. Rotate the three publication patterns. The
// native sweep and the extended proofs explore their cross product.
replay!(ble_rx_retry_zero, across_wrap(0, None, [1, 0], [0, 1]));
replay!(ble_rx_retry_one, across_wrap(1, None, [0, 1], [1, 0]));
replay!(
    ble_rx_bad_before_zero,
    across_wrap(0, Some(0), [0, 1], [1, 1])
);
replay!(
    ble_rx_bad_before_one,
    across_wrap(1, Some(0), [1, 0], [1, 1])
);
replay!(
    ble_rx_bad_after_zero,
    across_wrap(0, Some(1), [1, 1], [1, 0])
);
replay!(
    ble_rx_bad_after_one,
    across_wrap(1, Some(1), [1, 1], [0, 1])
);

fn across_wrap(first: usize, damage: Option<usize>, front: [u8; 2], tail: [u8; 2]) {
    run(|radio, device| {
        connected(radio);
        history_fill(0, 0x2540, 99, 0x9401);
        // SAFETY: Setup reset RXTOG before the late flag appeared.
        // The proof is the only writer of the idle host arena.
        unsafe { BB.block.cb.rxtog = 0 };
        history_publish(radio, device, 0);
        assert!(radio.state.rx_origin[0] == RxOrigin::Late);
        assert!(!radio.state.rx_seen);
        assert_eq!((radio.state.rx_sn, radio.stats.rx_error), (0, 0));

        // Both reports can name SN 0. Distinguish a real repeat from
        // damage on either side of the first accepted packet.
        let repeat = damage.is_none();
        let good = (0x0102, 11, 1);
        let mut packets = [good, good];
        if let Some(i) = damage {
            packets[i] = (kani::any(), 99, history_error(4));
        }
        publish_status_pair(radio, device, first, packets, front);
        assert_eq!(device.stack.first_bytes.as_slice(), &[11]);
        assert_eq!(radio.state.rx_sn, 1);

        let next = [(0x010a, 22), (0x0102, 33)];
        publish_pair(radio, device, first, next, tail);
        finished(
            radio,
            device,
            &[11, 22, 33],
            u32::from(!repeat),
            u32::from(repeat),
        );
        assert_eq!(usize::from(radio.state.rx_next), first);
        kani::cover!(radio.stats.rx == 3);
    });
}

#[kani::proof]
#[kani::stub(dma::rx_pdu, proof_pdu)]
#[kani::unwind(8)]
fn ble_rx_match_crosses_toggle() {
    run(|radio, _| {
        let old_toggle: bool = kani::any();
        let another_lap: bool = kani::any();
        match_across_toggle(radio, old_toggle, another_lap);
        // The first movement may refer to the release just performed.
        // A later lap must make a fresh discovery completion possible.
        let expected = if another_lap {
            RxOrigin::Inherited
        } else {
            RxOrigin::Returned
        };
        assert!(radio.state.rx_origin[1] == expected);
        assert!(matched(radio));
        // SAFETY: The final initiating drain returned to run's fixture.
        assert_eq!(unsafe { BB.block.cb.rxbufcntl }, [0, 0]);
        kani::cover!(old_toggle && !another_lap);
        kani::cover!(old_toggle && another_lap);
    });
}

// Check the driver against the producer's independent packet log.
// Each publication checks the prefix and, whenever the driver commits
// to an order, checks its cursor against the surviving real history.
// Require delivery at silence and retirement after a single empty PDU.
// Partition the symbolic search by discovery history. Both roles, both
// publication times, all four nibbles and both final orders remain free.
#[cfg(fm1_kani_rx_extended)]
mod extended {
    use super::*;
    replay!(ble_rx_repeat_or_error_across_wrap_zero, all_publications(0));
    replay!(ble_rx_repeat_or_error_across_wrap_one, all_publications(1));

    fn all_publications(first: usize) {
        let damage = kani::any::<bool>().then(|| usize::from(kani::any::<bool>()));
        across_wrap(first, damage, publication(), publication());
        kani::cover!(damage.is_none());
        kani::cover!(damage == Some(0));
        kani::cover!(damage == Some(1));
    }

    macro_rules! delivery {
        ($name:ident, $origin:expr) => {
            #[kani::proof]
            #[kani::stub(dma::rx_pdu, proof_pdu)]
            #[kani::unwind(3)]
            fn $name() {
                let source = $origin | (kani::any::<u8>() & 0x18);
                let script = kani::any::<u16>();
                model::exercise(source, script, kani::any());
                kani::cover!(script == 0x8484);
            }
        };
    }

    delivery!(rx_delivery_is_ordered_fresh, 0);
    delivery!(rx_delivery_is_ordered_clean_zero_first_zero, 1);
    delivery!(rx_delivery_is_ordered_clean_zero_first_one, 2);
    delivery!(rx_delivery_is_ordered_clean_one, 3);
    delivery!(rx_delivery_is_ordered_bad_zero_first_zero, 4);
    delivery!(rx_delivery_is_ordered_bad_zero_first_one, 5);
    delivery!(rx_delivery_is_ordered_bad_one, 6);
}

// Keep the smallest quiet-tail regression independent of the four-fill
// sweep. There is no fourth completion to resolve the ambiguity.
replay!(rx_progress_zero, progress(0));
replay!(rx_progress_one, progress(1));

fn progress(first: usize) {
    run(|radio, device| {
        connected(radio);
        history_fill(0, 0x2200, 99, 0x9401);
        // SAFETY: run owns the arena before the late discovery flag.
        unsafe { BB.block.cb.rxtog = 0 };
        history_publish(radio, device, 0);
        history_fill(first, 0x0102, 11, 1);
        history_publish(radio, device, first);
        history_fill(first ^ 1, 0x0102, 11, 1);
        history_fill(first, 0x010a, 22, 1);
        history_publish(radio, device, first ^ 1);
        history_publish(radio, device, first);
        assert_eq!(device.stack.first_bytes.as_slice(), &[11, 22]);
        assert_eq!((radio.stats.rx, radio.stats.rx_repeat), (2, 1));
        assert_eq!(radio.state.rx_sn, 0);
        kani::cover!(radio.state.rx_order == RxOrder::Accepted);
    });
}

// The same observable error and reset toggle have two explanations.
// A real connected error can have an invisible successor in 1. A late
// discovery error can leave the first connected packet in 0. Exercise
// both continuations without exposing the producer's choice to the IRQ.
replay!(rx_history_is_conservative_late, conservative(false));
replay!(rx_history_is_conservative_wrapped, conservative(true));

fn conservative(wrapped: bool) {
    run(|radio, device| {
        connected(radio);
        history_fill(0, 0x2200, 99, 0x9404);
        if wrapped {
            history_fill(1, 0x0102, 11, 1);
        } else {
            // SAFETY: Setup clears RXTOG in the private RAM fixture.
            unsafe { BB.block.cb.rxtog = 0 };
        }
        history_publish(radio, device, 0);
        assert!(!radio.state.rx_seen);
        assert!(device.stack.data.is_empty());
        assert_eq!((radio.stats.rx_error, radio.state.rx_sn), (1, 0));
        assert!(radio.state.rx_order != RxOrder::Ordered);

        let first = usize::from(wrapped);
        if !wrapped {
            history_fill(0, 0x0102, 11, 1);
        }
        history_publish(radio, device, first);
        history_fill(first ^ 1, 0x010a, 22, 1);
        history_publish(radio, device, first ^ 1);
        finished(radio, device, &[11, 22], 1, 0);
        assert_eq!(usize::from(radio.state.rx_next), first);
        kani::cover!(radio.stats.rx == 2);
    });
}

// Separate the byte-addressed PDU from the control words for CBMC.
// The largest access here is the 40-byte wipe during setup.
fn proof_pdu(index: usize) -> *mut u8 {
    static mut A: [u8; 40] = [0; 40];
    static mut B: [u8; 40] = [0; 40];
    match index {
        0 => (&raw mut A).cast(),
        1 => (&raw mut B).cast(),
        _ => unreachable!(),
    }
}
