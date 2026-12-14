//! Bluetooth Low Energy MIDI stack for the M-VAVE FM-1.
//!
//! C2Rust 0.22.1 translated the BLE stack from [`fm1-base`] and radio
//! support from [`felucca-bsp`]. Both projects imported Henri David's
//! Bluetooth code from [Optimist]. The translation stays private until
//! the BSP supplies its platform hooks and a public API.
//!
//! [`fm1-base`]: https://github.com/charlesvestal/fm1-base/tree/a62027dd80f663e1bec8e22662c8343872d76cb8/bt/ble
//! [`felucca-bsp`]: https://github.com/hugelton/felucca-bsp/tree/135fe4ba3ae1c7988a0c95e41eda4cf22d556844/chip
//! [Optimist]: https://github.com/w0ts/optimist/commit/3274ce561fcf95c77fecdb1cbb6b838d1fbe7ee3

#![no_std]

#[cfg(test)]
extern crate alloc;
#[cfg(test)]
extern crate std;

pub(crate) mod platform;
pub(crate) mod stack;
