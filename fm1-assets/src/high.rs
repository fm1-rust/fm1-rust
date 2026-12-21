//! Byte assets installed separately from the application.

use crc::{CRC_32_ISO_HDLC, Crc, NoTable};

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
        // A byte table keeps const evaluation practical for a full 60 KiB bank.
        const CRC: Crc<u32> = Crc::<u32>::new(&CRC_32_ISO_HDLC);
        Self {
            bytes,
            expected: CRC.checksum(bytes),
        }
    }

    /// Check the installed bytes and return the XIP slice on a match.
    ///
    /// Older installers can skip the resource. Call this once during setup
    /// and keep the result. Each call reads every byte of the asset.
    #[must_use]
    pub fn get(self) -> Option<&'static [u8]> {
        // Verify once at startup without linking the 1 KiB build-time table.
        const CRC: Crc<u32, NoTable> = Crc::<u32, NoTable>::new(&CRC_32_ISO_HDLC);
        let mut digest = CRC.digest();
        for byte in self.bytes {
            // SAFETY: Each pointer is a valid, aligned byte of immutable
            // storage. Force a load from the installed resource even when
            // the optimizer knows the array's build-time initializer.
            let installed = unsafe { core::ptr::read_volatile(byte) };
            digest.update(&[installed]);
        }
        (digest.finalize() == self.expected).then_some(self.bytes)
    }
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
    fn full_bank_matches_its_compile_time_checksum() {
        const BANK: super::HighAsset = high_flash_asset!(&[0xa5; 60 * 1024]);
        assert_eq!(BANK.get(), Some(BANK.bytes));
    }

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
