// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! AES-128, BLE packet protection (CCM), and legacy pairing primitives.

use aes::{Aes128Enc, cipher::BlockCipherEncrypt};
use ccm::{
    AeadInOut, Ccm, KeyInit, Nonce,
    aead::inout::InOutBuf,
    consts::{U4, U13},
};

// Bluetooth Core, Vol 6, Part E, section 1 fixes the MIC at four octets
// and the nonce at 13 octets. CCM uses only the forward AES transform.
#[cfg(feature = "hardware-aes")]
mod adapter;
#[cfg(all(test, feature = "hardware-aes"))]
pub(super) mod model;

pub(super) enum Packet<'a> {
    Seal(&'a mut [u8]),
    Open(&'a [u8], &'a mut [u8]),
}

#[derive(Debug, Eq, PartialEq)]
pub(super) enum PacketError {
    Rejected,
    #[cfg(feature = "hardware-aes")]
    Hardware,
}

impl Packet<'_> {
    fn apply<C: BlockCipherEncrypt<BlockSize = aes::cipher::consts::U16>>(
        &mut self,
        cipher: &C,
        nonce: &Nonce<U13>,
        hdr: u8,
    ) -> bool {
        let mode = Ccm::<_, U4, U13>::from(cipher);
        // Empty PDUs bypass CCM. The four MIC octets leave 251 data octets.
        match self {
            Self::Seal(packet) => {
                let Some((payload, mic)) = packet.split_last_chunk_mut::<4>() else {
                    return false;
                };
                if !(1..=251).contains(&payload.len()) {
                    return false;
                }
                let Ok(tag) = mode.encrypt_inout_detached(nonce, &aad(hdr), payload.into()) else {
                    return false;
                };
                mic.copy_from_slice(&tag);
                true
            }
            Self::Open(packet, output) => {
                let Some((payload, mic)) = packet.split_last_chunk::<4>() else {
                    return false;
                };
                if !(1..=251).contains(&payload.len()) {
                    return false;
                }
                // Preserve the original radio packet on authentication failure.
                let Ok(buffer) = InOutBuf::new(payload, output) else {
                    return false;
                };
                mode.decrypt_inout_detached(nonce, &aad(hdr), buffer, mic.into())
                    .is_ok()
            }
        }
    }
}

/// Both directions use one expanded session key and independent counters.
pub(super) struct BleSession {
    cipher: Aes128Enc,
    #[cfg(feature = "hardware-aes")]
    key: [u8; 16],
    tx: NonceState,
    rx: NonceState,
}

impl BleSession {
    /// Derive a session from the two contribution fields of LL_ENC_REQ
    /// and LL_ENC_RSP (Bluetooth Core, Vol 6, Part B, section 5.1.3).
    // Reuse the control handler's stack frame for the two short buffers.
    #[inline(always)]
    pub(super) fn from_exchange(
        mut ltk: [u8; 16],
        request: &[u8; 12],
        response: &[u8; 12],
        central: bool,
    ) -> Self {
        // Each side supplies eight diversifier octets and four IV octets.
        // The central sends the low half of SKD. Reverse it together with
        // the high half to feed AES the most significant octet first.
        let (skdm, ivm) = request.split_at(8);
        let (skds, ivs) = response.split_at(8);
        let mut skd = [0; 16];
        skd[..8].copy_from_slice(skdm);
        skd[8..].copy_from_slice(skds);
        skd.reverse();
        ltk.reverse();
        let key = ble_aes128(&ltk, &skd);

        // The CCM nonce keeps the IV halves in transmission order.
        let mut iv = [0; 8];
        iv[..4].copy_from_slice(ivm);
        iv[4..].copy_from_slice(ivs);
        Self::new(&key, iv, central)
    }

    // Keep key expansion and packet protection out of the surrounding
    // interrupt handler's stack frame. Each path needs its own scratch space.
    #[inline(never)]
    pub(super) fn new(key: &[u8; 16], iv: [u8; 8], central: bool) -> Self {
        let tx = NonceState {
            iv,
            ctr: 0,
            ctr_hi: 0,
            dir: u8::from(central),
        };
        let rx = NonceState {
            dir: u8::from(!central),
            ..tx
        };
        Self {
            cipher: Aes128Enc::new(key.into()),
            #[cfg(feature = "hardware-aes")]
            key: *key,
            tx,
            rx,
        }
    }

    /// Commit a nonce only after both the engine and CCM succeed.
    #[inline(never)]
    pub(super) fn protect(
        &mut self,
        #[cfg(feature = "hardware-aes")] engine: Option<&mut fm1::bluetooth::PacketAes>,
        hdr: u8,
        mut packet: Packet<'_>,
    ) -> Result<(), PacketError> {
        let counter = match &packet {
            Packet::Seal(_) => &mut self.tx,
            Packet::Open(..) => &mut self.rx,
        };
        let nonce = counter.nonce();
        #[cfg(feature = "hardware-aes")]
        let valid = match engine.and_then(|engine| {
            engine.try_packet(&self.key, |prepared| {
                let cipher = adapter::Adapter::new(prepared, &self.cipher);
                let valid = packet.apply(&cipher, &nonce, hdr);
                cipher.finish().map(|()| valid)
            })
        }) {
            Some(Ok(valid)) => valid,
            Some(Err(_)) => {
                // RustCrypto's block trait is infallible. Even a valid tag
                // cannot authorize release after an accelerator timeout.
                match packet {
                    Packet::Seal(out) | Packet::Open(_, out) => out.fill(0),
                }
                return Err(PacketError::Hardware);
            }
            None => packet.apply(&self.cipher, &nonce, hdr),
        };
        #[cfg(not(feature = "hardware-aes"))]
        let valid = packet.apply(&self.cipher, &nonce, hdr);
        if !valid {
            return Err(PacketError::Rejected);
        }
        counter.step();
        Ok(())
    }

    #[cfg(test)]
    pub(super) fn encrypt(&mut self, hdr: u8, packet: &mut [u8]) -> bool {
        self.protect(
            #[cfg(feature = "hardware-aes")]
            None,
            hdr,
            Packet::Seal(packet),
        )
        .is_ok()
    }

    #[cfg(test)]
    pub(super) fn decrypt(&mut self, hdr: u8, packet: &[u8], output: &mut [u8]) -> bool {
        self.protect(
            #[cfg(feature = "hardware-aes")]
            None,
            hdr,
            Packet::Open(packet, output),
        )
        .is_ok()
    }
}

struct NonceState {
    iv: [u8; 8],
    ctr: u32,
    ctr_hi: u8,
    dir: u8,
}

/// Encrypt one block in AES byte order (FIPS 197, section 5.1).
pub(super) fn ble_aes128(key: &[u8; 16], input: &[u8; 16]) -> [u8; 16] {
    let mut block = *input;
    Aes128Enc::new(key.into()).encrypt_block((&mut block).into());
    block
}

impl NonceState {
    /// The packet counter occupies 39 bits in little-endian order. The
    /// direction bit completes the fifth octet, followed by the shared IV.
    fn nonce(&self) -> Nonce<U13> {
        let mut nonce = Nonce::default();
        nonce[..4].copy_from_slice(&self.ctr.to_le_bytes());
        nonce[4] = (self.ctr_hi & 0x7f) | (self.dir << 7);
        nonce[5..].copy_from_slice(&self.iv);
        nonce
    }

    fn step(&mut self) {
        self.ctr = self.ctr.wrapping_add(1);
        if self.ctr == 0 {
            self.ctr_hi = self.ctr_hi.wrapping_add(1) & 0x7f;
        }
    }
}

/// Only the first header byte is associated data. Clear NESN, SN, and MD
/// (bits 2 to 4) because they can change when a packet is retransmitted.
fn aad(hdr: u8) -> [u8; 1] {
    [hdr & 0xe3]
}

// SMP encodes keys and data least significant octet first. Reverse
// each input for AES, then return the result in SMP order.
fn ble_e_le(mut key: [u8; 16], mut block: [u8; 16]) -> [u8; 16] {
    key.reverse();
    block.reverse();
    let mut output = ble_aes128(&key, &block);
    output.reverse();
    output
}

/// Legacy pairing confirmation c1 (Bluetooth Core, Vol 3, Part H,
/// section 2.2.3). Each address is paired with its address type.
pub(super) fn ble_smp_c1(
    k: &[u8; 16],
    r: &[u8; 16],
    preq: &[u8; 7],
    pres: &[u8; 7],
    (iat, ia): (u8, &[u8; 6]),
    (rat, ra): (u8, &[u8; 6]),
) -> [u8; 16] {
    // In little-endian order p1 begins with the address types, then
    // the complete request and response, including their SMP opcodes.
    let mut p1 = [0; 16];
    p1[0] = iat;
    p1[1] = rat;
    p1[2..9].copy_from_slice(preq);
    p1[9..].copy_from_slice(pres);
    let x = ble_e_le(*k, core::array::from_fn(|i| r[i] ^ p1[i]));

    // The second encryption binds both addresses. The four high
    // octets of p2 are zero, so they leave those octets of x unchanged.
    let mut p2 = [0; 16];
    p2[..6].copy_from_slice(ra);
    p2[6..12].copy_from_slice(ia);
    ble_e_le(*k, core::array::from_fn(|i| x[i] ^ p2[i]))
}

/// Legacy short-term key s1 (Bluetooth Core, Vol 3, Part H, section
/// 2.2.4). Encrypt the low halves of both random values with r2 first
/// in little-endian order.
pub(super) fn ble_smp_s1(k: &[u8; 16], r1: &[u8; 16], r2: &[u8; 16]) -> [u8; 16] {
    let mut x = [0; 16];
    x[..8].copy_from_slice(&r2[..8]);
    x[8..].copy_from_slice(&r1[..8]);
    ble_e_le(*k, x)
}

pub(super) fn ble_smp_passkey_tk(passkey: u32) -> [u8; 16] {
    let mut tk = [0; 16];
    tk[..3].copy_from_slice(&passkey.to_le_bytes()[..3]);
    tk
}

// AES, CCM, and legacy pairing vectors from fm1-base.
// <https://github.com/charlesvestal/fm1-base/blob/a62027dd80f663e1bec8e22662c8343872d76cb8/tests/bt/ble_prim_test.c#L58-L176>
#[cfg(test)]
mod tests {
    use super::*;

    // Bluetooth Core, Vol 6, Part C, section 1 gives the session key and
    // packet samples. AES takes the key most significant octet first.
    const SESSION_KEY: u128 = 0x99ad1b52_26a37e3e_058e3b8e_27c2c666;

    #[test]
    fn aes128_matches_fips_and_bluetooth_session_key_vectors() {
        fn encrypt(key: u128, input: u128) -> u128 {
            u128::from_be_bytes(ble_aes128(&key.to_be_bytes(), &input.to_be_bytes()))
        }

        // FIPS 197 (2001), Appendix C.1.
        let key = 0x00010203_04050607_08090a0b_0c0d0e0f;
        let block = 0x00112233_44556677_8899aabb_ccddeeff;
        let expected = 0x69c4e0d8_6a7b0430_d8cdb780_70b4c55a;
        assert_eq!(encrypt(key, block), expected);

        // The long-term key encrypts SKDs || SKDm to form the session key.
        let ltk = 0x4c683841_39f574d8_36bcf34e_9dfb01bf;
        let skd = 0x02132435_46576879_acbdcedf_e0f10213;
        assert_eq!(encrypt(ltk, skd), SESSION_KEY);
    }

    #[test]
    fn session_from_wire_fields_matches_start_encryption_vector_in_both_roles() {
        // Bluetooth Core, Vol 6, Part C, section 1. In wire order,
        // LL_ENC_REQ ends with SKDm, IVm and LL_ENC_RSP holds SKDs, IVs.
        let ltk = 0x4c683841_39f574d8_36bcf34e_9dfb01bf_u128.to_le_bytes();
        let request = [
            0x13, 0x02, 0xf1, 0xe0, 0xdf, 0xce, 0xbd, 0xac, 0x24, 0xab, 0xdc, 0xba,
        ];
        let response = [
            0x79, 0x68, 0x57, 0x46, 0x35, 0x24, 0x13, 0x02, 0xbe, 0xba, 0xaf, 0xde,
        ];
        let mut central = BleSession::from_exchange(ltk, &request, &response, true);
        let mut peripheral = BleSession::from_exchange(ltk, &request, &response, false);
        let mut packet = [6, 0, 0, 0, 0];
        assert!(central.encrypt(0x0f, &mut packet));
        assert_eq!(packet, [0x9f, 0xcd, 0xa7, 0xf4, 0x48]);
        let mut plain = [0; 1];
        assert!(peripheral.decrypt(0x0f, &packet, &mut plain));
        assert_eq!(plain, [6]);
    }

    fn sample(central: bool, ctr: u32) -> BleSession {
        // The nonce uses IVm followed by IVs, each least significant octet first.
        let iv = [0x24, 0xab, 0xdc, 0xba, 0xbe, 0xba, 0xaf, 0xde];
        let mut session = BleSession::new(&SESSION_KEY.to_be_bytes(), iv, central);
        session.rx.ctr = ctr;
        session.tx.ctr = ctr;
        session
    }

    #[test]
    fn ccm_accepts_the_central_start_response_only_when_complete() {
        let mut peripheral = sample(false, 0);
        let encrypted = [0x9f, 0xcd, 0xa7, 0xf4, 0x48];
        let mut output = [0xa5; 1];

        // LL_START_ENC_RSP carries one opcode and a four-octet MIC.
        for len in 0..5 {
            assert!(!peripheral.decrypt(0x0f, &encrypted[..len], &mut output));
            assert_eq!(output, [0xa5]);
            assert_eq!(peripheral.rx.ctr, 0);
        }
        assert!(peripheral.decrypt(0x0f, &encrypted, &mut output));
        assert_eq!(output, [0x06]);
        assert_eq!(peripheral.rx.ctr, 1);
    }

    #[test]
    fn ccm_authenticates_the_peripheral_data_packet() {
        let mut peripheral = sample(false, 1);
        let mut central = sample(true, 1);
        let payload = b"\x17\x0076543210ABCDEFGHIJKLMNOPQ";
        let mut packet = [0; 31];
        packet[..27].copy_from_slice(payload);
        assert!(peripheral.encrypt(0x06, &mut packet));
        let expected = [
            0xf3, 0x88, 0x81, 0xe7, 0xbd, 0x94, 0xc9, 0xc3, 0x69, 0xb9, 0xa6, 0x68, 0x46, 0xdd,
            0x47, 0x86, 0xaa, 0x8c, 0x39, 0xce, 0x54, 0x0d, 0x0d, 0xae, 0x3a, 0xdc, 0xdf, 0x89,
            0xb9, 0x60, 0x88,
        ];
        assert_eq!(packet, expected);
        assert_eq!(peripheral.tx.ctr, 2);

        // A change to the ciphertext, MIC, or LLID must leave the received
        // bytes and packet counter intact and clear the rejected plaintext.
        for (index, mask, header) in [(3, 0x10, 0x06), (30, 1, 0x06), (0, 0, 0x07)] {
            let mut changed = packet;
            changed[index] ^= mask;
            let before = changed;
            let mut output = [0xa5; 27];
            assert!(!central.decrypt(header, &changed, &mut output));
            assert_eq!(changed, before);
            assert_eq!(output, [0; 27]);
            assert_eq!((central.rx.ctr_hi, central.rx.ctr), (0, 1));
        }

        // The link layer masks NESN, SN, and MD (bits 2 to 4) before authentication.
        let mut output = [0; 27];
        assert!(central.decrypt(0x06 ^ 0x1c, &packet, &mut output));
        assert_eq!(&output, payload);
        assert_eq!(central.rx.ctr, 2);
    }

    #[test]
    fn directions_have_independent_counters_for_the_same_key() {
        let mut central = sample(true, 0);
        let mut peripheral = sample(false, 0);
        let mut request = [6, 0, 0, 0, 0];
        let mut reply = request;
        assert!(central.encrypt(3, &mut request));
        assert!(peripheral.encrypt(3, &mut reply));
        assert_ne!(request, reply);
        assert_eq!((central.tx.ctr, central.rx.ctr), (1, 0));
        assert_eq!((peripheral.tx.ctr, peripheral.rx.ctr), (1, 0));

        let mut plaintext = [0];
        assert!(peripheral.decrypt(3, &request, &mut plaintext));
        assert_eq!(plaintext, [6]);
        assert!(central.decrypt(3, &reply, &mut plaintext));
        assert_eq!(plaintext, [6]);
        assert_eq!((central.tx.ctr, central.rx.ctr), (1, 1));
        assert_eq!((peripheral.tx.ctr, peripheral.rx.ctr), (1, 1));
    }

    #[test]
    fn ccm_round_trips_payloads_across_a_counter_carry() {
        let mut original = [0; 255];
        for (byte, value) in original.iter_mut().zip(0u8..) {
            *byte = value;
        }
        for n in 1..=251 {
            let mut peripheral = sample(false, u32::MAX);
            peripheral.tx.ctr_hi = 0x12;
            let mut central = sample(true, u32::MAX);
            central.rx.ctr_hi = 0x12;
            let mut packet = original;

            // The transmitted frame includes the MIC. Only the plaintext
            // belongs in the receive buffer, even for the largest data PDU.
            let frame = &mut packet[..n + 4];
            assert!(peripheral.encrypt(0x02, frame), "length {n}");
            let mut output = [0xa5; 251];
            assert!(central.decrypt(0x02, frame, &mut output[..n]), "length {n}");
            assert_eq!(packet[n + 4..], original[n + 4..]);
            assert_eq!(output[..n], original[..n]);
            assert_eq!(output[n..], [0xa5; 251][n..]);
            assert_eq!((peripheral.tx.ctr_hi, peripheral.tx.ctr), (0x13, 0));
            assert_eq!((central.rx.ctr_hi, central.rx.ctr), (0x13, 0));
        }
    }

    #[test]
    fn ccm_invalid_lengths_leave_packet_and_counters_intact() {
        let mut state = sample(true, 123);
        let mut packet = [0xa5; 256];
        for len in [0, 1, 2, 3, 4, 256] {
            assert!(!state.encrypt(0x02, &mut packet[..len]));
            let mut output = [0xa5; 252];
            assert!(!state.decrypt(0x02, &packet[..len], &mut output[..len.saturating_sub(4)]));
            assert_eq!(output, [0xa5; 252]);
            assert_eq!((state.rx.ctr_hi, state.rx.ctr), (0, 123));
            assert_eq!((state.tx.ctr_hi, state.tx.ctr), (0, 123));
            assert_eq!(packet, [0xa5; 256]);
        }
    }

    #[test]
    fn ccm_requires_exact_plaintext_space() {
        let mut peripheral = sample(false, 0);
        let encrypted = [0x9f, 0xcd, 0xa7, 0xf4, 0x48];
        let mut output = [0xa5; 2];
        for len in [0, 2] {
            assert!(!peripheral.decrypt(0x0f, &encrypted, &mut output[..len]));
            assert_eq!(peripheral.rx.ctr, 0);
            assert_eq!(output, [0xa5; 2]);
        }
    }

    fn temporary_key(passkey: u32) -> [u8; 16] {
        // Bluetooth Core, Vol 3, Part H, section 2.3.5.3 encodes the
        // passkey as a 128-bit integer. Check that all high octets clear.
        let key = ble_smp_passkey_tk(passkey);
        assert_eq!(key, u128::from(passkey).to_le_bytes());
        key
    }

    #[test]
    fn legacy_pairing_confirm_matches_c1_vectors() {
        // Bluetooth Core, Vol 3, Part H, section 2.2.3. SMP sends the
        // opcode first and encodes the random value and addresses little-endian.
        let random = 0x5783d521_56ad6f0e_6388274e_c6702ee0u128.to_le_bytes();
        let request = [1, 1, 0, 0, 0x10, 7, 7];
        let response = [2, 3, 0, 0, 8, 0, 5];
        let initiator = [0xa6, 0xa5, 0xa4, 0xa3, 0xa2, 0xa1];
        let responder = [0xb6, 0xb5, 0xb4, 0xb3, 0xb2, 0xb1];
        for (passkey, expected) in [
            (0, 0x1e1e3fef_878988ea_d2a74dc5_bef13b86u128),
            (123_456, 0xe291fa93_7ed0b3fe_22dc3712_484e7acf),
            (999_999, 0x9764e409_5e4656f9_46d1713e_117e0cfc),
        ] {
            let key = temporary_key(passkey);
            let out = ble_smp_c1(
                &key,
                &random,
                &request,
                &response,
                (1, &initiator),
                (0, &responder),
            );
            assert_eq!(u128::from_le_bytes(out), expected, "passkey {passkey}");
        }
    }

    #[test]
    fn legacy_pairing_short_term_key_matches_s1_vectors() {
        // Bluetooth Core, Vol 3, Part H, section 2.2.4 uses the low 64
        // bits of each random value. Keep distinct high halves to detect swaps.
        let r1 = 0x000f0e0d_0c0b0a09_11223344_55667788u128.to_le_bytes();
        let r2 = 0x01020304_05060708_99aabbcc_ddeeff00u128.to_le_bytes();
        for (passkey, expected) in [
            (0, 0x9a1fe1f0_e8b0f49b_5b4216ae_796da062u128),
            (123_456, 0x6e22999f_da360d64_92fa4f2b_f0829e80),
        ] {
            let key = temporary_key(passkey);
            let out = ble_smp_s1(&key, &r1, &r2);
            assert_eq!(u128::from_le_bytes(out), expected, "passkey {passkey}");
        }
    }
}
