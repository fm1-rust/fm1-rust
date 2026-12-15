//! Byte assets installed separately from the application.

/// A high flash asset and the CRC-32 expected by this firmware.
///
/// Construct with [`high_flash_asset!`](crate::high_flash_asset). Only bytes
/// are supported because a missing or stale resource can contain arbitrary
/// bit patterns, including invalid values for Rust types such as references.
#[derive(Clone, Copy, Debug)]
pub struct HighAsset {
    bytes: &'static [u8],
    expected: u32,
}

impl HighAsset {
    /// Compute the expected checksum at compile time in the macro.
    #[doc(hidden)]
    #[must_use]
    pub const fn __new(bytes: &'static [u8]) -> Self {
        let mut crc = !0;
        let mut rest = bytes;
        while let Some((&byte, tail)) = rest.split_first() {
            crc = update(crc, byte);
            rest = tail;
        }
        Self {
            bytes,
            expected: !crc,
        }
    }

    /// Check the installed bytes and return the XIP slice on a match.
    ///
    /// Older installers can skip the resource. Call this once during setup
    /// and keep the result. Each call reads every byte of the asset.
    #[must_use]
    pub fn get(self) -> Option<&'static [u8]> {
        let mut crc = !0;
        for byte in self.bytes {
            // SAFETY: Each pointer is a valid, aligned byte of immutable
            // storage. Force a load from the installed resource even when
            // the optimizer knows the array's build-time initializer.
            crc = update(crc, unsafe { core::ptr::read_volatile(byte) });
        }
        (!crc == self.expected).then_some(self.bytes)
    }
}

// CRC-32/ISO-HDLC, reflected polynomial 0xEDB88320. Advancing four
// bits depends only on the low nibble and the unconsumed bits shifted
// right by four. Two such steps consume one byte with a 64-byte table.
const fn update(crc: u32, byte: u8) -> u32 {
    const TABLE: [u32; 16] = {
        let mut table = [0; 16];
        let mut i = 0u8;
        while i < 16 {
            let mut r = i as u32;
            let mut n = 4u8;
            while n != 0 {
                r = (r >> 1) ^ if r & 1 == 0 { 0 } else { 0xedb8_8320 };
                n = n.wrapping_sub(1);
            }
            table[i as usize] = r;
            i = i.wrapping_add(1);
        }
        table
    };
    let crc = crc ^ byte as u32;
    let crc = (crc >> 4) ^ TABLE[(crc & 15) as usize];
    (crc >> 4) ^ TABLE[(crc & 15) as usize]
}

macro_rules! define_high_flash_asset {
    ($(#[$placement:meta])*) => {
        /// Put a constant byte slice in the separate 60 KiB FM-1 high bank.
        /// On other targets the same bytes live in ordinary read-only memory.
        ///
        /// Include these bytes with `fm1 package --high-assets`. Installing the
        /// resource can overwrite stock sounds. See the crate's flash layout.
        ///
        /// ```
        /// const CLIP: fm1_assets::HighAsset = fm1_assets::high_flash_asset!(b"sample",);
        /// assert_eq!(CLIP.get(), Some(b"sample".as_slice()));
        /// ```
        #[macro_export]
        macro_rules! high_flash_asset {
            ($source:expr) => {{
                const SOURCE: &[u8] = $source;
                $(#[$placement])*
                static DATA: [u8; SOURCE.len()] = $crate::__copy_array(SOURCE);
                const ASSET: $crate::HighAsset = $crate::HighAsset::__new(&DATA);
                ASSET
            }};
            ($source:expr,) => { $crate::high_flash_asset!($source) };
        }
    };
}

#[cfg(fm1_assets_xip)]
// SAFETY: Only immutable bytes go into the dedicated read-only XIP bank.
define_high_flash_asset!(#[unsafe(link_section = ".fm1_high_assets")]);
#[cfg(not(fm1_assets_xip))]
define_high_flash_asset!();

#[cfg(test)]
mod tests {
    #[test]
    fn verifies_installed_bytes() {
        let asset = high_flash_asset!(b"123456789");
        assert_eq!(asset.expected, 0xcbf4_3926);
        assert_eq!(asset.get(), Some(b"123456789".as_slice()));
        let stale = super::HighAsset {
            bytes: b"123456788",
            ..asset
        };
        let fallback: &[u8] = b"default";
        let clips = [asset, stale].map(|clip| clip.get().unwrap_or(fallback));
        assert_eq!(clips, [b"123456789".as_slice(), fallback]);
    }
}
