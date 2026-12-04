//! OS-agnostic GPU adapter lifecycle and MMIO probing boundary.
//! Mirrors `nvdriver/src/nvidia/src/gpu.rs` for Windows WDDM miniport states.

pub mod chip_arch;
pub mod fsp;
pub mod gsp_boot;
pub mod gsp_image;
pub mod gsp_rpc;
pub mod gsp_transport;

use chip_arch::{ArchFamily, BootId, NV_PMC_BOOT_0, NV_PMC_BOOT_42};
use gsp_boot::{driver_store_gsp_filename, GspAbiVersion, DEFAULT_GSP_ABI};
use nv_win_abi::wddm::PciResourceBar;
use nv_win_abi::NvStatus;

/// Safe MMIO access trait implemented by `kernel-wddm` (over `MmMapIoSpaceEx`)
/// and by offline host unit tests.
pub trait MmioAccess {
    fn read32(&self, offset: u32) -> u32;
    fn write32(&mut self, offset: u32, value: u32);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdapterLifecycle {
    Added,
    Started,
    Stopped,
    Removed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProbedIdentity {
    pub boot0: u32,
    pub boot42: u32,
    pub boot_id: BootId,
    pub arch_family: ArchFamily,
    pub gsp_abi: GspAbiVersion,
    pub gsp_firmware: Option<&'static str>,
}

/// Core per-GPU adapter state owned by `kernel-wddm`'s WDDM miniport context.
#[derive(Clone, Copy, Debug)]
pub struct GpuAdapter {
    pub lifecycle: AdapterLifecycle,
    pub bar0: PciResourceBar,
    pub bar1: PciResourceBar,
    pub identity: Option<ProbedIdentity>,
}

impl GpuAdapter {
    pub const fn new_added() -> Self {
        Self {
            lifecycle: AdapterLifecycle::Added,
            bar0: PciResourceBar {
                bar_index: 0,
                flags: 0,
                physical_address: 0,
                size: 0,
            },
            bar1: PciResourceBar {
                bar_index: 1,
                flags: 0,
                physical_address: 0,
                size: 0,
            },
            identity: None,
        }
    }

    /// Probes `PMC_BOOT_0` and `PMC_BOOT_42` over BAR0 and transitions `Added|Stopped -> Started`.
    /// Rejects bus-drop `0xFFFF_FFFF` reads and unknown architecture tuples.
    pub fn start_with_mmio(
        &mut self,
        bar0: PciResourceBar,
        bar1: PciResourceBar,
        mmio: &impl MmioAccess,
    ) -> Result<ProbedIdentity, NvStatus> {
        if !matches!(
            self.lifecycle,
            AdapterLifecycle::Added | AdapterLifecycle::Stopped
        ) {
            return Err(NvStatus::STATE_IN_USE);
        }
        if bar0.size < 0x1000 {
            return Err(NvStatus::INVALID_ARGUMENT);
        }

        let boot0 = mmio.read32(NV_PMC_BOOT_0);
        let boot42 = mmio.read32(NV_PMC_BOOT_42);
        if boot0 == u32::MAX || boot42 == u32::MAX {
            return Err(NvStatus::INSUFFICIENT_RESOURCES);
        }

        let boot_id = BootId::decode(boot0, boot42);
        let arch_family = boot_id.arch_family().ok_or(NvStatus::NOT_SUPPORTED)?;
        let identity = ProbedIdentity {
            boot0,
            boot42,
            boot_id,
            arch_family,
            gsp_abi: DEFAULT_GSP_ABI,
            gsp_firmware: driver_store_gsp_filename(arch_family),
        };

        self.bar0 = bar0;
        self.bar1 = bar1;
        self.identity = Some(identity);
        self.lifecycle = AdapterLifecycle::Started;
        Ok(identity)
    }

    pub fn stop(&mut self) {
        if self.lifecycle == AdapterLifecycle::Started {
            self.lifecycle = AdapterLifecycle::Stopped;
        }
    }

    pub fn remove(&mut self) {
        self.lifecycle = AdapterLifecycle::Removed;
        self.identity = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct MockMmio {
        boot0: u32,
        boot42: u32,
    }

    impl MmioAccess for MockMmio {
        fn read32(&self, offset: u32) -> u32 {
            match offset {
                NV_PMC_BOOT_0 => self.boot0,
                NV_PMC_BOOT_42 => self.boot42,
                _ => 0,
            }
        }
        fn write32(&mut self, _offset: u32, _value: u32) {}
    }

    #[test]
    fn lifecycle_probes_gb202_and_rejects_bus_drop() {
        let bar0 = PciResourceBar {
            bar_index: 0,
            flags: 0,
            physical_address: 0xf600_0000,
            size: 0x0100_0000,
        };
        let bar1 = PciResourceBar {
            bar_index: 1,
            flags: 0,
            physical_address: 0x10_0000_0000,
            size: 0x08_0000_0000,
        };

        let mut adapter = GpuAdapter::new_added();
        let bad_mmio = MockMmio {
            boot0: u32::MAX,
            boot42: u32::MAX,
        };
        assert_eq!(
            adapter.start_with_mmio(bar0, bar1, &bad_mmio),
            Err(NvStatus::INSUFFICIENT_RESOURCES)
        );
        assert_eq!(adapter.lifecycle, AdapterLifecycle::Added);

        let gb202 = MockMmio {
            boot0: 0,
            boot42: (0x1b2 << 20) | (0xa << 16) | (0x1 << 12),
        };
        let id = adapter.start_with_mmio(bar0, bar1, &gb202).unwrap();
        assert_eq!(id.arch_family, ArchFamily::Blackwell2);
        assert_eq!(id.gsp_firmware, Some("gsp_ga10x.bin"));
        assert_eq!(adapter.lifecycle, AdapterLifecycle::Started);

        adapter.stop();
        assert_eq!(adapter.lifecycle, AdapterLifecycle::Stopped);
        adapter.remove();
        assert_eq!(adapter.lifecycle, AdapterLifecycle::Removed);
    }
}
