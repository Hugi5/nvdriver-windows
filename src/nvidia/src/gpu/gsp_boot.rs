//! GSP-RM firmware selection and ABI profile (aligned with `nvdriver` R620/R580 support).

use crate::gpu::chip_arch::ArchFamily;
pub use crate::gpu::gsp_rpc::{GspAbiVersion, DEFAULT_GSP_ABI};

/// Returns the Windows DriverStore GSP firmware filename (`%13%\gsp_*.bin`) required for
/// `family`, or `None` for pre-GSP architectures (Maxwell, Pascal, Volta).
pub const fn driver_store_gsp_filename(family: ArchFamily) -> Option<&'static str> {
    match family {
        ArchFamily::Maxwell1 | ArchFamily::Maxwell2 | ArchFamily::Pascal | ArchFamily::Volta => {
            None
        }
        ArchFamily::Turing => Some("gsp_tu10x.bin"),
        ArchFamily::Ampere
        | ArchFamily::Ada
        | ArchFamily::Hopper
        | ArchFamily::Blackwell1
        | ArchFamily::Blackwell2
        | ArchFamily::Rubin => Some("gsp_ga10x.bin"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selects_expected_driver_store_firmware() {
        assert_eq!(driver_store_gsp_filename(ArchFamily::Volta), None);
        assert_eq!(
            driver_store_gsp_filename(ArchFamily::Turing),
            Some("gsp_tu10x.bin")
        );
        assert_eq!(
            driver_store_gsp_filename(ArchFamily::Blackwell2),
            Some("gsp_ga10x.bin")
        );
        assert_eq!(
            driver_store_gsp_filename(ArchFamily::Rubin),
            Some("gsp_ga10x.bin")
        );
    }
}
