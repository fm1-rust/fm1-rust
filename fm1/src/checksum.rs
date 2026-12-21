//! Keep lookup tables out of the firmware. Each format selects its own CRC.
use crc::{Crc, NoTable};

// WL82 trim records and Felucca update headers use the same XMODEM variant.
#[cfg(any(
    feature = "bluetooth",
    all(feature = "firmware-update", any(fm1, test))
))]
pub(crate) const XMODEM: Crc<u16, NoTable> = Crc::<u16, NoTable>::new(&crc::CRC_16_XMODEM);

#[cfg(feature = "usb-midi-copy")]
pub(crate) const USB: Crc<u16, NoTable> = Crc::<u16, NoTable>::new(&crc::CRC_16_USB);

#[cfg(feature = "flash-storage")]
pub(crate) const RECORD: Crc<u32, NoTable> = Crc::<u32, NoTable>::new(&crc::CRC_32_ISO_HDLC);
