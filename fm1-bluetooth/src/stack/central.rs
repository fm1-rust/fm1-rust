// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Connection, pairing, discovery, and disconnect policy for a central.

use super::adapter::ble_app_state;
use super::gatt::{ble_gattc_event, ble_gattc_reset, ble_gattc_retry, ble_gattc_start};
use super::initiator::{
    ble_ll_central, ble_ll_conn_update, ble_ll_connect, ble_ll_connect_cancel, ble_ll_initiating,
    ble_ll_start_enc,
};
use super::link::{
    BLE_ERR_MIC_FAILURE, BLE_ERR_PIN_KEY_MISSING, BLE_ERR_REMOTE_USER, ble_ll_disconnect,
    ble_ll_encryption_support, ble_ll_tx_room, ll_params_ok,
};
use super::radio::ble_hw_time_us;
use super::security::{ble_smp_pair, smp_init_rsp_late, smp_init_timed_out};
use crate::platform::fm1_ble_pairing_allowed;
const BLE_CF_NEED_PAIR: u32 = 8;
const BLE_CF_PAIR_LOST: u8 = 9;

// A missing feature report should not block an otherwise usable MIDI
// connection. This bounds only the wait for features, never pairing.
const FEATURE_WAIT_US: u32 = 2_000_000;

#[derive(Copy, Clone)]
#[repr(C)]
pub(super) struct CentralState {
    pub(super) st: u8,
    pub(super) fail: u8,
    pub(super) code: u8,
    pub(super) enc_tried: u8,
    pub(super) pairing: u8,
    pub(super) encrypted: u8,
    pub(super) mitm: u8,
    pub(super) auth: u8,
    pub(super) leave: u8,
    pub(super) repair: u8,
    pub(super) prompted: u8,
    pub(super) gatt_after_keys: u8,
    pub(super) late_due: u8,
    pub(super) defer_discovery: bool,
    connected_at: u32,
    pub(super) leave_t: u32,
    pub(super) peer: ble_peer,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub(super) struct ble_peer {
    pub(super) addr: [u8; 6],
    pub(super) addr_rand: u8,
    pub(super) bonded: u8,
    pub(super) sec: u8,
    pub(super) ltk: [u8; 16],
    pub(super) rand: [u8; 8],
    pub(super) ediv: u16,
}
const BLE_CF_NONE: u32 = 0;
const BLE_CS_SETUP: u32 = 2;
const BLE_CS_IDLE: u32 = 0;
pub(super) const BLE_CF_KEY: u32 = 7;
const BLE_CF_LOST: u32 = 1;
const BLE_CS_READY: u32 = 3;
const BLE_CF_PAIRING: u32 = 3;
pub(super) const BLE_CF_AUTH: u32 = 4;
const BLE_CF_NEED_MITM: u32 = 6;
pub(super) const BLE_CF_NO_MIDI: u32 = 2;
pub(super) const BLE_CF_GATT: u32 = 5;
const BLE_CS_CONNECTING: u32 = 1;

pub(super) static mut bcen: CentralState = CentralState {
    st: 0,
    fail: 0,
    code: 0,
    enc_tried: 0,
    pairing: 0,
    encrypted: 0,
    mitm: 0,
    auth: 0,
    leave: 0,
    repair: 0,
    prompted: 0,
    gatt_after_keys: 0,
    late_due: 0,
    defer_discovery: false,
    connected_at: 0,
    leave_t: 0,
    peer: ble_peer {
        addr: [0; 6],
        addr_rand: 0,
        bonded: 0,
        sec: 0,
        ltk: [0; 16],
        rand: [0; 8],
        ediv: 0,
    },
};

pub(super) unsafe fn ble_central_fail() -> u8 {
    return bcen.fail;
}

pub(super) unsafe fn ble_central_code() -> u8 {
    return bcen.code;
}

pub(super) unsafe fn ble_central_connect(peer: &ble_peer, prefer_encryption: bool) -> i32 {
    if ble_ll_connect(&peer.addr, peer.addr_rand) == 0 {
        return 0;
    }
    bcen.prompted = 0;
    bcen.defer_discovery = prefer_encryption && fm1_ble_pairing_allowed() != 0;
    bcen.peer = *peer;
    bcen.st = BLE_CS_CONNECTING as u8;
    bcen.fail = BLE_CF_NONE as u8;
    bcen.code = 0;
    1
}

pub(super) unsafe fn ble_central_cancel() {
    if ble_ll_initiating() != 0 {
        ble_ll_connect_cancel();
        bcen.st = BLE_CS_IDLE as u8;
    } else if ble_ll_central() != 0 {
        ble_ll_disconnect(BLE_ERR_REMOTE_USER as u8);
    }
}

unsafe fn bcen_fail(why: u8, code: u8) {
    if bcen.fail as i32 == BLE_CF_NONE as i32 {
        bcen.fail = why;
        bcen.code = code;
    }
    if bcen.leave == 0 {
        bcen.leave = 1;
        bcen.leave_t = ble_hw_time_us();
    }
}

pub(super) unsafe fn ble_central_connected() {
    if ble_ll_central() == 0 {
        return;
    }
    bcen.st = BLE_CS_SETUP as u8;
    bcen.auth = 0;
    bcen.leave = bcen.auth;
    bcen.encrypted = bcen.leave;
    bcen.pairing = bcen.encrypted;
    bcen.enc_tried = bcen.pairing;
    bcen.late_due = 0;
    bcen.gatt_after_keys = bcen.late_due;
    bcen.prompted = bcen.gatt_after_keys;
    bcen.repair = bcen.prompted;
    bcen.mitm = (if bcen.peer.sec as u32 & 2u32 != 0 {
        1u32
    } else {
        0u32
    }) as u8;
    if bcen.defer_discovery {
        bcen.connected_at = ble_hw_time_us();
        return;
    }
    ble_gattc_start();
    if bcen.peer.bonded != 0 {
        bcen.enc_tried = 1;
        ble_ll_start_enc(&{ bcen.peer.ltk }, &{ bcen.peer.rand }, bcen.peer.ediv);
    }
}

pub(super) unsafe fn ble_central_disconnected(reason: u8) {
    if bcen.st as i32 == BLE_CS_SETUP as i32 || bcen.st as i32 == BLE_CS_READY as i32 {
        if bcen.fail as i32 == BLE_CF_NONE as i32 {
            bcen.fail = if bcen.pairing != 0 {
                BLE_CF_PAIR_LOST
            } else {
                BLE_CF_LOST as u8
            };
            bcen.code = reason;
            if bcen.peer.bonded != 0
                && bcen.enc_tried != 0
                && bcen.encrypted == 0
                && bcen.pairing == 0
                && (reason as i32 == BLE_ERR_MIC_FAILURE as i32
                    || reason as i32 == BLE_ERR_PIN_KEY_MISSING as i32)
            {
                bcen.fail = BLE_CF_KEY as u8;
            }
        }
        bcen.st = BLE_CS_IDLE as u8;
    }
    ble_gattc_reset();
}

// The link layer runs feature exchange independently of ATT. Only start
// discovery once, after the peer confirms encryption and negotiated keys
// have drained, or after the open-link policy has been selected.
unsafe fn start_deferred_discovery(now: u32) {
    if bcen.pairing != 0 || bcen.gatt_after_keys != 0 {
        return;
    }
    if bcen.encrypted == 0 {
        if bcen.enc_tried != 0 {
            return;
        }
        match ble_ll_encryption_support() {
            Some(true) => {
                // Share the Security Request path, including saved-key reuse.
                bcen_secure(0);
                return;
            }
            None if now.wrapping_sub(bcen.connected_at) < FEATURE_WAIT_US => return,
            Some(false) | None => {}
        }
    }
    bcen.defer_discovery = false;
    ble_gattc_start();
}

unsafe fn bcen_pair() {
    bcen.pairing = 1;
    bcen.prompted = 1;
    ble_smp_pair(bcen.mitm as i32);
}

unsafe fn bcen_secure(code: u8) -> i32 {
    if fm1_ble_pairing_allowed() == 0 {
        bcen_fail(BLE_CF_NEED_PAIR as u8, code);
        return 0;
    }
    if bcen.pairing != 0 {
        return 1;
    }
    if bcen.encrypted != 0 {
        if code as u32 == 0x5 && bcen.auth == 0 && bcen.mitm == 0 && bcen.repair == 0 {
            bcen.mitm = 1;
            bcen.repair = 1;
            bcen_pair();
            return 1;
        }
        return 0;
    }
    if bcen.peer.bonded != 0 {
        if bcen.enc_tried == 0 {
            bcen.enc_tried = 1;
            ble_ll_start_enc(&{ bcen.peer.ltk }, &{ bcen.peer.rand }, bcen.peer.ediv);
        }
        return 1;
    }
    bcen_pair();
    return 1;
}

pub(super) unsafe fn ble_central_gattc_ready() {
    bcen.st = BLE_CS_READY as u8;
    ble_app_state();
}

pub(super) unsafe fn ble_central_gattc_fail(why: u8, code: u8) {
    bcen_fail(why, code);
}

pub(super) unsafe fn ble_central_gattc_auth(code: u8) -> i32 {
    return bcen_secure(code);
}

pub(super) unsafe fn ble_central_sec_req(auth_req: u8) {
    if auth_req as u32 & 0x4u32 != 0 {
        bcen.mitm = 1;
    }
    if bcen_secure(0) == 0 {
        ble_gattc_retry();
    }
}

pub(super) unsafe fn ble_central_encrypted() {
    bcen.encrypted = 1;
    bcen.auth = (if bcen.peer.sec as u32 & 1u32 != 0 {
        1u32
    } else {
        0u32
    }) as u8;
    if bcen.pairing == 0 {
        ble_gattc_retry();
    }
}

pub(super) unsafe fn ble_central_paired(ok: i32, reason: u8, auth: u8) {
    bcen.pairing = 0;
    if ok == 0 {
        if bcen.repair as i32 == 1 && auth == 0 && reason as u32 != 0x3 {
            bcen_fail(BLE_CF_NEED_MITM as u8, reason);
            return;
        }
        bcen_fail(
            (if reason as u32 == 0x3 {
                BLE_CF_AUTH as i32
            } else {
                BLE_CF_PAIRING as i32
            }) as u8,
            reason,
        );
        return;
    }
    if bcen.repair as i32 == 1 {
        bcen.repair = 2;
    }
    bcen.late_due = (auth == 0) as u8;
    bcen.encrypted = 1;
    bcen.auth = auth;
    bcen.gatt_after_keys = 1;
}

pub(super) unsafe fn ble_central_late_fail(reason: u8, at: i32) -> i32 {
    let late: i32 = (bcen.late_due != 0 && reason as u32 == 0x8) as i32;
    if at == 2 {
        return 0;
    }
    if late != 0 {
        bcen.late_due = 0;
    }
    return (at == 0 || late != 0) as i32;
}

pub(super) unsafe fn ble_host_enc_failed(err: u8) {
    if ble_ll_central() == 0 {
        return;
    }
    if bcen.pairing != 0 {
        bcen.pairing = 0;
        bcen_fail(BLE_CF_PAIRING as u8, err);
        return;
    }
    bcen.peer.bonded = 0;
    bcen_pair();
}

pub(super) unsafe fn ble_central_event() {
    let mut now: u32 = 0;
    if ble_ll_central() == 0 {
        return;
    }
    now = ble_hw_time_us();
    if bcen.leave != 0 {
        if ble_ll_tx_room().wrapping_add(4) >= 1024 || now.wrapping_sub(bcen.leave_t) > 1000000 {
            bcen.leave = 0;
            ble_ll_disconnect(BLE_ERR_REMOTE_USER as u8);
        }
        return;
    }
    ble_gattc_event(now);
    if bcen.gatt_after_keys != 0 && ble_ll_tx_room().wrapping_add(4) >= 1024 {
        bcen.gatt_after_keys = 0;
        ble_gattc_retry();
    }
    if bcen.repair as i32 == 1 && smp_init_rsp_late(now) != 0 {
        bcen.pairing = 0;
        bcen_fail(BLE_CF_NEED_MITM as u8, 0xff);
    } else if smp_init_timed_out(now) != 0 {
        bcen.pairing = 0;
        bcen_fail(BLE_CF_PAIRING as u8, 0xff);
    } else if bcen.defer_discovery {
        // Check timeouts first. The send path samples the clock again,
        // so its timestamp can be newer than this event's snapshot.
        start_deferred_discovery(now);
    }
}

/// Validate an L2CAP Connection Parameter Update Request before asking
/// the controller to schedule it (Bluetooth Core, Vol 3, Part A, 4.20).
fn connection_params(data: &[u8]) -> Option<(u16, u16, u16)> {
    let &[a, b, c, d, e, f, g, h, ..] = data else {
        return None;
    };
    let min = u16::from_le_bytes([a, b]);
    let max = u16::from_le_bytes([c, d]);
    let latency = u16::from_le_bytes([e, f]);
    let timeout = u16::from_le_bytes([g, h]);
    // Check the longest permitted interval against the same supervision
    // timeout and latency rules used when establishing a link.
    ((6..=max).contains(&min) && ll_params_ok(max.into(), latency.into(), timeout.into()) != 0)
        .then_some((min, max, timeout))
}

pub(super) unsafe fn ble_central_sig(data: &[u8]) -> u8 {
    let Some((min, max, timeout)) = connection_params(data) else {
        return 1;
    };
    ble_ll_conn_update(min, max, timeout);
    0
}

pub(super) unsafe fn fm1_ble_need_pair() {
    bcen_fail(BLE_CF_NEED_PAIR as u8, 0);
}

#[cfg(test)]
mod tests {
    use super::connection_params;

    #[test]
    fn supervision_timeout_must_exceed_twice_the_longest_gap() {
        // At 25 ms per interval, skipping one event gives a 50 ms gap.
        // A 100 ms timeout is exactly twice the gap. The next tick passes.
        let mut request = [6, 0, 20, 0, 1, 0, 10, 0];
        assert_eq!(connection_params(&request), None);
        request[6] = 11;
        assert_eq!(connection_params(&request), Some((6, 20, 11)));
        for len in 0..request.len() {
            assert_eq!(connection_params(&request[..len]), None);
        }
    }

    #[test]
    fn interval_and_latency_limits_use_both_octets() {
        let request = [6, 0, 0x80, 0x0c, 0, 0, 0x80, 0x0c];
        assert_eq!(connection_params(&request), Some((6, 3200, 3200)));
        assert_eq!(
            connection_params(&[6, 0, 0x81, 0x0c, 0, 0, 0x80, 0x0c]),
            None
        );
        assert_eq!(connection_params(&[6, 0, 6, 0, 0xf4, 1, 0x80, 0x0c]), None);
    }
}
