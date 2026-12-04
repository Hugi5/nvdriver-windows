//! Clean-room RM server, `NvlEscapeHeader` dispatcher, `\\.\NvAdminDevice` unwrap,
//! and `KMTQAITYPE_UMDRIVERPRIVATE` serializer.
//! Mirrors `nvdriver/src/nvidia/src/rmapi.rs` with zero unsafe code.

use crate::gpu::ProbedIdentity;
use nv_win_abi::wddm::{
    esc_id, EscapeCategory, EscapeHeader, NativeEscapeOp, NvAdminIoctlHeader, NvlEscapeHeader,
    RmAlloc21, RmDupObject, NVL_ESC_CLIENT_SIGNATURE, NVL_ESC_HEADER_BYTES, NVL_ESC_SIGNATURE,
    NVWIN_ESCAPE_MAGIC, UMDRIVERPRIVATE_OFF_ADAPTER_ID, UMDRIVERPRIVATE_OFF_GPU_COUNT,
    UMDRIVERPRIVATE_OFF_GPU_IDS, UMDRIVERPRIVATE_SIZE_621, UMDRIVERPRIVATE_VERSION_1_4,
};
use nv_win_abi::{NvStatus, RmAlloc, RmControl, RmFree, Wire, DRIVER_VERSION};

/// Standard NVIDIA RM root/device/subdevice class IDs.
pub mod rm_class {
    pub const NV01_ROOT: u32 = 0x0000_0000;
    pub const NV01_ROOT_NON_PRIV: u32 = 0x0000_0001;
    pub const NV01_ROOT_CLIENT: u32 = 0x0000_0041;
    pub const NV01_DEVICE_0: u32 = 0x0000_0080;
    pub const NV20_SUBDEVICE_0: u32 = 0x0000_2080;
}

const MAX_CLIENTS: usize = 32;
const MAX_OBJECTS: usize = 128;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct RmObjectEntry {
    in_use: bool,
    h_client: u32,
    h_parent: u32,
    h_object: u32,
    class_id: u32,
}

impl RmObjectEntry {
    const fn empty() -> Self {
        Self {
            in_use: false,
            h_client: 0,
            h_parent: 0,
            h_object: 0,
            class_id: 0,
        }
    }
}

/// Stateful `#![no_std]` RM client/object handle server for Windows escape dispatch.
pub struct RmServer {
    next_client_handle: u32,
    clients: [u32; MAX_CLIENTS],
    objects: [RmObjectEntry; MAX_OBJECTS],
}

impl RmServer {
    pub const fn new() -> Self {
        Self {
            next_client_handle: 0xC1D0_0001,
            clients: [0; MAX_CLIENTS],
            objects: [RmObjectEntry::empty(); MAX_OBJECTS],
        }
    }

    /// Initializes a zero-filled `RmServer` in-place with zero stack allocation.
    pub fn init_zeroed(&mut self) {
        self.next_client_handle = 0xC1D0_0001;
    }

    fn has_client(&self, h_client: u32) -> bool {
        h_client != 0 && self.clients.contains(&h_client)
    }

    fn alloc_root(&mut self, requested: u32) -> Result<u32, NvStatus> {
        let slot = self
            .clients
            .iter_mut()
            .find(|c| **c == 0)
            .ok_or(NvStatus::INSUFFICIENT_RESOURCES)?;
        let handle = if requested != 0 {
            requested
        } else {
            let h = self.next_client_handle;
            self.next_client_handle = self.next_client_handle.wrapping_add(1);
            h
        };
        *slot = handle;
        Ok(handle)
    }

    fn alloc_object(
        &mut self,
        h_root: u32,
        h_parent: u32,
        h_new: u32,
        class_id: u32,
    ) -> Result<u32, NvStatus> {
        if matches!(
            class_id,
            rm_class::NV01_ROOT | rm_class::NV01_ROOT_NON_PRIV | rm_class::NV01_ROOT_CLIENT
        ) {
            return self.alloc_root(h_new);
        }
        if !self.has_client(h_root) {
            return Err(NvStatus::INVALID_CLIENT);
        }
        if h_new == 0 {
            return Err(NvStatus::INVALID_OBJECT_HANDLE);
        }
        if self
            .objects
            .iter()
            .any(|o| o.in_use && o.h_client == h_root && o.h_object == h_new)
        {
            return Err(NvStatus::STATE_IN_USE);
        }
        let slot = self
            .objects
            .iter_mut()
            .find(|o| !o.in_use)
            .ok_or(NvStatus::INSUFFICIENT_RESOURCES)?;
        *slot = RmObjectEntry {
            in_use: true,
            h_client: h_root,
            h_parent,
            h_object: h_new,
            class_id,
        };
        Ok(h_new)
    }

    fn free_object(&mut self, h_root: u32, h_object: u32) -> NvStatus {
        if !self.has_client(h_root) {
            return NvStatus::INVALID_CLIENT;
        }
        if h_object == h_root {
            for o in &mut self.objects {
                if o.in_use && o.h_client == h_root {
                    *o = RmObjectEntry::empty();
                }
            }
            for c in &mut self.clients {
                if *c == h_root {
                    *c = 0;
                    return NvStatus::OK;
                }
            }
            return NvStatus::INVALID_CLIENT;
        }
        for o in &mut self.objects {
            if o.in_use && o.h_client == h_root && o.h_object == h_object {
                *o = RmObjectEntry::empty();
                return NvStatus::OK;
            }
        }
        NvStatus::OBJECT_NOT_FOUND
    }

    fn dup_object(&mut self, dup: &RmDupObject) -> NvStatus {
        if !self.has_client(dup.h_client) || !self.has_client(dup.h_client_src) {
            return NvStatus::INVALID_CLIENT;
        }
        let src_class =
            match self.objects.iter().find(|o| {
                o.in_use && o.h_client == dup.h_client_src && o.h_object == dup.h_object_src
            }) {
                Some(o) => o.class_id,
                None => return NvStatus::OBJECT_NOT_FOUND,
            };
        match self.alloc_object(dup.h_client, dup.h_parent, dup.h_object, src_class) {
            Ok(_) => NvStatus::OK,
            Err(e) => e,
        }
    }

    fn handle_control(&self, ctrl: &RmControl) -> NvStatus {
        if !self.has_client(ctrl.h_client) {
            return NvStatus::INVALID_CLIENT;
        }
        if ctrl.h_object != ctrl.h_client
            && !self
                .objects
                .iter()
                .any(|o| o.in_use && o.h_client == ctrl.h_client && o.h_object == ctrl.h_object)
        {
            return NvStatus::OBJECT_NOT_FOUND;
        }
        // Individual RM control handlers will be wired as REA/GSP-RM controls are ported.
        NvStatus::NOT_SUPPORTED
    }

    /// Dispatches an REA-verified 48-byte `NvlEscapeHeader` packet in-place.
    pub fn dispatch_nvl_escape(
        &mut self,
        _identity: Option<ProbedIdentity>,
        buf: &mut [u8],
    ) -> Result<usize, NvStatus> {
        if buf.len() < NVL_ESC_HEADER_BYTES {
            return Err(NvStatus::INVALID_ARGUMENT);
        }
        let hdr = NvlEscapeHeader::decode(&buf[..NVL_ESC_HEADER_BYTES])
            .map_err(|_| NvStatus::INVALID_ARGUMENT)?;
        if !hdr.is_valid_signature() {
            return Err(NvStatus::INVALID_ARGUMENT);
        }
        let total_size = hdr.size as usize;
        if total_size < NVL_ESC_HEADER_BYTES || total_size > buf.len() {
            return Err(NvStatus::INVALID_ARGUMENT);
        }

        let payload = &mut buf[NVL_ESC_HEADER_BYTES..total_size];
        match hdr.escape_id {
            esc_id::RM_ALLOC_NVOS21 => {
                let mut req = RmAlloc21::decode(payload).map_err(|_| NvStatus::INVALID_ARGUMENT)?;
                match self.alloc_object(req.h_root, req.h_parent, req.h_new, req.class) {
                    Ok(h) => {
                        if req.h_root == 0 {
                            req.h_root = h;
                            req.h_new = h;
                        }
                        req.status = NvStatus::OK.0;
                    }
                    Err(st) => req.status = st.0,
                }
                req.encode(payload)
                    .map_err(|_| NvStatus::INVALID_ARGUMENT)?;
                Ok(total_size)
            }
            esc_id::RM_ALLOC_WITH_RIGHTS => {
                let mut req = RmAlloc::decode(payload).map_err(|_| NvStatus::INVALID_ARGUMENT)?;
                match self.alloc_object(req.h_root, req.h_parent, req.h_new, req.class) {
                    Ok(h) => {
                        if req.h_root == 0 {
                            req.h_root = h;
                            req.h_new = h;
                        }
                        req.status = NvStatus::OK.0;
                    }
                    Err(st) => req.status = st.0,
                }
                req.encode(payload)
                    .map_err(|_| NvStatus::INVALID_ARGUMENT)?;
                Ok(total_size)
            }
            esc_id::RM_FREE => {
                let mut req = RmFree::decode(payload).map_err(|_| NvStatus::INVALID_ARGUMENT)?;
                req.status = self.free_object(req.h_root, req.h_object).0;
                req.encode(payload)
                    .map_err(|_| NvStatus::INVALID_ARGUMENT)?;
                Ok(total_size)
            }
            esc_id::RM_CONTROL => {
                let mut req = RmControl::decode(payload).map_err(|_| NvStatus::INVALID_ARGUMENT)?;
                req.status = self.handle_control(&req).0;
                req.encode(payload)
                    .map_err(|_| NvStatus::INVALID_ARGUMENT)?;
                Ok(total_size)
            }
            esc_id::RM_DUP_OBJECT => {
                let mut req =
                    RmDupObject::decode(payload).map_err(|_| NvStatus::INVALID_ARGUMENT)?;
                req.status = self.dup_object(&req).0;
                req.encode(payload)
                    .map_err(|_| NvStatus::INVALID_ARGUMENT)?;
                Ok(total_size)
            }
            _ => match hdr.category() {
                EscapeCategory::Kmd | EscapeCategory::Common | EscapeCategory::Rm => {
                    Err(NvStatus::NOT_SUPPORTED)
                }
                EscapeCategory::Unknown(_) => Err(NvStatus::INVALID_ARGUMENT),
            },
        }
    }

    /// Unwraps a `\\.\NvAdminDevice` `DeviceIoControl(0x08DE0008)` buffer (`12B prefix + NvlEscapeHeader + payload`).
    pub fn dispatch_admin_ioctl(
        &mut self,
        identity: Option<ProbedIdentity>,
        buf: &mut [u8],
    ) -> Result<usize, NvStatus> {
        if buf.len() < NvAdminIoctlHeader::SIZE + NVL_ESC_HEADER_BYTES {
            return Err(NvStatus::INVALID_ARGUMENT);
        }
        let prefix = NvAdminIoctlHeader::decode(&buf[..NvAdminIoctlHeader::SIZE])
            .map_err(|_| NvStatus::INVALID_ARGUMENT)?;
        let esc_len = prefix.escape_size as usize;
        let total = NvAdminIoctlHeader::SIZE
            .checked_add(esc_len)
            .ok_or(NvStatus::INVALID_ARGUMENT)?;
        if esc_len < NVL_ESC_HEADER_BYTES || total > buf.len() {
            return Err(NvStatus::INVALID_ARGUMENT);
        }
        let written =
            self.dispatch_nvl_escape(identity, &mut buf[NvAdminIoctlHeader::SIZE..total])?;
        Ok(NvAdminIoctlHeader::SIZE + written)
    }
}

impl Default for RmServer {
    fn default() -> Self {
        Self::new()
    }
}

/// Populates a `KMTQAITYPE_UMDRIVERPRIVATE` (`Type = 0`, `0xCDF8` bytes) buffer matching
/// the header and GPU ID offsets verified in `621.47` `nvcuda64.dll` (`0x180494d81..0x180494e3a`).
pub fn fill_umdriver_private(
    identity: Option<ProbedIdentity>,
    adapter_id: u32,
    gpu_id: u32,
    out: &mut [u8],
) -> Result<(), NvStatus> {
    if out.len() != UMDRIVERPRIVATE_SIZE_621 {
        return Err(NvStatus::INVALID_ARGUMENT);
    }
    let sig = u32::from_le_bytes(out[0x00..0x04].try_into().unwrap());
    let client_sig = u32::from_le_bytes(out[0x0C..0x10].try_into().unwrap());
    if sig != NVL_ESC_SIGNATURE || client_sig != NVL_ESC_CLIENT_SIGNATURE {
        return Err(NvStatus::INVALID_ARGUMENT);
    }

    out[0x04..0x08].copy_from_slice(&UMDRIVERPRIVATE_VERSION_1_4.to_le_bytes());
    out[0x08..0x0C].copy_from_slice(&(UMDRIVERPRIVATE_SIZE_621 as u32).to_le_bytes());

    let chip_or_adapter = identity.map_or(adapter_id, |id| id.boot_id.chip_id);
    out[UMDRIVERPRIVATE_OFF_ADAPTER_ID..UMDRIVERPRIVATE_OFF_ADAPTER_ID + 4]
        .copy_from_slice(&chip_or_adapter.to_le_bytes());
    out[UMDRIVERPRIVATE_OFF_GPU_COUNT..UMDRIVERPRIVATE_OFF_GPU_COUNT + 4]
        .copy_from_slice(&1u32.to_le_bytes());
    out[UMDRIVERPRIVATE_OFF_GPU_IDS..UMDRIVERPRIVATE_OFF_GPU_IDS + 4]
        .copy_from_slice(&gpu_id.to_le_bytes());
    Ok(())
}

/// Populates baseline WDDM 3.x `DXGK_DRIVERCAPS` (`Type = 1`) matching the key capability bits
/// verified in `nvlddmkm.sys` (`0x14195f427..0x14195f4b4`: `VirtualAddressingSupported | GpuMmuSupported`
/// at `+0x44` bits 10..11, 64-bit DMA address ceiling at `+0x00`).
pub fn fill_driver_caps_baseline(out: &mut [u8]) -> Result<(), NvStatus> {
    if out.len() < 0x244 {
        return Err(NvStatus::INVALID_ARGUMENT);
    }
    out.fill(0);
    // +0x00: HighestAcceptableAddress (64-bit DMA capable)
    out[0x00..0x08].copy_from_slice(&u64::MAX.to_le_bytes());
    // +0x08: MaxAllocationListSlotId
    out[0x08..0x0C].copy_from_slice(&0x1000u32.to_le_bytes());
    // +0x0C: ApertureSegmentCommitLimit (256 MiB)
    out[0x0C..0x10].copy_from_slice(&0x1000_0000u32.to_le_bytes());
    // +0x40: SchedulingCaps (MultiEngineAware = bit 0)
    out[0x40..0x44].copy_from_slice(&0x1u32.to_le_bytes());
    // +0x44: MemoryManagementCaps (VirtualAddressingSupported bit 10 | GpuMmuSupported bit 11 = 0xC00)
    out[0x44..0x48].copy_from_slice(&0x0000_0C00u32.to_le_bytes());
    // +0x240: WDDM 3.x extended feature bits (bit 3 set as observed at 0x14195f434)
    out[0x240..0x244].copy_from_slice(&0x8u32.to_le_bytes());
    Ok(())
}

/// Populates baseline `DXGK_QUERYSEGMENTOUT4` (`Type = 24`) header (`NbSegment = 2`:
/// segment 1 = aperture, segment 2 = local VRAM; `PagingBufferSegmentId = 1`, `PagingBufferSize = 64 KiB`).
pub fn fill_query_segment4_header(out: &mut [u8]) -> Result<(), NvStatus> {
    if out.len() < 32 {
        return Err(NvStatus::INVALID_ARGUMENT);
    }
    // +0x00: NbSegment = 2 (aperture + local VRAM)
    out[0x00..0x04].copy_from_slice(&2u32.to_le_bytes());
    // +0x10: PagingBufferSegmentId = 1
    out[0x10..0x14].copy_from_slice(&1u32.to_le_bytes());
    // +0x14: PagingBufferSize = 64 KiB
    out[0x14..0x18].copy_from_slice(&0x1_0000u32.to_le_bytes());
    Ok(())
}

/// Stateless/top-level escape entry point for `DxgkDdiEscape` (dispatches both `NVDA` and `NVWN`).
pub fn dispatch_escape(
    server: &mut RmServer,
    identity: Option<ProbedIdentity>,
    buf: &mut [u8],
) -> Result<usize, NvStatus> {
    if buf.len() < 4 {
        return Err(NvStatus::INVALID_ARGUMENT);
    }
    let sig = u32::from_le_bytes(buf[0..4].try_into().unwrap());
    if sig == NVL_ESC_SIGNATURE {
        server.dispatch_nvl_escape(identity, buf)
    } else if sig == NVWIN_ESCAPE_MAGIC {
        dispatch_native_escape(identity, buf)
    } else {
        Err(NvStatus::NOT_SUPPORTED)
    }
}

/// Dispatches an internal `nvdriver-windows` diagnostic escape buffer in-place.
pub fn dispatch_native_escape(
    identity: Option<ProbedIdentity>,
    buf: &mut [u8],
) -> Result<usize, NvStatus> {
    if buf.len() < EscapeHeader::SIZE {
        return Err(NvStatus::INVALID_ARGUMENT);
    }

    let mut hdr =
        EscapeHeader::decode(&buf[..EscapeHeader::SIZE]).map_err(|_| NvStatus::INVALID_ARGUMENT)?;
    if hdr.magic != NVWIN_ESCAPE_MAGIC {
        return Err(NvStatus::NOT_SUPPORTED);
    }

    let op = NativeEscapeOp::from_raw(hdr.op).ok_or(NvStatus::NOT_SUPPORTED)?;
    let payload = &mut buf[EscapeHeader::SIZE..];

    let written = match op {
        NativeEscapeOp::QueryVersion => {
            let n = DRIVER_VERSION.len().min(payload.len());
            payload[..n].copy_from_slice(&DRIVER_VERSION[..n]);
            hdr.payload_size = n as u32;
            hdr.status = NvStatus::OK.0;
            n
        }
        NativeEscapeOp::QueryChipIdentity => {
            if payload.len() < 16 {
                return Err(NvStatus::INVALID_ARGUMENT);
            }
            let Some(id) = identity else {
                hdr.status = NvStatus::OBJECT_NOT_FOUND.0;
                hdr.payload_size = 0;
                hdr.encode(&mut buf[..EscapeHeader::SIZE])
                    .map_err(|_| NvStatus::INVALID_ARGUMENT)?;
                return Ok(EscapeHeader::SIZE);
            };
            payload[0..4].copy_from_slice(&id.boot0.to_le_bytes());
            payload[4..8].copy_from_slice(&id.boot42.to_le_bytes());
            payload[8..12].copy_from_slice(&id.boot_id.chip_id.to_le_bytes());
            payload[12..16].copy_from_slice(&(id.arch_family as u32).to_le_bytes());
            hdr.payload_size = 16;
            hdr.status = NvStatus::OK.0;
            16
        }
        NativeEscapeOp::RmAlloc | NativeEscapeOp::RmControl | NativeEscapeOp::RmFree => {
            hdr.payload_size = 0;
            hdr.status = NvStatus::NOT_SUPPORTED.0;
            0
        }
    };

    hdr.encode(&mut buf[..EscapeHeader::SIZE])
        .map_err(|_| NvStatus::INVALID_ARGUMENT)?;
    Ok(EscapeHeader::SIZE + written)
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use crate::gpu::chip_arch::{ArchFamily, BootId};
    use crate::gpu::gsp_boot::GspAbiVersion;
    use nv_win_abi::wddm::NVL_ESC_VERSION_1_2;
    use std::vec;

    #[test]
    fn rm_server_alloc_dup_control_free_over_admin_ioctl() {
        let mut srv = RmServer::new();

        // 1. AllocRoot via 0x05000003 wrapped in 12B NvAdminIoctlHeader (0x5c bytes)
        let mut alloc_root_buf = [0u8; 0x5c];
        NvAdminIoctlHeader {
            adapter_id: 1,
            flags: 0,
            escape_size: 0x50,
        }
        .encode(&mut alloc_root_buf[..12])
        .unwrap();
        NvlEscapeHeader {
            signature: NVL_ESC_SIGNATURE,
            version: NVL_ESC_VERSION_1_2,
            size: 0x50,
            client_signature: NVL_ESC_CLIENT_SIGNATURE,
            escape_id: esc_id::RM_ALLOC_NVOS21,
            reserved0: [0; 3],
            context_id: 0,
            reserved1: [0; 3],
        }
        .encode(&mut alloc_root_buf[12..12 + 0x30])
        .unwrap();
        RmAlloc21 {
            h_root: 0,
            h_parent: 0,
            h_new: 0,
            class: rm_class::NV01_ROOT_CLIENT,
            params: 0,
            status: 0,
            _pad: 0,
        }
        .encode(&mut alloc_root_buf[12 + 0x30..0x5c])
        .unwrap();

        let written = srv.dispatch_admin_ioctl(None, &mut alloc_root_buf).unwrap();
        assert_eq!(written, 0x5c);
        let root_resp = RmAlloc21::decode(&alloc_root_buf[12 + 0x30..0x5c]).unwrap();
        assert_eq!(root_resp.status, NvStatus::OK.0);
        let h_client = root_resp.h_root;
        assert_ne!(h_client, 0);

        // 2. Alloc NV01_DEVICE_0 via 0x05000021 (NVOS64)
        let mut alloc_dev_buf = [0u8; 0x60];
        NvlEscapeHeader {
            signature: NVL_ESC_SIGNATURE,
            version: NVL_ESC_VERSION_1_2,
            size: 0x60,
            client_signature: NVL_ESC_CLIENT_SIGNATURE,
            escape_id: esc_id::RM_ALLOC_WITH_RIGHTS,
            reserved0: [0; 3],
            context_id: 0,
            reserved1: [0; 3],
        }
        .encode(&mut alloc_dev_buf[..0x30])
        .unwrap();
        RmAlloc {
            h_root: h_client,
            h_parent: h_client,
            h_new: 0x1001,
            class: rm_class::NV01_DEVICE_0,
            params: 0,
            rights: 0,
            params_size: 0,
            flags: 0,
            status: 0,
        }
        .encode(&mut alloc_dev_buf[0x30..0x60])
        .unwrap();

        srv.dispatch_nvl_escape(None, &mut alloc_dev_buf).unwrap();
        let dev_resp = RmAlloc::decode(&alloc_dev_buf[0x30..0x60]).unwrap();
        assert_eq!(dev_resp.status, NvStatus::OK.0);

        // 3. Free client root via 0x0500000c (NVOS00)
        let mut free_buf = [0u8; 0x40];
        NvlEscapeHeader {
            signature: NVL_ESC_SIGNATURE,
            version: NVL_ESC_VERSION_1_2,
            size: 0x40,
            client_signature: NVL_ESC_CLIENT_SIGNATURE,
            escape_id: esc_id::RM_FREE,
            reserved0: [0; 3],
            context_id: 0,
            reserved1: [0; 3],
        }
        .encode(&mut free_buf[..0x30])
        .unwrap();
        RmFree {
            h_root: h_client,
            h_parent: h_client,
            h_object: h_client,
            status: 0,
        }
        .encode(&mut free_buf[0x30..0x40])
        .unwrap();
        srv.dispatch_nvl_escape(None, &mut free_buf).unwrap();
        let free_resp = RmFree::decode(&free_buf[0x30..0x40]).unwrap();
        assert_eq!(free_resp.status, NvStatus::OK.0);
    }

    #[test]
    fn fills_umdriver_private_for_gb202() {
        let boot42 = (0x1b2 << 20) | (0xa << 16) | (0x1 << 12);
        let id = ProbedIdentity {
            boot0: 0,
            boot42,
            boot_id: BootId::decode(0, boot42),
            arch_family: ArchFamily::Blackwell2,
            gsp_abi: GspAbiVersion::R620,
            gsp_firmware: Some("gsp_ga10x.bin"),
        };
        let mut out = vec![0u8; UMDRIVERPRIVATE_SIZE_621];
        out[0..4].copy_from_slice(&NVL_ESC_SIGNATURE.to_le_bytes());
        out[0x0c..0x10].copy_from_slice(&NVL_ESC_CLIENT_SIGNATURE.to_le_bytes());

        fill_umdriver_private(Some(id), 1, 0x0100, &mut out).unwrap();
        assert_eq!(
            u32::from_le_bytes(out[0x1c..0x20].try_into().unwrap()),
            0x1b2
        );
        assert_eq!(
            u32::from_le_bytes(out[0x3df8..0x3dfc].try_into().unwrap()),
            1
        );
        assert_eq!(
            u32::from_le_bytes(out[0x3e04..0x3e08].try_into().unwrap()),
            0x0100
        );
    }
}
