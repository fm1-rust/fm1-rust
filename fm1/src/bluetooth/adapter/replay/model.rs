// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Independent producer for short BLE histories. Each connected fill
//! has a unique ordinal. Retransmissions reuse the last logical ID.
//! Neither the driver's SN nor its cursor determines a producer action.
//! The driver sees only the simulated SRAM. One arena belongs to run.

use super::*;
use crate::bluetooth::state::RxOrder;

// The receiver's over-the-air acknowledgement can be lost before the
// sender sees it. The sender then retries the same logical PDU, including
// an empty continuation. Neither side consults the software consumer.
#[derive(Default)]
struct Peer {
    sn: u16,
    unconfirmed: Option<(u16, u8)>,
}

impl Peer {
    fn acknowledge(&mut self) {
        self.sn ^= 8;
        self.unconfirmed = None;
    }

    fn send(&mut self, kind: u8, id: u8) -> (u16, u8, bool) {
        if let Some((header, byte)) = self.unconfirmed {
            if kind == 2 {
                return (header, byte, true);
            }
            self.acknowledge();
        }
        let header = self.sn | if kind == 1 { 1 } else { 0x0102 };
        self.unconfirmed = Some((header, id));
        (header, id, false)
    }
}

#[derive(Default)]
struct Producer {
    next: usize,
    hidden: [bool; 2],
    ordinal: [u8; 2],
    #[cfg(test)]
    reports: [(u16, u8, u16); 2],
    peer: Peer,
    accepted: u32,
    errors: u32,
    repeats: u32,
    expected: heapless::Vec<u8, 4>,
}

fn flags() -> [u8; 2] {
    // SAFETY: Only the serialized producer inside run accesses BB here.
    unsafe { BB.block.cb.rxbufcntl }
}

impl Producer {
    fn check(&self, radio: &Radio, device: &Device<Recorder>) {
        // Every delivered ID must match the reference prefix, including
        // after a partial drain. Missing callbacks are checked at silence.
        let delivered = device.stack.first_bytes.as_slice();
        assert!(delivered.len() <= self.expected.len());
        // Compare the prefix in two-byte chunks. This bounds the inner
        // memcmp loop independently of the number of packet arrivals.
        for (i, chunk) in delivered.chunks(2).enumerate() {
            assert!(self.expected[i << 1..].starts_with(chunk));
        }
        assert_eq!(device.stack.data.len(), delivered.len());
        assert!(radio.stats.rx <= self.accepted);
        assert!(radio.stats.rx_error <= self.errors);
        assert!(radio.stats.rx_repeat <= self.repeats);
        assert_eq!(u32::from(radio.state.rx_sn), radio.stats.rx & 1);

        // A provisional cursor can point either way. Once the driver
        // commits to an order, the oldest outstanding connected ordinal
        // must be first. With none outstanding, use the actual producer.
        // Ordinal zero denotes discovery and is never connected data.
        if radio.state.rx_order == RxOrder::Accepted {
            let held = usize::from(radio.state.rx_next ^ 1);
            assert_eq!(flags()[held], 1);
            assert!(!self.hidden[held]);
            assert_ne!(self.ordinal[held], 0);
            // Only an unpublished younger packet can still be owed.
            if self.accepted != radio.stats.rx {
                assert!(self.hidden[held ^ 1]);
                assert!(self.ordinal[held ^ 1] > self.ordinal[held]);
                assert_eq!(self.accepted, radio.stats.rx.wrapping_add(1));
            }
        }
        if radio.state.rx_order == RxOrder::Ordered {
            let full = flags();
            let mut oldest = u8::MAX;
            let mut next = self.next;
            for (i, flag) in full.into_iter().enumerate() {
                let id = self.ordinal[i];
                if (self.hidden[i] || flag != 0) && id != 0 && id < oldest {
                    oldest = id;
                    next = i;
                }
            }
            assert_eq!(usize::from(radio.state.rx_next), next);
        }
    }

    fn publish(&mut self, radio: &mut Radio, device: &mut Device<Recorder>, mask: u8) {
        // Only completed, unpublished slots can gain a flag. The driver
        // cannot observe the completion ordinal or the hidden bit.
        let mut full = flags();
        for (i, flag) in full.iter_mut().enumerate() {
            if self.hidden[i] && mask & (1 << i) != 0 {
                assert_eq!(*flag, 0);
                *flag = 1;
                self.hidden[i] = false;
            }
        }
        // SAFETY: run owns the initialized arena. The simulated DMA
        // writer is stopped until the connected drain returns. Preserve
        // held slots and permit a drain even without a new publication.
        unsafe {
            BB.block.cb.rxbufcntl = full;
            dma::receive(radio, device);
        }
        self.check(radio, device);
    }

    fn fill(&mut self, radio: &mut Radio, device: &mut Device<Recorder>, id: u8, kind: u8) {
        let i = self.next;
        // Before reusing a slot, finish any delayed publication for it.
        // If the driver holds it, reveal the partner too. Failure to
        // make room is a counterexample, never a filtered input.
        if self.hidden[i] {
            self.publish(radio, device, 1 << i);
        }
        if flags()[i] != 0 {
            self.publish(radio, device, 3);
        }
        assert!(!self.hidden[i]);
        assert_eq!(flags()[i], 0);

        // A new packet is accepted by the radio before publication.
        // Losing its ACK permits another copy with the same SN and ID.
        // An error never advances this reference sequence. An empty
        // continuation consumes SN but does not enter the callback log.
        let (header, byte, status) = if kind == 3 {
            self.errors = self.errors.wrapping_add(1);
            (0x0102, 99, 4)
        } else {
            let (header, byte, repeat) = self.peer.send(kind, id);
            if repeat {
                self.repeats = self.repeats.wrapping_add(1);
            } else {
                self.accepted = self.accepted.wrapping_add(1);
                if kind != 1 {
                    self.expected.push(id).expect("four data packets at most");
                }
            }
            (header, byte, 1)
        };
        history_fill(i, header, byte, status);
        #[cfg(test)]
        {
            self.reports[i] = (header, byte, status);
        }
        self.ordinal[i] = id;
        self.hidden[i] = true;
        self.next ^= 1;
    }
}

// Source 0 has no stale report. Sources 1..=3 have a clean one,
// 4..=6 a damaged one. Each group covers stale 0 with either first
// connected slot, or stale 1 with slot 0 first. Bit 3 chooses whether
// the stale flag is visible at entry. Bit 4 selects the role.
fn start(source: u8, radio: &mut Radio, device: &mut Device<Recorder>) -> Producer {
    radio.state.mode = Mode::Connected;
    radio.state.master = source & 16 != 0;
    let mut p = Producer::default();
    let origin = source & 7;
    if (1..=6).contains(&origin) {
        let i = usize::from(matches!(origin, 3 | 6));
        p.next = usize::from(matches!(origin, 2 | 5));
        let bad = origin >= 4;
        p.errors = u32::from(bad);
        let status = if bad { 0x9404 } else { 0x9401 };
        history_fill(i, 0x2200, 99, status);
        #[cfg(test)]
        {
            p.reports[i] = (0x2200, 99, status);
        }
        // SAFETY: Sole producer, before any connected publication.
        // Connection setup resets the toggle, leaving the flag late.
        unsafe { BB.block.cb.rxtog = 0 };
        p.hidden[i] = true;
        if source & 8 != 0 {
            p.publish(radio, device, 3);
        }
    }

    p
}

pub(super) fn exercise(source: u8, script: u16, tail: bool) {
    run(|radio, device| {
        let mut p = start(source, radio, device);
        // A nibble selects data, empty, repeat, or error in bits 0..1
        // and the two publication enables in bits 2..3. When no packet
        // has been accepted, a repeat choice starts a new data packet.
        let mut step = |id, nibble: u8| {
            p.fill(radio, device, id, nibble & 3);
            p.publish(radio, device, (nibble >> 2) & 3);
        };
        let [lo, hi] = script.to_le_bytes();
        step(1, lo);
        step(2, lo >> 4);
        step(3, hi);
        step(4, hi >> 4);

        // All flags eventually appear. The peer then goes quiet.
        // Require exact delivery BEFORE generating any more traffic.
        p.publish(radio, device, if tail { 1 } else { 2 });
        p.publish(radio, device, 3);
        // publish already compared every byte of the delivered prefix.
        assert_eq!(device.stack.first_bytes.len(), p.expected.len());
        assert_eq!(radio.stats.rx, p.accepted);

        // A further drain without any radio activity must be idempotent.
        let quiet = (
            flags(),
            radio.stats.rx,
            radio.stats.rx_repeat,
            radio.stats.rx_error,
        );
        radio.state.rx_seen = false;
        p.publish(radio, device, 0);
        assert!(!radio.state.rx_seen);
        assert_eq!(
            quiet,
            (
                flags(),
                radio.stats.rx,
                radio.stats.rx_repeat,
                radio.stats.rx_error
            )
        );

        // One more empty reception must suffice to retire any held
        // evidence without an extra callback. Never assume an empty ring.
        if flags() != [0, 0] {
            p.fill(radio, device, 5, 1);
            p.publish(radio, device, 3);
        }
        assert_eq!(flags(), [0, 0]);
        assert_eq!(radio.stats.rx, p.accepted);
        assert_eq!(radio.stats.rx_error, p.errors);
        assert_eq!(radio.stats.rx_repeat, p.repeats);
        // publish already compared every byte of the delivered prefix.
        assert_eq!(device.stack.first_bytes.len(), p.expected.len());
    });
}

// Keep the individual regressions under Miri. Run the finite sweep
// once on a native host. The two roles share the connected selector.
#[cfg(all(test, not(miri)))]
#[test]
fn exhaustive_four_reception_histories() {
    for source in [0, 1, 2, 3, 4, 5, 6, 9, 10, 11, 12, 13, 14] {
        for script in 0..=u16::MAX {
            for tail in [false, true] {
                exercise(source, script, tail);
            }
        }
    }
}

#[test]
fn reserved_llid_ack_changes_the_next_peer_sn() {
    for ack in [false, true] {
        run(|radio, device| {
            radio.state.mode = Mode::Connected;
            radio.state.rx_origin = [crate::bluetooth::state::RxOrigin::Returned; 2];
            let mut peer = Peer::default();
            history_fill(0, 0, 99, 1);
            history_publish(radio, device, 0);
            assert_eq!(radio.stats.rx_error, 1);
            if ack {
                peer.acknowledge();
            }
            let (header, byte, _) = peer.send(0, 11);
            history_fill(1, header, byte, 1);
            history_publish(radio, device, 1);
            // Witness the loss if hardware ACKs reserved LLID 0.
            assert_eq!(radio.stats.rx_repeat, u32::from(ack));
            assert_eq!(
                device.stack.first_bytes.as_slice(),
                if ack { &[][..] } else { &[11][..] }
            );
        });
    }
}

// Explore to a fixed point as well as running the bounded scripts. Group
// concrete producer histories by compact driver state. Replay a shortest
// path per product state, never synthesizing a successful driver response.
// A drain can finish the current event or leave it open for more reports.
// Only equality with the previous event matters, so keep the activity and
// held credits in the state key but omit the absolute event counter.
#[cfg(all(test, not(miri)))]
#[test]
fn reachable_histories() {
    extern crate alloc;
    use crate::bluetooth::connection::take_event;
    use alloc::{collections::VecDeque, vec::Vec};
    use std::collections::{HashMap, HashSet};
    #[derive(Hash, PartialEq, Eq)]
    struct History {
        next: usize,
        toggle: u16,
        hidden: [bool; 2],
        flags: [u8; 2],
        // Discovery has ordinal zero. With both slots live, the producer
        // points at the oldest connected report (except during discovery).
        discovery: [bool; 2],
        live: [(u16, u8, u16); 2],
        last: Option<(u16, u8)>,
        peer_sn: u16,
        owed: Vec<u8>,
        debt: [u32; 3],
    }

    let mut histories = HashMap::new();
    let mut queue = VecDeque::new();
    let mut held_at_event_end = [false; 2];
    for source in 0..=14 {
        // A setup release and a stale completion exclude each other
        // in the same slot. Enumerate the compatible origins below.
        for returned in 0..4u8 {
            queue.push_back((source, returned, Vec::<u8>::new()));
        }
    }
    while let Some((source, returned, path)) = queue.pop_front() {
        run(|radio, device| {
            let mut p = start(if source > 6 { 0 } else { source }, radio, device);
            if source > 6 {
                // Both stale reports. Bits 0 and 1 mark damage, bit 2
                // chooses the first connected slot after release.
                let bits = source.wrapping_sub(7);
                p.next = usize::from(bits & 4 != 0);
                for i in 0..2 {
                    let bad = bits & (1 << i) != 0;
                    let status = if bad { 0x9404 } else { 0x9401 };
                    history_fill(i, 0x2200, 99, status);
                    p.reports[i] = (0x2200, 99, status);
                    p.errors = p.errors.wrapping_add(u32::from(bad));
                    p.hidden[i] = true;
                }
            }
            for i in 0..2 {
                if returned & (1 << i) != 0 {
                    if p.hidden[i] {
                        return;
                    }
                    radio.state.rx_origin[i] = crate::bluetooth::state::RxOrigin::Returned;
                }
            }
            // Setup starts at event zero. A second notification of the
            // previous event must leave this event's activity intact.
            radio.state.last_evt = u16::MAX;
            let mut event = 0u16;
            let mut seen = false;
            let mut id = 0u8;
            for &step in &path {
                if step < 4 {
                    id = id.checked_add(1).expect("shortest path fits");
                    assert!(!p.hidden[p.next] && flags()[p.next] == 0);
                    p.fill(radio, device, id, step);
                } else {
                    // Each valid connected reception counts on its first
                    // publication, even a retry, an empty continuation, or
                    // a packet waiting for its predecessor. The producer
                    // uses status 1 for success and ordinal 0 for discovery.
                    let mask = step & 3;
                    let good = [0, 1].map(|i| p.ordinal[i] != 0 && p.reports[i].2 == 1);
                    seen |= (0..2).any(|i| good[i] && p.hidden[i] && mask & (1 << i) != 0);
                    p.publish(radio, device, mask);
                    assert_eq!(radio.state.rx_seen, seen, "source {source} {path:?}");

                    // A valid report still held after the drain keeps its
                    // credit across events. Releasing it must clear that
                    // credit so a new fill of the same slot can count.
                    let full = flags();
                    let credited = [0, 1].map(|i| good[i] && full[i] != 0);
                    assert_eq!(take_event(&mut radio.state, event), None);
                    assert_eq!(radio.state.rx_seen, seen);
                    if step >= 8 {
                        let next = event.wrapping_add(1);
                        assert_eq!(take_event(&mut radio.state, next), Some((event, seen)));
                        assert!(!radio.state.rx_seen);
                        if credited.contains(&true) {
                            held_at_event_end[usize::from(seen)] = true;
                        }
                        event = next;
                        seen = false;
                    }
                    assert_eq!(
                        radio.state.rx_credited, credited,
                        "source {source} {path:?}"
                    );

                    // Retire the compared prefix to keep callback logs bounded.
                    for _ in &device.stack.first_bytes {
                        p.expected.remove(0);
                    }
                    device.stack.first_bytes.clear();
                    device.stack.data.clear();
                }
            }
            let full = flags();
            if !p.hidden.contains(&true) && path.last().is_some_and(|s| *s >= 4) {
                assert!(p.expected.is_empty(), "quiet source {source} {path:?}");
                assert_eq!(radio.stats.rx, p.accepted);
                assert_eq!(full[p.next], 0, "blocked source {source} {path:?}");
            }
            // IDs are opaque. Rename live IDs by equality, preserving aliases
            // between retransmissions, the last send and pending callbacks.
            let mut names = Vec::new();
            let mut name = |byte| {
                if !names.contains(&byte) {
                    names.push(byte);
                }
                u8::try_from(names.iter().position(|b| *b == byte).expect("live ID"))
                    .expect("small alphabet")
            };
            let mut live = [(0, 0, 0); 2];
            let mut discovery = [false; 2];
            for i in 0..2 {
                if p.hidden[i] || full[i] != 0 {
                    let (header, byte, status) = p.reports[i];
                    live[i] = (header, name(byte), status);
                    discovery[i] = p.ordinal[i] == 0;
                }
            }
            let h = History {
                next: p.next,
                // SAFETY: run exclusively owns the inactive radio.
                toggle: unsafe { BB.block.cb.rxtog },
                hidden: p.hidden,
                flags: full,
                discovery,
                live,
                last: p.peer.unconfirmed.map(|(header, b)| (header, name(b))),
                peer_sn: p.peer.sn,
                owed: p.expected.iter().copied().map(name).collect(),
                debt: [
                    p.accepted.wrapping_sub(radio.stats.rx),
                    p.errors.wrapping_sub(radio.stats.rx_error),
                    p.repeats.wrapping_sub(radio.stats.rx_repeat),
                ],
            };
            let state = &radio.state;
            let key = (
                state.rx_order as u8,
                state.rx_origin.map(|o| o as u8),
                state.rx_next,
                state.rx_sn,
                state.rx_seen,
                state.rx_credited,
            );
            let set = histories.entry(key).or_insert_with(HashSet::new);
            if !set.insert(h) {
                return;
            }
            // 0..4 fill without draining. Both 4..8 and 8..12 publish a
            // subset and drain, including no publication. Only 8..12
            // retire the event. A held slot cannot be overwritten.
            let start = if p.hidden[p.next] || full[p.next] != 0 {
                4
            } else {
                0
            };
            for step in start..12 {
                let mut child = path.clone();
                child.push(step);
                queue.push_back((source, returned, child));
            }
        });
    }
    // Reach both a quiet and an active event with a valid flag retained.
    assert_eq!(held_at_event_end, [true; 2]);
    assert!(
        histories
            .iter()
            .any(|((order, ..), set)| *order == RxOrder::Uncertain as u8
                && set.iter().any(|h| h.hidden[1] && !h.discovery[1])
                && set.iter().any(|h| h.next == 0 && h.hidden == [false; 2]))
    );
    std::println!(
        "{} compact states, {} histories",
        histories.len(),
        histories.values().map(HashSet::len).sum::<usize>()
    );
}
