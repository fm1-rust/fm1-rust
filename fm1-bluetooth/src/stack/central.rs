// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Connection, pairing, discovery, and disconnect policy for a central.

use super::link::{
    BLE_ERR_MIC_FAILURE, BLE_ERR_PIN_KEY_MISSING, BLE_ERR_REMOTE_USER, ll_params_ok,
};

const BLE_CF_NEED_PAIR: u8 = 8;
const BLE_CF_PAIR_LOST: u8 = 9;

// A missing feature report should not block an otherwise usable MIDI
// connection. This bounds only the wait for features, never pairing.
const FEATURE_WAIT_US: u32 = 2_000_000;

pub(super) struct CentralState {
    st: u8,
    fail: u8,
    code: u8,
    pub(super) enc_tried: u8,
    pub(super) pairing: u8,
    pub(super) encrypted: u8,
    mitm: u8,
    auth: u8,
    leave: u8,
    repair: u8,
    gatt_after_keys: u8,
    late_due: u8,
    pub(super) defer_discovery: bool,
    connected_at: u32,
    leave_t: u32,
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
const BLE_CF_NONE: u8 = 0;
const BLE_CS_SETUP: u8 = 2;
const BLE_CS_IDLE: u8 = 0;
pub(super) const BLE_CF_KEY: u32 = 7;
const BLE_CF_LOST: u8 = 1;
const BLE_CS_READY: u8 = 3;
const BLE_CF_PAIRING: u8 = 3;
pub(super) const BLE_CF_AUTH: u32 = 4;
const BLE_CF_NEED_MITM: u8 = 6;
pub(super) const BLE_CF_NO_MIDI: u32 = 2;
pub(super) const BLE_CF_GATT: u32 = 5;
const BLE_CS_CONNECTING: u8 = 1;

pub(super) const INITIAL: CentralState = CentralState {
    st: BLE_CS_IDLE,
    fail: BLE_CF_NONE,
    code: 0,
    enc_tried: 0,
    pairing: 0,
    encrypted: 0,
    mitm: 0,
    auth: 0,
    leave: 0,
    repair: 0,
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

impl super::Stack {
    /// Return active encryption, mutual support, and the current pairing stage.
    #[must_use]
    pub fn encryption(&self) -> (bool, Option<bool>, Option<super::PairingStage>) {
        use super::PairingStage;

        let active = self.encrypted();
        let supported = self.encryption_support();
        let stage = if !self.connected() {
            None
        } else if self.central.pairing != 0 {
            self.pairing_stage()
        } else if self.central.enc_tried != 0 && self.central.encrypted == 0 {
            Some(PairingStage::Resume)
        } else if self.central.defer_discovery && self.central.encrypted == 0 {
            Some(PairingStage::Features)
        } else {
            None
        };
        (active, supported, stage)
    }

    /// The last central failure and its protocol-specific reason, or zeros.
    #[must_use]
    pub fn failure(&self) -> (u8, u8) {
        (self.central.fail, self.central.code)
    }
}

impl<R: crate::Radio> super::Session<'_, R> {
    /// Start initiating from scan mode, optionally asking for encryption before discovery.
    /// Returns false if the stack is busy. The address is least significant byte first.
    pub fn connect(&mut self, addr: &[u8; 6], random: bool, prefer_encryption: bool) -> bool {
        // A failed resume invalidates the saved bond. A different address
        // or address type only prevents us from using it for this attempt.
        if u32::from(self.state.central.fail) == BLE_CF_KEY {
            self.state.remembered = None;
        }
        let addr_rand = u8::from(random);
        let peer = self
            .state
            .remembered
            .filter(|p| p.bonded != 0 && p.addr_rand == addr_rand && p.addr == *addr)
            .unwrap_or(ble_peer {
                addr: *addr,
                addr_rand,
                ..INITIAL.peer
            });
        if self.ble_ll_scanning() == 0 || self.ble_central_connect(&peer, prefer_encryption) == 0 {
            return false;
        }
        self.state.scan.clear();
        self.ble_app_state();
        true
    }

    pub(super) fn ble_central_connect(&mut self, peer: &ble_peer, prefer_encryption: bool) -> i32 {
        if self.ble_ll_connect(&peer.addr, peer.addr_rand) == 0 {
            return 0;
        }
        self.state.central.defer_discovery = prefer_encryption && self.pairing_allowed() != 0;
        self.state.central.peer = *peer;
        self.state.central.st = BLE_CS_CONNECTING;
        self.state.central.fail = BLE_CF_NONE;
        self.state.central.code = 0;
        1
    }

    pub(super) fn ble_central_cancel(&mut self) {
        if self.ble_ll_initiating() != 0 {
            self.ble_ll_connect_cancel();
            self.state.central.st = BLE_CS_IDLE;
        } else if self.ble_ll_central() != 0 {
            self.ble_ll_disconnect(BLE_ERR_REMOTE_USER as u8);
        }
    }

    fn bcen_fail(&mut self, why: u8, code: u8) {
        if self.state.central.fail == BLE_CF_NONE {
            self.state.central.fail = why;
            self.state.central.code = code;
        }
        if self.state.central.leave == 0 {
            self.state.central.leave = 1;
            self.state.central.leave_t = self.radio.time_us();
        }
    }

    pub(super) fn ble_central_connected(&mut self) {
        if self.ble_ll_central() == 0 {
            return;
        }
        self.state.central.st = BLE_CS_SETUP;
        self.state.central.auth = 0;
        self.state.central.leave = 0;
        self.state.central.encrypted = 0;
        self.state.central.pairing = 0;
        self.state.central.enc_tried = 0;
        self.state.central.late_due = 0;
        self.state.central.gatt_after_keys = 0;
        self.state.central.repair = 0;
        self.state.central.mitm = u8::from(self.state.central.peer.sec & 2 != 0);
        if self.state.central.defer_discovery {
            self.state.central.connected_at = self.radio.time_us();
            return;
        }
        self.ble_gattc_start();
        if self.state.central.peer.bonded != 0 {
            self.start_bond_encryption();
        }
    }

    fn start_bond_encryption(&mut self) {
        self.state.central.enc_tried = 1;
        let ble_peer {
            ltk, rand, ediv, ..
        } = self.state.central.peer;
        self.ble_ll_start_enc(&ltk, &rand, ediv);
    }

    pub(super) fn ble_central_disconnected(&mut self, reason: u8) {
        if matches!(self.state.central.st, BLE_CS_SETUP | BLE_CS_READY) {
            if self.state.central.fail == BLE_CF_NONE {
                self.state.central.fail = if self.state.central.pairing != 0 {
                    BLE_CF_PAIR_LOST
                } else {
                    BLE_CF_LOST
                };
                self.state.central.code = reason;
                if self.state.central.peer.bonded != 0
                    && self.state.central.enc_tried != 0
                    && self.state.central.encrypted == 0
                    && self.state.central.pairing == 0
                    && matches!(
                        u32::from(reason),
                        BLE_ERR_MIC_FAILURE | BLE_ERR_PIN_KEY_MISSING
                    )
                {
                    self.state.central.fail = BLE_CF_KEY as u8;
                }
            }
            self.state.central.st = BLE_CS_IDLE;
        }
        self.ble_gattc_reset();
    }

    // The link layer runs feature exchange independently of ATT. Only start
    // discovery once, after the peer confirms encryption and negotiated keys
    // have drained, or after the open-link policy has been selected.
    fn start_deferred_discovery(&mut self, now: u32) {
        if self.state.central.pairing != 0 || self.state.central.gatt_after_keys != 0 {
            return;
        }
        if self.state.central.encrypted == 0 {
            if self.state.central.enc_tried != 0 {
                return;
            }
            match self.state.encryption_support() {
                Some(true) => {
                    // Share the Security Request path, including saved-key reuse.
                    self.bcen_secure(0);
                    return;
                }
                None if now.wrapping_sub(self.state.central.connected_at) < FEATURE_WAIT_US => {
                    return;
                }
                Some(false) | None => {}
            }
        }
        self.state.central.defer_discovery = false;
        self.ble_gattc_start();
    }

    fn bcen_pair(&mut self) {
        self.state.central.pairing = 1;
        self.ble_smp_pair(i32::from(self.state.central.mitm));
    }

    fn bcen_secure(&mut self, code: u8) -> i32 {
        if self.pairing_allowed() == 0 {
            self.bcen_fail(BLE_CF_NEED_PAIR, code);
            return 0;
        }
        if self.state.central.pairing != 0 {
            return 1;
        }
        if self.state.central.encrypted != 0 {
            if code == 0x05
                && self.state.central.auth == 0
                && self.state.central.mitm == 0
                && self.state.central.repair == 0
            {
                self.state.central.mitm = 1;
                self.state.central.repair = 1;
                self.bcen_pair();
                return 1;
            }
            return 0;
        }
        if self.state.central.peer.bonded != 0 {
            if self.state.central.enc_tried == 0 {
                self.start_bond_encryption();
            }
            return 1;
        }
        self.bcen_pair();
        return 1;
    }

    pub(super) fn ble_central_gattc_ready(&mut self) {
        self.state.central.st = BLE_CS_READY;
        self.ble_app_state();
    }

    pub(super) fn ble_central_gattc_fail(&mut self, why: u8, code: u8) {
        self.bcen_fail(why, code);
    }

    pub(super) fn ble_central_gattc_auth(&mut self, code: u8) -> i32 {
        self.bcen_secure(code)
    }

    pub(super) fn ble_central_sec_req(&mut self, auth_req: u8) {
        if auth_req & 0x04 != 0 {
            self.state.central.mitm = 1;
        }
        if self.bcen_secure(0) == 0 {
            self.ble_gattc_retry();
        }
    }

    pub(super) fn ble_central_encrypted(&mut self) {
        self.state.central.encrypted = 1;
        self.state.central.auth = self.state.central.peer.sec & 1;
        if self.state.central.pairing == 0 {
            self.ble_gattc_retry();
        }
    }

    pub(super) fn ble_central_paired(&mut self, ok: i32, reason: u8, auth: u8) {
        self.state.central.pairing = 0;
        if ok == 0 {
            let failure = if reason == 0x03 {
                BLE_CF_AUTH as u8
            } else if self.state.central.repair == 1 && auth == 0 {
                BLE_CF_NEED_MITM
            } else {
                BLE_CF_PAIRING
            };
            self.bcen_fail(failure, reason);
            return;
        }
        if self.state.central.repair == 1 {
            self.state.central.repair = 2;
        }
        self.state.central.late_due = u8::from(auth == 0);
        self.state.central.encrypted = 1;
        self.state.central.auth = auth;
        self.state.central.gatt_after_keys = 1;
    }

    pub(super) fn ble_central_late_fail(&mut self, reason: u8, at: i32) -> i32 {
        if at == 2 {
            return 0;
        }
        let late = self.state.central.late_due != 0 && reason == 0x08;
        if late {
            self.state.central.late_due = 0;
        }
        i32::from(at == 0 || late)
    }

    pub(super) fn ble_host_enc_failed(&mut self, err: u8) {
        if self.ble_ll_central() == 0 {
            return;
        }
        if self.state.central.pairing != 0 {
            self.state.central.pairing = 0;
            self.bcen_fail(BLE_CF_PAIRING, err);
            return;
        }
        self.state.central.peer.bonded = 0;
        self.bcen_pair();
    }

    pub(super) fn ble_central_event(&mut self) {
        if self.ble_ll_central() == 0 {
            return;
        }
        let now = self.radio.time_us();
        if self.state.central.leave != 0 {
            if self.ble_ll_tx_room().wrapping_add(4) >= 1024
                || now.wrapping_sub(self.state.central.leave_t) > 1_000_000
            {
                self.state.central.leave = 0;
                self.ble_ll_disconnect(BLE_ERR_REMOTE_USER as u8);
            }
            return;
        }
        self.ble_gattc_event(now);
        if self.state.central.gatt_after_keys != 0 && self.ble_ll_tx_room().wrapping_add(4) >= 1024
        {
            self.state.central.gatt_after_keys = 0;
            self.ble_gattc_retry();
        }
        if self.state.central.repair == 1 && self.smp_init_rsp_late(now) != 0 {
            self.state.central.pairing = 0;
            self.bcen_fail(BLE_CF_NEED_MITM, 0xff);
        } else if self.smp_init_timed_out(now) != 0 {
            self.state.central.pairing = 0;
            self.bcen_fail(BLE_CF_PAIRING, 0xff);
        } else if self.state.central.defer_discovery {
            // Check timeouts first. The send path samples the clock again,
            // so its timestamp can be newer than this event's snapshot.
            self.start_deferred_discovery(now);
        }
    }

    pub(super) fn ble_central_sig(&mut self, data: &[u8]) -> u8 {
        let Some((min, max, timeout)) = connection_params(data) else {
            return 1;
        };
        self.ble_ll_conn_update(min, max, timeout);
        0
    }

    pub(super) fn fm1_ble_need_pair(&mut self) {
        self.bcen_fail(BLE_CF_NEED_PAIR, 0);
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

#[cfg(test)]
mod tests {
    use super::{BLE_CF_KEY, BLE_ERR_PIN_KEY_MISSING, INITIAL, ble_peer, connection_params};
    use crate::stack::PairingStage;
    use crate::stack::simulation::{Event, Peer};

    #[test]
    fn missing_key_restarts_pairing_on_the_next_connection() {
        const ADDR: [u8; 6] = [1, 2, 3, 4, 5, 0xc6];
        const ENCRYPTION_SUPPORTED: [u8; 11] = [3, 9, 9, 0x21, 0, 0, 0, 0, 0, 0, 0];

        let mut peer = Peer::new();
        peer.enable_pairing();
        peer.state.remembered = Some(ble_peer {
            addr: ADDR,
            addr_rand: 1,
            bonded: 1,
            ltk: [0x5a; 16],
            ..INITIAL.peer
        });
        assert!(!peer.stack().connect(&ADDR, true, true));
        peer.stack().start(&Peer::ADDR, true);

        // The same octets in a public address belong to a different peer.
        assert!(peer.stack().connect(&ADDR, false, true));
        assert_eq!(peer.events(), [Event::Link(0, 0, 1)]);
        assert_eq!(peer.state.central.peer.bonded, 0);
        peer.stack().cancel();

        assert!(peer.stack().connect(&ADDR, true, true));
        peer.stack().central_connected();
        assert_eq!(
            peer.state.encryption(),
            (false, None, Some(PairingStage::Features))
        );
        peer.rx(&ENCRYPTION_SUPPORTED);
        peer.central_event(1);
        assert_eq!(
            peer.state.encryption(),
            (false, Some(true), Some(PairingStage::Resume))
        );

        // The remote terminates the link because it no longer has the key.
        peer.rx(&[3, 2, 2, BLE_ERR_PIN_KEY_MISSING as u8]);
        peer.stack().event_end(0, true);
        assert_eq!(u32::from(peer.state.failure().0), BLE_CF_KEY);
        assert_eq!(peer.state.encryption(), (false, None, None));

        assert!(peer.stack().connect(&ADDR, true, true));
        peer.stack().central_connected();
        peer.rx(&ENCRYPTION_SUPPORTED);
        peer.central_event(1);
        assert_eq!(
            peer.state.encryption(),
            (false, Some(true), Some(PairingStage::Response))
        );
    }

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
