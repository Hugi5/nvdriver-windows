//! PCIe BAR0/BAR1 resource translation and volatile MMIO implementation of `nv_win_core::gpu::MmioAccess`.

use crate::nt::{
    CmResourceList, MmMapIoSpaceEx, MmUnmapIoSpace, Pvoid, CM_RESOURCE_TYPE_MEMORY,
    CM_RESOURCE_TYPE_MEMORY_LARGE, PAGE_NOCACHE, PAGE_READWRITE,
};
use nv_win_abi::wddm::PciResourceBar;
use nv_win_core::gpu::MmioAccess;

/// Uncached BAR0 MMIO mapping owned by `WddmAdapterContext`.
pub struct MappedBar0 {
    base: *mut u8,
    size: usize,
}

impl MappedBar0 {
    pub const fn unmapped() -> Self {
        Self {
            base: core::ptr::null_mut(),
            size: 0,
        }
    }

    /// Maps a PCI memory BAR uncached via `MmMapIoSpaceEx`.
    /// Live RTX 5090 (`GB202`, `621.01` `[O]`) exposes a 64 MiB (`0x0400_0000`) BAR0 register space.
    pub unsafe fn map(bar: PciResourceBar) -> Option<Self> {
        let map_len = (bar.size as usize).min(0x0400_0000);
        if map_len < 0x1000 || bar.physical_address == 0 {
            return None;
        }
        let va: Pvoid =
            unsafe { MmMapIoSpaceEx(bar.physical_address, map_len, PAGE_READWRITE | PAGE_NOCACHE) };
        if va.is_null() {
            return None;
        }
        Some(Self {
            base: va.cast::<u8>(),
            size: map_len,
        })
    }

    pub unsafe fn unmap(&mut self) {
        if !self.base.is_null() && self.size != 0 {
            unsafe { MmUnmapIoSpace(self.base.cast(), self.size) };
            self.base = core::ptr::null_mut();
            self.size = 0;
        }
    }
}

impl MmioAccess for MappedBar0 {
    fn read32(&self, offset: u32) -> u32 {
        let off = offset as usize;
        if self.base.is_null() || off.checked_add(4).is_none_or(|end| end > self.size) {
            return u32::MAX;
        }
        unsafe { core::ptr::read_volatile(self.base.add(off).cast::<u32>()) }
    }

    fn write32(&mut self, offset: u32, value: u32) {
        let off = offset as usize;
        if self.base.is_null() || off.checked_add(4).is_none_or(|end| end > self.size) {
            return;
        }
        unsafe { core::ptr::write_volatile(self.base.add(off).cast::<u32>(), value) }
    }
}

/// Extracts the first three PCI memory BARs (BAR0 MMIO registers, BAR1 framebuffer aperture,
/// BAR2/BAR3 instance memory aperture) from a Windows PnP `CM_RESOURCE_LIST`.
pub unsafe fn extract_all_bars_from_cm_resource_list(
    list: *const CmResourceList,
) -> (PciResourceBar, PciResourceBar, PciResourceBar) {
    let mut bar0 = PciResourceBar::default();
    let mut bar1 = PciResourceBar::default();
    let mut bar2 = PciResourceBar::default();
    if list.is_null() {
        return (bar0, bar1, bar2);
    }

    let full_count = unsafe { (*list).count };
    if full_count == 0 {
        return (bar0, bar1, bar2);
    }

    let partial_list = unsafe { &(*list).list[0].partial_resource_list };
    let count = partial_list.count.min(32) as usize;
    let base_ptr = partial_list.partial_descriptors.as_ptr();

    let mut found = 0u32;
    for i in 0..count {
        let desc = unsafe { core::ptr::read_unaligned(base_ptr.add(i)) };
        let is_mem =
            desc.r#type == CM_RESOURCE_TYPE_MEMORY || desc.r#type == CM_RESOURCE_TYPE_MEMORY_LARGE;
        if !is_mem {
            continue;
        }
        let size = if desc.r#type == CM_RESOURCE_TYPE_MEMORY_LARGE {
            // WDK CM_RESOURCE_MEMORY_LARGE_{40,48,64} scaling bits (flags bits 9..11).
            if (desc.flags & 0x0200) != 0 {
                u64::from(desc.length) << 8
            } else if (desc.flags & 0x0400) != 0 {
                u64::from(desc.length) << 16
            } else if (desc.flags & 0x0800) != 0 {
                u64::from(desc.length) << 32
            } else {
                u64::from(desc.length)
            }
        } else {
            u64::from(desc.length)
        };

        let bar = PciResourceBar {
            bar_index: found,
            flags: u32::from(desc.flags),
            physical_address: desc.start,
            size,
        };
        if found == 0 {
            bar0 = bar;
        } else if found == 1 {
            bar1 = bar;
        } else if found == 2 {
            bar2 = bar;
            break;
        }
        found += 1;
    }

    (bar0, bar1, bar2)
}

/// Extracts the first two PCI memory BARs (BAR0 MMIO registers, BAR1 framebuffer aperture)
/// from a Windows PnP `CM_RESOURCE_LIST`.
pub unsafe fn extract_bars_from_cm_resource_list(
    list: *const CmResourceList,
) -> (PciResourceBar, PciResourceBar) {
    let (bar0, bar1, _bar2) = unsafe { extract_all_bars_from_cm_resource_list(list) };
    (bar0, bar1)
}
