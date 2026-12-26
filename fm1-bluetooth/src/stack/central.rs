// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Connection, pairing, discovery, and disconnect policy for a central.

use super::connection::Parameters;
use super::gatt::AUTHENTICATION;
use super::link::{BLE_ERR_MIC_FAILURE, BLE_ERR_PIN_KEY_MISSING, BLE_ERR_REMOTE_USER};
use super::security::{AUTH_MITM, SMP_E_AUTH_REQ, SMP_E_UNSPEC};
use super::{Encryption, PairingStage};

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
enum KeyState {
    Open,
    Resuming { since: u32 },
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

/// Why the central failed to establish or keep a MIDI link.
///
/// The discriminants preserve the diagnostic IDs used by earlier firmware.
/// Cast a variant to `u8` to record its ID alongside the reason returned by
/// [`Stack::failure`](crate::Stack::failure).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
#[repr(u8)]
pub enum CentralFailure {
    /// The link ended through local or remote termination or a timeout.
    Lost = 1,
    /// Discovery could not find the MIDI service, characteristic, or descriptor.
    NoMidi = 2,
    /// Pairing or the initial encryption exchange failed or timed out.
    Pairing = 3,
    /// Pairing or attribute access could not satisfy the authentication requirements.
    Auth = 4,
    /// Discovery or subscription failed or timed out.
    Gatt = 5,
    /// The attempt to upgrade to an authenticated key failed or timed out.
    NeedMitm = 6,
    /// The link ended while resuming a bond with a missing key or invalid MIC.
    Key = 7,
    /// The peer requested security while pairing was disabled.
    NeedPair = 8,
    /// The link ended during pairing.
    PairLost = 9,
}

pub(super) struct CentralState {
    phase: Phase,
    failure: Option<(CentralFailure, u8)>,
    disconnect_requested_at: Option<u32>,
    encryption: KeyState,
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
    encryption: KeyState::Open,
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
    pub fn encryption(&self) -> Encryption {
        let stage = if !self.controller.connected() {
            None
        } else if self.host.central.pairing {
            self.host.pairing_stage()
        } else {
            match self.host.central.encryption {
                KeyState::Resuming { .. } => Some(PairingStage::Resume),
                KeyState::Open if matches!(self.host.central.phase, Phase::Deferred { .. }) => {
                    Some(PairingStage::Features)
                }
                _ => None,
            }
        };
        Encryption {
            active: self.controller.encrypted(),
            supported: self.controller.encryption_support(),
            stage,
        }
    }

    /// The first failure for the most recent central connection attempt.
    ///
    /// The second element is the link-layer, SMP, or ATT reason code when
    /// available. Local failures without a protocol code use zero, and
    /// local pairing and discovery timeouts use `0xff`.
    /// Starting a new connection attempt clears the previous failure.
    #[must_use]
    pub fn failure(&self) -> Option<(CentralFailure, u8)> {
        self.host.central.failure
    }
}

impl<R: crate::Radio> super::Session<'_, R> {
    /// Start initiating from scan mode using the [radio's pairing policy](crate::Radio::pairing).
    /// Returns false if the stack is busy.
    #[must_use]
    pub fn connect(&mut self, peer: crate::Peer) -> bool {
        let crate::Peer { address, random } = peer;
        // A failed resume invalidates the saved bond. A different address
        // or address type only prevents us from using it for this attempt.
        if matches!(self.state.central.failure, Some((CentralFailure::Key, _))) {
            self.state.remembered = INITIAL.peer;
        }
        if !self.controller.scanning() || !self.driver().initiate(&address, random) {
            return false;
        }
        let saved = self.state.remembered;
        let peer = if saved.bonded && saved.random == random && saved.addr == address {
            saved
        } else {
            Peer {
                addr: address,
                random,
                ..INITIAL.peer
            }
        };
        self.state.central = CentralState {
            phase: Phase::Connecting {
                prefer_encryption: self.radio.pairing() == crate::Pairing::Proactive,
            },
            peer,
            ..INITIAL
        };
        self.controller.scan.clear();
        self.ble_app_state();
        true
    }

    pub(super) fn ble_central_cancel(&mut self) {
        if self.controller.initiating() {
            self.driver().cancel_initiation();
            self.resume();
            self.state.central.phase = Phase::Idle;
        } else if self.controller.central() {
            self.driver().disconnect(BLE_ERR_REMOTE_USER);
        }
    }

    pub(super) fn central_fail(&mut self, why: CentralFailure, code: u8) {
        // Keep the original reason and deadline if another failure arrives
        // while the final outgoing packets drain.
        self.state.central.failure.get_or_insert((why, code));
        self.state
            .central
            .disconnect_requested_at
            .get_or_insert_with(|| self.radio.time_us());
    }

    pub(super) fn ble_central_connected(&mut self) {
        if !self.controller.central() {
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
        self.state.central.encryption = KeyState::Resuming {
            since: self.radio.time_us(),
        };
        let Peer {
            ltk, rand, ediv, ..
        } = self.state.central.peer;
        self.controller.start_encryption(&ltk, &rand, ediv);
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
                CentralFailure::PairLost
            } else if central.peer.bonded
                && matches!(central.encryption, KeyState::Resuming { .. })
                && matches!(reason, BLE_ERR_MIC_FAILURE | BLE_ERR_PIN_KEY_MISSING)
            {
                CentralFailure::Key
            } else {
                CentralFailure::Lost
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
            KeyState::Resuming { .. } => return,
            KeyState::Encrypted { .. } => {}
            KeyState::Open => match self.controller.encryption_support() {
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
        if self.radio.pairing() == crate::Pairing::Disabled {
            self.central_fail(CentralFailure::NeedPair, code);
            return false;
        }
        if self.state.central.pairing {
            return true;
        }
        if let KeyState::Encrypted { authenticated } = self.state.central.encryption {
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
            if matches!(self.state.central.encryption, KeyState::Open) {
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
        self.state.central.encryption = KeyState::Encrypted {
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
                CentralFailure::Auth
            } else if self.state.central.upgrade == Upgrade::Pairing && !authenticated {
                CentralFailure::NeedMitm
            } else {
                CentralFailure::Pairing
            };
            self.central_fail(failure, reason);
            return;
        }
        if self.state.central.upgrade == Upgrade::Pairing {
            self.state.central.upgrade = Upgrade::Complete;
        }
        self.state.central.expect_late_failure = !authenticated;
        self.state.central.encryption = KeyState::Encrypted { authenticated };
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
        if !self.controller.central() {
            return;
        }
        if self.state.central.pairing {
            self.state.central.pairing = false;
            self.central_fail(CentralFailure::Pairing, err);
            return;
        }
        self.state.central.peer.bonded = false;
        // The rejected resume no longer owns a deadline. Leave the new
        // pairing exchange on its own timer, even across a clock wrap.
        self.state.central.encryption = KeyState::Open;
        self.start_pairing();
    }

    pub(super) fn ble_central_event(&mut self) {
        if !self.controller.central() {
            return;
        }
        let now = self.radio.time_us();
        if let Some(requested_at) = self.state.central.disconnect_requested_at {
            if self.controller.link.tx_empty() || now.wrapping_sub(requested_at) > 1_000_000 {
                self.state.central.disconnect_requested_at = None;
                self.driver().disconnect(BLE_ERR_REMOTE_USER);
            }
            return;
        }
        // Bound the whole resume attempt, including time spent waiting
        // behind optional link procedures. Their individual deadlines
        // can restart. A local timeout says nothing about the saved key.
        if let KeyState::Resuming { since } = self.state.central.encryption
            && now.wrapping_sub(since) > 40_000_000
        {
            self.central_fail(CentralFailure::Pairing, 0xff);
            return;
        }
        self.ble_gattc_event(now);
        if self.state.central.wait_for_keys && self.controller.link.tx_empty() {
            self.state.central.wait_for_keys = false;
            self.ble_gattc_retry();
        }
        if self.state.central.upgrade == Upgrade::Pairing && self.smp_init_rsp_late(now) {
            self.state.central.pairing = false;
            self.central_fail(CentralFailure::NeedMitm, 0xff);
        } else if self.smp_init_timed_out(now) {
            self.state.central.pairing = false;
            self.central_fail(CentralFailure::Pairing, 0xff);
        } else if let Phase::Deferred { connected_at } = self.state.central.phase {
            // Check timeouts first. The send path samples the clock again,
            // so its timestamp can be newer than this event's snapshot.
            self.start_deferred_discovery(now.wrapping_sub(connected_at));
        }
    }

    pub(super) fn ble_central_sig(&mut self, data: &[u8]) -> u8 {
        let Some(Parameters { min, max, timeout }) = Parameters::decode(data) else {
            return 1;
        };
        self.driver().request_update(min, max, timeout);
        0
    }
}

#[cfg(test)]
mod tests {
    use super::{BLE_ERR_PIN_KEY_MISSING, INITIAL};
    use crate::stack::simulation::{Event, Peer};
    use crate::{CentralFailure, Encryption, PairingStage};

    #[test]
    fn central_failure_diagnostic_ids_are_stable() {
        let failures = [
            CentralFailure::Lost,
            CentralFailure::NoMidi,
            CentralFailure::Pairing,
            CentralFailure::Auth,
            CentralFailure::Gatt,
            CentralFailure::NeedMitm,
            CentralFailure::Key,
            CentralFailure::NeedPair,
            CentralFailure::PairLost,
        ];
        assert_eq!(
            failures.map(|failure| failure as u8),
            [1, 2, 3, 4, 5, 6, 7, 8, 9]
        );
    }

    #[test]
    fn feature_deadline_survives_a_clock_wrap() {
        let mut peer = Peer::new();
        peer.set_pairing(crate::Pairing::Proactive);
        // Connect half a second before the 32-bit microsecond clock wraps.
        peer.central_event(u32::MAX - 1_500_000);
        peer.stack().start(&Peer::ADDR, crate::Role::Central);
        assert!(peer.stack().connect(Peer::TARGET));
        peer.stack().central_connected();

        peer.central_event(1_999_999);
        assert_eq!(peer.state.encryption().stage, Some(PairingStage::Features));
        assert!(peer.tx().is_empty());
        peer.central_event(1);
        assert_eq!(peer.state.encryption().stage, None);
        // Discovery starts with an ATT Exchange MTU request.
        assert_eq!(peer.tx(), [2, 7, 3, 0, 4, 0, 0x02, 247, 0]);
    }

    #[test]
    fn first_failure_owns_the_disconnect_deadline_and_reason() {
        let mut peer = Peer::new();
        peer.stack().start(&Peer::ADDR, crate::Role::Central);
        assert!(peer.stack().connect(Peer::TARGET));
        peer.stack().central_connected();

        // Leave the MTU request queued. A second error while draining must
        // not postpone termination beyond one second from the first error.
        peer.stack().central_fail(CentralFailure::Gatt, 0x04);
        peer.central_event(900_000);
        peer.stack().central_fail(CentralFailure::Auth, 0x05);
        peer.central_event(100_001);
        assert_eq!(peer.tx(), [3, 2, 2, 0x13]);
        assert_eq!(peer.state.failure(), Some((CentralFailure::Gatt, 0x04)));

        assert!(peer.stack().connect(Peer::TARGET));
        assert_eq!(peer.state.failure(), None);
    }

    #[test]
    fn authentication_upgrade_ignores_at_most_one_late_pairing_failure() {
        let mut peer = Peer::new();
        peer.set_pairing(crate::Pairing::OnRequest);
        peer.stack().start(&Peer::ADDR, crate::Role::Central);
        assert!(peer.stack().connect(Peer::TARGET));
        peer.stack().central_connected();

        // Supply the result of Just Works. A protected characteristic
        // then asks for authentication, starting another pairing attempt.
        peer.stack().ble_central_paired(true, 0, false);
        assert!(peer.stack().secure(super::AUTHENTICATION));

        // The first SMP Pairing Failed (Unspecified Reason) can belong
        // to the old exchange. The second must end this attempt.
        peer.stack().ble_smp_rx(&[5, 8]);
        assert_eq!(peer.state.encryption().stage, Some(PairingStage::Response));
        assert_eq!(peer.state.failure(), None);
        peer.stack().ble_smp_rx(&[5, 8]);
        assert_eq!(peer.state.failure(), Some((CentralFailure::NeedMitm, 8)));
    }

    fn resuming_peer() -> Peer {
        let mut peer = Peer::new();
        peer.set_pairing(crate::Pairing::Proactive);
        // The simulated clock starts at 1 s. Account for the microsecond
        // below so the last allowed instant of the 40 s resume is u32::MAX.
        peer.central_event(u32::MAX - 41_000_001);
        peer.state.host.remembered = super::Peer {
            addr: Peer::REMOTE,
            random: true,
            bonded: true,
            ltk: [0x5a; 16],
            ..INITIAL.peer
        };
        peer.stack().start(&Peer::ADDR, crate::Role::Central);
        assert!(peer.stack().connect(Peer::TARGET));
        peer.stack().central_connected();
        peer.rx(&[3, 9, 9, 0x21, 0, 0, 0, 0, 0, 0, 0]);
        peer.central_event(1);
        assert_eq!(peer.state.encryption().stage, Some(PairingStage::Resume));
        peer
    }

    #[test]
    fn resume_deadline_keeps_the_saved_bond() {
        let mut peer = resuming_peer();
        peer.central_event(40_000_000);
        assert_eq!(peer.state.failure(), None);
        peer.central_event(1);
        assert_eq!(peer.state.failure(), Some((CentralFailure::Pairing, 0xff)));
        assert!(peer.state.host.central.peer.bonded);
        assert!(peer.state.host.remembered.bonded);
    }

    #[test]
    fn rejected_resume_gives_pairing_its_own_deadline() {
        use crate::stack::link::{LL_ENC_REQ, LL_LENGTH_REQ, LL_REJECT_EXT_IND};

        let mut peer = resuming_peer();
        // Finish version exchange and decline the optional length update
        // so the controller actually sends the saved-key request.
        peer.rx(&[3, 6, 12, 9, 0, 0, 0, 0]);
        peer.stack().event_end(0, true);
        assert_eq!(peer.tx()[2], 12); // LL_VERSION_IND
        assert_eq!(peer.tx()[2], LL_LENGTH_REQ);
        peer.rx(&[3, 3, LL_REJECT_EXT_IND, LL_LENGTH_REQ, 0x1a]);
        peer.stack().event_end(1, true);
        assert_eq!(peer.tx()[2], LL_ENC_REQ);

        // Reject the old key at the resume deadline. The next tick wraps
        // the clock and belongs to the new SMP Pairing Request.
        peer.central_event(40_000_000);
        assert_eq!(peer.state.failure(), None);
        peer.rx(&[3, 3, LL_REJECT_EXT_IND, LL_ENC_REQ, BLE_ERR_PIN_KEY_MISSING]);
        assert_eq!(&peer.tx()[2..7], &[7, 0, 6, 0, 1]);
        peer.central_event(1);
        assert_eq!(peer.state.failure(), None);
        assert_eq!(peer.state.encryption().stage, Some(PairingStage::Response));

        // The SMP response may take 30 s from the new request. Only the
        // first microsecond beyond that interval should fail the attempt.
        peer.central_event(29_999_999);
        assert_eq!(peer.state.failure(), None);
        peer.central_event(1);
        assert_eq!(peer.state.failure(), Some((CentralFailure::Pairing, 0xff)));
    }

    #[cfg(feature = "fm1")]
    #[test]
    fn local_aes_timeout_keeps_resumable_bond() {
        use crate::stack::{crypto::BleSession, link::BLE_ERR_LOCAL_HOST};
        use fm1::bluetooth::{PacketAes, aes::Aes128};
        let mut peer = resuming_peer();

        // Stall key setup during the first encrypted response.
        peer.install_aes(PacketAes::new(Aes128::simulated(
            |_| 0,
            |_, _| {},
            || 0,
            core::num::NonZeroU32::MIN,
        )));
        let link = &mut peer.state.controller.link;
        link.enc_rx = true;
        link.session = Some(BleSession::new(&[1; 16], [2; 8], true));
        let mut packet = [3, 5, 6, 0, 0, 0, 0];
        assert!(BleSession::new(&[1; 16], [2; 8], false).encrypt(3, &mut packet[2..]));
        peer.rx(&packet);
        assert_eq!(
            peer.state.failure(),
            Some((CentralFailure::Lost, BLE_ERR_LOCAL_HOST))
        );
        assert!(peer.stack().connect(Peer::TARGET));
        assert!(peer.state.host.central.peer.bonded);
        assert_eq!(peer.state.host.central.peer.ltk, [0x5a; 16]);
    }

    #[test]
    fn missing_key_restarts_pairing_on_the_next_connection() {
        const ADDR: [u8; 6] = [1, 2, 3, 4, 5, 0xc6];
        let target = crate::Peer {
            address: ADDR,
            random: true,
        };
        const ENCRYPTION_SUPPORTED: [u8; 11] = [3, 9, 9, 0x21, 0, 0, 0, 0, 0, 0, 0];

        let mut peer = Peer::new();
        peer.set_pairing(crate::Pairing::Proactive);
        peer.state.host.remembered = super::Peer {
            addr: ADDR,
            random: true,
            bonded: true,
            ltk: [0x5a; 16],
            ..INITIAL.peer
        };
        assert!(!peer.stack().connect(target));
        peer.stack().start(&Peer::ADDR, crate::Role::Central);

        // The same octets in a public address belong to a different peer.
        assert!(peer.stack().connect(crate::Peer {
            random: false,
            ..target
        }));
        assert_eq!(peer.events(), [Event::Link(crate::LinkEvent::Connecting)]);
        assert!(!peer.state.host.central.peer.bonded);
        peer.stack().cancel();

        assert!(peer.stack().connect(target));
        peer.stack().central_connected();
        assert_eq!(
            peer.state.encryption(),
            Encryption {
                stage: Some(PairingStage::Features),
                ..Encryption::default()
            }
        );
        peer.rx(&ENCRYPTION_SUPPORTED);
        peer.central_event(1);
        assert_eq!(
            peer.state.encryption(),
            Encryption {
                active: false,
                supported: Some(true),
                stage: Some(PairingStage::Resume),
            }
        );

        // The remote terminates the link because it no longer has the key.
        peer.rx(&[3, 2, 2, BLE_ERR_PIN_KEY_MISSING]);
        peer.stack().event_end(0, true);
        assert_eq!(
            peer.state.failure(),
            Some((CentralFailure::Key, BLE_ERR_PIN_KEY_MISSING))
        );
        assert_eq!(peer.state.encryption(), Encryption::default());

        assert!(peer.stack().connect(target));
        peer.stack().central_connected();
        peer.rx(&ENCRYPTION_SUPPORTED);
        peer.central_event(1);
        assert_eq!(
            peer.state.encryption(),
            Encryption {
                active: false,
                supported: Some(true),
                stage: Some(PairingStage::Response),
            }
        );
    }
}
