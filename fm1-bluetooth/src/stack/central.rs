// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Connection, pairing, discovery, and disconnect policy for a central.

use super::PairingStage;
use super::gatt::AUTHENTICATION;
use super::link::{
    BLE_ERR_MIC_FAILURE, BLE_ERR_PIN_KEY_MISSING, BLE_ERR_REMOTE_USER, ll_params_ok,
};
use super::security::{AUTH_MITM, SMP_E_AUTH_REQ, SMP_E_UNSPEC};

// A missing feature report should not block an otherwise usable MIDI
// connection. This bounds only the wait for features, never pairing.
const FEATURE_WAIT_US: u32 = 2_000_000;

#[repr(u8)]
enum Phase {
    Idle,
    Connecting { prefer_encryption: bool },
    // The link is up. Wait for feature exchange and any resulting key
    // distribution to finish before sending the first ATT request.
    Deferred { connected_at: u32 },
    Discovering,
    Ready,
}

// The central only learns the authentication level once encryption
// succeeds. The link layer separately tracks the actual cipher state.
// Explicit tags keep the inactive variants zero even with bool payloads.
#[repr(u8)]
enum Encryption {
    Open,
    Resuming,
    Encrypted { authenticated: bool },
}

// Each link gets one attempt to upgrade an unauthenticated key if the
// peer requires authentication during GATT discovery.
#[derive(PartialEq, Eq)]
enum Upgrade {
    Available,
    Pairing,
    Complete,
}

// Keep the diagnostic numbers returned by Stack::failure() stable.
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum Failure {
    Lost = 1,
    NoMidi = 2,
    Pairing = 3,
    Auth = 4,
    Gatt = 5,
    NeedMitm = 6,
    Key = 7,
    NeedPair = 8,
    PairLost = 9,
}

pub(super) struct CentralState {
    phase: Phase,
    failure: Option<(Failure, u8)>,
    disconnect_requested_at: Option<u32>,
    encryption: Encryption,
    pairing: bool,
    require_mitm: bool,
    upgrade: Upgrade,
    wait_for_keys: bool,
    expect_late_failure: bool,
    pub(super) peer: Peer,
}

#[derive(Copy, Clone)]
pub(super) struct Peer {
    pub(super) addr: [u8; 6],
    pub(super) random: bool,
    pub(super) bonded: bool,
    pub(super) authenticated: bool,
    pub(super) ltk: [u8; 16],
    pub(super) rand: [u8; 8],
    pub(super) ediv: u16,
}

pub(super) const INITIAL: CentralState = CentralState {
    phase: Phase::Idle,
    failure: None,
    disconnect_requested_at: None,
    encryption: Encryption::Open,
    pairing: false,
    require_mitm: false,
    upgrade: Upgrade::Available,
    wait_for_keys: false,
    expect_late_failure: false,
    peer: Peer {
        addr: [0; 6],
        random: false,
        bonded: false,
        authenticated: false,
        ltk: [0; 16],
        rand: [0; 8],
        ediv: 0,
    },
};

impl super::Stack {
    /// Return active encryption, mutual support, and the current pairing stage.
    #[must_use]
    pub fn encryption(&self) -> (bool, Option<bool>, Option<PairingStage>) {
        let stage = if !self.connected() {
            None
        } else if self.central.pairing {
            self.pairing_stage()
        } else {
            match self.central.encryption {
                Encryption::Resuming => Some(PairingStage::Resume),
                Encryption::Open if matches!(self.central.phase, Phase::Deferred { .. }) => {
                    Some(PairingStage::Features)
                }
                _ => None,
            }
        };
        (self.encrypted(), self.encryption_support(), stage)
    }

    pub(crate) fn central_failure(&self) -> Option<(Failure, u8)> {
        self.central.failure
    }

    /// The last central failure and its protocol-specific reason, or zeros.
    #[must_use]
    pub fn failure(&self) -> (u8, u8) {
        self.central_failure()
            .map_or((0, 0), |(failure, reason)| (failure as u8, reason))
    }
}

impl<R: crate::Radio> super::Session<'_, R> {
    /// Start initiating from scan mode, optionally asking for encryption before discovery.
    /// Returns false if the stack is busy. The address is least significant byte first.
    pub fn connect(&mut self, addr: &[u8; 6], random: bool, prefer_encryption: bool) -> bool {
        // A failed resume invalidates the saved bond. A different address
        // or address type only prevents us from using it for this attempt.
        if matches!(self.state.central.failure, Some((Failure::Key, _))) {
            self.state.remembered = INITIAL.peer;
        }
        if !self.ble_ll_connect(addr, random) {
            return false;
        }
        let saved = self.state.remembered;
        let peer = if saved.bonded && saved.random == random && saved.addr == *addr {
            saved
        } else {
            Peer {
                addr: *addr,
                random,
                ..INITIAL.peer
            }
        };
        self.state.central = CentralState {
            phase: Phase::Connecting {
                prefer_encryption: prefer_encryption && self.radio.pairing_allowed(),
            },
            peer,
            ..INITIAL
        };
        self.state.scan.clear();
        self.ble_app_state();
        true
    }

    pub(super) fn ble_central_cancel(&mut self) {
        if self.ble_ll_initiating() {
            self.ble_ll_connect_cancel();
            self.state.central.phase = Phase::Idle;
        } else if self.ble_ll_central() {
            self.ble_ll_disconnect(BLE_ERR_REMOTE_USER);
        }
    }

    pub(super) fn central_fail(&mut self, why: Failure, code: u8) {
        // Keep the original reason and deadline if another failure arrives
        // while the final outgoing packets drain.
        self.state.central.failure.get_or_insert((why, code));
        self.state
            .central
            .disconnect_requested_at
            .get_or_insert_with(|| self.radio.time_us());
    }

    pub(super) fn ble_central_connected(&mut self) {
        if !self.ble_ll_central() {
            return;
        }
        if matches!(
            self.state.central.phase,
            Phase::Connecting {
                prefer_encryption: true
            }
        ) {
            self.state.central.phase = Phase::Deferred {
                connected_at: self.radio.time_us(),
            };
            return;
        }
        self.state.central.phase = Phase::Discovering;
        self.ble_gattc_start();
        if self.state.central.peer.bonded {
            self.start_bond_encryption();
        }
    }

    fn start_bond_encryption(&mut self) {
        self.state.central.encryption = Encryption::Resuming;
        let Peer {
            ltk, rand, ediv, ..
        } = self.state.central.peer;
        self.ble_ll_start_enc(&ltk, &rand, ediv);
    }

    pub(super) fn ble_central_disconnected(&mut self, reason: u8) {
        let central = &mut self.state.central;
        if matches!(
            central.phase,
            Phase::Deferred { .. } | Phase::Discovering | Phase::Ready
        ) {
            // Only forget a saved key when resuming that particular bond
            // failed. A disconnect after successful encryption keeps it.
            let failure = if central.pairing {
                Failure::PairLost
            } else if central.peer.bonded
                && matches!(central.encryption, Encryption::Resuming)
                && matches!(reason, BLE_ERR_MIC_FAILURE | BLE_ERR_PIN_KEY_MISSING)
            {
                Failure::Key
            } else {
                Failure::Lost
            };
            central.failure.get_or_insert((failure, reason));
            central.phase = Phase::Idle;
        }
        self.ble_gattc_reset();
    }

    // The link layer runs feature exchange independently of ATT. Only start
    // discovery once, after negotiated keys have drained or the open-link
    // policy has been selected. Timers use a wrapping microsecond counter.
    fn start_deferred_discovery(&mut self, elapsed_us: u32) {
        if self.state.central.pairing || self.state.central.wait_for_keys {
            return;
        }
        match self.state.central.encryption {
            Encryption::Resuming => return,
            Encryption::Encrypted { .. } => {}
            Encryption::Open => match self.state.encryption_support() {
                Some(true) => {
                    // Share the Security Request path, including saved-key reuse.
                    self.secure(0);
                    return;
                }
                None if elapsed_us < FEATURE_WAIT_US => return,
                Some(false) | None => {}
            },
        }
        self.state.central.phase = Phase::Discovering;
        self.ble_gattc_start();
    }

    fn start_pairing(&mut self) {
        self.state.central.pairing = true;
        self.ble_smp_pair(self.state.central.require_mitm);
    }

    // Return true if the pending ATT request must wait for security.
    pub(super) fn secure(&mut self, code: u8) -> bool {
        if !self.radio.pairing_allowed() {
            self.central_fail(Failure::NeedPair, code);
            return false;
        }
        if self.state.central.pairing {
            return true;
        }
        if let Encryption::Encrypted { authenticated } = self.state.central.encryption {
            // ATT Insufficient Authentication on an encrypted link can
            // require a new key generated with MITM protection.
            if code == AUTHENTICATION
                && !authenticated
                && !self.state.central.require_mitm
                && self.state.central.upgrade == Upgrade::Available
            {
                self.state.central.require_mitm = true;
                self.state.central.upgrade = Upgrade::Pairing;
                self.start_pairing();
                return true;
            }
            return false;
        }
        if self.state.central.peer.bonded {
            if matches!(self.state.central.encryption, Encryption::Open) {
                self.start_bond_encryption();
            }
        } else {
            self.start_pairing();
        }
        true
    }

    pub(super) fn ble_central_gattc_ready(&mut self) {
        self.state.central.phase = Phase::Ready;
        self.ble_app_state();
    }

    pub(super) fn ble_central_sec_req(&mut self, auth_req: u8) {
        self.state.central.require_mitm |= auth_req & AUTH_MITM != 0;
        if !self.secure(0) {
            self.ble_gattc_retry();
        }
    }

    pub(super) fn ble_central_encrypted(&mut self) {
        self.state.central.encryption = Encryption::Encrypted {
            authenticated: self.state.central.peer.authenticated,
        };
        if !self.state.central.pairing {
            self.ble_gattc_retry();
        }
    }

    pub(super) fn ble_central_paired(&mut self, ok: bool, reason: u8, authenticated: bool) {
        self.state.central.pairing = false;
        if !ok {
            let failure = if reason == SMP_E_AUTH_REQ {
                Failure::Auth
            } else if self.state.central.upgrade == Upgrade::Pairing && !authenticated {
                Failure::NeedMitm
            } else {
                Failure::Pairing
            };
            self.central_fail(failure, reason);
            return;
        }
        if self.state.central.upgrade == Upgrade::Pairing {
            self.state.central.upgrade = Upgrade::Complete;
        }
        self.state.central.expect_late_failure = !authenticated;
        self.state.central.encryption = Encryption::Encrypted { authenticated };
        self.state.central.wait_for_keys = true;
    }

    // A peer can send a delayed Unspecified Reason after Just Works.
    // Ignore it once, and only before the next pairing response arrives.
    pub(super) fn ble_central_late_fail(
        &mut self,
        reason: u8,
        stage: Option<PairingStage>,
    ) -> bool {
        if !matches!(stage, None | Some(PairingStage::Response)) {
            return false;
        }
        if self.state.central.expect_late_failure && reason == SMP_E_UNSPEC {
            self.state.central.expect_late_failure = false;
            return true;
        }
        stage.is_none()
    }

    pub(super) fn ble_host_enc_failed(&mut self, err: u8) {
        if !self.ble_ll_central() {
            return;
        }
        if self.state.central.pairing {
            self.state.central.pairing = false;
            self.central_fail(Failure::Pairing, err);
            return;
        }
        self.state.central.peer.bonded = false;
        self.start_pairing();
    }

    pub(super) fn ble_central_event(&mut self) {
        if !self.ble_ll_central() {
            return;
        }
        let now = self.radio.time_us();
        if let Some(requested_at) = self.state.central.disconnect_requested_at {
            if self.state.link.tx_empty() || now.wrapping_sub(requested_at) > 1_000_000 {
                self.state.central.disconnect_requested_at = None;
                self.ble_ll_disconnect(BLE_ERR_REMOTE_USER);
            }
            return;
        }
        self.ble_gattc_event(now);
        if self.state.central.wait_for_keys && self.state.link.tx_empty() {
            self.state.central.wait_for_keys = false;
            self.ble_gattc_retry();
        }
        if self.state.central.upgrade == Upgrade::Pairing && self.smp_init_rsp_late(now) {
            self.state.central.pairing = false;
            self.central_fail(Failure::NeedMitm, 0xff);
        } else if self.smp_init_timed_out(now) {
            self.state.central.pairing = false;
            self.central_fail(Failure::Pairing, 0xff);
        } else if let Phase::Deferred { connected_at } = self.state.central.phase {
            // Check timeouts first. The send path samples the clock again,
            // so its timestamp can be newer than this event's snapshot.
            self.start_deferred_discovery(now.wrapping_sub(connected_at));
        }
    }

    pub(super) fn ble_central_sig(&mut self, data: &[u8]) -> u8 {
        let Some((min, max, timeout)) = connection_params(data) else {
            return 1;
        };
        self.ble_ll_conn_update(min, max, timeout);
        0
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
    ((6..=max).contains(&min) && ll_params_ok(max, latency, timeout)).then_some((min, max, timeout))
}

#[cfg(test)]
mod tests {
    use super::{BLE_ERR_PIN_KEY_MISSING, Failure, INITIAL, connection_params};
    use crate::stack::PairingStage;
    use crate::stack::simulation::{Event, Peer};

    #[test]
    fn feature_deadline_survives_a_clock_wrap() {
        let mut peer = Peer::new();
        peer.enable_pairing();
        // Connect half a second before the 32-bit microsecond clock wraps.
        peer.central_event(u32::MAX - 1_500_000);
        peer.stack().start(&Peer::ADDR, true);
        assert!(peer.stack().connect(&Peer::REMOTE, true, true));
        peer.stack().central_connected();

        peer.central_event(1_999_999);
        assert_eq!(peer.state.encryption().2, Some(PairingStage::Features));
        assert!(peer.tx().is_empty());
        peer.central_event(1);
        assert_eq!(peer.state.encryption().2, None);
        // Discovery starts with an ATT Exchange MTU request.
        assert_eq!(peer.tx(), [2, 7, 3, 0, 4, 0, 0x02, 247, 0]);
    }

    #[test]
    fn first_failure_owns_the_disconnect_deadline_and_reason() {
        let mut peer = Peer::new();
        peer.stack().start(&Peer::ADDR, true);
        assert!(peer.stack().connect(&Peer::REMOTE, true, false));
        peer.stack().central_connected();

        // Leave the MTU request queued. A second error while draining must
        // not postpone termination beyond one second from the first error.
        peer.stack().central_fail(Failure::Gatt, 0x04);
        peer.central_event(900_000);
        peer.stack().central_fail(Failure::Auth, 0x05);
        peer.central_event(100_001);
        assert_eq!(peer.tx(), [3, 2, 2, 0x13]);
        assert_eq!(peer.state.failure(), (5, 0x04));

        assert!(peer.stack().connect(&Peer::REMOTE, true, false));
        assert_eq!(peer.state.failure(), (0, 0));
    }

    #[test]
    fn authentication_upgrade_ignores_at_most_one_late_pairing_failure() {
        let mut peer = Peer::new();
        peer.enable_pairing();
        peer.stack().start(&Peer::ADDR, true);
        assert!(peer.stack().connect(&Peer::REMOTE, true, false));
        peer.stack().central_connected();

        // Supply the result of Just Works. A protected characteristic
        // then asks for authentication, starting another pairing attempt.
        peer.stack().ble_central_paired(true, 0, false);
        assert!(peer.stack().secure(super::AUTHENTICATION));

        // The first SMP Pairing Failed (Unspecified Reason) can belong
        // to the old exchange. The second must end this attempt.
        peer.stack().ble_smp_rx(&[5, 8]);
        assert_eq!(peer.state.encryption().2, Some(PairingStage::Response));
        assert_eq!(peer.state.failure(), (0, 0));
        peer.stack().ble_smp_rx(&[5, 8]);
        assert_eq!(peer.state.failure(), (6, 8));
    }

    #[test]
    fn missing_key_restarts_pairing_on_the_next_connection() {
        const ADDR: [u8; 6] = [1, 2, 3, 4, 5, 0xc6];
        const ENCRYPTION_SUPPORTED: [u8; 11] = [3, 9, 9, 0x21, 0, 0, 0, 0, 0, 0, 0];

        let mut peer = Peer::new();
        peer.enable_pairing();
        peer.state.remembered = super::Peer {
            addr: ADDR,
            random: true,
            bonded: true,
            ltk: [0x5a; 16],
            ..INITIAL.peer
        };
        assert!(!peer.stack().connect(&ADDR, true, true));
        peer.stack().start(&Peer::ADDR, true);

        // The same octets in a public address belong to a different peer.
        assert!(peer.stack().connect(&ADDR, false, true));
        assert_eq!(peer.events(), [Event::Link(0, 0, 1)]);
        assert!(!peer.state.central.peer.bonded);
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
        peer.rx(&[3, 2, 2, BLE_ERR_PIN_KEY_MISSING]);
        peer.stack().event_end(0, true);
        assert_eq!(peer.state.failure().0, Failure::Key as u8);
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
