// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! AES-128, BLE packet protection (CCM), and legacy pairing primitives.

#![forbid(unsafe_code)]

#[derive(Copy, Clone)]
#[repr(C)]
pub(super) struct ble_ccm {
    pub(super) key: [u8; 16],
    pub(super) iv: [u8; 8],
    pub(super) ctr: u32,
    pub(super) ctr_hi: u8,
    pub(super) dir: u8,
}

static ble_sbox: [u8; 256] = [
    0x63, 0x7c, 0x77, 0x7b, 0xf2, 0x6b, 0x6f, 0xc5, 0x30, 0x1, 0x67, 0x2b, 0xfe, 0xd7, 0xab, 0x76,
    0xca, 0x82, 0xc9, 0x7d, 0xfa, 0x59, 0x47, 0xf0, 0xad, 0xd4, 0xa2, 0xaf, 0x9c, 0xa4, 0x72, 0xc0,
    0xb7, 0xfd, 0x93, 0x26, 0x36, 0x3f, 0xf7, 0xcc, 0x34, 0xa5, 0xe5, 0xf1, 0x71, 0xd8, 0x31, 0x15,
    0x4, 0xc7, 0x23, 0xc3, 0x18, 0x96, 0x5, 0x9a, 0x7, 0x12, 0x80, 0xe2, 0xeb, 0x27, 0xb2, 0x75,
    0x9, 0x83, 0x2c, 0x1a, 0x1b, 0x6e, 0x5a, 0xa0, 0x52, 0x3b, 0xd6, 0xb3, 0x29, 0xe3, 0x2f, 0x84,
    0x53, 0xd1, 0, 0xed, 0x20, 0xfc, 0xb1, 0x5b, 0x6a, 0xcb, 0xbe, 0x39, 0x4a, 0x4c, 0x58, 0xcf,
    0xd0, 0xef, 0xaa, 0xfb, 0x43, 0x4d, 0x33, 0x85, 0x45, 0xf9, 0x2, 0x7f, 0x50, 0x3c, 0x9f, 0xa8,
    0x51, 0xa3, 0x40, 0x8f, 0x92, 0x9d, 0x38, 0xf5, 0xbc, 0xb6, 0xda, 0x21, 0x10, 0xff, 0xf3, 0xd2,
    0xcd, 0xc, 0x13, 0xec, 0x5f, 0x97, 0x44, 0x17, 0xc4, 0xa7, 0x7e, 0x3d, 0x64, 0x5d, 0x19, 0x73,
    0x60, 0x81, 0x4f, 0xdc, 0x22, 0x2a, 0x90, 0x88, 0x46, 0xee, 0xb8, 0x14, 0xde, 0x5e, 0xb, 0xdb,
    0xe0, 0x32, 0x3a, 0xa, 0x49, 0x6, 0x24, 0x5c, 0xc2, 0xd3, 0xac, 0x62, 0x91, 0x95, 0xe4, 0x79,
    0xe7, 0xc8, 0x37, 0x6d, 0x8d, 0xd5, 0x4e, 0xa9, 0x6c, 0x56, 0xf4, 0xea, 0x65, 0x7a, 0xae, 0x8,
    0xba, 0x78, 0x25, 0x2e, 0x1c, 0xa6, 0xb4, 0xc6, 0xe8, 0xdd, 0x74, 0x1f, 0x4b, 0xbd, 0x8b, 0x8a,
    0x70, 0x3e, 0xb5, 0x66, 0x48, 0x3, 0xf6, 0xe, 0x61, 0x35, 0x57, 0xb9, 0x86, 0xc1, 0x1d, 0x9e,
    0xe1, 0xf8, 0x98, 0x11, 0x69, 0xd9, 0x8e, 0x94, 0x9b, 0x1e, 0x87, 0xe9, 0xce, 0x55, 0x28, 0xdf,
    0x8c, 0xa1, 0x89, 0xd, 0xbf, 0xe6, 0x42, 0x68, 0x41, 0x99, 0x2d, 0xf, 0xb0, 0x54, 0xbb, 0x16,
];

/// Multiply a byte by x in the AES field. When the high bit is set,
/// reduce x^8 modulo x^8 + x^4 + x^3 + x + 1 by XORing the low byte 0x1b.
fn ble_xt(x: u8) -> u8 {
    (x << 1) ^ ((x >> 7) * 0x1b)
}

/// AES-128 encryption (FIPS 197, sections 5.1 and 5.2). Both arguments
/// use AES byte order. This port retains the original lookup-table S-box.
pub(super) fn ble_aes128(key: &[u8; 16], input: &[u8; 16]) -> [u8; 16] {
    let mut k = *key;
    let mut rc = 1;
    let mut s: [u8; 16] = core::array::from_fn(|i| input[i] ^ k[i]);

    for round in 1..=10 {
        // The state is column-major. Shifting row r left by r columns
        // moves the byte from offset i + 4r (mod 16) to i. Substitute
        // each source byte as we copy it into the shifted state.
        let mut shifted = [0; 16];
        for (i, byte) in shifted.iter_mut().enumerate() {
            let row = i % 4;
            *byte = ble_sbox[usize::from(s[(i + 4 * row) % 16])];
        }

        // MixColumns has first row [2, 3, 1, 1]. Its dot product is
        // the column XOR plus a plus 2(a + b) in the AES field.
        // Rotate the same expression for each subsequent row. Round
        // ten omits MixColumns.
        if round != 10 {
            for [a, b, c, d] in shifted.as_chunks_mut::<4>().0 {
                let x = *a ^ *b ^ *c ^ *d;
                let first = *a;
                *a ^= x ^ ble_xt(*a ^ *b);
                *b ^= x ^ ble_xt(*b ^ *c);
                *c ^= x ^ ble_xt(*c ^ *d);
                *d ^= x ^ ble_xt(*d ^ first);
            }
        }

        // Expand one round key at a time. Only the first word needs
        // RotWord, SubWord, and the round constant. Each following
        // word XORs its old value with the newly expanded previous word.
        k[0] ^= ble_sbox[usize::from(k[13])] ^ rc;
        k[1] ^= ble_sbox[usize::from(k[14])];
        k[2] ^= ble_sbox[usize::from(k[15])];
        k[3] ^= ble_sbox[usize::from(k[12])];
        for i in 4..16 {
            k[i] ^= k[i - 4];
        }
        rc = ble_xt(rc);

        for i in 0..16 {
            s[i] = shifted[i] ^ k[i];
        }
    }
    s
}

impl ble_ccm {
    /// Bluetooth Core, Vol 6, Part E, section 1. The direction occupies
    /// the top bit of the little-endian 39-bit packet counter field.
    fn nonce(&self) -> [u8; 13] {
        let mut nonce = [0; 13];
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

    // Both the authentication block and the counter blocks have a
    // two-octet big-endian suffix (RFC 3610, sections 2.2 and 2.3).
    fn block(&self, flags: u8, tail: u16) -> [u8; 16] {
        let mut b = [0; 16];
        b[0] = flags;
        b[1..14].copy_from_slice(&self.nonce());
        b[14..].copy_from_slice(&tail.to_be_bytes());
        b
    }

    fn mic(&self, hdr: u8, payload: &[u8]) -> [u8; 4] {
        // The first block authenticates the payload length. Bit 6
        // indicates associated data, bits 5..3 encode (4 - 2) / 2 for
        // a four-byte MIC, and bits 2..0 encode 2 - 1 for the suffix.
        let mut x = ble_aes128(&self.key, &self.block(0x49, payload.len() as u16));

        // The associated data is one header byte preceded by the
        // length 0x0001. The sequence and More Data bits can change
        // on retransmission, so mask those three bits before CBC-MAC.
        x[1] ^= 1;
        x[2] ^= hdr & 0xe3;
        x = ble_aes128(&self.key, &x);

        // Zero padding contributes nothing to the XOR of a short final
        // block. Counter block zero masks the first four MAC octets.
        for chunk in payload.chunks(16) {
            for (byte, &input) in x.iter_mut().zip(chunk) {
                *byte ^= input;
            }
            x = ble_aes128(&self.key, &x);
        }
        let mask = ble_aes128(&self.key, &self.block(1, 0));
        core::array::from_fn(|i| x[i] ^ mask[i])
    }

    fn apply_ctr(&self, payload: &mut [u8]) {
        // Payload encryption starts at counter one. The link-layer
        // packet length bounds the number of blocks to at most 16.
        for (i, chunk) in payload.chunks_mut(16).enumerate() {
            let stream = ble_aes128(&self.key, &self.block(1, i as u16 + 1));
            for (byte, mask) in chunk.iter_mut().zip(stream) {
                *byte ^= mask;
            }
        }
    }
}

/// The link-layer length includes the four-byte MIC. Empty data PDUs
/// bypass encryption, so an encrypted packet has at least five bytes.
pub(super) fn ble_ccm_encrypt(c: &mut ble_ccm, hdr: u8, packet: &mut [u8]) -> bool {
    if !(5..=255).contains(&packet.len()) {
        return false;
    }
    let (payload, mic) = packet.split_at_mut(packet.len() - 4);
    mic.copy_from_slice(&c.mic(hdr, payload));
    c.apply_ctr(payload);
    c.step();
    true
}

/// Authenticate before advancing the packet counter. Applying the same
/// counter stream twice restores the ciphertext when verification fails.
pub(super) fn ble_ccm_decrypt(c: &mut ble_ccm, hdr: u8, packet: &mut [u8]) -> bool {
    if !(5..=255).contains(&packet.len()) {
        return false;
    }
    let (payload, mic) = packet.split_at_mut(packet.len() - 4);
    c.apply_ctr(payload);
    if c.mic(hdr, payload) != mic[..] {
        c.apply_ctr(payload);
        return false;
    }
    c.step();
    true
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

    fn sample(dir: u8, ctr: u32) -> ble_ccm {
        ble_ccm {
            key: SESSION_KEY.to_be_bytes(),
            // The nonce uses IVm followed by IVs, each least significant octet first.
            iv: [0x24, 0xab, 0xdc, 0xba, 0xbe, 0xba, 0xaf, 0xde],
            ctr,
            ctr_hi: 0,
            dir,
        }
    }

    #[test]
    fn ccm_accepts_the_central_start_response_only_when_complete() {
        let mut rx = sample(1, 0);
        let encrypted = [0x9f, 0xcd, 0xa7, 0xf4, 0x48];
        let mut packet = encrypted;

        // LL_START_ENC_RSP carries one opcode and a four-octet MIC.
        for len in 0..5 {
            assert!(!ble_ccm_decrypt(&mut rx, 0x0f, &mut packet[..len]));
            assert_eq!(packet, encrypted);
            assert_eq!(rx.ctr, 0);
        }
        assert!(ble_ccm_decrypt(&mut rx, 0x0f, &mut packet));
        assert_eq!(packet[0], 0x06);
        assert_eq!(rx.ctr, 1);
    }

    #[test]
    fn ccm_authenticates_the_peripheral_data_packet() {
        let mut tx = sample(0, 1);
        let mut rx = tx;
        let payload = b"\x17\x0076543210ABCDEFGHIJKLMNOPQ";
        let mut packet = [0; 31];
        packet[..27].copy_from_slice(payload);
        assert!(ble_ccm_encrypt(&mut tx, 0x06, &mut packet));
        let expected = [
            0xf3, 0x88, 0x81, 0xe7, 0xbd, 0x94, 0xc9, 0xc3, 0x69, 0xb9, 0xa6, 0x68, 0x46, 0xdd,
            0x47, 0x86, 0xaa, 0x8c, 0x39, 0xce, 0x54, 0x0d, 0x0d, 0xae, 0x3a, 0xdc, 0xdf, 0x89,
            0xb9, 0x60, 0x88,
        ];
        assert_eq!(packet, expected);
        assert_eq!(tx.ctr, 2);

        // A change to the ciphertext, MIC, or LLID must leave the received
        // bytes and packet counter intact so the original can still arrive.
        for (index, mask, header) in [(3, 0x10, 0x06), (30, 1, 0x06), (0, 0, 0x07)] {
            let mut changed = packet;
            changed[index] ^= mask;
            let before = changed;
            assert!(!ble_ccm_decrypt(&mut rx, header, &mut changed));
            assert_eq!(changed, before);
            assert_eq!((rx.ctr_hi, rx.ctr), (0, 1));
        }

        // The link layer masks NESN, SN, and MD (bits 2 to 4) before authentication.
        assert!(ble_ccm_decrypt(&mut rx, 0x06 ^ 0x1c, &mut packet));
        assert_eq!(&packet[..27], payload);
        assert_eq!(rx.ctr, 2);
    }

    #[test]
    fn ccm_round_trips_payloads_across_a_counter_carry() {
        let mut original = [0; 255];
        for (byte, value) in original.iter_mut().zip(0u8..) {
            *byte = value;
        }
        for n in 1..=251 {
            let mut tx = sample(0, u32::MAX);
            tx.ctr_hi = 0x12;
            let mut rx = tx;
            let mut packet = original;

            // The last four octets are reserved for the MIC in both directions.
            let frame = &mut packet[..n + 4];
            assert!(ble_ccm_encrypt(&mut tx, 0x02, frame), "length {n}");
            assert!(ble_ccm_decrypt(&mut rx, 0x02, frame), "length {n}");
            assert_eq!(packet[n + 4..], original[n + 4..]);
            assert_eq!(packet[..n], original[..n]);
            assert_eq!((tx.ctr_hi, tx.ctr), (0x13, 0));
            assert_eq!((rx.ctr_hi, rx.ctr), (0x13, 0));
        }
    }

    #[test]
    fn ccm_invalid_lengths_leave_packet_and_counters_intact() {
        let mut state = sample(1, 123);
        let mut packet = [0xa5; 256];
        for len in [0, 1, 2, 3, 4, 256] {
            assert!(!ble_ccm_encrypt(&mut state, 0x02, &mut packet[..len]));
            assert!(!ble_ccm_decrypt(&mut state, 0x02, &mut packet[..len]));
            assert_eq!((state.ctr_hi, state.ctr), (0, 123));
            assert_eq!(packet, [0xa5; 256]);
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
