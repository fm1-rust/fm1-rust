// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! AES-128, BLE packet protection (CCM), and legacy pairing primitives.

use super::prim::{ble_copy, ble_eq, ble_zero};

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

unsafe fn ble_xt(x: u32) -> u8 {
    return (x << 1 ^ (x >> 7).wrapping_mul(0x1b)) as u8;
}

pub(super) unsafe fn ble_aes128(key: *const u8, in_0: *const u8, out: *mut u8) {
    let mut s: [u8; 16] = [0; 16];
    let mut k: [u8; 16] = [0; 16];
    let mut t: [u8; 16] = [0; 16];
    let mut i: u32 = 0;
    let mut r: u32 = 0;
    let mut rc: u32 = 1;
    i = 0;
    while i < 16 {
        k[i as usize] = *key.offset(i as isize);
        s[i as usize] = (*in_0.offset(i as isize) as i32 ^ *key.offset(i as isize) as i32) as u8;
        i = i.wrapping_add(1);
    }
    r = 1;
    while r <= 10 {
        i = 0;
        while i < 16 {
            t[i as usize] = ble_sbox
                [s[(i.wrapping_add(4u32.wrapping_mul(i & 3u32)) & 15u32) as usize] as usize];
            i = i.wrapping_add(1);
        }
        i = 0;
        while i < 16 {
            let a0: u8 = t[i as usize];
            let a1: u8 = t[i.wrapping_add(1) as usize];
            let a2: u8 = t[i.wrapping_add(2) as usize];
            let a3: u8 = t[i.wrapping_add(3) as usize];
            let x: u8 = (a0 as i32 ^ a1 as i32 ^ a2 as i32 ^ a3 as i32) as u8;
            if r == 10 {
                s[i as usize] = a0;
                s[i.wrapping_add(1) as usize] = a1;
                s[i.wrapping_add(2) as usize] = a2;
                s[i.wrapping_add(3) as usize] = a3;
            } else {
                s[i as usize] =
                    (a0 as i32 ^ x as i32 ^ ble_xt((a0 as i32 ^ a1 as i32) as u32) as i32) as u8;
                s[i.wrapping_add(1) as usize] =
                    (a1 as i32 ^ x as i32 ^ ble_xt((a1 as i32 ^ a2 as i32) as u32) as i32) as u8;
                s[i.wrapping_add(2) as usize] =
                    (a2 as i32 ^ x as i32 ^ ble_xt((a2 as i32 ^ a3 as i32) as u32) as i32) as u8;
                s[i.wrapping_add(3) as usize] =
                    (a3 as i32 ^ x as i32 ^ ble_xt((a3 as i32 ^ a0 as i32) as u32) as i32) as u8;
            }
            i = i.wrapping_add(4);
        }
        k[0] = (k[0] as i32 ^ (ble_sbox[k[13] as usize] as u32 ^ rc) as u8 as i32) as u8;
        k[1] = (k[1] as i32 ^ ble_sbox[k[14] as usize] as i32) as u8;
        k[2] = (k[2] as i32 ^ ble_sbox[k[15] as usize] as i32) as u8;
        k[3] = (k[3] as i32 ^ ble_sbox[k[12] as usize] as i32) as u8;
        i = 4;
        while i < 16 {
            k[i as usize] = (k[i as usize] as i32 ^ k[i.wrapping_sub(4) as usize] as i32) as u8;
            i = i.wrapping_add(1);
        }
        rc = ble_xt(rc) as u32;
        i = 0;
        while i < 16 {
            s[i as usize] = (s[i as usize] as i32 ^ k[i as usize] as i32) as u8;
            i = i.wrapping_add(1);
        }
        r = r.wrapping_add(1);
    }
    ble_copy(out, &raw mut s as *mut u8, 16);
}

unsafe fn ble_ccm_block(c: *const ble_ccm, flags: u8, tail: u32, b: *mut u8) {
    *b = flags;
    *b.offset(1) = (*c).ctr as u8;
    *b.offset(2) = ((*c).ctr >> 8) as u8;
    *b.offset(3) = ((*c).ctr >> 16) as u8;
    *b.offset(4) = ((*c).ctr >> 24) as u8;
    *b.offset(5) = ((*c).ctr_hi as u32 & 0x7fu32 | ((*c).dir as u32) << 7) as u8;
    ble_copy(b.offset(6), &raw const (*c).iv as *const u8, 8);
    *b.offset(14) = (tail >> 8) as u8;
    *b.offset(15) = tail as u8;
}

unsafe fn ble_ccm_mic(c: *const ble_ccm, hdr: u8, p: *const u8, len: u32, mic: *mut u8) {
    let mut x: [u8; 16] = [0; 16];
    let mut b: [u8; 16] = [0; 16];
    let mut i: u32 = 0;
    let mut j: u32 = 0;
    ble_ccm_block(c, 0x49, len, &raw mut b as *mut u8);
    ble_aes128(
        &raw const (*c).key as *const u8,
        &raw mut b as *const u8,
        &raw mut x as *mut u8,
    );
    x[0] = (x[0] as i32 ^ 0i32) as u8;
    x[1] = (x[1] as i32 ^ 0x1i32) as u8;
    x[2] = (x[2] as i32 ^ (hdr as u32 & 0xe3u32) as u8 as i32) as u8;
    ble_aes128(
        &raw const (*c).key as *const u8,
        &raw mut x as *const u8,
        &raw mut x as *mut u8,
    );
    i = 0;
    while i < len {
        j = 0;
        while j < 16 && i.wrapping_add(j) < len {
            x[j as usize] =
                (x[j as usize] as i32 ^ *p.offset(i.wrapping_add(j) as isize) as i32) as u8;
            j = j.wrapping_add(1);
        }
        ble_aes128(
            &raw const (*c).key as *const u8,
            &raw mut x as *const u8,
            &raw mut x as *mut u8,
        );
        i = i.wrapping_add(16);
    }
    ble_ccm_block(c, 0x1, 0, &raw mut b as *mut u8);
    ble_aes128(
        &raw const (*c).key as *const u8,
        &raw mut b as *const u8,
        &raw mut b as *mut u8,
    );
    i = 0;
    while i < 4 {
        *mic.offset(i as isize) = (x[i as usize] as i32 ^ b[i as usize] as i32) as u8;
        i = i.wrapping_add(1);
    }
}

unsafe fn ble_ccm_ctr(c: *const ble_ccm, p: *mut u8, len: u32) {
    let mut s: [u8; 16] = [0; 16];
    let mut i: u32 = 0;
    let mut j: u32 = 0;
    i = 0;
    while i < len {
        ble_ccm_block(
            c,
            0x1,
            i.wrapping_div(16).wrapping_add(1),
            &raw mut s as *mut u8,
        );
        ble_aes128(
            &raw const (*c).key as *const u8,
            &raw mut s as *const u8,
            &raw mut s as *mut u8,
        );
        j = 0;
        while j < 16 && i.wrapping_add(j) < len {
            let ref mut fresh4 = *p.offset(i.wrapping_add(j) as isize);
            *fresh4 = (*fresh4 as i32 ^ s[j as usize] as i32) as u8;
            j = j.wrapping_add(1);
        }
        i = i.wrapping_add(16);
    }
}

unsafe fn ble_ccm_step(c: *mut ble_ccm) {
    (*c).ctr = (*c).ctr.wrapping_add(1);
    if (*c).ctr == 0 {
        (*c).ctr_hi = (((*c).ctr_hi as u32).wrapping_add(1) & 0x7fu32) as u8;
    }
}

pub(super) unsafe fn ble_ccm_encrypt(c: *mut ble_ccm, hdr: u8, p: *mut u8, len: u8) {
    ble_ccm_mic(c, hdr, p, len as u32, p.offset(len as isize));
    ble_ccm_ctr(c, p, len as u32);
    ble_ccm_step(c);
}

pub(super) unsafe fn ble_ccm_decrypt(c: *mut ble_ccm, hdr: u8, p: *mut u8, mut len: u8) -> i32 {
    let mut mic: [u8; 4] = [0; 4];
    if (len as u32) < 5 {
        return 0;
    }
    len = (len as u32).wrapping_sub(4) as u8;
    ble_ccm_ctr(c, p, len as u32);
    ble_ccm_mic(c, hdr, p, len as u32, &raw mut mic as *mut u8);
    if ble_eq(&raw mut mic as *mut u8, p.offset(len as isize), 4) == 0 {
        ble_ccm_ctr(c, p, len as u32);
        return 0;
    }
    ble_ccm_step(c);
    return 1;
}

unsafe fn ble_e_le(k: *const u8, in_0: *const u8, out: *mut u8) {
    let mut kb: [u8; 16] = [0; 16];
    let mut ib: [u8; 16] = [0; 16];
    let mut ob: [u8; 16] = [0; 16];
    let mut i: u32 = 0;
    i = 0;
    while i < 16 {
        kb[i as usize] = *k.offset(15u32.wrapping_sub(i) as isize);
        ib[i as usize] = *in_0.offset(15u32.wrapping_sub(i) as isize);
        i = i.wrapping_add(1);
    }
    ble_aes128(
        &raw mut kb as *const u8,
        &raw mut ib as *const u8,
        &raw mut ob as *mut u8,
    );
    i = 0;
    while i < 16 {
        *out.offset(i as isize) = ob[15u32.wrapping_sub(i) as usize];
        i = i.wrapping_add(1);
    }
}

pub(super) unsafe fn ble_smp_c1(
    k: *const u8,
    r: *const u8,
    preq: *const u8,
    pres: *const u8,
    iat: u8,
    ia: *const u8,
    rat: u8,
    ra: *const u8,
    out: *mut u8,
) {
    let mut p: [u8; 16] = [0; 16];
    let mut x: [u8; 16] = [0; 16];
    let mut i: u32 = 0;
    p[0] = iat;
    p[1] = rat;
    ble_copy((&raw mut p as *mut u8).offset(2), preq, 7);
    ble_copy((&raw mut p as *mut u8).offset(9), pres, 7);
    i = 0;
    while i < 16 {
        x[i as usize] = (*r.offset(i as isize) as i32 ^ p[i as usize] as i32) as u8;
        i = i.wrapping_add(1);
    }
    ble_e_le(k, &raw mut x as *const u8, &raw mut x as *mut u8);
    ble_copy(&raw mut p as *mut u8, ra, 6);
    ble_copy((&raw mut p as *mut u8).offset(6), ia, 6);
    ble_zero((&raw mut p as *mut u8).offset(12), 4);
    i = 0;
    while i < 16 {
        x[i as usize] = (x[i as usize] as i32 ^ p[i as usize] as i32) as u8;
        i = i.wrapping_add(1);
    }
    ble_e_le(k, &raw mut x as *const u8, out);
}

pub(super) unsafe fn ble_smp_s1(k: *const u8, r1: *const u8, r2: *const u8, out: *mut u8) {
    let mut x: [u8; 16] = [0; 16];
    ble_copy(&raw mut x as *mut u8, r2, 8);
    ble_copy((&raw mut x as *mut u8).offset(8), r1, 8);
    ble_e_le(k, &raw mut x as *const u8, out);
}

pub(super) unsafe fn ble_smp_passkey_tk(passkey: u32, tk: *mut u8) {
    ble_zero(tk, 16);
    *tk = passkey as u8;
    *tk.offset(1) = (passkey >> 8) as u8;
    *tk.offset(2) = (passkey >> 16) as u8;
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
            let key = key.to_be_bytes();
            let input = input.to_be_bytes();
            let mut out = [0; 16];
            // SAFETY: The key, input, and output are distinct 16-octet buffers.
            unsafe { ble_aes128(key.as_ptr(), input.as_ptr(), out.as_mut_ptr()) };
            u128::from_be_bytes(out)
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
        // SAFETY: Each length fits the local packet. Only this test uses rx.
        unsafe {
            for len in 0..5 {
                assert_eq!(ble_ccm_decrypt(&mut rx, 0x0f, packet.as_mut_ptr(), len), 0);
                assert_eq!(packet, encrypted);
                assert_eq!(rx.ctr, 0);
            }
            assert_eq!(ble_ccm_decrypt(&mut rx, 0x0f, packet.as_mut_ptr(), 5), 1);
        }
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
        // SAFETY: The buffer holds 27 octets and four more for the MIC.
        unsafe { ble_ccm_encrypt(&mut tx, 0x06, packet.as_mut_ptr(), 27) };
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
            // SAFETY: The local 31-octet copy includes its MIC.
            let ok = unsafe { ble_ccm_decrypt(&mut rx, header, changed.as_mut_ptr(), 31) };
            assert_eq!(ok, 0);
            assert_eq!(changed, before);
            assert_eq!((rx.ctr_hi, rx.ctr), (0, 1));
        }

        // The link layer masks NESN, SN, and MD (bits 2 to 4) before authentication.
        // SAFETY: The original 31-octet packet still includes its MIC.
        let ok = unsafe { ble_ccm_decrypt(&mut rx, 0x06 ^ 0x1c, packet.as_mut_ptr(), 31) };
        assert_eq!(ok, 1);
        assert_eq!(&packet[..27], payload);
        assert_eq!(rx.ctr, 2);
    }

    #[test]
    fn ccm_round_trips_payloads_across_a_counter_carry() {
        let mut original = [0; 251];
        for (byte, value) in original.iter_mut().zip(0u8..) {
            *byte = value;
        }
        for len in 1..=247u8 {
            let mut tx = sample(0, u32::MAX);
            tx.ctr_hi = 0x12;
            let mut rx = tx;
            let mut packet = original;

            // Encryption appends the MIC. Decryption counts it in the length.
            // SAFETY: Each packet fits 247 payload octets and four MIC octets.
            let ok = unsafe {
                ble_ccm_encrypt(&mut tx, 0x02, packet.as_mut_ptr(), len);
                ble_ccm_decrypt(&mut rx, 0x02, packet.as_mut_ptr(), len.strict_add(4))
            };
            assert_eq!(ok, 1, "length {len}");
            let n = usize::from(len);
            assert_eq!(packet[..n], original[..n]);
            assert_eq!((tx.ctr_hi, tx.ctr), (0x13, 0));
            assert_eq!((rx.ctr_hi, rx.ctr), (0x13, 0));
        }
    }

    fn temporary_key(passkey: u32) -> [u8; 16] {
        // Bluetooth Core, Vol 3, Part H, section 2.3.5.3 encodes the
        // passkey as a 128-bit integer. Check that all high octets clear.
        let mut key = [0xff; 16];
        // SAFETY: The output reserves the full 16-octet key.
        unsafe { ble_smp_passkey_tk(passkey, key.as_mut_ptr()) };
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
            let mut out = [0; 16];
            // SAFETY: Each PDU has seven octets, each address has six, and
            // the key, random value, and separate output have sixteen each.
            unsafe {
                ble_smp_c1(
                    key.as_ptr(),
                    random.as_ptr(),
                    request.as_ptr(),
                    response.as_ptr(),
                    1,
                    initiator.as_ptr(),
                    0,
                    responder.as_ptr(),
                    out.as_mut_ptr(),
                );
            }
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
            let mut out = [0; 16];
            // SAFETY: All four buffers are distinct and hold sixteen octets each.
            unsafe { ble_smp_s1(key.as_ptr(), r1.as_ptr(), r2.as_ptr(), out.as_mut_ptr()) };
            assert_eq!(u128::from_le_bytes(out), expected, "passkey {passkey}");
        }
    }
}
