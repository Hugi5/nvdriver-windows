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

/// `DeviceIoControl` code sent by `nvcuda64.dll` (`0x18028517b`) to `\\.\NvAdminDevice`.
pub const IOCTL_NV_ADMIN_ESCAPE: u32 = 0x08DE_0008;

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
}
