//! Validate the addresses used for volatile access on the 32-bit WL82.

use std::error::Error;
use svd_parser::svd::{MaybeArray, RegisterCluster};
use svd2rust::Config;

// svd-parser expands arrays and flattens clusters with u32 arithmetic.
// Check the largest offset before expansion can discard an overflow.
fn last<T>(first: u32, item: &MaybeArray<T>) -> Option<u32> {
    match item {
        MaybeArray::Single(_) => Some(first),
        MaybeArray::Array(_, dim) => {
            first.checked_add(dim.dim.checked_sub(1)?.checked_mul(dim.dim_increment)?)
        }
    }
}

fn check_offsets(items: &[RegisterCluster], parent: u32) -> Result<(), String> {
    for item in items {
        // The pinned generator may reuse the original Rust type even
        // when a derived register overrides its width or access. Use
        // explicit definitions here. Whole peripheral aliases are fine.
        if item.derived_from().is_some() {
            return Err(format!(
                "define {} explicitly instead of deriving a register or cluster",
                item.name()
            ));
        }
        let end = match item {
            RegisterCluster::Register(r) => last(r.address_offset, r),
            RegisterCluster::Cluster(c) => last(c.address_offset, c),
        }
        .and_then(|offset| parent.checked_add(offset))
        .ok_or_else(|| format!("invalid or overflowing offset for {}", item.name()))?;
        if let RegisterCluster::Cluster(c) = item {
            check_offsets(&c.children, end)?;
        }
    }
    Ok(())
}

pub(super) fn validate(input: &str, config: &Config) -> Result<(), Box<dyn Error>> {
    // Resolve inherited sizes, derived peripherals, clusters, and each array
    // element for validation. Generate from the original SVD so that shared
    // register types and array accessors retain their existing API.
    let device = svd2rust::load_from(input, config)?;
    for peripheral in &device.peripherals {
        u32::try_from(peripheral.base_address)
            .ok()
            .and_then(|base| last(base, peripheral))
            .ok_or_else(|| format!("invalid or overflowing base for {}", peripheral.name))?;
        if let Some(items) = &peripheral.registers {
            check_offsets(items, 0)?;
        }
    }
    let map = svd_parser::expand(&device)?;
    if map.address_unit_bits != 8 {
        return Err("WL82 register addresses must be in bytes".into());
    }

    let mut count = 0;
    for peripheral in &map.peripherals {
        for register in peripheral.registers() {
            let name = format!("{}.{}", peripheral.name, register.name);
            let Some(bits @ (8 | 16 | 32)) = register.properties.size else {
                return Err(format!("{name} must specify an 8-, 16-, or 32-bit access").into());
            };
            // The bus uses four-byte slots even for narrow registers. Check
            // the final address against the width of the actual transaction.
            let address = peripheral
                .base_address
                .checked_add(config.base_address_shift)
                .and_then(|base| base.checked_add(u64::from(register.address_offset)))
                .and_then(|address| u32::try_from(address).ok())
                .ok_or_else(|| format!("{name} is outside the WL82 address space"))?;
            if !address.is_multiple_of(bits / 8) {
                return Err(format!("{name} at {address:#x} is misaligned for {bits} bits").into());
            }
            count += 1;
        }
    }
    eprintln!(
        "Checked {count} registers in {} peripherals",
        map.peripherals.len()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(registers: &str, extra: &str) -> Result<(), Box<dyn Error>> {
        let input = format!(
            r#"<device schemaVersion="1.3">
            <name>TEST</name><version>1</version><description>Test device</description>
            <addressUnitBits>8</addressUnitBits><width>32</width><size>32</size>
            <peripherals>
              <peripheral>
                <name>PORT</name><baseAddress>0x1000</baseAddress>
                <registers>{registers}</registers>
              </peripheral>
              {extra}
            </peripherals>
            </device>"#
        );
        validate(&input, &crate::config())
    }

    #[test]
    fn alignment_depends_on_access_width() {
        let register = "<register><name>DATA</name><addressOffset>2</addressOffset>";
        check(&format!("{register}<size>16</size></register>"), "").unwrap();
        let err = check(&format!("{register}</register>"), "").unwrap_err();
        assert_eq!(
            err.to_string(),
            "PORT.DATA at 0x1002 is misaligned for 32 bits"
        );
    }

    #[test]
    fn checks_later_array_elements() {
        let err = check(
            "<register><dim>2</dim><dimIncrement>6</dimIncrement>
             <name>DATA%s</name><addressOffset>0</addressOffset></register>",
            "",
        )
        .unwrap_err();
        assert_eq!(
            err.to_string(),
            "PORT.DATA1 at 0x1006 is misaligned for 32 bits"
        );
    }

    #[test]
    fn checks_derived_bases() {
        let err = check(
            "<register><name>DATA</name><addressOffset>0</addressOffset></register>",
            r#"<peripheral derivedFrom="PORT">
                <name>OTHER</name><baseAddress>0x2002</baseAddress>
               </peripheral>"#,
        )
        .unwrap_err();
        assert_eq!(
            err.to_string(),
            "OTHER.DATA at 0x2002 is misaligned for 32 bits"
        );
    }

    #[test]
    fn rejects_addresses_that_would_wrap_on_target() {
        let err = check(
            "<register><name>DATA</name><addressOffset>4</addressOffset></register>",
            r#"<peripheral derivedFrom="PORT">
                <name>OTHER</name><baseAddress>0xfffffffc</baseAddress>
               </peripheral>"#,
        )
        .unwrap_err();
        assert_eq!(
            err.to_string(),
            "OTHER.DATA is outside the WL82 address space"
        );
    }

    #[test]
    fn reject_derived_width_override_before_codegen() {
        let err = check(
            r#"<register><name>DATA</name><addressOffset>0</addressOffset><size>32</size></register>
               <register derivedFrom="DATA"><name>OTHER</name>
               <addressOffset>6</addressOffset><size>16</size></register>"#,
            "",
        )
        .unwrap_err();
        assert!(err.to_string().contains("define OTHER explicitly"));
    }

    #[test]
    fn reject_wrapped_array_offsets_before_expansion() {
        let err = check(
            "<register><dim>2</dim><dimIncrement>4</dimIncrement>
             <name>DATA[%s]</name><addressOffset>0xfffffffc</addressOffset></register>",
            "",
        )
        .unwrap_err();
        assert!(err.to_string().contains("overflowing offset for DATA"));
    }

    #[test]
    fn reject_wrapped_cluster_offsets_before_expansion() {
        let err = check(
            "<cluster><name>CHANNEL</name><addressOffset>0xfffffffc</addressOffset>
             <register><name>STATUS</name><addressOffset>4</addressOffset></register></cluster>",
            "",
        )
        .unwrap_err();
        assert!(err.to_string().contains("overflowing offset for STATUS"));
    }
}
