// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Replay descriptor publication and callbacks against ordinary host RAM.
//! No live DMA, interrupt timing, or register access is modeled here.

#[cfg(test)]
extern crate std;

#[cfg(test)]
mod advertising_handoff;
#[cfg(any(test, fm1_kani_rx_extended))]
mod model;
#[cfg(kani)]
mod proofs;

#[cfg(test)]
use super::super::state::TxSlot;
use super::super::{Mode, baseband::BB, dma, registers::Link};
#[cfg(test)]
use super::scanning;
use super::{
    Advertising, Device, DriverState, Handler, Radio, Stats, Timing, Token, advertising, initiating,
};
#[cfg(test)]
use std::sync::Mutex;

#[derive(Default)]
enum Action {
    #[default]
    Send,
    BadLength,
    RestartOnAck,
    RestartOnTransmit,
    RestartOnPending,
    RestartOnRequest,
    RestartOnReceive,
    Connect,
}

#[derive(Default)]
struct Recorder {
    requests: heapless::Vec<[u8; 36], 4>,
    advertisements: usize,
    data: heapless::Vec<[u8; 2], 4>,
    first_bytes: heapless::Vec<u8, 4>,
    action: Action,
    sends: usize,
    acks: usize,
}

impl Handler for Recorder {
    fn stop(&mut self, _: &mut Radio) {}
    fn advertisement(&mut self, _: &mut Radio, _: &[u8], _: u16) {
        self.advertisements = self.advertisements.saturating_add(1);
    }
    fn central_connected(&mut self, _: &mut Radio) {}
    fn receive(&mut self, radio: &mut Radio, packet: &[u8], _: &mut [u8; 251]) {
        if matches!(self.action, Action::RestartOnReceive) {
            radio.state.stop(|| true);
            radio.state.mode = Mode::Connected;
            // SAFETY: run owns the simulated replacement link. A drain of
            // the old link must not clear either of these new flags.
            unsafe { BB.block.cb.rxbufcntl = [1, 1] };
        }
        self.data
            .push(*packet.first_chunk().expect("data header"))
            .expect("four callbacks fit");
        if let Some(&byte) = packet.get(2) {
            self.first_bytes.push(byte).expect("four callbacks fit");
        }
    }

    fn connection_request(&mut self, radio: &mut Radio, packet: &[u8]) -> bool {
        self.requests
            .push(packet.try_into().expect("complete CONNECT_IND"))
            .expect("at most two request callbacks expected");
        if matches!(self.action, Action::RestartOnRequest) {
            // Model a successful stop and reopen within the callback.
            radio.state.stop(|| true);
            radio.state.mode = Mode::Advertising;
            radio.conn_start(&connection());
            assert_eq!(radio.state.mode, Mode::Advertising);
        }
        if matches!(self.action, Action::Connect) {
            // The advertised request from the replay fixture.
            radio.conn_start(&connection());
        }
        // The safe trait permits acceptance without a synchronous mode change.
        true
    }

    fn event_end(&mut self, _: &mut Radio, _: u16, _: bool) {}

    fn transmit<'a>(&mut self, r: &mut Radio, p: &'a mut [u8; 257]) -> Option<&'a [u8]> {
        self.sends = self.sends.saturating_add(1);
        p.fill(0xef);
        p[0] = 0x12;
        p[1] = 255;
        // Model the restart flag without issuing a stop command on the host.
        if matches!(self.action, Action::RestartOnTransmit) {
            r.state.reconfigured = true;
        }
        if matches!(self.action, Action::BadLength) {
            return Some(&p[..256]);
        }
        Some(p)
    }

    fn tx_pending(&mut self, r: &mut Radio) -> bool {
        if matches!(self.action, Action::RestartOnPending) {
            r.state.reconfigured = true;
        }
        true
    }

    fn tx_acked(&mut self, r: &mut Radio) {
        self.acks = self.acks.saturating_add(1);
        if matches!(self.action, Action::RestartOnAck) {
            r.state.reconfigured = true;
        }
    }
}

fn run(test: impl FnOnce(&mut Radio, &mut Device<Recorder>)) {
    // These are the only host tests using BB. Serialize even under the
    // parallel test runner. No firmware ISR or DMA engine is installed.
    // Each Kani proof starts with its own sequential arena.
    #[cfg(test)]
    static LOCK: Mutex<()> = Mutex::new(());
    #[cfg(test)]
    let _guard = LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    // SAFETY: Host-only inert tokens. No register access or HAL installation.
    // No PAC accessors are called and the handles remain local to this test.
    let (baseband, rng) = unsafe { (wl82_pac::Baseband::steal(), wl82_pac::Rng::steal()) };
    let mut radio = Radio {
        _core: Token::new(),
        state: DriverState::new(),
        timing: Timing::default(),
        stats: Stats::default(),
        trace: crate::radio::Trace::default(),
        link: Link::new(baseband),
        rng,
    };
    let mut device = Device {
        stack: Recorder::default(),
        packet: [0; 257],
        plaintext: [0; 251],
    };
    // SAFETY: The test lock or a single Kani execution excludes other
    // users of the static. No radio or interrupt is running.
    unsafe {
        BB.block.cb.rxtog = 0;
        BB.block.cb.rxbufcntl = [0; 2];
        dma::prepare_rx();
    }
    test(&mut radio, &mut device);
}

#[test]
fn tx_checks_lengths_and_honors_callback_invalidation() {
    run(|radio, device| {
        radio.state.mode = Mode::Connected;
        // SAFETY: run owns both slots. Supply the free flags before filling
        // them, then simulate hardware completion before the ACK test.
        unsafe {
            BB.block.cb.txtog = 0;
            BB.block.cb.txbufcntl = [1, 1];
            BB.block.cb.txdhdr = [4, 4];
            dma::transmit(radio, device);
            assert_eq!((device.stack.sends, device.stack.acks), (2, 0));
            assert_eq!({ BB.block.cb.txdhdr }, [0xff0e; 2]);
            assert_eq!({ BB.block.cb.txbufcntl }, [0, 0]);
            assert_eq!(radio.state.tx, [TxSlot::QueuedMore; 2]);

            device.stack.action = Action::RestartOnAck;
            BB.block.cb.txbufcntl = [1, 1];
            dma::transmit(radio, device);
            assert_eq!((device.stack.sends, device.stack.acks), (2, 1));
            assert_eq!(radio.state.tx, [TxSlot::Idle, TxSlot::QueuedMore]);
            assert_eq!({ BB.block.cb.txbufcntl }, [1, 1]);

            radio.state.reconfigured = false;
            radio.state.tx = [TxSlot::Idle; 2];
            device.stack.action = Action::RestartOnTransmit;
            dma::transmit(radio, device);
            assert_eq!((device.stack.sends, device.stack.acks), (3, 1));
            assert_eq!({ BB.block.cb.txbufcntl }, [1, 1]);

            radio.state.reconfigured = false;
            device.stack.action = Action::BadLength;
            dma::transmit(radio, device);
            assert_eq!((device.stack.sends, device.stack.acks), (5, 1));
            assert_eq!({ BB.block.cb.txbufcntl }, [1, 1]);

            radio.state.tx = [TxSlot::Queued; 2];
            device.stack.action = Action::RestartOnPending;
            BB.block.cb.txbufcntl = [0, 0];
            BB.block.cb.txdhdr = [4, 4];
            dma::transmit(radio, device);
            assert!(radio.state.reconfigured);
            assert_eq!({ BB.block.cb.txdhdr }, [4, 4]);
            assert_eq!(radio.state.tx, [TxSlot::Queued; 2]);
        }
    });
}

const PAYLOAD: [u8; 34] = [
    17, 18, 19, 20, 21, 0xc2, 1, 2, 3, 4, 5, 6, 0xd6, 0xbe, 0x89, 0x42, 0x11, 0x22, 0x33, 1, 0, 0,
    24, 0, 0, 0, 200, 0, 255, 255, 255, 255, 31, 5,
];

/// # Safety
/// Hold the replay lock and select RX slot 0 or 1 between driver calls.
unsafe fn request(radio: &mut Radio, index: usize) {
    let adv = [0x40, 6, 1, 2, 3, 4, 5, 6];
    radio.state.mode = Mode::Advertising;
    radio.state.adv = Advertising::new(&adv, &adv, 160);
    // SAFETY: Only the fixture writes this slot. The simulated payload
    // starts at offset 20, leaving 264 bytes for the 34-byte request.
    // Use the header, length, and status observed with a Mac on FM-1.
    unsafe {
        core::ptr::copy_nonoverlapping(PAYLOAD.as_ptr(), dma::rx_pdu(index).add(2), 34);
        BB.block.cb.rxahdr[index] = 0x2285;
        BB.block.cb.rxdhdr[index] = 0x2200;
        BB.block.cb.rxstat[index] = 0x9401;
    }
}

#[test]
fn one_completion_is_one_connection_request() {
    run(|radio, device| {
        // SAFETY: The fixture has exclusive access to both slots. The
        // handler accepts the request without actually changing roles.
        unsafe {
            request(radio, 0);
            BB.block.cb.rxtog = 1;
            BB.block.cb.rxbufcntl = [0x81, 0];
            advertising::receive_late(radio, device);
            assert_eq!(device.stack.requests.len(), 1);
            assert_eq!(&device.stack.requests[0][..2], &[0x85, 34]);
            assert_eq!(&device.stack.requests[0][2..], &PAYLOAD);
            assert_eq!({ BB.block.cb.rxbufcntl }, [0x80, 0]);
            assert_eq!(dma::rx_pdu(0).cast::<[u8; 40]>().read(), [0; 40]);
            advertising::receive_late(radio, device);
            assert_eq!(device.stack.requests.len(), 1);

            // An identical packet with a new completion is a new request.
            request(radio, 1);
            BB.block.cb.rxtog = 0;
            BB.block.cb.rxbufcntl[1] = 1;
            advertising::receive_late(radio, device);
            assert_eq!(device.stack.requests.len(), 2);
        }
    });
}

#[test]
fn unflagged_advertising_waits_for_toggle_and_complete_report() {
    run(|radio, device| {
        // SAFETY: The fixture publishes each field between calls, with
        // both flags clear as observed on hardware while advertising.
        unsafe {
            request(radio, 0);
            let prefix = dma::rx_pdu(0);
            prefix.cast::<[u8; 2]>().write([0xaa, 0xbb]);
            let original = prefix.cast::<[u8; 36]>().read();
            advertising::receive_late(radio, device);
            assert!(device.stack.requests.is_empty());

            BB.block.cb.rxtog = 1;
            BB.block.cb.rxstat[0] = 0;
            advertising::receive_late(radio, device);
            BB.block.cb.rxstat[0] = 0x9401;
            BB.block.cb.rxdhdr[0] = 0;
            advertising::receive_late(radio, device);
            assert!(device.stack.requests.is_empty());

            BB.block.cb.rxdhdr[0] = 0x2200;
            advertising::receive_late(radio, device);
            advertising::receive_late(radio, device);
            assert_eq!(device.stack.requests.len(), 1);
            assert_eq!(&device.stack.requests[0][2..], &PAYLOAD);
            assert_eq!(prefix.cast::<[u8; 36]>().read(), original);
            assert_eq!({ BB.block.cb.rxahdr[0] }, 0x2285);
            assert_eq!({ BB.block.cb.rxdhdr[0] }, 0x2200);
            assert_eq!({ BB.block.cb.rxstat[0] }, 0x9401);

            // If a flag arrives later, clear it without a second callback.
            BB.block.cb.rxbufcntl[0] = 1;
            advertising::receive_late(radio, device);
            assert_eq!(device.stack.requests.len(), 1);
            assert_eq!({ BB.block.cb.rxbufcntl[0] }, 0);
        }
    });
}

#[test]
fn a_late_flag_survives_an_intervening_toggle_without_replaying() {
    run(|radio, device| {
        // SAFETY: The fixture supplies one transition per slot. Slot 0's
        // flag becomes visible only when the next packet is in slot 1.
        unsafe {
            request(radio, 0);
            BB.block.cb.rxtog = 1;
            advertising::receive_late(radio, device);
            request(radio, 1);
            BB.block.cb.rxtog = 0;
            BB.block.cb.rxbufcntl[0] = 1;
            advertising::receive_late(radio, device);
            assert_eq!(device.stack.requests.len(), 2);
            assert_eq!({ BB.block.cb.rxbufcntl }, [0, 0]);

            // A fresh transition past slot 0 permits the same bytes again.
            request(radio, 0);
            BB.block.cb.rxtog = 1;
            advertising::receive_late(radio, device);
            assert_eq!(device.stack.requests.len(), 3);
        }
    });
}

#[test]
fn a_new_toggle_supersedes_an_incomplete_report() {
    run(|radio, device| {
        // SAFETY: The first transition has no published length. The
        // second transition moves past a different complete request.
        unsafe {
            request(radio, 0);
            BB.block.cb.rxdhdr[0] = 0;
            BB.block.cb.rxtog = 1;
            advertising::receive_late(radio, device);
            assert!(device.stack.requests.is_empty());

            request(radio, 1);
            BB.block.cb.rxtog = 0;
            advertising::receive_late(radio, device);
            assert_eq!(device.stack.requests.len(), 1);
        }
    });
}

#[test]
fn advertising_restart_invalidates_the_second_slot() {
    run(|radio, device| {
        device.stack.action = Action::RestartOnRequest;
        // SAFETY: The fixture supplies two filled slots. The callback
        // models stop and reopen without issuing a hardware command.
        unsafe {
            request(radio, 0);
            request(radio, 1);
            BB.block.cb.rxbufcntl = [1, 1];
            advertising::receive_late(radio, device);
            assert_eq!(device.stack.requests.len(), 1);
            assert_eq!({ BB.block.cb.rxbufcntl }, [0, 1]);
            assert_eq!({ BB.block.cb.rxstat[1] }, 0x9401);
        }
    });
}

#[test]
fn scanning_and_inactive_initiation_leave_unflagged_headers_intact() {
    run(|radio, device| {
        // SAFETY: run owns both slots. Passive scanning never needs the
        // hardware RNG. No initiation attempt is installed, so its handler
        // can retire the report without reading the clock or starting a link.
        unsafe {
            for mode in [Mode::Scanning, Mode::Initiating] {
                radio.state.mode = mode;
                BB.block.cb.rxtog = 1;
                BB.block.cb.rxahdr[0] = 0x40;
                BB.block.cb.rxdhdr[0] = 6 << 8;
                BB.block.cb.rxstat[0] = 1;
                let mut service = |radio: &mut Radio| {
                    if mode == Mode::Scanning {
                        scanning::receive(radio, device);
                    } else {
                        initiating::receive(radio);
                    }
                };
                service(radio);
                assert_eq!({ BB.block.cb.rxstat[0] }, 1);
                assert_eq!({ BB.block.cb.rxdhdr[0] }, 6 << 8);
                BB.block.cb.rxbufcntl[0] = 1;
                service(radio);
                assert_eq!({ BB.block.cb.rxstat[0] }, 0);
                assert_eq!({ BB.block.cb.rxbufcntl[0] }, 0);
                assert_eq!(device.stack.advertisements, 1);
            }
        }
    });
}

fn connection() -> crate::bluetooth::Connection {
    crate::bluetooth::Connection {
        aa: 0x4289_bed6,
        crc_init: 0x0033_2211,
        win_size: 1,
        win_offset: 0,
        interval: 24,
        latency: 0,
        timeout: 200,
        chm: [255, 255, 255, 255, 31],
        hop: 5,
        sca: 0,
    }
}

fn initiate(radio: &mut Radio) {
    radio.state.mode = Mode::Initiating;
    radio.state.attempt = Some(initiating::Attempt::replay(connection()));
}

#[test]
fn only_a_live_request_can_replace_advertising_tx() {
    for after_callback in [false, true] {
        run(|radio, device| {
            // SAFETY: The replay lock excludes other users. Model a live
            // advertiser, optionally after the handler returned without
            // scheduling a connection. Neither case grants TX ownership.
            unsafe {
                dma::prepare_tx();
                request(radio, 0);
                if after_callback {
                    BB.block.cb.rxbufcntl[0] = 1;
                    advertising::receive_late(radio, device);
                    assert_eq!(device.stack.requests.len(), 1);
                }
                BB.block.cb.txbufcntl = [0x80, 0x40];
                BB.block.cb.txdhdr = [0x1200, 0x0800];
                radio.conn_start(&connection());
                assert_eq!({ BB.block.cb.txbufcntl }, [0x80, 0x40]);
                assert_eq!({ BB.block.cb.txdhdr }, [0x1200, 0x0800]);
            }
            assert_eq!(radio.state.mode, Mode::Advertising);
            assert_eq!(radio.stats.connects, 0);
        });
    }
}

fn matched(radio: &Radio) -> bool {
    radio
        .state
        .attempt
        .as_ref()
        .is_some_and(initiating::Attempt::matched)
}

#[test]
fn initiating_retries_delayed_unflagged_report_without_writing_the_slot() {
    run(|radio, _| {
        initiate(radio);
        // SAFETY: run owns both slots. Replay FM-1 descriptor words with
        // a synthetic random peer address and delay the good status.
        unsafe {
            let peer = dma::rx_pdu(0).add(2).cast::<[u8; 6]>();
            peer.write([0xf3; 6]);
            BB.block.cb.rxahdr[0] = 0x2560;
            BB.block.cb.rxdhdr[0] = 0x2540;
            BB.block.cb.rxstat[0] = 0x9401;
            initiating::receive(radio);
            assert!(!matched(radio));
            BB.block.cb.rxtog = 1;
            BB.block.cb.rxstat[0] = 0x9400;
            initiating::receive(radio);
            assert!(!matched(radio));
            BB.block.cb.rxstat[0] = 0x9401;
            initiating::receive(radio);
            assert!(matched(radio));
            let timestamp = radio.state.matched_at;
            initiating::receive(radio);
            assert_eq!(radio.state.matched_at, timestamp);
            assert_eq!(peer.read(), [0xf3; 6]);
            assert_eq!({ BB.block.cb.rxstat[0] }, 0x9401);
            assert_eq!({ BB.block.cb.rxbufcntl }, [0, 0]);
        }
    });
}

#[test]
fn initiating_requires_a_new_toggle_after_a_peer_mismatch() {
    run(|radio, _| {
        initiate(radio);
        // SAFETY: run owns both slots and no hardware is running.
        unsafe {
            BB.block.cb.rxtog = 1;
            BB.block.cb.rxahdr = [0x2560, 0x2560];
            BB.block.cb.rxdhdr = [0x2540, 0x2540];
            BB.block.cb.rxstat = [0x9401, 0x9401];
            initiating::receive(radio);
            assert!(!matched(radio));
            for i in 0..2 {
                dma::rx_pdu(i).add(2).cast::<[u8; 6]>().write([0xf3; 6]);
            }
            initiating::receive(radio);
            assert!(!matched(radio));
            BB.block.cb.rxtog = 0;
            initiating::receive(radio);
            assert!(matched(radio));
        }
    });
}

fn accept_unflagged(radio: &mut Radio, device: &mut Device<Recorder>) {
    // SAFETY: Called under run's lock. Only column writes are stubbed.
    // The advertising and peripheral paths use the same initialized slots.
    unsafe {
        dma::prepare_tx();
        device.stack.action = Action::Connect;
        request(radio, 0);
        BB.block.cb.rxtog = 1;
        advertising::receive_late(radio, device);
        assert_eq!(device.stack.requests.len(), 1);
        assert_eq!(radio.state.mode, Mode::Connected);
        // Model the next IRQ after the synchronous transition.
        radio.state.reconfigured = false;
    }
}

#[test]
fn late_advertising_flag_is_not_connected_data() {
    run(|radio, device| {
        accept_unflagged(radio, device);
        // SAFETY: run owns the arena. Publish just the same late flag as in
        // the unflagged advertising replay, after synchronous acceptance.
        unsafe {
            BB.block.cb.rxbufcntl[0] = 1;
            dma::receive(radio, device);
        }
        assert_eq!(
            (
                device.stack.data.as_slice(),
                radio.state.rx_seen,
                radio.state.rx_sn,
                radio.state.rx_next
            ),
            ([].as_slice(), false, 0, 0)
        );
    });
}

fn first_data(late: bool) {
    run(|radio, device| {
        accept_unflagged(radio, device);
        // SAFETY: All writes happen between calls, under run's lock.
        // The real first data packet uses slot 0 after RXTOG resets.
        unsafe {
            if late {
                BB.block.cb.rxbufcntl[0] = 1;
                dma::receive(radio, device);
            }
            BB.block.cb.rxahdr[0] = 0;
            BB.block.cb.rxdhdr[0] = 0x0102;
            BB.block.cb.rxstat[0] = 1;
            dma::rx_pdu(0).add(2).write(42);
            BB.block.cb.rxtog = 1;
            BB.block.cb.rxbufcntl[0] = 1;
            dma::receive(radio, device);
            assert_eq!(
                (device.stack.data.as_slice(), { BB.block.cb.rxbufcntl[0] }),
                ([[2, 1]].as_slice(), 0)
            );
        }
    });
}

#[test]
fn first_connected_packet_without_a_late_flag() {
    first_data(false);
}

#[test]
fn first_connected_packet_after_a_late_flag() {
    first_data(true);
}

#[test]
fn a_late_discovery_slot_does_not_strand_the_first_data_packet() {
    for old in [0, 1] {
        run(|radio, device| {
            accept_unflagged(radio, device);
            let fresh = old ^ 1;
            // SAFETY: Only this fixture accesses the two initialized slots.
            // Keep the same length and status but give each a distinct payload.
            unsafe {
                BB.block.cb.rxdhdr[old] = 0x2540;
                BB.block.cb.rxdhdr[fresh] = 0x2502;
                BB.block.cb.rxstat = [1, 1];
                dma::rx_pdu(old).add(2).write(7);
                dma::rx_pdu(fresh).add(2).write(42);
                BB.block.cb.rxbufcntl = [1, 1];
                dma::receive(radio, device);
                assert_eq!({ BB.block.cb.rxbufcntl }, [0, 0]);
                assert_eq!(dma::rx_pdu(old).add(2).read(), 7);
            }
            assert_eq!(device.stack.first_bytes.as_slice(), &[42]);
            assert_eq!(usize::from(radio.state.rx_next), old);
            assert_eq!(radio.state.rx_sn, 1);
            assert_eq!(radio.stats.rx_repeat, 0);
        });
    }
}

// Conditional hardware model. As in the single-packet replay, a late
// discovery completion in slot 0 lets SN 0 arrive in slot 1. Here the
// next interrupt is delayed until both connected completions are visible.
#[test]
fn handoff_probe_reused_slot_must_not_discard_the_second_packet() {
    run(|radio, device| {
        accept_unflagged(radio, device);
        // SAFETY: run holds the replay mutex. Both RX slots are initialized
        // host RAM. Only refill a slot after the previous release.
        unsafe {
            BB.block.cb.rxstat = [1, 1];
            BB.block.cb.rxdhdr[0] = 0x2200;
            BB.block.cb.rxbufcntl[0] = 1;
            dma::receive(radio, device);
            assert_eq!({ BB.block.cb.rxbufcntl }, [0, 0]);
            assert_eq!((radio.state.rx_next, radio.state.rx_sn), (0, 0));

            // Publish SN 0 in slot 1, then SN 1 in the released slot 0.
            for (slot, header, byte) in [(1, 0x0102, 11), (0, 0x010a, 22)] {
                BB.block.cb.rxahdr[slot] = 0;
                BB.block.cb.rxdhdr[slot] = header;
                dma::rx_pdu(slot).add(2).write(byte);
                BB.block.cb.rxtog = u16::from(slot == 0);
                BB.block.cb.rxbufcntl[slot] = 1;
            }
            dma::receive(radio, device);
            assert_eq!({ BB.block.cb.rxbufcntl }, [0, 0]);
        }
        assert_eq!((radio.state.rx_next, radio.state.rx_sn), (1, 0));
        assert_eq!(
            (device.stack.first_bytes.as_slice(), radio.stats.rx_repeat),
            ([11, 22].as_slice(), 0)
        );
    });
}

#[test]
fn reused_slot_waits_for_the_first_flag_across_interrupts() {
    run(|radio, device| {
        accept_unflagged(radio, device);
        // SAFETY: The fixture owns both slots. Each flag is published
        // after its payload, and slot 0 is reused only after release.
        unsafe {
            BB.block.cb.rxstat = [1, 1];
            BB.block.cb.rxbufcntl[0] = 1;
            dma::receive(radio, device);
            assert_eq!({ BB.block.cb.rxbufcntl }, [0, 0]);

            // The second packet's flag is visible first. Never read
            // slot 1 on the strength of its header or the toggle alone.
            BB.block.cb.rxdhdr = [0x010a, 0x0102];
            dma::rx_pdu(0).add(2).write(22);
            dma::rx_pdu(1).add(2).write(11);
            BB.block.cb.rxtog = 1;
            BB.block.cb.rxbufcntl[0] = 1;
            dma::receive(radio, device);
            assert_eq!({ BB.block.cb.rxbufcntl }, [1, 0]);
            // Slot 0 is already valid for supervision. Its predecessor
            // in slot 1 still has no flag, so neither can be delivered.
            assert_eq!(radio.state.rx_credited, [true, false]);
            assert!(finish_rx_event(radio, device, 1));
            assert!(!finish_rx_event(radio, device, 2));
            assert_eq!((radio.state.rx_next, radio.state.rx_sn), (0, 0));
            assert!(device.stack.data.is_empty());

            BB.block.cb.rxbufcntl[1] = 1;
            dma::receive(radio, device);
            assert_eq!({ BB.block.cb.rxbufcntl }, [0, 0]);
            assert_eq!(radio.state.rx_credited, [false; 2]);
            assert!(finish_rx_event(radio, device, 3));
        }
        assert_eq!(device.stack.first_bytes.as_slice(), &[11, 22]);
        assert_eq!((radio.state.rx_next, radio.state.rx_sn), (1, 0));
        assert_eq!((radio.stats.rx, radio.stats.rx_repeat), (2, 0));
    });
}

#[test]
fn after_the_first_packet_a_repeat_still_precedes_new_data() {
    run(|radio, device| {
        accept_unflagged(radio, device);
        // SAFETY: run serializes the arena. Do not change either
        // descriptor until the drain has released it.
        unsafe {
            BB.block.cb.rxstat = [1, 1];
            BB.block.cb.rxdhdr = [0x0102, 0x0c00];
            dma::rx_pdu(0).add(2).write(11);
            BB.block.cb.rxbufcntl = [1, 1];
            dma::receive(radio, device);
            assert_eq!({ BB.block.cb.rxbufcntl }, [0, 0]);
            assert_eq!((radio.state.rx_next, radio.state.rx_sn), (1, 1));

            // Slot 1 previously held a late discovery report. It now
            // holds a genuine SN 0 repeat before slot 0's new SN 1.
            BB.block.cb.rxdhdr = [0x010a, 0x0102];
            dma::rx_pdu(1).add(2).write(11);
            dma::rx_pdu(0).add(2).write(22);
            BB.block.cb.rxtog = 1;
            BB.block.cb.rxbufcntl = [1, 1];
            dma::receive(radio, device);
            assert_eq!({ BB.block.cb.rxbufcntl }, [0, 0]);
        }
        assert_eq!(device.stack.first_bytes.as_slice(), &[11, 22]);
        assert_eq!((radio.state.rx_next, radio.state.rx_sn), (1, 0));
        assert_eq!((radio.stats.rx, radio.stats.rx_repeat), (2, 1));
    });
}

// Use the same ring order as handoff_probe_reused_slot_must_not_discard_the_second_packet.
// This time the second completion is a retransmission, so SN cannot tell
// which slot came first. Both flags are published in order.
#[test]
fn first_packet_retransmission_must_not_reverse_the_rx_cursor() {
    run(|radio, device| {
        accept_unflagged(radio, device);
        // SAFETY: run serializes both slots in host RAM. Publish flags
        // after payloads and reuse slots only after checking release.
        unsafe {
            BB.block.cb.rxstat = [1, 1];
            BB.block.cb.rxdhdr[0] = 0x2200;
            BB.block.cb.rxbufcntl[0] = 1;
            dma::receive(radio, device);
            assert_eq!({ BB.block.cb.rxbufcntl }, [0, 0]);

            // SN 0 in slot 1, then a repeat in slot 0. Now the hardware
            // would use slot 1 for the next packet in this ring model.
            for slot in [1, 0] {
                BB.block.cb.rxahdr[slot] = 0;
                BB.block.cb.rxdhdr[slot] = 0x0102;
                dma::rx_pdu(slot).add(2).write(11);
                BB.block.cb.rxtog = u16::from(slot == 0);
                BB.block.cb.rxbufcntl[slot] = 1;
            }
            dma::receive(radio, device);
            assert_eq!({ BB.block.cb.rxbufcntl }, [0, 0]);
            assert_eq!(device.stack.first_bytes.as_slice(), &[11]);
            assert_eq!(radio.stats.rx_repeat, 1);

            // The next two new packets are SN 1 and SN 0. Give the
            // driver an interrupt after each publication.
            for (slot, header, byte) in [(1, 0x010a, 22), (0, 0x0102, 33)] {
                BB.block.cb.rxdhdr[slot] = header;
                dma::rx_pdu(slot).add(2).write(byte);
                BB.block.cb.rxtog = u16::from(slot == 0);
                BB.block.cb.rxbufcntl[slot] = 1;
                dma::receive(radio, device);
            }
            assert_eq!({ BB.block.cb.rxbufcntl }, [0, 0]);
        }
        assert_eq!(device.stack.first_bytes.as_slice(), &[11, 22, 33]);
        assert_eq!((radio.stats.rx, radio.stats.rx_repeat), (3, 1));
        assert_eq!((radio.state.rx_next, radio.state.rx_sn), (1, 1));
    });
}

#[test]
fn delayed_repeat_flag_must_not_replay_old_payload_as_new() {
    run(|radio, device| {
        accept_unflagged(radio, device);
        // SAFETY: run serializes the arena. Do not change either
        // descriptor until the drain has released it.
        unsafe {
            BB.block.cb.rxstat = [1, 1];
            BB.block.cb.rxdhdr = [0x0102, 0x0c00];
            dma::rx_pdu(0).add(2).write(11);
            BB.block.cb.rxbufcntl = [1, 1];
            dma::receive(radio, device);
            assert_eq!({ BB.block.cb.rxbufcntl }, [0, 0]);
            assert_eq!((radio.state.rx_next, radio.state.rx_sn), (1, 1));

            // Slot 1 previously held a late discovery report. It now
            // holds a genuine SN 0 repeat before slot 0's new SN 1.
            BB.block.cb.rxdhdr = [0x010a, 0x0102];
            dma::rx_pdu(1).add(2).write(11);
            dma::rx_pdu(0).add(2).write(22);
            BB.block.cb.rxtog = 1;
            // SN 0 was received first, but only SN 1's filled flag is visible.
            // Leave both headers and payloads untouched between IRQs.
            BB.block.cb.rxbufcntl = [1, 0];
            dma::receive(radio, device);
            assert_eq!({ BB.block.cb.rxbufcntl }, [1, 0]);
            assert_eq!(device.stack.first_bytes.as_slice(), &[11]);
            assert_eq!((radio.state.rx_next, radio.state.rx_sn), (1, 1));
            BB.block.cb.rxbufcntl[1] = 1;
            dma::receive(radio, device);
            assert_eq!({ BB.block.cb.rxbufcntl }, [0, 0]);
        }
        assert_eq!(device.stack.first_bytes.as_slice(), &[11, 22]);
        assert_eq!((radio.state.rx_next, radio.state.rx_sn), (1, 0));
        assert_eq!((radio.stats.rx, radio.stats.rx_repeat), (2, 1));
    });
}

// Model two completions in radio order. Publish both flags together,
// older first, or younger first. A separate IRQ follows each publication.
fn publish_pair(
    radio: &mut Radio,
    device: &mut Device<Recorder>,
    first: usize,
    packets: [(u16, u8); 2],
    visible: [u8; 2],
) {
    publish_status_pair(
        radio,
        device,
        first,
        packets.map(|(header, byte)| (header, byte, 1)),
        visible,
    );
}

fn publish_status_pair(
    radio: &mut Radio,
    device: &mut Device<Recorder>,
    first: usize,
    packets: [(u16, u8, u16); 2],
    visible: [u8; 2],
) {
    // SAFETY: run owns the initialized host arena. Only write empty
    // slots and leave each descriptor untouched across the split drain.
    unsafe {
        assert_eq!({ BB.block.cb.rxbufcntl }, [0, 0]);
        for (slot, (header, byte, status)) in [first, first ^ 1].into_iter().zip(packets) {
            BB.block.cb.rxahdr[slot] = 0;
            BB.block.cb.rxdhdr[slot] = header;
            BB.block.cb.rxstat[slot] = status;
            dma::rx_pdu(slot).add(2).write(byte);
            BB.block.cb.rxtog = u16::from(slot == 0);
        }
        BB.block.cb.rxbufcntl = visible;
        dma::receive(radio, device);
        if visible != [1, 1] {
            BB.block.cb.rxbufcntl[usize::from(visible[0])] = 1;
            dma::receive(radio, device);
        }
        assert_eq!({ BB.block.cb.rxbufcntl }, [0, 0]);
    }
}

const PUBLICATIONS: [[u8; 2]; 3] = [[1, 1], [1, 0], [0, 1]];

fn retire_late_slot_zero(radio: &mut Radio, device: &mut Device<Recorder>, central: bool) {
    if central {
        match_unflagged(radio, device);
    } else {
        accept_unflagged(radio, device);
    }
    // SAFETY: run owns the host arena. Publish the preceding discovery
    // completion and confirm release before either slot can be reused.
    unsafe {
        BB.block.cb.rxbufcntl[0] = 1;
        dma::receive(radio, device);
        assert_eq!({ BB.block.cb.rxbufcntl }, [0, 0]);
    }
}

#[test]
fn first_repeat_and_following_wrap_in_both_roles() {
    for central in [false, true] {
        for first in [0, 1] {
            for initial in PUBLICATIONS {
                for following in PUBLICATIONS {
                    run(|radio, device| {
                        retire_late_slot_zero(radio, device, central);
                        publish_pair(radio, device, first, [(0x0102, 11); 2], initial);
                        publish_pair(
                            radio,
                            device,
                            first,
                            [(0x010a, 22), (0x0102, 33)],
                            following,
                        );
                        assert_eq!(
                            device.stack.first_bytes.as_slice(),
                            &[11, 22, 33],
                            "central={central} first={first} initial={initial:?} following={following:?}"
                        );
                        assert_eq!((radio.stats.rx, radio.stats.rx_repeat), (3, 1));
                        assert_eq!(usize::from(radio.state.rx_next), first);
                    });
                }
            }
        }
    }
}

// Simulated reports. Neither reversed flag publication nor the contents
// of a damaged header have been established on hardware. Cover both error
// bits with LLID 0 as well as plausible headers with the expected SN.
#[test]
fn initial_rx_error_keeps_the_next_pair_in_order() {
    // (header, first payload byte, status). An error does not consume SN.
    let good = (0x0102, 11, 1);
    for packets in [
        [(0x0102, 99, 4), good],
        [good, (0x010a, 99, 4)],
        [(0, 99, 4), good],
        [good, (0, 99, 4)],
        [(0, 99, 0x9408), good],
        [good, (0, 99, 0x9408)],
    ] {
        for central in [false, true] {
            for first in [0, 1] {
                for visible in PUBLICATIONS {
                    for following in PUBLICATIONS {
                        run(|radio, device| {
                            retire_late_slot_zero(radio, device, central);
                            publish_status_pair(radio, device, first, packets, visible);
                            assert_eq!(device.stack.first_bytes.as_slice(), &[11]);
                            assert_eq!((radio.stats.rx_error, radio.state.rx_sn), (1, 1));
                            publish_pair(
                                radio,
                                device,
                                first,
                                [(0x010a, 22), (0x0102, 33)],
                                following,
                            );
                            assert_eq!(
                                device.stack.first_bytes.as_slice(),
                                &[11, 22, 33],
                                "central={central} first={first} packets={packets:?} visible={visible:?} following={following:?}"
                            );
                            assert_eq!((radio.stats.rx, radio.stats.rx_repeat), (3, 0));
                            assert_eq!(usize::from(radio.state.rx_next), first);
                        });
                    }
                }
            }
        }
    }
}

// Publish one report per interrupt in radio order. After slot 0 has
// returned discovery, LLID 0 is an error even with a good status word.
#[test]
fn zero_llid_rx_error_after_an_already_retired_discovery_report() {
    for central in [false, true] {
        for bad_status in [4, 8, 1] {
            run(|radio, device| {
                retire_late_slot_zero(radio, device, central);
                // SAFETY: run owns the host arena. Only populate released
                // slots. Model a fresh event before each receive call.
                unsafe {
                    for (slot, header, byte, status) in [
                        (1, 0x0102, 11, 1),
                        (0, 0, 99, bad_status),
                        (1, 0x010a, 22, 1),
                        (0, 0x0102, 33, 1),
                    ] {
                        assert_eq!({ BB.block.cb.rxbufcntl }, [0, 0]);
                        radio.state.rx_seen = false;
                        BB.block.cb.rxahdr[slot] = 0;
                        BB.block.cb.rxdhdr[slot] = header;
                        BB.block.cb.rxstat[slot] = status;
                        dma::rx_pdu(slot).add(2).write(byte);
                        BB.block.cb.rxtog = u16::from(slot == 0);
                        BB.block.cb.rxbufcntl[slot] = 1;
                        dma::receive(radio, device);
                        assert_eq!(radio.state.rx_seen, header != 0);
                        assert_eq!(usize::from(radio.state.rx_next), slot ^ 1);
                    }
                    assert_eq!({ BB.block.cb.rxbufcntl }, [0, 0]);
                }
                assert_eq!(device.stack.first_bytes.as_slice(), &[11, 22, 33]);
                assert_eq!((radio.stats.rx_error, radio.stats.rx_repeat), (1, 0));
                #[cfg(feature = "bluetooth-trace")]
                {
                    let [_, _, late, _, data, _] = crate::bluetooth::handoff::snapshot();
                    let header = if central { 0x2540 } else { 0x2200 };
                    assert_eq!(late.expect("discovery in L0").report[1], header);
                    assert_eq!(data.expect("failed RX in D0").report, [0, 0, bad_status]);
                }
            });
        }
    }
}

#[test]
fn valid_sequence_progression_does_not_wait_for_a_full_pair() {
    run(|radio, device| {
        retire_late_slot_zero(radio, device, false);
        // SAFETY: The fixture owns the released slot and publishes its
        // flag only after completing the first connected packet.
        unsafe {
            BB.block.cb.rxdhdr[1] = 0x0102;
            BB.block.cb.rxstat[1] = 1;
            dma::rx_pdu(1).add(2).write(11);
            BB.block.cb.rxtog = 0;
            BB.block.cb.rxbufcntl[1] = 1;
            dma::receive(radio, device);
        }
        // Simulate event end. A valid SN 1 confirms order despite RXTOG
        // pointing at slot 0 and the following SN 0 flag still pending.
        radio.state.rx_seen = false;
        publish_pair(radio, device, 0, [(0x010a, 22), (0x0102, 33)], [1, 0]);
        assert_eq!(device.stack.first_bytes.as_slice(), &[11, 22, 33]);
        assert_eq!((radio.stats.rx_error, radio.stats.rx_repeat), (0, 0));
    });
}

#[test]
fn a_repeat_in_producer_order_does_not_require_a_full_pair() {
    run(|radio, device| {
        accept_unflagged(radio, device);
        // SAFETY: run owns the arena. Present one completed slot per IRQ,
        // advancing the producer normally before each call.
        unsafe {
            BB.block.cb.rxbufcntl[0] = 1;
            dma::receive(radio, device);
            for (slot, header, byte) in [(1, 0x0102, 11), (0, 0x0102, 11), (1, 0x010a, 22)] {
                assert_eq!({ BB.block.cb.rxbufcntl }, [0, 0]);
                BB.block.cb.rxdhdr[slot] = header;
                BB.block.cb.rxstat[slot] = 1;
                dma::rx_pdu(slot).add(2).write(byte);
                BB.block.cb.rxtog = u16::from(slot == 0);
                BB.block.cb.rxbufcntl[slot] = 1;
                dma::receive(radio, device);
            }
            assert_eq!({ BB.block.cb.rxbufcntl }, [0, 0]);
        }
        assert_eq!(device.stack.first_bytes.as_slice(), &[11, 22]);
        assert_eq!((radio.stats.rx, radio.stats.rx_repeat), (2, 1));
    });
}

#[cfg(feature = "bluetooth-trace")]
#[test]
fn lone_other_slot_is_observed_without_skipping_the_cursor() {
    use crate::bluetooth::handoff::{early_single_counts, pair_counts, single_counts};
    run(|radio, device| {
        accept_unflagged(radio, device);
        let early = early_single_counts();
        let steady = single_counts();
        let pairs = pair_counts();
        // Publish slot 1 alone, then reveal its predecessor. Repeat the
        // same split after both slots have carried connected packets.
        for (first, second) in [(11, 22), (33, 44)] {
            // SAFETY: run owns the host arena. Fill only released slots.
            // Publish both flags independently and leave the held slot
            // intact until the driver has returned it.
            unsafe {
                assert_eq!({ BB.block.cb.rxbufcntl }, [0, 0]);
                BB.block.cb.rxdhdr = [0x0102, 0x010a];
                BB.block.cb.rxstat = [1, 1];
                dma::rx_pdu(0).add(2).write(first);
                dma::rx_pdu(1).add(2).write(second);
                BB.block.cb.rxtog = 0;
                BB.block.cb.rxbufcntl[1] = 1;
                dma::receive(radio, device);
                assert_eq!({ BB.block.cb.rxbufcntl }, [0, 1]);
                assert_eq!((radio.state.rx_next, radio.state.rx_sn), (0, 0));
                assert_eq!(early_single_counts().1, early.1 + 1);
                assert_eq!(single_counts().1, steady.1 + u16::from(first == 33));
                assert_eq!(pair_counts(), pairs);
                BB.block.cb.rxbufcntl[0] = 1;
                dma::receive(radio, device);
                assert_eq!({ BB.block.cb.rxbufcntl }, [0, 0]);
            }
        }
        // After consuming the first slot of each pair, the remaining
        // slot is a second single observation, this time in order.
        assert_eq!(early_single_counts(), (early.0 + 2, early.1 + 1));
        assert_eq!(single_counts(), (steady.0 + 2, steady.1 + 1));
        assert_eq!(pair_counts(), (pairs.0 + 1, pairs.1));
        assert_eq!(device.stack.first_bytes.as_slice(), &[11, 22, 33, 44]);
    });
}

#[cfg(feature = "bluetooth-trace")]
#[test]
fn steady_toggle_disagreement_is_diagnostic_only() {
    use crate::bluetooth::handoff::pair_counts;
    run(|radio, device| {
        accept_unflagged(radio, device);
        publish_pair(radio, device, 0, [(0x0102, 11), (0x010a, 22)], [1, 1]);
        let (pairs, different) = pair_counts();
        // SAFETY: The fixture holds both released slots. Repeat the
        // same order with RXTOG deliberately contradicting the cursor.
        unsafe {
            dma::rx_pdu(0).add(2).write(33);
            dma::rx_pdu(1).add(2).write(44);
            BB.block.cb.rxtog = 1;
            BB.block.cb.rxbufcntl = [1, 1];
            dma::receive(radio, device);
            assert_eq!({ BB.block.cb.rxbufcntl }, [0, 0]);
        }
        assert_eq!(device.stack.first_bytes.as_slice(), &[11, 22, 33, 44]);
        assert_eq!(pair_counts(), (pairs + 1, different + 1));
    });
}

#[test]
fn two_late_flags_preserve_the_cursor_and_expected_sequence_number() {
    run(|radio, device| {
        accept_unflagged(radio, device);
        // SAFETY: The host fixture owns both slots. Both old reports become
        // visible after the toggle reset, with no connected packet yet.
        unsafe {
            BB.block.cb.rxstat = [1, 1];
            BB.block.cb.rxdhdr = [0x2200, 0x0c00];
            BB.block.cb.rxbufcntl = [1, 1];
            dma::receive(radio, device);
            assert_eq!({ BB.block.cb.rxbufcntl }, [0, 0]);
            assert_eq!({ BB.block.cb.rxdhdr }, [0x2200, 0x0c00]);
        }
        assert!(!radio.state.rx_seen);
        assert_eq!((radio.state.rx_next, radio.state.rx_sn), (0, 0));
        assert!(device.stack.data.is_empty());
        // SAFETY: The fixture still owns both slots. Publish SN 1 before
        // SN 0. No completion may be counted as a repeat or lost.
        unsafe {
            BB.block.cb.rxdhdr = [0x0102, 0x010a];
            dma::rx_pdu(0).add(2).write(11);
            dma::rx_pdu(1).add(2).write(22);
            BB.block.cb.rxbufcntl[1] = 1;
            dma::receive(radio, device);
            assert_eq!({ BB.block.cb.rxbufcntl }, [0, 1]);
            BB.block.cb.rxbufcntl[0] = 1;
            dma::receive(radio, device);
            assert_eq!({ BB.block.cb.rxbufcntl }, [0, 0]);
        }
        assert_eq!(device.stack.first_bytes.as_slice(), &[11, 22]);
        assert_eq!(radio.stats.rx_repeat, 0);
        #[cfg(feature = "bluetooth-trace")]
        {
            let [before, after, late0, late1, data0, data1] =
                crate::bluetooth::handoff::snapshot().map(|s| s.expect("complete trace"));
            assert_eq!((before.flags & 4, after.flags & 4), (4, 0));
            assert_eq!((late0.report[1], late1.report[1]), (0x2200, 0x0c00));
            assert_eq!((data0.report[1], data1.report[1]), (0x0102, 0x010a));
            assert_eq!((data0.flags & 0x1b, data1.flags & 0x1b), (3, 0x1a));
        }
    });
}

#[test]
fn both_inherited_slots_accept_data_of_the_same_length_as_their_requests() {
    for late in [false, true] {
        run(|radio, device| {
            // SAFETY: run serializes access to the inert host arena. Install
            // TX before entering the connection. Model an unflagged SCAN_REQ
            // in slot 0 followed by an unflagged CONNECT_IND in slot 1.
            unsafe {
                dma::prepare_tx();
                request(radio, 0);
                BB.block.cb.rxahdr[0] = 0x0c83;
                BB.block.cb.rxdhdr[0] = 0x0c00;
                BB.block.cb.rxtog = 1;
                advertising::receive_late(radio, device);
                assert!(device.stack.requests.is_empty());

                device.stack.action = Action::Connect;
                request(radio, 1);
                BB.block.cb.rxtog = 0;
                advertising::receive_late(radio, device);
                assert_eq!(radio.state.mode, Mode::Connected);
                radio.state.reconfigured = false;
            }

            for (index, len, flags) in [(0, 12u8, 2u8), (1, 34, 10)] {
                // SAFETY: The lock is still held. Each synthetic handoff
                // occurs between handler calls. Both payloads fit in the
                // 264 bytes after the slot prefix and data header.
                unsafe {
                    if late {
                        BB.block.cb.rxbufcntl[index] = 1;
                        dma::receive(radio, device);
                        assert_eq!({ BB.block.cb.rxbufcntl[index] }, 0);
                        assert_eq!(usize::from(radio.state.rx_next), index);
                        assert_eq!(usize::from(radio.state.rx_sn), index);
                        assert_eq!(device.stack.data.len(), index);
                    }
                    // LLID 2 with SN 0, then LLID 2 with SN 1.
                    BB.block.cb.rxahdr[index] = 0;
                    BB.block.cb.rxdhdr[index] = u16::from_le_bytes([flags, len]);
                    BB.block.cb.rxstat[index] = 1;
                    dma::rx_pdu(index).add(2).write_bytes(42, usize::from(len));
                    BB.block.cb.rxtog ^= 1;
                    BB.block.cb.rxbufcntl[index] = 1;
                    dma::receive(radio, device);
                    assert_eq!({ BB.block.cb.rxbufcntl[index] }, 0);
                }
            }
            assert_eq!(device.stack.data.as_slice(), &[[2, 12], [10, 34]]);
            assert_eq!((radio.state.rx_next, radio.state.rx_sn), (0, 0));
            assert_eq!(radio.stats.rx, 2);
            assert_eq!((radio.stats.rx_repeat, radio.stats.rx_error), (0, 0));
        });
    }
}

#[test]
fn short_flagged_request_does_not_acquire_a_synthetic_length() {
    run(|radio, device| {
        // SAFETY: run holds exclusive host access. Advertise type 5 and
        // only 12 payload bytes. The remainder is not part of this packet.
        unsafe {
            request(radio, 0);
            // Leave the first request unflagged, so its tail remains in
            // slot 0. Observe a second transition through slot 1.
            BB.block.cb.rxtog = 1;
            advertising::receive_late(radio, device);
            request(radio, 1);
            BB.block.cb.rxtog = 0;
            advertising::receive_late(radio, device);
            assert_eq!(device.stack.requests.len(), 2);
            device.stack.requests.clear();

            // A new short transfer overwrites the two addresses only.
            // Both lengths say 12 even though the type says CONNECT_IND.
            let bytes = [1, 1, 1, 1, 1, 1, 1, 2, 3, 4, 5, 6];
            dma::rx_pdu(0).add(2).cast::<[u8; 12]>().write(bytes);
            BB.block.cb.rxtog = 1;
            BB.block.cb.rxahdr[0] = 0x0c85;
            BB.block.cb.rxdhdr[0] = 12 << 8;
            BB.block.cb.rxbufcntl[0] = 1;
            advertising::receive_late(radio, device);
            assert!(
                device.stack.requests.is_empty(),
                "delivered {:?}",
                device.stack.requests
            );
        }
    });
}

#[test]
fn separate_scan_report_cannot_be_reinterpreted_as_an_inline_connection() {
    run(|radio, device| {
        // SAFETY: run serializes the host SRAM arena. Both slot indices are
        // valid. All fixture writes happen between driver calls.
        unsafe {
            // A failed unflagged frame leaves bytes 12 and 13 in slot 0.
            request(radio, 0);
            let data = dma::rx_pdu(0).add(2);
            data.add(12).cast::<[u8; 2]>().write([5, 6]);
            BB.block.cb.rxstat[0] = 2;
            BB.block.cb.rxtog = 1;
            advertising::receive_late(radio, device);
            request(radio, 1);
            BB.block.cb.rxstat[1] = 2;
            BB.block.cb.rxtog = 0;
            advertising::receive_late(radio, device);
            assert!(device.stack.requests.is_empty());

            // A 12-byte SCAN_REQ for a different advertiser. The first
            // two address bytes resemble an inline CONNECT_IND header.
            // The last four bytes plus the stale pair match our address.
            let scan = [0x85, 34, 17, 18, 19, 20, 21, 0xc2, 1, 2, 3, 4];
            data.cast::<[u8; 12]>().write(scan);
            BB.block.cb.rxahdr[0] = 0x0c83;
            BB.block.cb.rxdhdr[0] = 0x0c00;
            BB.block.cb.rxstat[0] = 1;
            BB.block.cb.rxtog = 1;
            BB.block.cb.rxbufcntl[0] = 1;
            advertising::receive_late(radio, device);
            assert_eq!({ BB.block.cb.rxbufcntl[0] }, 0);
            assert!(
                device.stack.requests.is_empty(),
                "delivered {:?}",
                device.stack.requests
            );
        }
    });
}

// Model a Hercules match with the filled flag still pending at role change.
fn match_unflagged(radio: &mut Radio, device: &mut Device<Recorder>) {
    initiate(radio);
    finish_unflagged_match(radio, device);
}

fn finish_unflagged_match(radio: &mut Radio, device: &mut Device<Recorder>) {
    // SAFETY: run serializes the inert arena. Install the initialized
    // TX slots and finish the advertising payload before advancing RXTOG.
    unsafe {
        dma::prepare_tx();
        dma::rx_pdu(0).add(2).cast::<[u8; 6]>().write([0xf3; 6]);
        BB.block.cb.rxahdr[0] = 0x2560;
        BB.block.cb.rxdhdr[0] = 0x2540;
        BB.block.cb.rxstat[0] = 0x9401;
        BB.block.cb.rxtog = 1;
        initiating::receive(radio);
        assert!(matched(radio));
        initiating::event(radio, device);
        assert_eq!(radio.state.mode, Mode::Connected);
        radio.state.reconfigured = false;
    }
}

// These are host-side ordering hypotheses. No claim is made here that
// this order of descriptor writes has been observed on a physical FM-1.
#[test]
fn central_late_initiating_flag_is_not_connected_data() {
    run(|radio, device| {
        match_unflagged(radio, device);
        // SAFETY: run owns the arena. Publish the late discovery flag.
        unsafe {
            BB.block.cb.rxbufcntl[0] = 1;
            dma::receive(radio, device);
        }
        assert_eq!(
            (
                device.stack.data.as_slice(),
                radio.state.rx_seen,
                radio.state.rx_sn,
                radio.state.rx_next
            ),
            ([].as_slice(), false, 0, 0)
        );
    });
}

#[test]
fn peripheral_retains_sequence_when_both_discovery_slots_were_flagged() {
    run(|radio, device| {
        // SAFETY: run exclusively owns both test slots. Model two pending
        // advertising completions. The first callback accepts a request.
        // Only the released first slot is filled with fresh connected data.
        unsafe {
            dma::prepare_tx();
            device.stack.action = Action::Connect;
            request(radio, 0);
            request(radio, 1);
            BB.block.cb.rxbufcntl = [1, 1];
            BB.block.cb.rxtog = 0;
            advertising::receive_late(radio, device);
            assert_eq!(radio.state.mode, Mode::Connected);
            radio.state.reconfigured = false;
            BB.block.cb.rxahdr[0] = 0;
            BB.block.cb.rxdhdr[0] = 0x0102;
            BB.block.cb.rxstat[0] = 1;
            dma::rx_pdu(0).add(2).write(42);
            BB.block.cb.rxtog = 1;
            BB.block.cb.rxbufcntl[0] = 1;
            dma::receive(radio, device);
        }
        assert_eq!(
            (
                device.stack.data.as_slice(),
                radio.state.rx_sn,
                radio.state.rx_next,
                radio.stats.rx_repeat
            ),
            ([[2, 1]].as_slice(), 1, 1, 0)
        );
    });
}

#[test]
fn returning_the_match_before_reset_keeps_slot_zero_first() {
    for central in [false, true] {
        run(|radio, device| {
            // SAFETY: run owns the inert arena. Only slot zero is flagged.
            // Both roles return it before the connection setup drain.
            unsafe {
                dma::prepare_tx();
                BB.block.cb.rxtog = 1;
                if central {
                    initiate(radio);
                    dma::rx_pdu(0).add(2).cast::<[u8; 6]>().write([0xf3; 6]);
                    BB.block.cb.rxahdr[0] = 0x2560;
                    BB.block.cb.rxdhdr[0] = 0x2540;
                    BB.block.cb.rxstat[0] = 0x9401;
                    BB.block.cb.rxbufcntl[0] = 1;
                    initiating::receive(radio);
                    assert!(matched(radio));
                    // The event handler drains again before starting the link.
                    initiating::receive(radio);
                    initiating::event(radio, device);
                } else {
                    device.stack.action = Action::Connect;
                    request(radio, 0);
                    BB.block.cb.rxbufcntl[0] = 1;
                    advertising::receive_late(radio, device);
                }
                assert_eq!(radio.state.mode, Mode::Connected);
                radio.state.reconfigured = false;
                assert_eq!({ BB.block.cb.rxbufcntl }, [0, 0]);

                // Publish the younger packet first. A pre-reset return
                // cannot justify skipping the missing slot zero flag.
                BB.block.cb.rxahdr = [0, 0];
                BB.block.cb.rxdhdr = [0, 0x0102];
                BB.block.cb.rxstat = [1, 1];
                dma::rx_pdu(1).add(2).write(11);
                BB.block.cb.rxtog = 0;
                BB.block.cb.rxbufcntl[1] = 1;
                dma::receive(radio, device);
                assert_eq!({ BB.block.cb.rxbufcntl }, [0, 1]);
                assert!(device.stack.data.is_empty());
                BB.block.cb.rxbufcntl[0] = 1;
                dma::receive(radio, device);
                assert_eq!({ BB.block.cb.rxbufcntl }, [0, 0]);
            }
            assert_eq!((radio.stats.rx_error, radio.state.rx_sn), (1, 1));
            assert_eq!(radio.state.rx_next, 0);
            #[cfg(feature = "bluetooth-trace")]
            {
                let [_, _, late, _, data, _] = crate::bluetooth::handoff::snapshot();
                assert!(late.is_none());
                assert_eq!(data.expect("failed RX in D0").report, [0, 0, 1]);
            }
            publish_pair(radio, device, 0, [(0x010a, 22), (0x0102, 33)], [1, 1]);
            assert_eq!(device.stack.first_bytes.as_slice(), &[11, 22, 33]);
        });
    }
}

#[test]
fn a_release_in_an_earlier_drain_does_not_retire_a_reused_slot() {
    for central in [false, true] {
        run(|radio, device| {
            // SAFETY: run serializes the arena. Return an unrelated slot
            // in an earlier IRQ before matching an unflagged peer.
            unsafe {
                if central {
                    initiate(radio);
                    BB.block.cb.rxstat[1] = 4;
                    BB.block.cb.rxbufcntl[1] = 1;
                    initiating::receive(radio);
                    assert!(!matched(radio));
                } else {
                    request(radio, 1);
                    BB.block.cb.rxstat[1] = 4;
                    BB.block.cb.rxbufcntl[1] = 1;
                    advertising::receive_late(radio, device);
                }
                assert_eq!({ BB.block.cb.rxbufcntl }, [0, 0]);
                BB.block.cb.rxdhdr[1] = 0x0c00;
                BB.block.cb.rxstat[1] = 1;
            }
            if central {
                finish_unflagged_match(radio, device);
            } else {
                accept_unflagged(radio, device);
            }
            // SAFETY: Publish the outstanding discovery report only
            // after setup. It must not consume a connected slot.
            unsafe {
                BB.block.cb.rxbufcntl[1] = 1;
                dma::receive(radio, device);
                assert_eq!({ BB.block.cb.rxbufcntl }, [0, 0]);
            }
            assert_eq!((radio.stats.rx_error, radio.state.rx_next), (0, 0));
            publish_pair(radio, device, 0, [(0x0102, 11), (0x010a, 22)], [1, 1]);
            assert_eq!(device.stack.first_bytes.as_slice(), &[11, 22]);
        });
    }
}

// Conditional model. Both advertising slots have already been returned
// when the first data packet arrives. Only the damaged header and status
// are hypothetical here. No delayed flag or retransmission is required.
#[test]
fn zero_llid_rx_error_after_both_discovery_slots_returned_at_setup() {
    for bad_status in [4, 8, 1] {
        replay_setup_rx_error(bad_status);
    }
}

fn replay_setup_rx_error(bad_status: u16) {
    run(|radio, device| {
        // SAFETY: run serializes the initialized host arena. Use the
        // ordinary peripheral transition with two flagged requests.
        unsafe {
            dma::prepare_tx();
            device.stack.action = Action::Connect;
            request(radio, 0);
            request(radio, 1);
            BB.block.cb.rxbufcntl = [1, 1];
            BB.block.cb.rxtog = 0;
            advertising::receive_late(radio, device);
            assert_eq!(radio.state.mode, Mode::Connected);
            radio.state.reconfigured = false;
            assert_eq!({ BB.block.cb.rxbufcntl }, [0, 0]);
        }
        // One completion per IRQ in radio order. Only successful packets
        // consume SN. Slot 1's first connected reception is an error.
        for (slot, header, byte, status) in [
            (0, 0x0102, 11, 1),
            (1, 0, 99, bad_status),
            (0, 0x010a, 22, 1),
            (1, 0x0102, 33, 1),
        ] {
            // SAFETY: The host fixture still owns the arena. Refill only
            // a returned slot and publish its filled flag last.
            unsafe {
                assert_eq!(BB.block.cb.rxbufcntl[slot] & 1, 0);
                BB.block.cb.rxahdr[slot] = 0;
                BB.block.cb.rxdhdr[slot] = header;
                BB.block.cb.rxstat[slot] = status;
                dma::rx_pdu(slot).add(2).write(byte);
                BB.block.cb.rxtog = u16::from(slot == 0);
                BB.block.cb.rxbufcntl[slot] = 1;
                dma::receive(radio, device);
                assert_eq!({ BB.block.cb.rxbufcntl }, [0, 0]);
                if header == 0 {
                    assert_eq!(
                        (radio.state.rx_next, radio.state.rx_sn),
                        (0, 1),
                        "RXSTAT={bad_status}"
                    );
                }
            }
        }
        assert_eq!(device.stack.first_bytes.as_slice(), &[11, 22, 33]);
        assert_eq!((radio.stats.rx_error, radio.stats.rx_repeat), (1, 0));
        #[cfg(feature = "bluetooth-trace")]
        {
            let [_, _, _, late, _, data] = crate::bluetooth::handoff::snapshot();
            assert_eq!(
                late.expect("discovery in L1").report,
                [0x2285, 0x2200, 0x9401]
            );
            assert_eq!(data.expect("failed RX in D1").report, [0, 0, bad_status]);
        }
    });
}

fn match_across_toggle(radio: &mut Radio, old_toggle: bool, another_lap: bool) {
    initiate(radio);
    // SAFETY: run owns the initialized arena and both vectors are
    // inactive. Slot 1 has room for the peer's six bytes at offset
    // 20. Only refill a released slot, between serialized calls.
    unsafe {
        dma::prepare_tx();
        BB.block.cb.rxtog = 1;
        BB.block.cb.rxstat[0] = 4;
        BB.block.cb.rxbufcntl[0] = 1;
        initiating::receive(radio);
        assert!(!matched(radio));

        // Model the values read by the IRQ. Slot 1 completes just
        // before or just after the one toggle read. Its flag is
        // visible in both cases by the time the handler checks it.
        dma::rx_pdu(1).add(2).cast::<[u8; 6]>().write([0xf3; 6]);
        BB.block.cb.rxahdr[1] = 0x2560;
        BB.block.cb.rxdhdr[1] = 0x2540;
        BB.block.cb.rxstat[1] = 0x9401;
        BB.block.cb.rxtog = u16::from(old_toggle);
        BB.block.cb.rxbufcntl[1] = 1;
        initiating::receive(radio);
        assert!(matched(radio));
        assert_eq!({ BB.block.cb.rxbufcntl }, [0, 0]);

        // The next drain sees the movement past the same completion.
        BB.block.cb.rxtog = 0;
        initiating::receive(radio);
        if another_lap {
            // Two more observed movements identify a new use of
            // slot 1. Its discovery flag can still arrive late.
            BB.block.cb.rxtog = 1;
            initiating::receive(radio);
            BB.block.cb.rxahdr[1] = 0x2560;
            BB.block.cb.rxdhdr[1] = 0x2540;
            BB.block.cb.rxstat[1] = 0x9401;
            BB.block.cb.rxtog = 0;
            initiating::receive(radio);
        }
    }
}

#[test]
fn matching_flag_can_arrive_after_the_initiator_samples_rxtog() {
    for (old_toggle, another_lap) in [(false, false), (false, true), (true, true), (true, false)] {
        run(|radio, device| {
            match_across_toggle(radio, old_toggle, another_lap);
            // SAFETY: run still owns both initialized slots. The peer
            // matched and the final drain left both flags clear.
            unsafe {
                initiating::event(radio, device);
                assert_eq!(radio.state.mode, Mode::Connected);
                radio.state.reconfigured = false;
                if another_lap {
                    BB.block.cb.rxbufcntl[1] = 1;
                    dma::receive(radio, device);
                    assert_eq!({ BB.block.cb.rxbufcntl }, [0, 0]);
                    assert_eq!((radio.state.rx_next, radio.stats.rx_error), (0, 0));
                }
            }
            // As in the setup replay, LLID 0 with good status is a
            // hypothetical connected error in an already returned slot.
            publish_pair(radio, device, 0, [(0x0102, 11), (0, 99)], [1, 1]);
            publish_pair(radio, device, 0, [(0x010a, 22), (0x0102, 33)], [1, 1]);
            assert_eq!(
                device.stack.first_bytes.as_slice(),
                &[11, 22, 33],
                "old_toggle={old_toggle}"
            );
            assert_eq!((radio.stats.rx_error, radio.stats.rx_repeat), (1, 0));
        });
    }
}

#[test]
fn errored_advertising_flag_can_arrive_after_acceptance() {
    for status in [4, 8] {
        run(|radio, device| {
            // SAFETY: run owns the inert arena. Model an errored unflagged
            // report in slot 0 followed by an unflagged CONNECT_IND in 1.
            unsafe {
                dma::prepare_tx();
                request(radio, 0);
                BB.block.cb.rxstat[0] = status;
                BB.block.cb.rxtog = 1;
                advertising::receive_late(radio, device);
                assert!(device.stack.requests.is_empty());
                assert_eq!(radio.state.rx_next, 1);
                device.stack.action = Action::Connect;
                request(radio, 1);
                BB.block.cb.rxtog = 0;
                advertising::receive_late(radio, device);
                assert_eq!(radio.state.mode, Mode::Connected);
                assert_eq!({ BB.block.cb.rxstat[0] }, status);
                assert_eq!({ BB.block.cb.rxtog }, 0);
                radio.state.reconfigured = false;
                // Only publish the old flag. No data or toggle changes.
                BB.block.cb.rxbufcntl[0] = 1;
                dma::receive(radio, device);
                assert_eq!({ BB.block.cb.rxbufcntl }, [0, 0]);
            }
            publish_pair(radio, device, 0, [(0x0102, 11), (0x010a, 22)], [1, 1]);
            publish_pair(radio, device, 0, [(0x0102, 33), (0x010a, 44)], [1, 1]);
            assert_eq!(device.stack.first_bytes.as_slice(), &[11, 22, 33, 44]);
        });
    }
}

#[test]
fn a_hidden_second_flag_can_make_a_connected_error_look_late() {
    for returned in [true, false] {
        run(|radio, device| {
            if returned {
                // SAFETY: run owns both slots. Return both flags during setup.
                unsafe {
                    dma::prepare_tx();
                    device.stack.action = Action::Connect;
                    request(radio, 0);
                    request(radio, 1);
                    BB.block.cb.rxbufcntl = [1, 1];
                    advertising::receive_late(radio, device);
                    assert_eq!(radio.state.mode, Mode::Connected);
                    radio.state.reconfigured = false;
                }
            } else {
                accept_unflagged(radio, device);
            }
            // The connected ring has wrapped, but only the first flag is
            // visible. The slot 0 error must still be counted once.
            publish_status_pair(radio, device, 0, [(0, 99, 4), (0x0102, 11, 1)], [1, 0]);
            publish_pair(radio, device, 0, [(0x010a, 22), (0x0102, 33)], [1, 1]);
            assert_eq!(device.stack.first_bytes.as_slice(), &[11, 22, 33]);
            assert_eq!(
                (radio.stats.rx_error, radio.stats.rx_repeat),
                (1, 0),
                "returned={returned}"
            );
        });
    }
}

#[test]
fn a_late_errored_advertising_slot_one_after_the_first_connected_packet() {
    run(|radio, device| {
        // SAFETY: The fixture owns both slots throughout. Unflagged
        // scan request, bad report in 1, and CONNECT_IND in 0.
        unsafe {
            dma::prepare_tx();
            request(radio, 0);
            BB.block.cb.rxahdr[0] = 0x0c03;
            BB.block.cb.rxdhdr[0] = 0x0c00;
            BB.block.cb.rxtog = 1;
            advertising::receive_late(radio, device);
            request(radio, 1);
            BB.block.cb.rxstat[1] = 4;
            BB.block.cb.rxtog = 0;
            advertising::receive_late(radio, device);
            assert!(device.stack.requests.is_empty());
            device.stack.action = Action::Connect;
            request(radio, 0);
            BB.block.cb.rxtog = 1;
            advertising::receive_late(radio, device);
            assert_eq!(radio.state.mode, Mode::Connected);
            radio.state.reconfigured = false;
            BB.block.cb.rxahdr[0] = 0;
            BB.block.cb.rxdhdr[0] = 0x0102;
            BB.block.cb.rxstat[0] = 1;
            dma::rx_pdu(0).add(2).write(11);
            BB.block.cb.rxtog = 1;
            BB.block.cb.rxbufcntl[0] = 1;
            dma::receive(radio, device);
            assert_eq!(device.stack.first_bytes.as_slice(), &[11]);
            BB.block.cb.rxbufcntl[1] = 1;
            dma::receive(radio, device);
            assert_eq!({ BB.block.cb.rxbufcntl }, [0, 0]);
        }
        publish_pair(radio, device, 1, [(0x010a, 22), (0x0102, 33)], [1, 1]);
        assert_eq!(device.stack.first_bytes.as_slice(), &[11, 22, 33]);
    });
}

fn history_fill(slot: usize, header: u16, byte: u8, status: u16) {
    // SAFETY: run serializes access to the inert arena. Indexing the
    // flag checks the slot number before the payload write. The byte
    // at offset 20 fits in the 284-byte slot. The flag stays clear.
    unsafe {
        assert_eq!(BB.block.cb.rxbufcntl[slot] & 1, 0, "slot {slot} still held");
        BB.block.cb.rxahdr[slot] = 0;
        BB.block.cb.rxdhdr[slot] = header;
        BB.block.cb.rxstat[slot] = status;
        dma::rx_pdu(slot).add(2).write(byte);
        BB.block.cb.rxtog = u16::from(slot == 0);
    }
}

fn history_publish(radio: &mut Radio, device: &mut Device<Recorder>, slot: usize) {
    // SAFETY: run owns both initialized slots. Publish only the named
    // completion. The producer cannot run again until receive returns.
    unsafe {
        BB.block.cb.rxbufcntl[slot] = 1;
        dma::receive(radio, device);
    }
}

#[test]
fn errored_stale_discovery_in_slot_zero() {
    run(|radio, device| {
        accept_unflagged(radio, device);
        // SAFETY: run owns the arena. Only the stale status changes
        // before publication. The toggle stays at its reset value.
        unsafe { BB.block.cb.rxstat[0] = 0x9404 };
        history_publish(radio, device, 0);
        for (slot, header, byte) in [
            (0, 0x0102, 11),
            (1, 0x010a, 22),
            (0, 0x0102, 33),
            (1, 0x010a, 44),
        ] {
            history_fill(slot, header, byte, 1);
            history_publish(radio, device, slot);
        }
        assert_eq!(device.stack.first_bytes.as_slice(), &[11, 22, 33, 44]);
        assert_eq!(radio.stats.rx_error, 1);
    });
}

#[test]
fn wrapped_error_with_delayed_second_flag() {
    run(|radio, device| {
        accept_unflagged(radio, device);
        history_fill(0, 0x0102, 99, 4);
        history_fill(1, 0x0102, 22, 1); // retransmission, flag delayed
        history_publish(radio, device, 0);
        history_publish(radio, device, 1);
        for (slot, header, byte) in [(0, 0x010a, 33), (1, 0x0102, 44)] {
            history_fill(slot, header, byte, 1);
            history_publish(radio, device, slot);
        }
        assert_eq!(device.stack.first_bytes.as_slice(), &[22, 33, 44]);
        assert_eq!(radio.stats.rx_error, 1);
    });
}

#[test]
fn wrapped_error_refilled_before_second_flag() {
    run(|radio, device| {
        accept_unflagged(radio, device);
        history_fill(0, 0x0102, 99, 4);
        history_fill(1, 0x0102, 22, 1); // retransmission, flag delayed
        history_publish(radio, device, 0);
        history_fill(0, 0x010a, 33, 1);
        history_publish(radio, device, 0);
        history_publish(radio, device, 1);
        history_fill(1, 0x0102, 44, 1);
        history_publish(radio, device, 1);
        assert_eq!(device.stack.first_bytes.as_slice(), &[22, 33, 44]);
        assert_eq!(radio.stats.rx_error, 1);
    });
}

#[test]
fn errored_stale_discovery_in_slot_one() {
    run(|radio, device| {
        accept_unflagged(radio, device);
        // SAFETY: run owns the arena. Only the stale status changes
        // before publication. The toggle stays at its reset value.
        unsafe { BB.block.cb.rxstat[1] = 0x9404 };
        history_publish(radio, device, 1);
        for (slot, header, byte) in [
            (0, 0x0102, 11),
            (1, 0x010a, 22),
            (0, 0x0102, 33),
            (1, 0x010a, 44),
        ] {
            history_fill(slot, header, byte, 1);
            history_publish(radio, device, slot);
        }
        assert_eq!(device.stack.first_bytes.as_slice(), &[11, 22, 33, 44]);
        assert_eq!(radio.stats.rx_error, 1);
    });
}

#[test]
fn two_wrapped_errors() {
    run(|radio, device| {
        accept_unflagged(radio, device);
        history_fill(0, 0x0102, 99, 4);
        history_fill(1, 0x0102, 98, 4); // flag delayed
        history_publish(radio, device, 0);
        history_publish(radio, device, 1);
        for (slot, header, byte) in [(0, 0x0102, 22), (1, 0x010a, 33)] {
            history_fill(slot, header, byte, 1);
            history_publish(radio, device, slot);
        }
        assert_eq!(device.stack.first_bytes.as_slice(), &[22, 33]);
        assert_eq!(radio.stats.rx_error, 2);
    });
}

// A real first packet, its repeat, and a second packet. Publishing
// the repeat alone after a wrap used to strand 22 until a fourth fill.
#[test]
fn silence_after_delayed_repeat_still_delivers_the_last_packet() {
    run(|radio, device| {
        retire_late_slot_zero(radio, device, false);
        history_fill(0, 0x0102, 11, 1);
        history_publish(radio, device, 0);
        history_fill(1, 0x0102, 11, 1);
        history_fill(0, 0x010a, 22, 1);
        history_publish(radio, device, 1);
        history_publish(radio, device, 0);
        assert_eq!(device.stack.first_bytes.as_slice(), &[11, 22]);

        // SAFETY: No producer or DMA runs during this extra event drain.
        unsafe { dma::receive(radio, device) };
        assert_eq!(device.stack.first_bytes.as_slice(), &[11, 22]);
        history_fill(1, 0x0102, 33, 1);
        history_publish(radio, device, 1);
        assert_eq!(device.stack.first_bytes.as_slice(), &[11, 22, 33]);
        assert_eq!((radio.stats.rx_repeat, radio.stats.rx_error), (1, 0));
    });
}

#[test]
fn clean_and_damaged_discovery_can_both_arrive_after_setup() {
    run(|radio, device| {
        accept_unflagged(radio, device);
        history_fill(0, 0x2200, 99, 0x9401);
        history_fill(1, 0x2200, 99, 0x9404);
        // SAFETY: run owns both reports. Setup has reset the toggle.
        unsafe {
            BB.block.cb.rxbufcntl = [1, 1];
            dma::receive(radio, device);
        }
        assert_eq!(radio.stats.rx_error, 1);
        history_fill(1, 0x0102, 11, 1);
        history_publish(radio, device, 1);
        assert_eq!(device.stack.first_bytes.as_slice(), &[11]);
    });
}

#[test]
fn accepted_copy_survives_silence_and_callback_restart() {
    use crate::bluetooth::state::RxOrder;
    for restart in [false, true] {
        run(|radio, device| {
            retire_late_slot_zero(radio, device, false);
            history_fill(0, 0x0102, 11, 1);
            history_publish(radio, device, 0);
            history_fill(1, 0x0102, 11, 1);
            history_fill(0, 0x010a, 22, 1);
            history_publish(radio, device, 1);
            if restart {
                device.stack.action = Action::RestartOnReceive;
            }
            history_publish(radio, device, 0);
            assert_eq!(device.stack.first_bytes.as_slice(), &[11, 22]);
            // SAFETY: run excludes other users of the fixture.
            let flags = unsafe { BB.block.cb.rxbufcntl };
            if restart {
                assert!(radio.state.reconfigured);
                assert_eq!(flags, [1, 1]);
                assert!(!radio.state.rx_seen);
                assert_eq!(radio.state.rx_credited, [false; 2]);
                return;
            }
            assert!(radio.state.rx_order == RxOrder::Accepted);
            assert_eq!(flags, [1, 0]);
            radio.state.rx_seen = false;
            // SAFETY: Neither slot has changed during this quiet event.
            unsafe { dma::receive(radio, device) };
            assert!(!radio.state.rx_seen);
            history_fill(1, 1, 0, 1);
            history_publish(radio, device, 1);
            assert!(radio.state.rx_seen);
            assert_eq!(radio.stats.rx, 3);
            assert_eq!(device.stack.first_bytes.as_slice(), &[11, 22]);
        });
    }
}

#[test]
fn accepted_younger_copy_accounts_for_the_older_report_once() {
    for damaged in [false, true] {
        run(|radio, device| {
            retire_late_slot_zero(radio, device, false);
            history_fill(0, 0x0102, 11, 1);
            history_publish(radio, device, 0);
            history_fill(1, 0x0102, 11, 1);
            history_fill(0, 0x010a, 22, if damaged { 4 } else { 1 });
            history_publish(radio, device, 1);
            // First publish the younger copy. The older 0 is still hidden.
            history_fill(1, 0x010a, 22, 1);
            history_publish(radio, device, 1);
            assert_eq!(device.stack.first_bytes.as_slice(), &[11, 22]);
            radio.state.rx_seen = false;
            history_publish(radio, device, 0);
            assert_eq!(radio.state.rx_seen, !damaged);
            assert_eq!(radio.stats.rx_error, u32::from(damaged));
            assert_eq!(radio.stats.rx_repeat, if damaged { 1 } else { 2 });
            assert_eq!(radio.stats.rx, 2);
            assert_eq!(radio.state.rx_sn, 0);
            assert_eq!(device.stack.first_bytes.as_slice(), &[11, 22]);
        });
    }
}

#[cfg(test)]
fn finish_rx_event(radio: &mut Radio, device: &mut Device<Recorder>, next: u16) -> bool {
    // SAFETY: run serializes both simulated IRQs. RX uses only the live
    // connection's initialized slots and the producer stays idle until return.
    unsafe { dma::receive(radio, device) };
    let (counter, received) = super::super::connection::take_event(&mut radio.state, next)
        .expect("a new connection event in the replay");
    assert_eq!(counter, next.wrapping_sub(1));
    received
}

#[cfg(test)]
fn replay_retry_credit(central: bool) {
    run(|radio, device| {
        if central {
            match_unflagged(radio, device);
        } else {
            accept_unflagged(radio, device);
        }
        // Every completion publishes immediately. After the first good
        // empty PDU, an ACK is lost. A damaged copy and a valid retry
        // follow. The fourth event contains only a damaged report.
        let mut received = [false; 4];
        let reports = [(0, 1, 1), (1, 1, 4), (0, 1, 1), (1, 9, 4)];
        for (i, (slot, header, status)) in reports.into_iter().enumerate() {
            history_fill(slot, header, 0, status);
            history_publish(radio, device, slot);
            let next = u16::try_from(i).expect("four events").wrapping_add(1);
            received[i] = finish_rx_event(radio, device, next);
        }
        assert!(device.stack.data.is_empty());
        assert_eq!(radio.state.rx_sn, 1);
        assert_eq!(radio.stats.rx, 1);
        assert_eq!(radio.stats.rx_repeat, 1);
        assert_eq!(radio.stats.rx_error, 2);
        assert_eq!(received, [true, false, true, false]);
    });
}

#[test]
fn central_valid_retry_counts_in_its_own_event() {
    replay_retry_credit(true);
}

#[test]
fn peripheral_valid_retry_counts_in_its_own_event() {
    replay_retry_credit(false);
}

#[test]
fn held_retry_counts_once_even_if_the_peer_goes_quiet() {
    run(|radio, device| {
        accept_unflagged(radio, device);
        let mut received = [false; 5];
        for (i, (slot, status)) in [(0, 1), (1, 4), (0, 1)].into_iter().enumerate() {
            history_fill(slot, 1, 0, status);
            history_publish(radio, device, slot);
            let next = u16::try_from(i).expect("three events").wrapping_add(1);
            received[i] = finish_rx_event(radio, device, next);
        }
        // A held descriptor alone cannot refresh later quiet events.
        received[3] = finish_rx_event(radio, device, 4);
        received[4] = finish_rx_event(radio, device, 5);
        assert_eq!(received, [true, false, true, false, false]);
    });
}
