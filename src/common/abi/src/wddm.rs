//! Clean-room Windows WDDM DDI constants and REA-verified NVIDIA Windows escape envelopes.
//!
//! Provenance `[A]`:
//! - `DXGKDDI_INTERFACE_VERSION_*` whitelist and `IOCTL_DXGK_INITIALIZE_{V1,V2}` verified
//!   from `621.47` `nvlddmkm.sys` `displib!DxgkInitialize` (`0x1400e2b1c`) & `DriverEntry` (`0x1461f00b0`).
//! - `NvlEscapeHeader` (`0x30` bytes) and `NvAdminIoctlHeader` (`0x0c` bytes, `0x08DE0008`)
//!   verified from `621.47` `nvlddmkm.sys` (`0x140e4d0f0`) and `nvcuda64.dll` (`0x180283f40`, `0x18028511b`, `0x18041260c`).

use crate::{check, Wire, WireError};

/// REA-verified `DXGKDDI_INTERFACE_VERSION_*` constants accepted by `displib!DxgkInitialize`.
pub const DXGKDDI_INTERFACE_VERSION_WDDM2_0: u32 = 0x5023;
pub const DXGKDDI_INTERFACE_VERSION_WDDM2_7: u32 = 0xB004;
pub const DXGKDDI_INTERFACE_VERSION_WDDM3_0: u32 = 0xE003;
pub const DXGKDDI_INTERFACE_VERSION_WDDM3_1: u32 = 0xF003;
pub const DXGKDDI_INTERFACE_VERSION_WDDM3_2: u32 = 0x10004;
pub const DXGKDDI_INTERFACE_VERSION_WDDM3_3: u32 = 0x11007;

/// Exact `sizeof(DRIVER_INITIALIZATION_DATA)` zeroed and passed by `621.47` `nvlddmkm.sys`.
pub const DRIVER_INITIALIZATION_DATA_SIZE_WDDM3_3: usize = 0x608;

/// Internal IOCTLs sent to `\Device\DxgKrnl` by `displib!DxgkInitialize` (`0x1400e285c`/`0x1400e2c5e`)
/// to retrieve the 8-byte `pfnDxgkInitialize` kernel function pointer.
pub const IOCTL_DXGK_INITIALIZE_V1: u32 = 0x0023_003F;
pub const IOCTL_DXGK_INITIALIZE_V2: u32 = 0x0023_0047;

/// Checks `version` against the exact whitelist verified in `displib!DxgkInitialize` (`0x1400e2b6c..0x1400e2c14`).
pub const fn is_supported_dxgk_interface_version(version: u32) -> bool {
    matches!(
        version,
        0x1052
            | 0x1053
            | 0x2005
            | 0x300E
            | 0x4002
            | 0x4003
            | 0x5023
            | 0x6003
            | 0x6010
            | 0x6011
            | 0x700A
            | 0x8001
            | 0x9006
            | 0xA00B
            | 0xB004
            | 0xC004
            | 0xD001
            | 0xE003
            | 0xF003
            | 0x10004
    ) || version >= 0x11007
}

/// Documented `DXGK_QUERYADAPTERINFOTYPE` values observed on the WDDM boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum QueryAdapterInfoType {
    UmDriverPrivate = 0,
    DriverCaps = 1,
    QuerySegment = 2,
    QuerySegment4 = 24,
    DdiVersion = 29,
    GpuMmuCaps = 31,
}

impl QueryAdapterInfoType {
    pub const fn from_raw(raw: u32) -> Option<Self> {
        match raw {
            0 => Some(Self::UmDriverPrivate),
            1 => Some(Self::DriverCaps),
            2 => Some(Self::QuerySegment),
            24 => Some(Self::QuerySegment4),
            29 => Some(Self::DdiVersion),
            31 => Some(Self::GpuMmuCaps),
            _ => None,
        }
    }
}

/// Translated PCI memory/register BAR descriptor handed from WDDM `DxgkDdiStartDevice`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
#[repr(C)]
pub struct PciResourceBar {
    pub bar_index: u32,
    pub flags: u32,
    pub physical_address: u64,
    pub size: u64,
}

impl Wire for PciResourceBar {
    const SIZE: usize = 24;

    fn decode(bytes: &[u8]) -> Result<Self, WireError> {
        check(bytes, Self::SIZE)?;
        Ok(Self {
            bar_index: u32::from_le_bytes(bytes[0..4].try_into().unwrap()),
            flags: u32::from_le_bytes(bytes[4..8].try_into().unwrap()),
            physical_address: u64::from_le_bytes(bytes[8..16].try_into().unwrap()),
            size: u64::from_le_bytes(bytes[16..24].try_into().unwrap()),
        })
    }

    fn encode(&self, bytes: &mut [u8]) -> Result<(), WireError> {
        check(bytes, Self::SIZE)?;
        bytes.fill(0);
        bytes[0..4].copy_from_slice(&self.bar_index.to_le_bytes());
        bytes[4..8].copy_from_slice(&self.flags.to_le_bytes());
        bytes[8..16].copy_from_slice(&self.physical_address.to_le_bytes());
        bytes[16..24].copy_from_slice(&self.size.to_le_bytes());
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// REA-verified NVIDIA Windows Escape & NvAdminDevice Wire Envelopes (621.47)
// ---------------------------------------------------------------------------

/// Primary signature at `+0x00` of NVIDIA Windows private escape packets (`"NVDA"`).
pub const NVL_ESC_SIGNATURE: u32 = 0x4E56_4441;
/// Header version at `+0x04` observed across all 128 escape builders in `621.47` `nvcuda64.dll`.
pub const NVL_ESC_VERSION_1_2: u32 = 0x0001_0002;
/// Client signature at `+0x0c` (`"NV**"`) checked by `nvlddmkm.sys` `0x140e4d178`.
pub const NVL_ESC_CLIENT_SIGNATURE: u32 = 0x4E56_2A2A;
/// Minimum `D3DKMTEscape` private data size (`0x30` = 48 bytes) checked by `nvlddmkm.sys` `0x140e4d16c`.
pub const NVL_ESC_HEADER_BYTES: usize = 0x30;
/// Completion status written into `NvlEscapeHeader.reserved1[2]` (`+0x2c`) on success
/// (verified checked as `>= 1` in `621.47` `nvcuda64.dll` `0x1802857af`, `0x1802862ce`).
pub const NVL_ESC_STATUS_SUCCESS: u32 = 1;

/// `DeviceIoControl` code sent by `nvcuda64.dll` (`0x18028517b`) to `\\.\NvAdminDevice`.
pub const IOCTL_NV_ADMIN_ESCAPE: u32 = 0x08DE_0008;

/// REA-verified `KMTQAITYPE_UMDRIVERPRIVATE` (`Type = 0`) layout constants (`621.47` `nvcuda64.dll` `0x180494d81`).
pub const UMDRIVERPRIVATE_SIZE_621: usize = 0xCDF8;
pub const UMDRIVERPRIVATE_COMPACT_SIZE: usize = 0x040D;
pub const UMDRIVERPRIVATE_VERSION_1_4: u32 = 0x0001_0004;
pub const UMDRIVERPRIVATE_OFF_ADAPTER_ID: usize = 0x001C;
pub const UMDRIVERPRIVATE_OFF_GPU_COUNT: usize = 0x3DF8;
pub const UMDRIVERPRIVATE_OFF_GPU_IDS: usize = 0x3E04;

/// REA-verified `escape_id` constants observed in `621.47` `nvcuda64.dll`.
pub mod esc_id {
    /// KMD adapter info escape (`0xc0` bytes, `0x18041263c`).
    pub const KMD_ADAPTER_INFO: u32 = 0x0100_0001;
    /// `NVOS21_PARAMETERS` `NvRmAlloc` (`0x50` bytes = `0x30` hdr + 32B payload, `0x1804136e1`).
    pub const RM_ALLOC_NVOS21: u32 = 0x0500_0003;
    /// `NvRmConfigGet` / 20B payload (`0x44` bytes, `0x1804132f9`).
    pub const RM_CONFIG_GET: u32 = 0x0500_000B;
    /// `NVOS00_PARAMETERS` `NvRmFree` (`0x40` bytes = `0x30` hdr + 16B payload, `0x1802853a9`).
    pub const RM_FREE: u32 = 0x0500_000C;
    /// `NvRmVidHeapControl` (`0xe8` bytes, `0x180413876`).
    pub const RM_VID_HEAP_CONTROL: u32 = 0x0500_0010;
    /// `NvRmI2cAccess` (`0x50` bytes = `0x30` hdr + 32B payload, `0x180413c2b`).
    pub const RM_I2C_ACCESS: u32 = 0x0500_0016;
    /// `NvRmMapMemory` (`0x68` bytes = `0x30` hdr + 56B payload, `0x180413dc8`).
    pub const RM_MAP_MEMORY: u32 = 0x0500_0018;
    /// `NvRmMapMemoryDma` (`0x60` bytes = `0x30` hdr + 48B payload, `0x180413f56`).
    pub const RM_MAP_MEMORY_DMA: u32 = 0x0500_001B;
    /// `NvRmUnmapMemoryDma` (`0x50` bytes = `0x30` hdr + 32B payload, `0x1804140ae`).
    pub const RM_UNMAP_MEMORY_DMA: u32 = 0x0500_001C;
    /// `NvRmAllocContextDma2` (`0x68` bytes = `0x30` hdr + 56B payload, `0x180414223`).
    pub const RM_ALLOC_CONTEXT_DMA2: u32 = 0x0500_001D;
    /// `NvRmBindContextDma` (`0x40` bytes = `0x30` hdr + 16B payload, `0x180414355`).
    pub const RM_BIND_CONTEXT_DMA: u32 = 0x0500_001E;
    /// `NvRmAllocMemory64` (`0x70` bytes = `0x30` hdr + 64B payload, `0x18041448d`).
    pub const RM_ALLOC_MEMORY64: u32 = 0x0500_0020;
    /// `NVOS64_PARAMETERS` `NvRmAllocWithRights` (`0x60` bytes = `0x30` hdr + 48B `RmAlloc`, `0x1804146d9`).
    pub const RM_ALLOC_WITH_RIGHTS: u32 = 0x0500_0021;
    /// `NVOS54_PARAMETERS` `NvRmControl` (`0x50` bytes = `0x30` hdr + 32B `RmControl`, `0x180413abe`).
    pub const RM_CONTROL: u32 = 0x0500_0024;
    /// `NVOS55_PARAMETERS` `NvRmDupObject` (`0x4c` bytes = `0x30` hdr + 28B `RmDupObject`, `0x180414979`).
    pub const RM_DUP_OBJECT: u32 = 0x0500_0026;
    /// Inline-parameter `NvRmAlloc` over `D3DKMTEscape` (`0x48 + params_size`, `0x18028576d`).
    pub const RM_ALLOC_INLINE: u32 = 0x0500_002A;
    /// Inline-parameter `NvRmControl` over `D3DKMTEscape` (`0x44 + params_size`, `0x18028623c`).
    pub const RM_CONTROL_INLINE: u32 = 0x0500_002B;
    /// `NVOS57_PARAMETERS` `NvRmShare` (`0x48` bytes = `0x30` hdr + 24B `RmShare`, `0x180414b80`).
    pub const RM_SHARE: u32 = 0x0500_002C;
}

/// 32-byte `NVOS21_PARAMETERS` (`RM_ALLOC_NVOS21 = 0x05000003`) payload at `+0x30`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct RmAlloc21 {
    pub h_root: u32,
    pub h_parent: u32,
    pub h_new: u32,
    pub class: u32,
    pub params: u64,
    pub status: u32,
    pub _pad: u32,
}

impl Wire for RmAlloc21 {
    const SIZE: usize = 32;

    fn decode(bytes: &[u8]) -> Result<Self, WireError> {
        check(bytes, Self::SIZE)?;
        Ok(Self {
            h_root: u32::from_le_bytes(bytes[0..4].try_into().unwrap()),
            h_parent: u32::from_le_bytes(bytes[4..8].try_into().unwrap()),
            h_new: u32::from_le_bytes(bytes[8..12].try_into().unwrap()),
            class: u32::from_le_bytes(bytes[12..16].try_into().unwrap()),
            params: u64::from_le_bytes(bytes[16..24].try_into().unwrap()),
            status: u32::from_le_bytes(bytes[24..28].try_into().unwrap()),
            _pad: u32::from_le_bytes(bytes[28..32].try_into().unwrap()),
        })
    }

    fn encode(&self, bytes: &mut [u8]) -> Result<(), WireError> {
        check(bytes, Self::SIZE)?;
        bytes.fill(0);
        bytes[0..4].copy_from_slice(&self.h_root.to_le_bytes());
        bytes[4..8].copy_from_slice(&self.h_parent.to_le_bytes());
        bytes[8..12].copy_from_slice(&self.h_new.to_le_bytes());
        bytes[12..16].copy_from_slice(&self.class.to_le_bytes());
        bytes[16..24].copy_from_slice(&self.params.to_le_bytes());
        bytes[24..28].copy_from_slice(&self.status.to_le_bytes());
        bytes[28..32].copy_from_slice(&self._pad.to_le_bytes());
        Ok(())
    }
}

/// 28-byte `NVOS55_PARAMETERS` (`RM_DUP_OBJECT = 0x05000026`) payload at `+0x30`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct RmDupObject {
    pub h_client: u32,
    pub h_parent: u32,
    pub h_object: u32,
    pub h_client_src: u32,
    pub h_object_src: u32,
    pub flags: u32,
    pub status: u32,
}

impl Wire for RmDupObject {
    const SIZE: usize = 28;

    fn decode(bytes: &[u8]) -> Result<Self, WireError> {
        check(bytes, Self::SIZE)?;
        Ok(Self {
            h_client: u32::from_le_bytes(bytes[0..4].try_into().unwrap()),
            h_parent: u32::from_le_bytes(bytes[4..8].try_into().unwrap()),
            h_object: u32::from_le_bytes(bytes[8..12].try_into().unwrap()),
            h_client_src: u32::from_le_bytes(bytes[12..16].try_into().unwrap()),
            h_object_src: u32::from_le_bytes(bytes[16..20].try_into().unwrap()),
            flags: u32::from_le_bytes(bytes[20..24].try_into().unwrap()),
            status: u32::from_le_bytes(bytes[24..28].try_into().unwrap()),
        })
    }

    fn encode(&self, bytes: &mut [u8]) -> Result<(), WireError> {
        check(bytes, Self::SIZE)?;
        bytes.fill(0);
        bytes[0..4].copy_from_slice(&self.h_client.to_le_bytes());
        bytes[4..8].copy_from_slice(&self.h_parent.to_le_bytes());
        bytes[8..12].copy_from_slice(&self.h_object.to_le_bytes());
        bytes[12..16].copy_from_slice(&self.h_client_src.to_le_bytes());
        bytes[16..20].copy_from_slice(&self.h_object_src.to_le_bytes());
        bytes[20..24].copy_from_slice(&self.flags.to_le_bytes());
        bytes[24..28].copy_from_slice(&self.status.to_le_bytes());
        Ok(())
    }
}

/// 24-byte `NVOS57_PARAMETERS` (`RM_SHARE = 0x0500002C`) payload at `+0x30`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct RmShare {
    pub h_client: u32,
    pub h_object: u32,
    pub share_policy: u64,
    pub status: u32,
    pub _pad: u32,
}

impl Wire for RmShare {
    const SIZE: usize = 24;

    fn decode(bytes: &[u8]) -> Result<Self, WireError> {
        check(bytes, Self::SIZE)?;
        Ok(Self {
            h_client: u32::from_le_bytes(bytes[0..4].try_into().unwrap()),
            h_object: u32::from_le_bytes(bytes[4..8].try_into().unwrap()),
            share_policy: u64::from_le_bytes(bytes[8..16].try_into().unwrap()),
            status: u32::from_le_bytes(bytes[16..20].try_into().unwrap()),
            _pad: u32::from_le_bytes(bytes[20..24].try_into().unwrap()),
        })
    }

    fn encode(&self, bytes: &mut [u8]) -> Result<(), WireError> {
        check(bytes, Self::SIZE)?;
        bytes.fill(0);
        bytes[0..4].copy_from_slice(&self.h_client.to_le_bytes());
        bytes[4..8].copy_from_slice(&self.h_object.to_le_bytes());
        bytes[8..16].copy_from_slice(&self.share_policy.to_le_bytes());
        bytes[16..20].copy_from_slice(&self.status.to_le_bytes());
        bytes[20..24].copy_from_slice(&self._pad.to_le_bytes());
        Ok(())
    }
}

/// 144-byte (`0x90`) payload for `KMD_ADAPTER_INFO` (`0x01000001`, total `0xc0` B).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct KmdAdapterInfo {
    pub flags: u32,
    pub adapter_id: u32,
    pub chip_id: u32,
    pub arch_id: u32,
    pub gpu_count: u32,
    pub gpu_id: u32,
    pub driver_version: [u8; 32],
    pub reserved: [u8; 88],
}

impl Wire for KmdAdapterInfo {
    const SIZE: usize = 0x90;

    fn decode(bytes: &[u8]) -> Result<Self, WireError> {
        check(bytes, Self::SIZE)?;
        let mut driver_version = [0u8; 32];
        driver_version.copy_from_slice(&bytes[0x18..0x38]);
        let mut reserved = [0u8; 88];
        reserved.copy_from_slice(&bytes[0x38..0x90]);
        Ok(Self {
            flags: u32::from_le_bytes(bytes[0x00..0x04].try_into().unwrap()),
            adapter_id: u32::from_le_bytes(bytes[0x04..0x08].try_into().unwrap()),
            chip_id: u32::from_le_bytes(bytes[0x08..0x0c].try_into().unwrap()),
            arch_id: u32::from_le_bytes(bytes[0x0c..0x10].try_into().unwrap()),
            gpu_count: u32::from_le_bytes(bytes[0x10..0x14].try_into().unwrap()),
            gpu_id: u32::from_le_bytes(bytes[0x14..0x18].try_into().unwrap()),
            driver_version,
            reserved,
        })
    }

    fn encode(&self, bytes: &mut [u8]) -> Result<(), WireError> {
        check(bytes, Self::SIZE)?;
        bytes.fill(0);
        bytes[0x00..0x04].copy_from_slice(&self.flags.to_le_bytes());
        bytes[0x04..0x08].copy_from_slice(&self.adapter_id.to_le_bytes());
        bytes[0x08..0x0c].copy_from_slice(&self.chip_id.to_le_bytes());
        bytes[0x0c..0x10].copy_from_slice(&self.arch_id.to_le_bytes());
        bytes[0x10..0x14].copy_from_slice(&self.gpu_count.to_le_bytes());
        bytes[0x14..0x18].copy_from_slice(&self.gpu_id.to_le_bytes());
        bytes[0x18..0x38].copy_from_slice(&self.driver_version);
        bytes[0x38..0x90].copy_from_slice(&self.reserved);
        Ok(())
    }
}

/// 20-byte `NVOS13_PARAMETERS` (`RM_CONFIG_GET = 0x0500000B`, total `0x44` B).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct RmConfigGet {
    pub h_client: u32,
    pub h_device: u32,
    pub index: u32,
    pub value: u32,
    pub status: u32,
}

impl Wire for RmConfigGet {
    const SIZE: usize = 20;

    fn decode(bytes: &[u8]) -> Result<Self, WireError> {
        check(bytes, Self::SIZE)?;
        Ok(Self {
            h_client: u32::from_le_bytes(bytes[0..4].try_into().unwrap()),
            h_device: u32::from_le_bytes(bytes[4..8].try_into().unwrap()),
            index: u32::from_le_bytes(bytes[8..12].try_into().unwrap()),
            value: u32::from_le_bytes(bytes[12..16].try_into().unwrap()),
            status: u32::from_le_bytes(bytes[16..20].try_into().unwrap()),
        })
    }

    fn encode(&self, bytes: &mut [u8]) -> Result<(), WireError> {
        check(bytes, Self::SIZE)?;
        bytes[0..4].copy_from_slice(&self.h_client.to_le_bytes());
        bytes[4..8].copy_from_slice(&self.h_device.to_le_bytes());
        bytes[8..12].copy_from_slice(&self.index.to_le_bytes());
        bytes[12..16].copy_from_slice(&self.value.to_le_bytes());
        bytes[16..20].copy_from_slice(&self.status.to_le_bytes());
        Ok(())
    }
}

/// 184-byte (`0xb8`) `NVOS32_PARAMETERS` (`RM_VID_HEAP_CONTROL = 0x05000010`, total `0xe8` B).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct RmVidHeapControl {
    pub h_root: u32,
    pub h_object_parent: u32,
    pub function: u32,
    pub h_vaspace: u32,
    pub ivc_heap_number: u16,
    pub _pad0: u16,
    pub status: u32,
    pub total: u64,
    pub free: u64,
    pub data: [u8; 144],
}

impl Wire for RmVidHeapControl {
    const SIZE: usize = 0xb8;

    fn decode(bytes: &[u8]) -> Result<Self, WireError> {
        check(bytes, Self::SIZE)?;
        let mut data = [0u8; 144];
        data.copy_from_slice(&bytes[0x28..0xb8]);
        Ok(Self {
            h_root: u32::from_le_bytes(bytes[0x00..0x04].try_into().unwrap()),
            h_object_parent: u32::from_le_bytes(bytes[0x04..0x08].try_into().unwrap()),
            function: u32::from_le_bytes(bytes[0x08..0x0c].try_into().unwrap()),
            h_vaspace: u32::from_le_bytes(bytes[0x0c..0x10].try_into().unwrap()),
            ivc_heap_number: u16::from_le_bytes(bytes[0x10..0x12].try_into().unwrap()),
            _pad0: u16::from_le_bytes(bytes[0x12..0x14].try_into().unwrap()),
            status: u32::from_le_bytes(bytes[0x14..0x18].try_into().unwrap()),
            total: u64::from_le_bytes(bytes[0x18..0x20].try_into().unwrap()),
            free: u64::from_le_bytes(bytes[0x20..0x28].try_into().unwrap()),
            data,
        })
    }

    fn encode(&self, bytes: &mut [u8]) -> Result<(), WireError> {
        check(bytes, Self::SIZE)?;
        bytes[0x00..0x04].copy_from_slice(&self.h_root.to_le_bytes());
        bytes[0x04..0x08].copy_from_slice(&self.h_object_parent.to_le_bytes());
        bytes[0x08..0x0c].copy_from_slice(&self.function.to_le_bytes());
        bytes[0x0c..0x10].copy_from_slice(&self.h_vaspace.to_le_bytes());
        bytes[0x10..0x12].copy_from_slice(&self.ivc_heap_number.to_le_bytes());
        bytes[0x12..0x14].copy_from_slice(&self._pad0.to_le_bytes());
        bytes[0x14..0x18].copy_from_slice(&self.status.to_le_bytes());
        bytes[0x18..0x20].copy_from_slice(&self.total.to_le_bytes());
        bytes[0x20..0x28].copy_from_slice(&self.free.to_le_bytes());
        bytes[0x28..0xb8].copy_from_slice(&self.data);
        Ok(())
    }
}

/// 32-byte `NVOS_I2C_ACCESS_PARAMS` (`RM_I2C_ACCESS = 0x05000016`, total `0x50` B).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct RmI2cAccess {
    pub h_client: u32,
    pub h_device: u32,
    pub param_size: u32,
    pub _pad0: u32,
    pub param_struct_ptr: u64,
    pub status: u32,
    pub _pad1: u32,
}

impl Wire for RmI2cAccess {
    const SIZE: usize = 32;

    fn decode(bytes: &[u8]) -> Result<Self, WireError> {
        check(bytes, Self::SIZE)?;
        Ok(Self {
            h_client: u32::from_le_bytes(bytes[0x00..0x04].try_into().unwrap()),
            h_device: u32::from_le_bytes(bytes[0x04..0x08].try_into().unwrap()),
            param_size: u32::from_le_bytes(bytes[0x08..0x0c].try_into().unwrap()),
            _pad0: u32::from_le_bytes(bytes[0x0c..0x10].try_into().unwrap()),
            param_struct_ptr: u64::from_le_bytes(bytes[0x10..0x18].try_into().unwrap()),
            status: u32::from_le_bytes(bytes[0x18..0x1c].try_into().unwrap()),
            _pad1: u32::from_le_bytes(bytes[0x1c..0x20].try_into().unwrap()),
        })
    }

    fn encode(&self, bytes: &mut [u8]) -> Result<(), WireError> {
        check(bytes, Self::SIZE)?;
        bytes[0x00..0x04].copy_from_slice(&self.h_client.to_le_bytes());
        bytes[0x04..0x08].copy_from_slice(&self.h_device.to_le_bytes());
        bytes[0x08..0x0c].copy_from_slice(&self.param_size.to_le_bytes());
        bytes[0x0c..0x10].copy_from_slice(&self._pad0.to_le_bytes());
        bytes[0x10..0x18].copy_from_slice(&self.param_struct_ptr.to_le_bytes());
        bytes[0x18..0x1c].copy_from_slice(&self.status.to_le_bytes());
        bytes[0x1c..0x20].copy_from_slice(&self._pad1.to_le_bytes());
        Ok(())
    }
}

/// 56-byte `NVOS33_PARAMETERS` (`RM_MAP_MEMORY = 0x05000018`, total `0x68` B).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct RmMapMemory {
    pub h_client: u32,
    pub h_device: u32,
    pub h_memory: u32,
    pub h_memory_ctx: u32,
    pub offset: u64,
    pub length: u64,
    pub linear_address: u64,
    pub flags: u32,
    pub reserved: u32,
    pub status: u32,
    pub _pad: u32,
}

impl Wire for RmMapMemory {
    const SIZE: usize = 56;

    fn decode(bytes: &[u8]) -> Result<Self, WireError> {
        check(bytes, Self::SIZE)?;
        Ok(Self {
            h_client: u32::from_le_bytes(bytes[0x00..0x04].try_into().unwrap()),
            h_device: u32::from_le_bytes(bytes[0x04..0x08].try_into().unwrap()),
            h_memory: u32::from_le_bytes(bytes[0x08..0x0c].try_into().unwrap()),
            h_memory_ctx: u32::from_le_bytes(bytes[0x0c..0x10].try_into().unwrap()),
            offset: u64::from_le_bytes(bytes[0x10..0x18].try_into().unwrap()),
            length: u64::from_le_bytes(bytes[0x18..0x20].try_into().unwrap()),
            linear_address: u64::from_le_bytes(bytes[0x20..0x28].try_into().unwrap()),
            flags: u32::from_le_bytes(bytes[0x28..0x2c].try_into().unwrap()),
            reserved: u32::from_le_bytes(bytes[0x2c..0x30].try_into().unwrap()),
            status: u32::from_le_bytes(bytes[0x30..0x34].try_into().unwrap()),
            _pad: u32::from_le_bytes(bytes[0x34..0x38].try_into().unwrap()),
        })
    }

    fn encode(&self, bytes: &mut [u8]) -> Result<(), WireError> {
        check(bytes, Self::SIZE)?;
        bytes[0x00..0x04].copy_from_slice(&self.h_client.to_le_bytes());
        bytes[0x04..0x08].copy_from_slice(&self.h_device.to_le_bytes());
        bytes[0x08..0x0c].copy_from_slice(&self.h_memory.to_le_bytes());
        bytes[0x0c..0x10].copy_from_slice(&self.h_memory_ctx.to_le_bytes());
        bytes[0x10..0x18].copy_from_slice(&self.offset.to_le_bytes());
        bytes[0x18..0x20].copy_from_slice(&self.length.to_le_bytes());
        bytes[0x20..0x28].copy_from_slice(&self.linear_address.to_le_bytes());
        bytes[0x28..0x2c].copy_from_slice(&self.flags.to_le_bytes());
        bytes[0x2c..0x30].copy_from_slice(&self.reserved.to_le_bytes());
        bytes[0x30..0x34].copy_from_slice(&self.status.to_le_bytes());
        bytes[0x34..0x38].copy_from_slice(&self._pad.to_le_bytes());
        Ok(())
    }
}

/// 48-byte `NVOS46_PARAMETERS` (`RM_MAP_MEMORY_DMA = 0x0500001B`, total `0x60` B).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct RmMapMemoryDma {
    pub h_client: u32,
    pub h_device: u32,
    pub h_dma: u32,
    pub h_memory: u32,
    pub offset: u64,
    pub length: u64,
    pub dma_offset: u64,
    pub status: u32,
    pub flags: u32,
}

impl Wire for RmMapMemoryDma {
    const SIZE: usize = 48;

    fn decode(bytes: &[u8]) -> Result<Self, WireError> {
        check(bytes, Self::SIZE)?;
        Ok(Self {
            h_client: u32::from_le_bytes(bytes[0x00..0x04].try_into().unwrap()),
            h_device: u32::from_le_bytes(bytes[0x04..0x08].try_into().unwrap()),
            h_dma: u32::from_le_bytes(bytes[0x08..0x0c].try_into().unwrap()),
            h_memory: u32::from_le_bytes(bytes[0x0c..0x10].try_into().unwrap()),
            offset: u64::from_le_bytes(bytes[0x10..0x18].try_into().unwrap()),
            length: u64::from_le_bytes(bytes[0x18..0x20].try_into().unwrap()),
            dma_offset: u64::from_le_bytes(bytes[0x20..0x28].try_into().unwrap()),
            status: u32::from_le_bytes(bytes[0x28..0x2c].try_into().unwrap()),
            flags: u32::from_le_bytes(bytes[0x2c..0x30].try_into().unwrap()),
        })
    }

    fn encode(&self, bytes: &mut [u8]) -> Result<(), WireError> {
        check(bytes, Self::SIZE)?;
        bytes[0x00..0x04].copy_from_slice(&self.h_client.to_le_bytes());
        bytes[0x04..0x08].copy_from_slice(&self.h_device.to_le_bytes());
        bytes[0x08..0x0c].copy_from_slice(&self.h_dma.to_le_bytes());
        bytes[0x0c..0x10].copy_from_slice(&self.h_memory.to_le_bytes());
        bytes[0x10..0x18].copy_from_slice(&self.offset.to_le_bytes());
        bytes[0x18..0x20].copy_from_slice(&self.length.to_le_bytes());
        bytes[0x20..0x28].copy_from_slice(&self.dma_offset.to_le_bytes());
        bytes[0x28..0x2c].copy_from_slice(&self.status.to_le_bytes());
        bytes[0x2c..0x30].copy_from_slice(&self.flags.to_le_bytes());
        Ok(())
    }
}

/// 32-byte `NVOS47_PARAMETERS` (`RM_UNMAP_MEMORY_DMA = 0x0500001C`, total `0x50` B).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct RmUnmapMemoryDma {
    pub h_client: u32,
    pub h_device: u32,
    pub h_dma: u32,
    pub h_memory: u32,
    pub dma_offset: u64,
    pub status: u32,
    pub flags: u32,
}

impl Wire for RmUnmapMemoryDma {
    const SIZE: usize = 32;

    fn decode(bytes: &[u8]) -> Result<Self, WireError> {
        check(bytes, Self::SIZE)?;
        Ok(Self {
            h_client: u32::from_le_bytes(bytes[0x00..0x04].try_into().unwrap()),
            h_device: u32::from_le_bytes(bytes[0x04..0x08].try_into().unwrap()),
            h_dma: u32::from_le_bytes(bytes[0x08..0x0c].try_into().unwrap()),
            h_memory: u32::from_le_bytes(bytes[0x0c..0x10].try_into().unwrap()),
            dma_offset: u64::from_le_bytes(bytes[0x10..0x18].try_into().unwrap()),
            status: u32::from_le_bytes(bytes[0x18..0x1c].try_into().unwrap()),
            flags: u32::from_le_bytes(bytes[0x1c..0x20].try_into().unwrap()),
        })
    }

    fn encode(&self, bytes: &mut [u8]) -> Result<(), WireError> {
        check(bytes, Self::SIZE)?;
        bytes[0x00..0x04].copy_from_slice(&self.h_client.to_le_bytes());
        bytes[0x04..0x08].copy_from_slice(&self.h_device.to_le_bytes());
        bytes[0x08..0x0c].copy_from_slice(&self.h_dma.to_le_bytes());
        bytes[0x0c..0x10].copy_from_slice(&self.h_memory.to_le_bytes());
        bytes[0x10..0x18].copy_from_slice(&self.dma_offset.to_le_bytes());
        bytes[0x18..0x1c].copy_from_slice(&self.status.to_le_bytes());
        bytes[0x1c..0x20].copy_from_slice(&self.flags.to_le_bytes());
        Ok(())
    }
}

/// 56-byte `NVOS39_PARAMETERS` (`RM_ALLOC_CONTEXT_DMA2 = 0x0500001D`, total `0x68` B).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct RmAllocContextDma2 {
    pub h_object_parent: u32,
    pub h_sub_device: u32,
    pub h_object_new: u32,
    pub h_class: u32,
    pub flags: u32,
    pub selector: u32,
    pub h_memory: u32,
    pub _pad0: u32,
    pub offset: u64,
    pub limit: u64,
    pub status: u32,
    pub _pad1: u32,
}

impl Wire for RmAllocContextDma2 {
    const SIZE: usize = 56;

    fn decode(bytes: &[u8]) -> Result<Self, WireError> {
        check(bytes, Self::SIZE)?;
        Ok(Self {
            h_object_parent: u32::from_le_bytes(bytes[0x00..0x04].try_into().unwrap()),
            h_sub_device: u32::from_le_bytes(bytes[0x04..0x08].try_into().unwrap()),
            h_object_new: u32::from_le_bytes(bytes[0x08..0x0c].try_into().unwrap()),
            h_class: u32::from_le_bytes(bytes[0x0c..0x10].try_into().unwrap()),
            flags: u32::from_le_bytes(bytes[0x10..0x14].try_into().unwrap()),
            selector: u32::from_le_bytes(bytes[0x14..0x18].try_into().unwrap()),
            h_memory: u32::from_le_bytes(bytes[0x18..0x1c].try_into().unwrap()),
            _pad0: u32::from_le_bytes(bytes[0x1c..0x20].try_into().unwrap()),
            offset: u64::from_le_bytes(bytes[0x20..0x28].try_into().unwrap()),
            limit: u64::from_le_bytes(bytes[0x28..0x30].try_into().unwrap()),
            status: u32::from_le_bytes(bytes[0x30..0x34].try_into().unwrap()),
            _pad1: u32::from_le_bytes(bytes[0x34..0x38].try_into().unwrap()),
        })
    }

    fn encode(&self, bytes: &mut [u8]) -> Result<(), WireError> {
        check(bytes, Self::SIZE)?;
        bytes[0x00..0x04].copy_from_slice(&self.h_object_parent.to_le_bytes());
        bytes[0x04..0x08].copy_from_slice(&self.h_sub_device.to_le_bytes());
        bytes[0x08..0x0c].copy_from_slice(&self.h_object_new.to_le_bytes());
        bytes[0x0c..0x10].copy_from_slice(&self.h_class.to_le_bytes());
        bytes[0x10..0x14].copy_from_slice(&self.flags.to_le_bytes());
        bytes[0x14..0x18].copy_from_slice(&self.selector.to_le_bytes());
        bytes[0x18..0x1c].copy_from_slice(&self.h_memory.to_le_bytes());
        bytes[0x1c..0x20].copy_from_slice(&self._pad0.to_le_bytes());
        bytes[0x20..0x28].copy_from_slice(&self.offset.to_le_bytes());
        bytes[0x28..0x30].copy_from_slice(&self.limit.to_le_bytes());
        bytes[0x30..0x34].copy_from_slice(&self.status.to_le_bytes());
        bytes[0x34..0x38].copy_from_slice(&self._pad1.to_le_bytes());
        Ok(())
    }
}

/// 16-byte `NVOS49_PARAMETERS` (`RM_BIND_CONTEXT_DMA = 0x0500001E`, total `0x40` B).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct RmBindContextDma {
    pub h_client: u32,
    pub h_channel: u32,
    pub h_ctx_dma: u32,
    pub status: u32,
}

impl Wire for RmBindContextDma {
    const SIZE: usize = 16;

    fn decode(bytes: &[u8]) -> Result<Self, WireError> {
        check(bytes, Self::SIZE)?;
        Ok(Self {
            h_client: u32::from_le_bytes(bytes[0x00..0x04].try_into().unwrap()),
            h_channel: u32::from_le_bytes(bytes[0x04..0x08].try_into().unwrap()),
            h_ctx_dma: u32::from_le_bytes(bytes[0x08..0x0c].try_into().unwrap()),
            status: u32::from_le_bytes(bytes[0x0c..0x10].try_into().unwrap()),
        })
    }

    fn encode(&self, bytes: &mut [u8]) -> Result<(), WireError> {
        check(bytes, Self::SIZE)?;
        bytes[0x00..0x04].copy_from_slice(&self.h_client.to_le_bytes());
        bytes[0x04..0x08].copy_from_slice(&self.h_channel.to_le_bytes());
        bytes[0x08..0x0c].copy_from_slice(&self.h_ctx_dma.to_le_bytes());
        bytes[0x0c..0x10].copy_from_slice(&self.status.to_le_bytes());
        Ok(())
    }
}

/// 64-byte `NVOS02_PARAMETERS` (`RM_ALLOC_MEMORY64 = 0x05000020`, total `0x70` B).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct RmAllocMemory64 {
    pub h_root: u32,
    pub h_object_parent: u32,
    pub h_object_new: u32,
    pub h_class: u32,
    pub flags: u32,
    pub _pad0: u32,
    pub p_memory: u64,
    pub limit: u64,
    pub reserved0: u64,
    pub reserved1: u64,
    pub status: u32,
    pub _pad1: u32,
}

impl Wire for RmAllocMemory64 {
    const SIZE: usize = 64;

    fn decode(bytes: &[u8]) -> Result<Self, WireError> {
        check(bytes, Self::SIZE)?;
        Ok(Self {
            h_root: u32::from_le_bytes(bytes[0x00..0x04].try_into().unwrap()),
            h_object_parent: u32::from_le_bytes(bytes[0x04..0x08].try_into().unwrap()),
            h_object_new: u32::from_le_bytes(bytes[0x08..0x0c].try_into().unwrap()),
            h_class: u32::from_le_bytes(bytes[0x0c..0x10].try_into().unwrap()),
            flags: u32::from_le_bytes(bytes[0x10..0x14].try_into().unwrap()),
            _pad0: u32::from_le_bytes(bytes[0x14..0x18].try_into().unwrap()),
            p_memory: u64::from_le_bytes(bytes[0x18..0x20].try_into().unwrap()),
            limit: u64::from_le_bytes(bytes[0x20..0x28].try_into().unwrap()),
            reserved0: u64::from_le_bytes(bytes[0x28..0x30].try_into().unwrap()),
            reserved1: u64::from_le_bytes(bytes[0x30..0x38].try_into().unwrap()),
            status: u32::from_le_bytes(bytes[0x38..0x3c].try_into().unwrap()),
            _pad1: u32::from_le_bytes(bytes[0x3c..0x40].try_into().unwrap()),
        })
    }

    fn encode(&self, bytes: &mut [u8]) -> Result<(), WireError> {
        check(bytes, Self::SIZE)?;
        bytes[0x00..0x04].copy_from_slice(&self.h_root.to_le_bytes());
        bytes[0x04..0x08].copy_from_slice(&self.h_object_parent.to_le_bytes());
        bytes[0x08..0x0c].copy_from_slice(&self.h_object_new.to_le_bytes());
        bytes[0x0c..0x10].copy_from_slice(&self.h_class.to_le_bytes());
        bytes[0x10..0x14].copy_from_slice(&self.flags.to_le_bytes());
        bytes[0x14..0x18].copy_from_slice(&self._pad0.to_le_bytes());
        bytes[0x18..0x20].copy_from_slice(&self.p_memory.to_le_bytes());
        bytes[0x20..0x28].copy_from_slice(&self.limit.to_le_bytes());
        bytes[0x28..0x30].copy_from_slice(&self.reserved0.to_le_bytes());
        bytes[0x30..0x38].copy_from_slice(&self.reserved1.to_le_bytes());
        bytes[0x38..0x3c].copy_from_slice(&self.status.to_le_bytes());
        bytes[0x3c..0x40].copy_from_slice(&self._pad1.to_le_bytes());
        Ok(())
    }
}

/// 24-byte (`0x18`) fixed header for `RM_ALLOC_INLINE` (`0x0500002A`, followed by `params_size` inline bytes).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct RmAllocInlineHeader {
    pub h_root: u32,
    pub h_parent: u32,
    pub h_new: u32,
    pub class: u32,
    pub params_size: u32,
    pub status: u32,
}

impl Wire for RmAllocInlineHeader {
    const SIZE: usize = 24;

    fn decode(bytes: &[u8]) -> Result<Self, WireError> {
        check(bytes, Self::SIZE)?;
        Ok(Self {
            h_root: u32::from_le_bytes(bytes[0x00..0x04].try_into().unwrap()),
            h_parent: u32::from_le_bytes(bytes[0x04..0x08].try_into().unwrap()),
            h_new: u32::from_le_bytes(bytes[0x08..0x0c].try_into().unwrap()),
            class: u32::from_le_bytes(bytes[0x0c..0x10].try_into().unwrap()),
            params_size: u32::from_le_bytes(bytes[0x10..0x14].try_into().unwrap()),
            status: u32::from_le_bytes(bytes[0x14..0x18].try_into().unwrap()),
        })
    }

    fn encode(&self, bytes: &mut [u8]) -> Result<(), WireError> {
        check(bytes, Self::SIZE)?;
        bytes[0x00..0x04].copy_from_slice(&self.h_root.to_le_bytes());
        bytes[0x04..0x08].copy_from_slice(&self.h_parent.to_le_bytes());
        bytes[0x08..0x0c].copy_from_slice(&self.h_new.to_le_bytes());
        bytes[0x0c..0x10].copy_from_slice(&self.class.to_le_bytes());
        bytes[0x10..0x14].copy_from_slice(&self.params_size.to_le_bytes());
        bytes[0x14..0x18].copy_from_slice(&self.status.to_le_bytes());
        Ok(())
    }
}

/// 20-byte (`0x14`) fixed header for `RM_CONTROL_INLINE` (`0x0500002B`, followed by `params_size` inline bytes).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct RmControlInlineHeader {
    pub h_client: u32,
    pub h_object: u32,
    pub cmd: u32,
    pub params_size: u32,
    pub status: u32,
}

impl Wire for RmControlInlineHeader {
    const SIZE: usize = 20;

    fn decode(bytes: &[u8]) -> Result<Self, WireError> {
        check(bytes, Self::SIZE)?;
        Ok(Self {
            h_client: u32::from_le_bytes(bytes[0x00..0x04].try_into().unwrap()),
            h_object: u32::from_le_bytes(bytes[0x04..0x08].try_into().unwrap()),
            cmd: u32::from_le_bytes(bytes[0x08..0x0c].try_into().unwrap()),
            params_size: u32::from_le_bytes(bytes[0x0c..0x10].try_into().unwrap()),
            status: u32::from_le_bytes(bytes[0x10..0x14].try_into().unwrap()),
        })
    }

    fn encode(&self, bytes: &mut [u8]) -> Result<(), WireError> {
        check(bytes, Self::SIZE)?;
        bytes[0x00..0x04].copy_from_slice(&self.h_client.to_le_bytes());
        bytes[0x04..0x08].copy_from_slice(&self.h_object.to_le_bytes());
        bytes[0x08..0x0c].copy_from_slice(&self.cmd.to_le_bytes());
        bytes[0x0c..0x10].copy_from_slice(&self.params_size.to_le_bytes());
        bytes[0x10..0x14].copy_from_slice(&self.status.to_le_bytes());
        Ok(())
    }
}

/// High-byte escape namespace categories observed across 57 opcodes in `621.47` `nvcuda64.dll`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EscapeCategory {
    /// `0x0100_xxxx` — KMD / WDDM adapter & allocation escapes (37 opcodes in `nvcuda64.dll`).
    Kmd,
    /// `0x0200_xxxx` — Common shared escapes (2 opcodes in `nvcuda64.dll`).
    Common,
    /// `0x0500_xxxx` — RM API escapes (18 opcodes in `nvcuda64.dll`).
    Rm,
    /// Unrecognized category.
    Unknown(u8),
}

impl EscapeCategory {
    pub const fn from_escape_id(escape_id: u32) -> Self {
        match (escape_id >> 24) as u8 {
            0x01 => Self::Kmd,
            0x02 => Self::Common,
            0x05 => Self::Rm,
            other => Self::Unknown(other),
        }
    }
}

/// REA-verified 48-byte (`0x30`) NVIDIA Windows private escape header shared by
/// WDDM `D3DKMTEscape` and `\\.\NvAdminDevice` `DeviceIoControl(0x08DE0008)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct NvlEscapeHeader {
    /// `+0x00`: `NVL_ESC_SIGNATURE` (`0x4E564441`)
    pub signature: u32,
    /// `+0x04`: `NVL_ESC_VERSION_1_2` (`0x00010002`)
    pub version: u32,
    /// `+0x08`: Total escape packet size in bytes (`>= 0x30`)
    pub size: u32,
    /// `+0x0c`: `NVL_ESC_CLIENT_SIGNATURE` (`0x4E562A2A`)
    pub client_signature: u32,
    /// `+0x10`: Escape opcode (`0x0100xxxx` / `0x0200xxxx` / `0x0500xxxx`)
    pub escape_id: u32,
    /// `+0x14..+0x1f`: Reserved/header metadata
    pub reserved0: [u32; 3],
    /// `+0x20`: Preserved context/GPU selector (`nvcuda64.dll` `0x180283f74`)
    pub context_id: u32,
    /// `+0x24..+0x2f`: Reserved/status tail
    pub reserved1: [u32; 3],
}

impl NvlEscapeHeader {
    pub const fn is_valid_signature(&self) -> bool {
        self.signature == NVL_ESC_SIGNATURE && self.client_signature == NVL_ESC_CLIENT_SIGNATURE
    }

    pub const fn category(&self) -> EscapeCategory {
        EscapeCategory::from_escape_id(self.escape_id)
    }
}

impl Wire for NvlEscapeHeader {
    const SIZE: usize = NVL_ESC_HEADER_BYTES;

    fn decode(bytes: &[u8]) -> Result<Self, WireError> {
        check(bytes, Self::SIZE)?;
        Ok(Self {
            signature: u32::from_le_bytes(bytes[0x00..0x04].try_into().unwrap()),
            version: u32::from_le_bytes(bytes[0x04..0x08].try_into().unwrap()),
            size: u32::from_le_bytes(bytes[0x08..0x0c].try_into().unwrap()),
            client_signature: u32::from_le_bytes(bytes[0x0c..0x10].try_into().unwrap()),
            escape_id: u32::from_le_bytes(bytes[0x10..0x14].try_into().unwrap()),
            reserved0: [
                u32::from_le_bytes(bytes[0x14..0x18].try_into().unwrap()),
                u32::from_le_bytes(bytes[0x18..0x1c].try_into().unwrap()),
                u32::from_le_bytes(bytes[0x1c..0x20].try_into().unwrap()),
            ],
            context_id: u32::from_le_bytes(bytes[0x20..0x24].try_into().unwrap()),
            reserved1: [
                u32::from_le_bytes(bytes[0x24..0x28].try_into().unwrap()),
                u32::from_le_bytes(bytes[0x28..0x2c].try_into().unwrap()),
                u32::from_le_bytes(bytes[0x2c..0x30].try_into().unwrap()),
            ],
        })
    }

    fn encode(&self, bytes: &mut [u8]) -> Result<(), WireError> {
        check(bytes, Self::SIZE)?;
        bytes.fill(0);
        bytes[0x00..0x04].copy_from_slice(&self.signature.to_le_bytes());
        bytes[0x04..0x08].copy_from_slice(&self.version.to_le_bytes());
        bytes[0x08..0x0c].copy_from_slice(&self.size.to_le_bytes());
        bytes[0x0c..0x10].copy_from_slice(&self.client_signature.to_le_bytes());
        bytes[0x10..0x14].copy_from_slice(&self.escape_id.to_le_bytes());
        for (i, v) in self.reserved0.iter().enumerate() {
            bytes[0x14 + i * 4..0x18 + i * 4].copy_from_slice(&v.to_le_bytes());
        }
        bytes[0x20..0x24].copy_from_slice(&self.context_id.to_le_bytes());
        for (i, v) in self.reserved1.iter().enumerate() {
            bytes[0x24 + i * 4..0x28 + i * 4].copy_from_slice(&v.to_le_bytes());
        }
        Ok(())
    }
}

/// REA-verified 12-byte prefix wrapping `NvlEscapeHeader` on `\\.\NvAdminDevice`
/// `DeviceIoControl(IOCTL_NV_ADMIN_ESCAPE = 0x08DE0008)` (`nvcuda64.dll` `0x180285161..0x1802851cb`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct NvAdminIoctlHeader {
    pub adapter_id: u32,
    pub flags: u32,
    pub escape_size: u32,
}

impl Wire for NvAdminIoctlHeader {
    const SIZE: usize = 12;

    fn decode(bytes: &[u8]) -> Result<Self, WireError> {
        check(bytes, Self::SIZE)?;
        Ok(Self {
            adapter_id: u32::from_le_bytes(bytes[0..4].try_into().unwrap()),
            flags: u32::from_le_bytes(bytes[4..8].try_into().unwrap()),
            escape_size: u32::from_le_bytes(bytes[8..12].try_into().unwrap()),
        })
    }

    fn encode(&self, bytes: &mut [u8]) -> Result<(), WireError> {
        check(bytes, Self::SIZE)?;
        bytes.fill(0);
        bytes[0..4].copy_from_slice(&self.adapter_id.to_le_bytes());
        bytes[4..8].copy_from_slice(&self.flags.to_le_bytes());
        bytes[8..12].copy_from_slice(&self.escape_size.to_le_bytes());
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Internal clean-room diagnostic escape header (`NVWN`)
// ---------------------------------------------------------------------------

pub const NVWIN_ESCAPE_MAGIC: u32 = u32::from_le_bytes(*b"NVWN");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum NativeEscapeOp {
    QueryVersion = 1,
    QueryChipIdentity = 2,
    RmAlloc = 3,
    RmControl = 4,
    RmFree = 5,
}

impl NativeEscapeOp {
    pub const fn from_raw(raw: u32) -> Option<Self> {
        match raw {
            1 => Some(Self::QueryVersion),
            2 => Some(Self::QueryChipIdentity),
            3 => Some(Self::RmAlloc),
            4 => Some(Self::RmControl),
            5 => Some(Self::RmFree),
            _ => None,
        }
    }
}

/// 16-byte wire header for `nvdriver-windows` internal diagnostic escapes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct EscapeHeader {
    pub magic: u32,
    pub op: u32,
    pub payload_size: u32,
    pub status: u32,
}

impl Wire for EscapeHeader {
    const SIZE: usize = 16;

    fn decode(bytes: &[u8]) -> Result<Self, WireError> {
        check(bytes, Self::SIZE)?;
        Ok(Self {
            magic: u32::from_le_bytes(bytes[0..4].try_into().unwrap()),
            op: u32::from_le_bytes(bytes[4..8].try_into().unwrap()),
            payload_size: u32::from_le_bytes(bytes[8..12].try_into().unwrap()),
            status: u32::from_le_bytes(bytes[12..16].try_into().unwrap()),
        })
    }

    fn encode(&self, bytes: &mut [u8]) -> Result<(), WireError> {
        check(bytes, Self::SIZE)?;
        bytes.fill(0);
        bytes[0..4].copy_from_slice(&self.magic.to_le_bytes());
        bytes[4..8].copy_from_slice(&self.op.to_le_bytes());
        bytes[8..12].copy_from_slice(&self.payload_size.to_le_bytes());
        bytes[12..16].copy_from_slice(&self.status.to_le_bytes());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::mem::{align_of, offset_of, size_of};

    #[test]
    fn wddm_and_rea_escape_layouts() {
        assert!(is_supported_dxgk_interface_version(
            DXGKDDI_INTERFACE_VERSION_WDDM3_2
        ));
        assert!(is_supported_dxgk_interface_version(
            DXGKDDI_INTERFACE_VERSION_WDDM3_3
        ));
        assert!(!is_supported_dxgk_interface_version(0x10002)); // pre-REA wrong guess

        assert_eq!(size_of::<PciResourceBar>(), 24);
        assert_eq!(align_of::<PciResourceBar>(), 8);
        assert_eq!(offset_of!(PciResourceBar, bar_index), 0);
        assert_eq!(offset_of!(PciResourceBar, flags), 4);
        assert_eq!(offset_of!(PciResourceBar, physical_address), 8);
        assert_eq!(offset_of!(PciResourceBar, size), 16);

        assert_eq!(size_of::<NvlEscapeHeader>(), 0x30);
        assert_eq!(align_of::<NvlEscapeHeader>(), 4);
        assert_eq!(offset_of!(NvlEscapeHeader, signature), 0x00);
        assert_eq!(offset_of!(NvlEscapeHeader, version), 0x04);
        assert_eq!(offset_of!(NvlEscapeHeader, size), 0x08);
        assert_eq!(offset_of!(NvlEscapeHeader, client_signature), 0x0c);
        assert_eq!(offset_of!(NvlEscapeHeader, escape_id), 0x10);
        assert_eq!(offset_of!(NvlEscapeHeader, context_id), 0x20);

        let nvl = NvlEscapeHeader {
            signature: NVL_ESC_SIGNATURE,
            version: NVL_ESC_VERSION_1_2,
            size: 0x50,
            client_signature: NVL_ESC_CLIENT_SIGNATURE,
            escape_id: 0x0500_0003,
            reserved0: [0; 3],
            context_id: 0x1234,
            reserved1: [0; 3],
        };
        assert!(nvl.is_valid_signature());
        assert_eq!(nvl.category(), EscapeCategory::Rm);
        let mut raw_nvl = [0u8; NvlEscapeHeader::SIZE];
        nvl.encode(&mut raw_nvl).unwrap();
        assert_eq!(NvlEscapeHeader::decode(&raw_nvl).unwrap(), nvl);

        assert_eq!(size_of::<NvAdminIoctlHeader>(), 12);
        let adm = NvAdminIoctlHeader {
            adapter_id: 1,
            flags: 0,
            escape_size: 0x50,
        };
        let mut raw_adm = [0u8; NvAdminIoctlHeader::SIZE];
        adm.encode(&mut raw_adm).unwrap();
        assert_eq!(NvAdminIoctlHeader::decode(&raw_adm).unwrap(), adm);

        assert_eq!(size_of::<EscapeHeader>(), 16);
        let hdr = EscapeHeader {
            magic: NVWIN_ESCAPE_MAGIC,
            op: NativeEscapeOp::QueryChipIdentity as u32,
            payload_size: 0,
            status: 0,
        };
        let mut raw = [0u8; EscapeHeader::SIZE];
        hdr.encode(&mut raw).unwrap();
        assert_eq!(EscapeHeader::decode(&raw).unwrap(), hdr);
    }

    #[test]
    fn wave5_rm_0500_and_kmd_adapter_info_layouts_and_roundtrips() {
        assert_eq!(size_of::<KmdAdapterInfo>(), 0x90);
        assert_eq!(offset_of!(KmdAdapterInfo, chip_id), 0x08);
        assert_eq!(offset_of!(KmdAdapterInfo, driver_version), 0x18);

        assert_eq!(size_of::<RmConfigGet>(), 20);
        assert_eq!(offset_of!(RmConfigGet, value), 0x0c);
        assert_eq!(offset_of!(RmConfigGet, status), 0x10);

        assert_eq!(size_of::<RmVidHeapControl>(), 0xb8);
        assert_eq!(offset_of!(RmVidHeapControl, status), 0x14);
        assert_eq!(offset_of!(RmVidHeapControl, total), 0x18);
        assert_eq!(offset_of!(RmVidHeapControl, free), 0x20);

        assert_eq!(size_of::<RmI2cAccess>(), 32);
        assert_eq!(offset_of!(RmI2cAccess, param_size), 0x08);
        assert_eq!(offset_of!(RmI2cAccess, param_struct_ptr), 0x10);
        assert_eq!(offset_of!(RmI2cAccess, status), 0x18);

        assert_eq!(size_of::<RmMapMemory>(), 56);
        assert_eq!(offset_of!(RmMapMemory, offset), 0x10);
        assert_eq!(offset_of!(RmMapMemory, linear_address), 0x20);
        assert_eq!(offset_of!(RmMapMemory, status), 0x30);

        assert_eq!(size_of::<RmMapMemoryDma>(), 48);
        assert_eq!(offset_of!(RmMapMemoryDma, offset), 0x10);
        assert_eq!(offset_of!(RmMapMemoryDma, dma_offset), 0x20);
        assert_eq!(offset_of!(RmMapMemoryDma, status), 0x28);

        assert_eq!(size_of::<RmUnmapMemoryDma>(), 32);
        assert_eq!(offset_of!(RmUnmapMemoryDma, dma_offset), 0x10);
        assert_eq!(offset_of!(RmUnmapMemoryDma, status), 0x18);

        assert_eq!(size_of::<RmAllocContextDma2>(), 56);
        assert_eq!(offset_of!(RmAllocContextDma2, h_memory), 0x18);
        assert_eq!(offset_of!(RmAllocContextDma2, offset), 0x20);
        assert_eq!(offset_of!(RmAllocContextDma2, status), 0x30);

        assert_eq!(size_of::<RmBindContextDma>(), 16);
        assert_eq!(offset_of!(RmBindContextDma, status), 0x0c);

        assert_eq!(size_of::<RmAllocMemory64>(), 64);
        assert_eq!(offset_of!(RmAllocMemory64, p_memory), 0x18);
        assert_eq!(offset_of!(RmAllocMemory64, limit), 0x20);
        assert_eq!(offset_of!(RmAllocMemory64, status), 0x38);

        assert_eq!(size_of::<RmAllocInlineHeader>(), 24);
        assert_eq!(offset_of!(RmAllocInlineHeader, params_size), 0x10);
        assert_eq!(offset_of!(RmAllocInlineHeader, status), 0x14);

        assert_eq!(size_of::<RmControlInlineHeader>(), 20);
        assert_eq!(offset_of!(RmControlInlineHeader, params_size), 0x0c);
        assert_eq!(offset_of!(RmControlInlineHeader, status), 0x10);

        // Roundtrip spot checks
        let dma = RmMapMemoryDma {
            h_client: 1,
            h_device: 2,
            h_dma: 3,
            h_memory: 4,
            offset: 0x1000,
            length: 0x2000,
            dma_offset: 0x1_0000_0000,
            status: 0,
            flags: 0x10,
        };
        let mut b48 = [0u8; RmMapMemoryDma::SIZE];
        dma.encode(&mut b48).unwrap();
        assert_eq!(RmMapMemoryDma::decode(&b48).unwrap(), dma);

        let inline_ctrl = RmControlInlineHeader {
            h_client: 0xc1d0_0001,
            h_object: 0x2080_0001,
            cmd: 0x2080_0102,
            params_size: 16,
            status: 0,
        };
        let mut b20 = [0u8; RmControlInlineHeader::SIZE];
        inline_ctrl.encode(&mut b20).unwrap();
        assert_eq!(RmControlInlineHeader::decode(&b20).unwrap(), inline_ctrl);
    }
}
