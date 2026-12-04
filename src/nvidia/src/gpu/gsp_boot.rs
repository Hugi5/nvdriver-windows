//! GSP-RM firmware selection and ABI profile (aligned with `nvdriver` R620/R580 support).

use crate::gpu::chip_arch::ArchFamily;

/// GSP-RM wire ABI branch (R620 default for RTX 5090 / 621.47; R580 compat for 582.xx).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GspAbiVersion {
    R580,
    R620,
}

pub const DEFAULT_GSP_ABI: GspAbiVersion = GspAbiVersion::R620;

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
