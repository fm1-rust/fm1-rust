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

    // Recheck the stored count and each ID before use. A bad list must
    // abort this instruction, never truncate it or omit an override.
    fn ids(&self) -> Option<&[u8]> {
        self.ids.get(..self.len)
    }

    fn descriptor(id: u8) -> Option<[u8; 4]> {
        let (fields, _) = ble_rf_fields.as_chunks::<4>();
        fields.get(usize::from(id)).copied()
    }

    pub(super) fn needs_record(&self) -> Option<bool> {
        let mut needed = false;
        for &id in self.ids()? {
            let [selector, ..] = Self::descriptor(id)?;
            needed |= selector & 3 == 3;
        }
        Some(needed)
    }

    // Descriptor order matters. When calibration supplies record 187,
    // leave those fields for the measured, destination-specific correction.
    pub(super) fn apply(&self, trims: &Trims, mut word: u32, measured: bool) -> Option<u32> {
        for &id in self.ids()? {
            let [selector, offset, shift, width] = Self::descriptor(id)?;
            let bytes: &[u8] = match selector & 3 {
                0 => &trims.x106,
                1 => &trims.x107,
                2 => &trims.x108,
                _ if measured => continue,
                _ => &trims.x187,
            };
            let value = u32::from(*bytes.get(usize::from(offset))?);

            // A high width bit means replace the entire word, with zero
            // denoting an absent override. Otherwise replace just the field.
            if width & 0x80 != 0 {
                if value != 0 {
                    word = value;
                }
            } else {
                if width == 0 || width >= 32 || u16::from(shift) + u16::from(width) > 32 {
                    return None;
                }
                let mask = ((1u32 << width) - 1) << shift;
                word = (word & !mask) | ((value << shift) & mask);
            }
        }
        Some(word)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reject_damaged_trim_list() {
        let mut f = Fields::default();
        for len in [9, 128, usize::MAX] {
            f.len = len;
            assert_eq!(f.needs_record(), None);
            assert_eq!(f.apply(&super::super::TRIMS, 0, false), None);
        }
        f.len = 2;
        f.ids[0] = 8; // A record request must not hide a later bad ID.
        for id in [52, 128, 255] {
            f.ids[1] = id;
            assert_eq!(f.needs_record(), None);
            assert_eq!(f.apply(&super::super::TRIMS, 0, true), None);
        }
    }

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
        assert_eq!(fields.needs_record(), Some(true));
        assert_eq!(fields.apply(&trims, 1, false), Some((11 << 13) | 0x301));
        assert_eq!(fields.apply(&trims, 1, true), Some((11 << 13) | 1));
        trims.x108[0] = 17;
        assert_eq!(fields.apply(&trims, 1, false), Some(17));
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
            assert!(fields.apply(&trims, 0, false).is_some_and(|v| v != 0));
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

#[cfg(kani)]
mod proofs {
    use super::*;

    fn arbitrary_fields() -> Fields {
        Fields {
            ids: kani::any(),
            len: kani::any(),
            use_last: kani::any(),
        }
    }

    fn valid(f: &Fields) -> bool {
        f.ids.get(..f.len).is_some_and(|ids| {
            ids.iter()
                .all(|&id| usize::from(id) < ble_rf_fields.len() / 4)
        })
    }

    // Start from a valid prefix, including a full list. A rejected
    // instruction cannot change the set of pending descriptors.
    #[kani::proof]
    #[kani::unwind(10)]
    fn rf_push_preserves_valid_ids() {
        let mut f = arbitrary_fields();
        kani::assume(valid(&f));
        let old = f.len;
        let ids = f.ids;
        let id = kani::any();
        let accepted = f.push(id, kani::any()).is_some();
        assert_eq!(
            accepted,
            usize::from(id) < ble_rf_fields.len() / 4 && old < ids.len()
        );
        assert_eq!(f.len, old + usize::from(accepted));
        assert_eq!(&f.ids[..old], &ids[..old]);
        if accepted {
            assert_eq!(f.ids[old], id);
        }
        assert!(valid(&f));
    }

    // No validity assumption here. This includes a damaged length or
    // IDs after construction, with the compiled V15 table intact.
    #[kani::proof]
    #[kani::unwind(10)]
    fn rf_arbitrary_fields() {
        let f = arbitrary_fields();
        let trims = Trims {
            x106: kani::any(),
            x107: kani::any(),
            x108: kani::any(),
            x187: kani::any(),
        };
        assert_eq!(f.needs_record().is_some(), valid(&f));
        assert_eq!(
            f.apply(&trims, kani::any(), kani::any()).is_some(),
            valid(&f)
        );
    }
}
