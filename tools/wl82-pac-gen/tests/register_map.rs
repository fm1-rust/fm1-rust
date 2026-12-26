//! Compare the SVD with the addresses and access widths of the compiled PAC.

use std::collections::BTreeMap;

// Map each qualified SVD name to its byte address and register width in bits.
type RegisterMap = BTreeMap<String, (usize, usize)>;

fn expected_registers() -> RegisterMap {
    // Parse the source directly, independently of the generator's Rust output.
    // Expand arrays and aliases so every instance has a distinct map entry.
    let config = svd_parser::Config::default()
        .validate_level(svd_parser::ValidateLevel::Strict)
        .expand_properties(true)
        .expand(true);
    let svd = include_str!("../../../wl82-pac/wl82.svd");
    let device = svd_parser::parse_with_config(svd, &config).expect("valid WL82 SVD");
    let mut map = RegisterMap::new();
    for peripheral in &device.peripherals {
        for register in peripheral.registers() {
            let name = format!("{}.{}", peripheral.name, register.name);
            let address = peripheral.base_address + u64::from(register.address_offset);
            let width = register.properties.size.expect("register width");
            let entry = (usize::try_from(address).unwrap(), width as usize);
            assert!(
                map.insert(name.clone(), entry).is_none(),
                "duplicate {name}"
            );
        }
    }
    map
}

fn check<T>(map: &mut RegisterMap, name: &str, ptr: *mut T) {
    // The PAC spells the GPIO IN register as in_ to avoid the Rust keyword.
    let key = name.trim_end_matches('_').to_ascii_uppercase();
    let (address, bits) = map
        .remove(&key)
        .unwrap_or_else(|| panic!("unknown or repeated register {key}"));
    assert_eq!(ptr.addr(), address, "{key} address");
    assert_eq!(size_of::<T>() * 8, bits, "{key} access width");
}

#[test]
fn every_svd_register_matches_its_pac_accessor() {
    let mut expected = expected_registers();
    // SAFETY: This test owns the only handles in its process. It inspects
    // addresses without reading or writing the unmapped device memory.
    let p = unsafe { wl82_pac::Peripherals::steal() };

    // Name the public accessors explicitly. Adding a register leaves an
    // unchecked SVD entry until its accessor is exercised here.
    macro_rules! registers {
        ([$($instance:ident),+], $fields:tt) => {
            $(registers!($instance, $fields);)+
        };
        ($instance:ident, [$($field:ident),+ $(,)?]) => {
            $(check(
                &mut expected,
                concat!(stringify!($instance), ".", stringify!($field)),
                p.$instance.$field().as_ptr(),
            );)+
        };
    }

    registers!(
        baseband,
        [
            con, t08, t0c, t10, t14, t18, colcmd, coldata, colres, ien, iack, ipnd, t34, stat,
            g2en, g2pnd,
        ]
    );
    registers!(rng, [word0, word1]);
    registers!(
        clock,
        [pwr_con, sys_div, clk_con0, clk_con1, clk_con2, clk_con3]
    );
    registers!(
        iomap,
        [con0, con1, con2, con3, con4, con5, con6, con7, con8]
    );
    registers!(
        [timer0, timer1, timer2, timer3, timer4, timer5],
        [con, cnt, prd, pwm]
    );
    registers!(
        [pa, pb, pc, pd, pe, pf, pg, ph],
        [out, in_, dir, die, pu, pd, hd0, hd, dieh]
    );
    registers!([spi0, spi1, spi2, spi3], [con, baud, buf, adr, cnt]);
    registers!(
        [uart0, uart1, uart2],
        [
            con0, con1, baud, buf, otcnt, txadr, txcnt, rxsadr, rxeadr, rxcnt, hrxcnt,
        ]
    );
    registers!(alnk0, [con0, con1, con2, con3, len]);
    registers!(dma, [msg, msg_ch, rdh, wrl, wrh]);
    registers!(dcp, [con, adr]);
    registers!(fft, [con, cadr]);
    registers!(
        aes,
        [
            con, datin, key, encres0, encres1, encres2, encres3, decres0, decres1, decres2, decres3
        ]
    );

    for (index, reg) in p.alnk0.adr_iter().enumerate() {
        check(&mut expected, &format!("ALNK0.ADR{index}"), reg.as_ptr());
    }
    for (index, reg) in p.dma.pri_iter().enumerate() {
        check(&mut expected, &format!("DMA.PRI{index}"), reg.as_ptr());
    }
    assert!(
        expected.is_empty(),
        "unchecked SVD registers: {expected:#?}"
    );
}
