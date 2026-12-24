// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Regression vectors from the pre-refactor packer and readers at
//! fm1-rust e400eab. Only the five volatile register reads were stubbed.
//! These are synthetic inputs, not calibration data from a specific unit.

use super::{TrimRecord, analog_dc, signed_dc};

const MEASURED: [u8; 68] = [
    0xff, 0x03, 0x00, 0x00, 0xe1, 0xff, 0xff, 0xff, 0xee, 0x02, 0x00, 0x00, 0x03, 0xfe, 0xff, 0xff,
    0xff, 0x01, 0x00, 0x00, 0xd5, 0xff, 0xff, 0xff, 0x55, 0x23, 0xff, 0xff, 0x00, 0x00, 0x00, 0x00,
    0xdf, 0xfe, 0xff, 0xff, 0x5d, 0x01, 0x00, 0x00, 0x34, 0x12, 0xcd, 0xab, 0x98, 0xba, 0xdc, 0xfe,
    0x01, 0x00, 0x02, 0x00, 0xff, 0x03, 0x00, 0x02, 0x01, 0x02, 0xaa, 0x02, 0x00, 0x03, 0x23, 0x01,
    0x15, 0xb0, 0x00, 0x00,
];

#[test]
fn pack_matches_the_original_record_and_read_order() {
    let mut record = TrimRecord::new();
    let tx = [0x7ff, -31, 0x2ee, 0x203, 0x1ff, -43];
    let rx = [[1, 2], [0x3ff, 0x200], [0x201, 0x2aa], [0x300, 0x123]];
    let mut reads = [
        (0x1191c, 0xfeed_d50f),
        (0x11920, 0xbeef_00a3),
        (0x11908, 0x06ba_9081),
        (0x1195c, 0xabcd_1234),
        (0x11960, 0xfedc_ba98),
    ]
    .into_iter();
    record.pack(&tx, &rx, |address| {
        let (expected, result) = reads.next().expect("exactly five reads");
        assert_eq!(address, expected);
        result
    });
    assert_eq!(reads.len(), 0);
    assert_eq!(record.0, MEASURED);
}

#[test]
fn neutral_record_has_canonical_zeros_and_crc() {
    // Poison the destination so stale padding cannot pass unnoticed.
    let mut record = TrimRecord([0x55; 68]);
    record.pack(&[1023, 0, 1023, 0, 0, 0], &[[0x200; 2]; 4], |_| 0);
    let mut expected = [0; 68];
    expected[..2].copy_from_slice(&[0xff, 3]);
    expected[8..10].copy_from_slice(&[0xff, 3]);
    expected[26..28].fill(0xff);
    expected[48..64].copy_from_slice(&[0, 2, 0, 2, 0, 2, 0, 2, 0, 2, 0, 2, 0, 2, 0, 2]);
    expected[64..66].copy_from_slice(&[0xcc, 0xf6]);
    assert_eq!(record.0, expected);
    assert_eq!(record.register(0x11908, 0), (1 << 16) | (1 << 26));
}

#[test]
fn dc_sign_and_magnitude_round_trip_except_for_negative_zero() {
    for field in 0..=0x3ff {
        let expected = if field == 0 { 0x200 } else { field };
        assert_eq!(analog_dc(signed_dc(field)), expected);
    }
}

const DEFAULT: u32 = 0xa5a5_a5a5;

#[test]
fn measured_registers_and_bluetooth_trims_match_the_script() {
    let record = TrimRecord(MEASURED);
    for (address, expected) in [
        (0x1191c, 0xa5a5_d5a5),
        (0x11920, 0xa5a7_35a3),
        (0x11910, 0xa5b3_65a5),
        (0x11908, 0xa6ba_90a5),
        (0x1195c, 0xabcd_1234),
        (0x11960, 0xfedc_ba98),
        (0x11900, DEFAULT),
    ] {
        assert_eq!(record.register(address, DEFAULT), expected);
    }
    assert_eq!(
        record.bluetooth(0x0310_0000, 0x8000_8080),
        (0x031f_d87f, 0x8043_5d7f)
    );
}

#[test]
fn window_and_gain_boundaries_match_the_script() {
    let record = TrimRecord(MEASURED);
    for (entry, expected) in [
        (4, 0xff),
        (5, 0xf8),
        (6, 0xbb),
        (7, 0x80),
        (8, 0x7f),
        (9, 0xf5),
        (0x61, 0xe7),
        (0x62, 0xa5a5_a5a7),
        (0x63, DEFAULT),
    ] {
        assert_eq!(record.window(2, entry, DEFAULT), expected);
    }
    for (entry, expected) in [(9, 255), (10, 0), (11, 255), (12, 0), (13, DEFAULT)] {
        assert_eq!(record.window(3, entry, DEFAULT), expected);
    }
    for (start, end, expected) in [
        (0, 127, DEFAULT),
        (128, 132, 0x0080_15a5),
        (133, 179, 0x803f_f5a5),
        (180, 185, 0xaaa0_15a5),
        (186, 223, 0x48f0_05a5),
        (224, 255, DEFAULT),
    ] {
        for entry in start..=end {
            assert_eq!(record.lut(entry, DEFAULT), expected);
        }
    }
}
