// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Replay descriptor publication and callbacks against ordinary host RAM.
//! No live DMA, interrupt timing, or register access is modeled here.

extern crate std;

use super::super::{Mode, baseband::BB, dma, registers::Link, rf::Rf, state::TxSlot};
use super::{
    Advertising, Device, DriverState, Handler, Radio, Stats, Timing, Token, advertising,
    initiating, scanning,
};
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
    Connect,
}

#[derive(Default)]
struct Recorder {
    requests: heapless::Vec<[u8; 36], 4>,
    advertisements: usize,
    data: heapless::Vec<[u8; 2], 4>,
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
    fn receive(&mut self, _: &mut Radio, packet: &[u8], _: &mut [u8; 251]) {
        self.data
            .push(*packet.first_chunk().expect("data header"))
            .expect("four callbacks fit");
    }

    fn connection_request(&mut self, radio: &mut Radio, packet: &[u8]) -> bool {
        self.requests
            .push(packet.try_into().expect("complete CONNECT_IND"))
            .expect("at most two request callbacks expected");
        if matches!(self.action, Action::RestartOnRequest) {
            radio.state.reconfigured = true;
        }
        if matches!(self.action, Action::Connect) {
            // The advertised request from the replay fixture.
            radio.conn_start(&crate::bluetooth::Connection {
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
            });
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
    static LOCK: Mutex<()> = Mutex::new(());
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
        rf: Rf::new(),
        clock: crate::bluetooth::RfClock {},
        link: Link::new(baseband),
        rng,
    };
    let mut device = Device {
        stack: Recorder::default(),
        packet: [0; 257],
        plaintext: [0; 251],
    };
    // SAFETY: The mutex excludes other users of the static, and no host
    // task starts the radio. Initialize both slots as on a stopped link.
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
        // SAFETY: The fixture supplies two filled slots. Only the restart
        // flag is modeled, without issuing a hardware command.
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

fn initiate(radio: &mut Radio) {
    radio.state.mode = Mode::Initiating;
    radio.state.attempt = Some(initiating::Attempt::replay(crate::bluetooth::Connection {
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
    }));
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
