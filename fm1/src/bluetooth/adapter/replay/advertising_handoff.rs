// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! A filled flag and an advertising toggle can be observed at different times.

use super::*;

// Two unflagged reports bring RXTOG back to slot 0. A delayed flag
// may still belong to the first report, even after slot 1 was consumed.
fn two_requests(radio: &mut Radio, device: &mut Device<Recorder>, first_connect: bool) {
    // SAFETY: run owns the initialized host arena. Publish complete
    // separate-header reports, changing slots only between drains.
    unsafe {
        dma::prepare_tx();
        for i in [0, 1] {
            request(radio, i);
            if i == 1 || !first_connect {
                BB.block.cb.rxahdr[i] = 0x0c03;
                BB.block.cb.rxdhdr[i] = 0x0c00;
            }
            BB.block.cb.rxtog = u16::from(i == 0);
            advertising::receive_late(radio, device);
        }
    }
    assert_eq!(device.stack.requests.len(), usize::from(first_connect));
    assert_eq!(radio.state.rx_next, 0);
    device.stack.action = Action::Connect;
}

#[test]
fn peripheral_request_after_two_unflagged_scans() {
    for old_toggle in [false, true] {
        run(|radio, device| {
            two_requests(radio, device, false);
            // SAFETY: Only this producer writes the idle fixture. Model a
            // fresh, complete CONNECT_IND in slot 0. The toggle may still
            // name slot 0 when the handler acquires the flag.
            unsafe {
                request(radio, 0);
                BB.block.cb.rxbufcntl[0] = 1;
                BB.block.cb.rxtog = u16::from(!old_toggle);
                advertising::receive_late(radio, device);
            }
            assert_eq!(device.stack.requests.len(), 1, "old_toggle={old_toggle}");
            assert_eq!(radio.state.mode, Mode::Connected);
        });
    }
}

#[test]
fn late_connect_flag_needs_a_new_toggle_to_repeat_the_callback() {
    for fresh in [false, true] {
        run(|radio, device| {
            two_requests(radio, device, true);
            // SAFETY: The complete request in slot 0 is unchanged. Only
            // a fresh transition past that slot identifies another PDU
            // with exactly the same bytes. Both flags must be retired.
            unsafe {
                BB.block.cb.rxbufcntl[0] = 1;
                BB.block.cb.rxtog = u16::from(fresh);
                advertising::receive_late(radio, device);
                assert_eq!({ BB.block.cb.rxbufcntl }, [0, 0]);
            }
            assert_eq!(device.stack.requests.len(), if fresh { 2 } else { 1 });
            assert_eq!(radio.state.mode == Mode::Connected, fresh);
        });
    }
}

#[test]
fn delayed_scan_flag_requires_positive_evidence_of_reuse() {
    for (header, len, status) in [(3, 12, 1), (5, 33, 1), (0, 34, 1), (5, 34, 0), (5, 34, 4)] {
        run(|radio, device| {
            two_requests(radio, device, false);
            // SAFETY: The replay mutex excludes other users. Leave valid
            // connection bytes in the slot, but no fresh toggle and no
            // complete, error-free CONNECT_IND report to authorize them.
            unsafe {
                BB.block.cb.rxahdr[0] = header;
                BB.block.cb.rxdhdr[0] = len << 8;
                BB.block.cb.rxstat[0] = status;
                BB.block.cb.rxbufcntl[0] = 1;
                advertising::receive_late(radio, device);
                assert_eq!({ BB.block.cb.rxbufcntl }, [0, 0]);
            }
            assert!(device.stack.requests.is_empty());
            assert_eq!(radio.state.mode, Mode::Advertising);
        });
    }
}
