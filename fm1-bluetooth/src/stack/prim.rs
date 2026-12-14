// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Channel maps and access addresses.

/// A channel map needs at least two usable data channels (Core, Vol 6,
/// Part B, section 2.3.3.1). The radio builds its own remapping table.
pub(super) fn valid_channel_map(map: &[u8; 5]) -> bool {
    // Channels 0..=36 occupy 37 bits, least significant bit first. Exclude
    // the reserved high three bits even if the peer has set them.
    (0..37)
        .filter(|ch| map[ch / 8] & (1 << (ch % 8)) != 0)
        .nth(1)
        .is_some()
}

/// Check a data access address for the LE 1M PHY as in Bluetooth Core,
/// Vol 6, Part B, section 2.1.2.
pub(super) fn ble_aa_valid(aa: u32) -> bool {
    // Each set bit in the XOR marks one difference from the advertising
    // address. Reject zero or one difference and four identical octets.
    let difference = aa ^ 0x8e89_bed6;
    if difference == 0 || difference.is_power_of_two() {
        return false;
    }
    let [a, b, c, d] = aa.to_le_bytes();
    if a == b && b == c && c == d {
        return false;
    }

    // Bit i of transitions compares bits i and i+1 of the address. Mask
    // off bit 31 because it has no neighbor. There must be at most 24
    // transitions in all and at least two among the six high bits.
    let transitions = (aa ^ (aa >> 1)) & 0x7fff_ffff;
    if transitions.count_ones() > 24 || (transitions >> 26).count_ones() < 2 {
        return false;
    }

    // Six consecutive zero transitions mean seven equal bits. The 26
    // possible runs start at bits 0 through 25 of a 32-bit address.
    (0..26).all(|start| (transitions >> start) & 0x3f != 0)
}

// Channel map and access address vectors from fm1-base.
// <https://github.com/charlesvestal/fm1-base/blob/a62027dd80f663e1bec8e22662c8343872d76cb8/tests/bt/ble_prim_test.c#L243-L291>
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_data_channels_count_toward_the_minimum() {
        assert!(valid_channel_map(&[0xff; 5]));
        assert!(valid_channel_map(&[0x05, 0, 0, 0, 0x10]));
        assert!(!valid_channel_map(&[0, 0, 0, 0, 0xe0]));
        assert!(!valid_channel_map(&[1, 0, 0, 0, 0xe0]));
        assert!(valid_channel_map(&[1, 0, 0, 0, 0xf0]));
    }

    #[test]
    fn data_access_address_obeys_le_1m_rules() {
        // Bluetooth Core, Vol 6, Part B, section 2.1.2 excludes the
        // advertising address and any address one bit away from it.
        const ADV: u32 = 0x8e89_bed6;

        assert!(!ble_aa_valid(ADV));
        for bit in 0..32 {
            assert!(!ble_aa_valid(ADV ^ (1 << bit)), "bit {bit}");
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
            assert!(!ble_aa_valid(address), "{address:#010x}");
        }
        for address in [0x5065_4a6b, 0xaf9a_9d2b, 0x7176_4129] {
            assert!(ble_aa_valid(address), "{address:#010x}");
        }
    }
}
