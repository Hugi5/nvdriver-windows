//! Static PCI admission and firmware-selection table.
//! Mirrors `nvdriver/src/nvidia/src/hardware.rs` with RTX 5090 (`0x2b85`) as the primary
//! Windows bootstrap test GPU alongside representative Maxwell–Rubin devices.

pub const NVIDIA_PCI_VENDOR_ID: u16 = 0x10de;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    /// Pre-GSP native Rust bring-up (Maxwell, Pascal, Volta).
    PreGsp,
    /// Dual-capable Turing/Ampere/Ada GPUs (GSP-RM preferred).
    BothGsp,
    /// GSP-RM mandatory (Hopper, Blackwell, Rubin).
    GspOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Product {
    pub device: u16,
    pub subvendor: Option<u16>,
    pub subdevice: Option<u16>,
    pub name: &'static str,
    pub route: Route,
}

/// Bootstrap PCI product table (no artificial mining/brand/P2P lockouts).
pub const PRODUCTS: &[Product] = &[
    // Blackwell 2 (GB202) — primary Windows test target
    Product {
        device: 0x2b85,
        subvendor: None,
        subdevice: None,
        name: "NVIDIA GeForce RTX 5090",
        route: Route::GspOnly,
    },
    // Ada Lovelace (AD102)
    Product {
        device: 0x2684,
        subvendor: None,
        subdevice: None,
        name: "NVIDIA GeForce RTX 4090",
        route: Route::BothGsp,
    },
    // Ampere (GA102)
    Product {
        device: 0x2204,
        subvendor: None,
        subdevice: None,
        name: "NVIDIA GeForce RTX 3090",
        route: Route::BothGsp,
    },
    // Volta (GV100) — nvdriver reference silicon
    Product {
        device: 0x1db5,
        subvendor: None,
        subdevice: None,
        name: "NVIDIA Tesla V100-SXM2-32GB",
        route: Route::PreGsp,
    },
    Product {
        device: 0x1db4,
        subvendor: None,
        subdevice: None,
        name: "NVIDIA Tesla V100-PCIE-16GB",
        route: Route::PreGsp,
    },
];

/// Looks up a PCI `(vendor, device)` pair in the static admission table.
pub fn admit_pci_device(vendor: u16, device: u16) -> Option<&'static Product> {
    if vendor != NVIDIA_PCI_VENDOR_ID {
        return None;
    }
    PRODUCTS.iter().find(|p| p.device == device)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn admits_rtx_5090_and_rejects_non_nvidia() {
        let rtx5090 = admit_pci_device(0x10de, 0x2b85).expect("RTX 5090 must be admitted");
        assert_eq!(rtx5090.name, "NVIDIA GeForce RTX 5090");
        assert_eq!(rtx5090.route, Route::GspOnly);

        assert!(admit_pci_device(0x1af4, 0x1050).is_none()); // VirtIO GPU
        assert!(admit_pci_device(0x1002, 0x13c0).is_none()); // AMD iGPU
    }
}
