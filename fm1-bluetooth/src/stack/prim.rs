// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Channel maps, access addresses, and little-endian packet fields.

#[derive(Copy, Clone)]
#[repr(C)]
pub(super) struct ble_chmap {
    pub(super) used: [u8; 37],
    pub(super) n: u8,
}

unsafe fn ble_chmap_has(chm: *const u8, ch: u8) -> i32 {
    // Data channels occupy bits 0 through 36 of five little-endian octets.
    // Ignore the three reserved bits even when the peer sets them.
    if ch >= 37 {
        return 0;
    }
    let byte = *chm.add(usize::from(ch / 8));
    i32::from((byte >> (ch % 8)) & 1)
}

pub(super) unsafe fn ble_chmap_set(m: *mut ble_chmap, chm: *const u8) -> i32 {
    // Collect enabled channels in ascending order for channel remapping.
    // A usable connection must hop between at least two channels.
    let mut n = 0u8;
    for ch in 0..37 {
        if ble_chmap_has(chm, ch) != 0 {
            (*m).used[usize::from(n)] = ch;
            n += 1;
        }
    }
    (*m).n = n;
    i32::from(n >= 2)
}

/// Check a data access address for the LE 1M PHY as in Bluetooth Core,
/// Vol 6, Part B, section 2.1.2.
pub(super) fn ble_aa_valid(aa: u32) -> i32 {
    // Each set bit in the XOR marks one difference from the advertising
    // address. Reject zero or one difference and four identical octets.
    let difference = aa ^ 0x8e89_bed6;
    if difference == 0 || difference.is_power_of_two() {
        return 0;
    }
    let [a, b, c, d] = aa.to_le_bytes();
    if a == b && b == c && c == d {
        return 0;
    }

    // Compare each bit to the preceding bit. Six adjacent equalities
    // mean seven equal bits, one longer than the allowed maximum run.
    let mut run = 1;
    let mut transitions = 0;
    let mut high_transitions = 0;
    for bit in 1..32 {
        if (aa >> bit ^ aa >> (bit - 1)) & 1 != 0 {
            transitions += 1;
            run = 1;
            // Bits 26 through 31 contain five adjacent pairs. The higher
            // bit of the first pair is bit 27.
            if bit >= 27 {
                high_transitions += 1;
            }
        } else {
            run += 1;
            if run > 6 {
                return 0;
            }
        }
    }
    i32::from(transitions <= 24 && high_transitions >= 2)
}

// Packet fields can start at odd offsets. Byte arrays have alignment one,
// including on the WL82. A 24-bit field must never read a fourth byte.
#[inline]
pub(super) unsafe fn ble_rd16(p: *const u8) -> u16 {
    u16::from_le_bytes(p.cast::<[u8; 2]>().read())
}

#[inline]
pub(super) unsafe fn ble_rd24(p: *const u8) -> u32 {
    let [a, b, c] = p.cast::<[u8; 3]>().read();
    u32::from_le_bytes([a, b, c, 0])
}

#[inline]
pub(super) unsafe fn ble_rd32(p: *const u8) -> u32 {
    u32::from_le_bytes(p.cast::<[u8; 4]>().read())
}

#[inline]
pub(super) unsafe fn ble_wr16(p: *mut u8, v: u32) {
    let [lo, hi, ..] = v.to_le_bytes();
    p.cast::<[u8; 2]>().write([lo, hi]);
}

#[inline]
pub(super) unsafe fn ble_copy(d: *mut u8, s: *const u8, n: u32) {
    // Preserve the original forward copy, including calls with a null
    // source and zero length when clearing the advertising payload.
    for i in 0..n as usize {
        *d.add(i) = *s.add(i);
    }
}

#[inline]
pub(super) unsafe fn ble_zero(d: *mut u8, n: u32) {
    for i in 0..n as usize {
        *d.add(i) = 0;
    }
}

#[inline]
pub(super) unsafe fn ble_eq(a: *const u8, b: *const u8, n: u32) -> i32 {
    for i in 0..n as usize {
        if *a.add(i) != *b.add(i) {
            return 0;
        }
    }
    1
}

pub(super) use core::cmp::min as ble_min;

// Channel map and access address vectors from fm1-base.
// <https://github.com/charlesvestal/fm1-base/blob/a62027dd80f663e1bec8e22662c8343872d76cb8/tests/bt/ble_prim_test.c#L243-L291>
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channel_map_lists_data_channels_in_ascending_order() {
        let mut map = ble_chmap {
            used: [0; 37],
            n: 0,
        };
        let all = [0xff; 5];
        let sparse = [0x05, 0, 0, 0, 0x10];

        // Bits 37 to 39 are reserved. A connection needs at least two data
        // channels, even when the reserved bits in the last octet are set.
        // SAFETY: Each input has five octets and map is exclusively owned.
        unsafe {
            assert_eq!(ble_chmap_set(&mut map, all.as_ptr()), 1);
            assert_eq!(map.n, 37);
            assert!(map.used.into_iter().eq(0..37));
            for ch in 37..40 {
                assert_eq!(ble_chmap_has(all.as_ptr(), ch), 0);
            }

            assert_eq!(ble_chmap_set(&mut map, sparse.as_ptr()), 1);
            assert_eq!(&map.used[..usize::from(map.n)], [0, 2, 36]);

            assert_eq!(ble_chmap_set(&mut map, [0, 0, 0, 0, 0xe0].as_ptr()), 0);
            assert_eq!(ble_chmap_set(&mut map, [1, 0, 0, 0, 0xe0].as_ptr()), 0);
            assert_eq!(ble_chmap_set(&mut map, [1, 0, 0, 0, 0xf0].as_ptr()), 1);
            assert_eq!(&map.used[..usize::from(map.n)], [0, 36]);
        }
    }

    #[test]
    fn data_access_address_obeys_le_1m_rules() {
        // Bluetooth Core, Vol 6, Part B, section 2.1.2 excludes the
        // advertising address and any address one bit away from it.
        const ADV: u32 = 0x8e89_bed6;

        assert_eq!(ble_aa_valid(ADV), 0);
        for bit in 0..32 {
            assert_eq!(ble_aa_valid(ADV ^ (1 << bit)), 0, "bit {bit}");
        }

        for address in [
            0x5a5a_5a5a, // Four equal octets.
            0x4a7f_0a55,
            0x4a80_0a55, // Runs of seven equal bits.
            0x5555_5556,
            0xaaaa_aaa9, // More than 24 transitions.
            0x03a9_c66b,
            0xfda9_c66b, // Fewer than two in the top six bits.
        ] {
            assert_eq!(ble_aa_valid(address), 0, "{address:#010x}");
        }
        for address in [0x5065_4a6b, 0xaf9a_9d2b, 0x7176_4129] {
            assert_eq!(ble_aa_valid(address), 1, "{address:#010x}");
        }
    }

    #[test]
    fn little_endian_fields_can_start_at_odd_offsets() {
        let mut bytes = [0xff, 0x12, 0x34, 0x56, 0xab];
        // SAFETY: Four octets follow the prefix. The two-octet write
        // starts at the same offset after all reads have finished.
        unsafe {
            assert_eq!(ble_rd16(bytes[1..].as_ptr()), 0x3412);
            assert_eq!(ble_rd24(bytes[1..].as_ptr()), 0x56_3412);
            assert_eq!(ble_rd32(bytes[1..].as_ptr()), 0xab56_3412);
            ble_wr16(bytes[1..].as_mut_ptr(), 0xdead_beef);
        }
        assert_eq!(bytes, [0xff, 0xef, 0xbe, 0x56, 0xab]);
    }
}
