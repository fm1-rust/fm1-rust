// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Pending V15 trim descriptors for the next register or window write.

#![forbid(unsafe_code)]

use super::super::tables::ble_rf_fields;
use super::Trims;

#[derive(Default)]
pub(super) struct Fields {
    ids: [u8; 8],
    len: usize,
    pub(super) use_last: bool,
}

impl Fields {
    pub(super) fn push(&mut self, id: u8, flags: u8) -> Option<()> {
        self.use_last |= flags & 1 != 0;
        if usize::from(id) >= ble_rf_fields.len() / 4 {
            return None;
        }
        *self.ids.get_mut(self.len)? = id;
        self.len += 1;
        Some(())
    }

    pub(super) fn is_empty(&self) -> bool {
        self.len == 0
    }

    fn descriptors(&self) -> impl Iterator<Item = [u8; 4]> + '_ {
        let (fields, _) = ble_rf_fields.as_chunks::<4>();
        self.ids[..self.len]
            .iter()
            .map(|&id| fields[usize::from(id)])
    }

    pub(super) fn needs_record(&self) -> bool {
        self.descriptors().any(|[selector, ..]| selector & 3 == 3)
    }

    // Descriptor order matters. When calibration supplies record 187,
    // leave those fields for the measured, destination-specific correction.
    pub(super) fn apply(&self, trims: &Trims, mut word: u32, measured: bool) -> u32 {
        for [selector, offset, shift, width] in self.descriptors() {
            let bytes: &[u8] = match selector & 3 {
                0 => &trims.x106,
                1 => &trims.x107,
                2 => &trims.x108,
                _ if measured => continue,
                _ => &trims.x187,
            };
            let value = u32::from(bytes[usize::from(offset)]);

            // A high width bit means replace the entire word, with zero
            // denoting an absent override. Otherwise replace just the field.
            if width & 0x80 != 0 {
                if value != 0 {
                    word = value;
                }
            } else {
                let mask = ((1 << width) - 1) << shift;
                word = (word & !mask) | ((value << shift) & mask);
            }
        }
        word
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measured_fields_and_missing_overrides() {
        let mut trims = Trims {
            x106: [0x1b, 0],
            x107: [0; 7],
            x108: [0; 20],
            x187: [3; 68],
        };
        let mut fields = Fields::default();
        fields.push(0, 1).expect("valid V15 trim");
        fields.push(8, 0).expect("valid V15 trim");
        fields.push(40, 0).expect("valid V15 trim");
        assert!(fields.use_last);
        assert!(fields.needs_record());
        assert_eq!(fields.apply(&trims, 1, false), (11 << 13) | 0x301);
        assert_eq!(fields.apply(&trims, 1, true), (11 << 13) | 1);
        trims.x108[0] = 17;
        assert_eq!(fields.apply(&trims, 1, false), 17);
    }

    #[test]
    fn all_v15_descriptors_fit_the_factory_records() {
        let trims = Trims {
            x106: [1; 2],
            x107: [1; 7],
            x108: [1; 20],
            x187: [1; 68],
        };
        for id in 0..52 {
            let mut fields = Fields::default();
            fields.push(id, 0).expect("valid V15 trim");
            assert_ne!(fields.apply(&trims, 0, false), 0);
        }
        let mut fields = Fields::default();
        assert!(fields.push(52, 0).is_none());
        for id in 0..8 {
            fields.push(id, 0).expect("valid V15 trim");
        }
        assert!(fields.push(8, 1).is_none());
        assert!(fields.use_last);
    }
}
