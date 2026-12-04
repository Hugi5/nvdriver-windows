//! GSP-RM WPR2 metadata (`GspFwWprMeta`), heap sizing (`_nv041332rm`), and DriverStore
//! firmware selection for Turing–Blackwell (`GB202` RTX 5090)–Rubin.
//!
//! Ported directly from `nvdriver/src/nvidia/src/gpu/gsp_boot.rs` (`#![no_std]`, `#![forbid(unsafe_code)]`).

use crate::gpu::chip_arch::ArchFamily;
pub use crate::gpu::gsp_rpc::{GspAbiVersion, DEFAULT_GSP_ABI};

pub const GSP_FW_WPR_META_MAGIC: u64 = 0xdc3a_ae21_371a_60b3;
pub const GSP_FW_WPR_META_REVISION: u64 = 1;
pub const GSP_FW_WPR_META_VERIFIED: u64 = 0xa0a0_a0a0_a0a0_a0a0;

pub const GSP_FW_WPR_META_FLAG_BOOST_CLOCKS: u8 = 1 << 0;
pub const GSP_FW_WPR_META_FLAG_SRIOV_ENABLED: u8 = 1 << 2;
pub const GSP_FW_WPR_META_FLAG_MULTI_GPU_NVLE: u8 = 1 << 3;

pub const DEFAULT_VGA_WORKSPACE_SIZE: u64 = 0x10_0000;
pub const GH100_VGA_WORKSPACE_SIZE: u64 = 0x2_0000;
pub const WPR2_META_GUARD_SIZE: u64 = 0x10_0000;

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

/// 256-byte `GspFwWprMeta` handoff structure shared between CPU-RM, Booter/FSP, and GSP-RM.
/// Field offsets match `_nv041392rm` (TU102–AD10x) and `_nv041391rm` (GH100/GB10x/GB20x) + R620 `pagingConfig`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GspFwWprMeta {
    pub magic: u64,                         // +0x00
    pub revision: u64,                      // +0x08
    pub sysmem_addr_of_radix3_elf: u64,     // +0x10
    pub size_of_radix3_elf: u64,            // +0x18
    pub sysmem_addr_of_bootloader: u64,     // +0x20
    pub size_of_bootloader: u64,            // +0x28
    pub bootloader_code_offset: u64,        // +0x30
    pub bootloader_data_offset: u64,        // +0x38
    pub bootloader_manifest_offset: u64,    // +0x40
    pub sysmem_addr_of_signature: u64,      // +0x48
    pub size_of_signature: u64,             // +0x50
    pub gsp_fw_rsvd_start: u64,             // +0x58
    pub non_wpr_heap_offset: u64,           // +0x60
    pub non_wpr_heap_size: u64,             // +0x68
    pub gsp_fw_wpr_start: u64,              // +0x70
    pub gsp_fw_heap_offset: u64,            // +0x78
    pub gsp_fw_heap_size: u64,              // +0x80
    pub gsp_fw_offset: u64,                 // +0x88
    pub boot_bin_offset: u64,               // +0x90
    pub frts_offset: u64,                   // +0x98
    pub frts_size: u64,                     // +0xa0
    pub gsp_fw_wpr_end: u64,                // +0xa8
    pub fb_size: u64,                       // +0xb0
    pub vga_workspace_offset: u64,          // +0xb8
    pub vga_workspace_size: u64,            // +0xc0
    pub boot_count: u64,                    // +0xc8
    pub partition_rpc_padding: [u32; 4],    // +0xd0
    pub sysmem_addr_of_crash_report: u64,   // +0xe0
    pub size_of_crash_report: u32,          // +0xe8
    pub ls_ucode_version: u32,              // +0xec
    pub gsp_fw_heap_vf_partition_count: u8, // +0xf0
    pub flags: u8,                          // +0xf1
    pub paging_config: u16,                 // +0xf2
    pub pmu_reserved_size: u32,             // +0xf4
    pub verified: u64,                      // +0xf8
}

const _: () = assert!(core::mem::size_of::<GspFwWprMeta>() == 256);

impl GspFwWprMeta {
    pub const fn zeroed() -> Self {
        Self {
            magic: 0,
            revision: 0,
            sysmem_addr_of_radix3_elf: 0,
            size_of_radix3_elf: 0,
            sysmem_addr_of_bootloader: 0,
            size_of_bootloader: 0,
            bootloader_code_offset: 0,
            bootloader_data_offset: 0,
            bootloader_manifest_offset: 0,
            sysmem_addr_of_signature: 0,
            size_of_signature: 0,
            gsp_fw_rsvd_start: 0,
            non_wpr_heap_offset: 0,
            non_wpr_heap_size: 0,
            gsp_fw_wpr_start: 0,
            gsp_fw_heap_offset: 0,
            gsp_fw_heap_size: 0,
            gsp_fw_offset: 0,
            boot_bin_offset: 0,
            frts_offset: 0,
            frts_size: 0,
            gsp_fw_wpr_end: 0,
            fb_size: 0,
            vga_workspace_offset: 0,
            vga_workspace_size: 0,
            boot_count: 0,
            partition_rpc_padding: [0; 4],
            sysmem_addr_of_crash_report: 0,
            size_of_crash_report: 0,
            ls_ucode_version: 0,
            gsp_fw_heap_vf_partition_count: 0,
            flags: 0,
            paging_config: 0,
            pmu_reserved_size: 0,
            verified: 0,
        }
    }

    pub const fn is_verified(&self) -> bool {
        self.magic == GSP_FW_WPR_META_MAGIC
            && self.revision == GSP_FW_WPR_META_REVISION
            && self.verified == GSP_FW_WPR_META_VERIFIED
    }

    pub fn write_le_bytes(&self, out: &mut [u8]) -> Option<usize> {
        if out.len() < 256 {
            return None;
        }
        let put64 = |buf: &mut [u8], off: usize, v: u64| {
            buf[off..off + 8].copy_from_slice(&v.to_le_bytes());
        };
        let put32 = |buf: &mut [u8], off: usize, v: u32| {
            buf[off..off + 4].copy_from_slice(&v.to_le_bytes());
        };
        put64(out, 0x00, self.magic);
        put64(out, 0x08, self.revision);
        put64(out, 0x10, self.sysmem_addr_of_radix3_elf);
        put64(out, 0x18, self.size_of_radix3_elf);
        put64(out, 0x20, self.sysmem_addr_of_bootloader);
        put64(out, 0x28, self.size_of_bootloader);
        put64(out, 0x30, self.bootloader_code_offset);
        put64(out, 0x38, self.bootloader_data_offset);
        put64(out, 0x40, self.bootloader_manifest_offset);
        put64(out, 0x48, self.sysmem_addr_of_signature);
        put64(out, 0x50, self.size_of_signature);
        put64(out, 0x58, self.gsp_fw_rsvd_start);
        put64(out, 0x60, self.non_wpr_heap_offset);
        put64(out, 0x68, self.non_wpr_heap_size);
        put64(out, 0x70, self.gsp_fw_wpr_start);
        put64(out, 0x78, self.gsp_fw_heap_offset);
        put64(out, 0x80, self.gsp_fw_heap_size);
        put64(out, 0x88, self.gsp_fw_offset);
        put64(out, 0x90, self.boot_bin_offset);
        put64(out, 0x98, self.frts_offset);
        put64(out, 0xa0, self.frts_size);
        put64(out, 0xa8, self.gsp_fw_wpr_end);
        put64(out, 0xb0, self.fb_size);
        put64(out, 0xb8, self.vga_workspace_offset);
        put64(out, 0xc0, self.vga_workspace_size);
        put64(out, 0xc8, self.boot_count);
        put32(out, 0xd0, self.partition_rpc_padding[0]);
        put32(out, 0xd4, self.partition_rpc_padding[1]);
        put32(out, 0xd8, self.partition_rpc_padding[2]);
        put32(out, 0xdc, self.partition_rpc_padding[3]);
        put64(out, 0xe0, self.sysmem_addr_of_crash_report);
        put32(out, 0xe8, self.size_of_crash_report);
        put32(out, 0xec, self.ls_ucode_version);
        out[0xf0] = self.gsp_fw_heap_vf_partition_count;
        out[0xf1] = self.flags;
        out[0xf2..0xf4].copy_from_slice(&self.paging_config.to_le_bytes());
        put32(out, 0xf4, self.pmu_reserved_size);
        put64(out, 0xf8, self.verified);
        Some(256)
    }
}

/// Inputs for Hopper/Blackwell (`GB202` RTX 5090) FSP-booted WPR2 metadata (`_nv041391rm`).
#[derive(Clone, Copy, Debug)]
pub struct Gh100WprInputs {
    pub pmu_reserved_size: u32,
    pub sysmem_addr_of_radix3_elf: u64,
    pub size_of_radix3_elf: u64,
    pub sysmem_addr_of_bootloader: u64,
    pub size_of_bootloader: u64,
    pub bootloader_code_offset: u64,
    pub bootloader_data_offset: u64,
    pub bootloader_manifest_offset: u64,
    pub sysmem_addr_of_signature: u64,
    pub size_of_signature: u64,
    pub non_wpr_heap_size: u64,
    pub gsp_fw_heap_size: u64,
    pub frts_size: u64,
    pub vf_partition_count: u8,
    pub sysmem_addr_of_crash_report: u64,
    pub size_of_crash_report: u32,
    pub sriov_enabled: bool,
}

/// Exact Hopper/Blackwell (`GB202`) WPR2 metadata initializer matching `_nv041391rm`.
pub fn init_wpr_meta_gh100(inp: &Gh100WprInputs) -> GspFwWprMeta {
    let mut m = GspFwWprMeta::zeroed();
    m.vga_workspace_size = GH100_VGA_WORKSPACE_SIZE;
    m.pmu_reserved_size = inp.pmu_reserved_size;
    m.size_of_bootloader = inp.size_of_bootloader;
    m.sysmem_addr_of_bootloader = inp.sysmem_addr_of_bootloader;
    m.size_of_radix3_elf = inp.size_of_radix3_elf;
    m.sysmem_addr_of_radix3_elf = inp.sysmem_addr_of_radix3_elf;
    m.bootloader_code_offset = inp.bootloader_code_offset;
    m.bootloader_data_offset = inp.bootloader_data_offset;
    m.bootloader_manifest_offset = inp.bootloader_manifest_offset;
    m.sysmem_addr_of_signature = inp.sysmem_addr_of_signature;
    m.size_of_signature = inp.size_of_signature;
    m.non_wpr_heap_size = inp.non_wpr_heap_size;
    m.gsp_fw_heap_size = inp.gsp_fw_heap_size;
    m.frts_size = inp.frts_size;
    m.gsp_fw_heap_vf_partition_count = inp.vf_partition_count;
    m.sysmem_addr_of_crash_report = inp.sysmem_addr_of_crash_report;
    m.size_of_crash_report = inp.size_of_crash_report;
    m.revision = GSP_FW_WPR_META_REVISION;
    m.magic = GSP_FW_WPR_META_MAGIC;
    if inp.sriov_enabled {
        m.flags |= GSP_FW_WPR_META_FLAG_SRIOV_ENABLED;
    }
    m
}

/// Exact GSP-RM WPR heap size calculation matching `_nv041332rm` (`kgspCalculateWprHeapSize`).
pub const fn calculate_wpr_heap_size(
    fb_size: u64,
    override_mb: u32,
    min_mb: u32,
    max_mb: u32,
    cap_mb: u32,
    extra_bytes: u32,
    vgpu_extra_bytes: u32,
) -> u64 {
    if override_mb != 0 {
        let upper = if max_mb < cap_mb { max_mb } else { cap_mb };
        let clamped = if override_mb < min_mb {
            min_mb
        } else if override_mb > upper {
            upper
        } else {
            override_mb
        };
        return (clamped as u64) << 20;
    }

    let fb_gib = fb_size.saturating_add(0x3fff_ffff) >> 30;
    let fb_scale = (fb_gib.saturating_mul(0x1_8000).saturating_add(0xf_ffff)) & !0xf_ffff;
    let raw = 0x600_0000_u64
        .saturating_add(fb_scale)
        .saturating_add(extra_bytes as u64)
        .saturating_add(vgpu_extra_bytes as u64);
    let min_bytes = (min_mb as u64) << 20;
    let cap_bytes = (cap_mb as u64) << 20;
    if raw < min_bytes {
        min_bytes
    } else if raw > cap_bytes {
        cap_bytes
    } else {
        raw
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selects_expected_driver_store_firmware_and_gb202_wpr_meta() {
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

        // RTX 5090 (GB202, 32 GiB VRAM) WPR heap sizing & 256B WPR meta serialization
        let heap = calculate_wpr_heap_size(32u64 << 30, 0, 96, 512, 512, 0, 0);
        assert_eq!(heap, 0x630_0000); // 99 MiB

        let meta = init_wpr_meta_gh100(&Gh100WprInputs {
            pmu_reserved_size: 0x40_0000,
            sysmem_addr_of_radix3_elf: 0x1_0000_0000,
            size_of_radix3_elf: 0x117_28d8,
            sysmem_addr_of_bootloader: 0x1_0200_0000,
            size_of_bootloader: 0x1_0000,
            bootloader_code_offset: 0x100,
            bootloader_data_offset: 0x8000,
            bootloader_manifest_offset: 0x0,
            sysmem_addr_of_signature: 0x1_0202_0000,
            size_of_signature: 0x1000,
            non_wpr_heap_size: 0x10_0000,
            gsp_fw_heap_size: heap,
            frts_size: 0x10_0000,
            vf_partition_count: 0,
            sysmem_addr_of_crash_report: 0,
            size_of_crash_report: 0,
            sriov_enabled: false,
        });
        assert_eq!(meta.magic, GSP_FW_WPR_META_MAGIC);
        assert_eq!(meta.vga_workspace_size, GH100_VGA_WORKSPACE_SIZE);
        let mut wire = [0u8; 256];
        assert_eq!(meta.write_le_bytes(&mut wire), Some(256));
        assert_eq!(
            u64::from_le_bytes(wire[0..8].try_into().unwrap()),
            GSP_FW_WPR_META_MAGIC
        );
    }
}
