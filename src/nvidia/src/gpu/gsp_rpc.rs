//! GSP-RM RPC message header (`rpc_message_header_v`) and R620/R580 message queue
//! element framing (`MCTP` + `NVDM` + `GMCAPI` and legacy R580 `0x30`-byte XOR-checksum)
//! ported directly from `nvdriver/src/nvidia/src/gpu/gsp_rpc.rs`.
//!
//! Pure `#![no_std]`, `#![forbid(unsafe_code)]`, zero-allocation wire codecs for
//! Turing–Blackwell (`GB202` RTX 5090)–Rubin.

use nv_win_abi::NvStatus;

/// `rpc_message_header_v` byte size (`0x20`).
pub const RPC_HEADER_BYTES: usize = 0x20;
/// `header_version` (`3 << 24`).
pub const RPC_HEADER_VERSION: u32 = 0x0300_0000;
/// `signature` (`"VRPC"` little-endian).
pub const RPC_SIGNATURE: u32 = 0x4350_5256;
/// Sentinel stored in `rpc_result` and `rpc_result_private` before dispatch.
pub const RPC_RESULT_SENTINEL: u32 = 0xffff_ffff;

/// R580 `GSP_MSG_QUEUE_ELEMENT` header size (`0x30` bytes).
pub const MSG_ELEM_HEADER_BYTES: usize = 0x30;
/// Maximum R580 `rpc_message_header_v.length` (`0xffd0`).
pub const RPC_MAX_LENGTH: usize = 0xffd0;
/// GSP-RM queue element page stride (`4 KiB`).
pub const MSG_PAGE_BYTES: usize = 0x1000;

/// BAR0 GSP queue doorbell registers (`_nv034199rm`/`_nv041429rm`, stride 8, count 8).
pub const NV_PGSP_QUEUE_HEAD_0: u32 = 0x0011_0c00;
pub const NV_PGSP_CMDQ_TAIL_0: u32 = 0x0011_0c04;
pub const NV_PGSP_QUEUE_TAIL_0: u32 = 0x0011_0c80;
pub const NV_PGSP_MSGQ_TAIL_0: u32 = 0x0011_0c84;
pub const GSP_QUEUE_COUNT: u32 = 8;

pub const fn cmdq_head_reg(queue_id: u32) -> Option<u32> {
    if queue_id < GSP_QUEUE_COUNT {
        Some(NV_PGSP_QUEUE_HEAD_0 + queue_id * 8)
    } else {
        None
    }
}

pub const fn msgq_head_reg(queue_id: u32) -> Option<u32> {
    if queue_id < GSP_QUEUE_COUNT {
        Some(NV_PGSP_QUEUE_TAIL_0 + queue_id * 8)
    } else {
        None
    }
}

/// GSP-RM wire protocol ABI version (`R580` = legacy 0x30 XOR-checksum; `R620` = MCTP+NVDM+GMCAPI).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GspAbiVersion {
    R580,
    R620,
}

/// Default GSP-RM ABI for RTX 5090 (`GB202`) / `621.47` Windows baseline.
pub const DEFAULT_GSP_ABI: GspAbiVersion = GspAbiVersion::R620;

/// R620 MCTP/NVDM framing constants (verified against `nvdriver`'s `620.70.06` oracle).
pub const MCTP_MAGIC: u32 = 0x4d43_5450; // "MCTP"
pub const MCTP_MAGIC_SEEN: u32 = 0x5345_454e; // "SEEN"
pub const MCTP_HEADER_VERSION_1: u32 = 0x1;
pub const MCTP_MSG_HEADER_TYPE_VENDOR_PCI: u32 = 0x7e;
pub const MCTP_MSG_HEADER_VENDOR_ID_NV: u32 = 0x10de;
pub const NVDM_TYPE_RM_RPC: u8 = 0x25;
pub const NVDM_TYPE_GMCAPI: u8 = 0x26;
pub const MSG_ELEM_HDR_620_NO_ENC: usize = 0x18;
pub const MSG_ELEM_HDR_620_WITH_ENC: usize = 0x28;
pub const MSG_ELEM_620_ENC_OFFSET: usize = 0x20;
pub const MSG_ELEM_MAX_BYTES: usize = 0x1_0000;
pub const RPC_MAX_LENGTH_620: usize = MSG_ELEM_MAX_BYTES - MSG_ELEM_HDR_620_NO_ENC;
pub const RPC_MAX_LENGTH_620_ENCRYPTED: usize = MSG_ELEM_MAX_BYTES - MSG_ELEM_HDR_620_WITH_ENC;

/// `sizeof(GMCAPI_HEADER)` (`0x28` = 40 bytes).
pub const GMCAPI_HEADER_BYTES: usize = 0x28;
pub const GMCAPI_HEADER_COMMAND_ID_MASK: u32 = 0x00ff_ffff;
pub const GMCAPI_HEADER_COMMAND_FLAGS_RESPONSE: u32 = 0x0100_0000;

pub mod gmcapi_cmd {
    pub const GSP_INIT: u32 = 0x0001_0001;
    pub const EXEC_GENERIC_BOOTLOADER: u32 = 0x0001_0002;
    pub const EXEC_HS_BINARY: u32 = 0x0001_0003;
    pub const GSP_SUSPEND: u32 = 0x0001_0004;
    pub const GSP_RESUME_DONE: u32 = 0x0001_0005;
}

#[inline]
pub const fn mctp_create_transport_header(som: u8, eom: u8, seid: u8, deid: u8, seq: u8) -> u32 {
    (MCTP_HEADER_VERSION_1 & 0xf)
        | (((deid as u32) & 0xff) << 8)
        | (((seid as u32) & 0xff) << 16)
        | (((seq as u32) & 0x3) << 28)
        | (((eom as u32) & 0x1) << 30)
        | (((som as u32) & 0x1) << 31)
}

#[inline]
pub const fn mctp_create_nvdm_header(nvdm_type: u8) -> u32 {
    (MCTP_MSG_HEADER_TYPE_VENDOR_PCI & 0x7f)
        | ((MCTP_MSG_HEADER_VENDOR_ID_NV & 0xffff) << 8)
        | ((nvdm_type as u32) << 24)
}

#[inline]
pub const fn mctp_header_version(hdr: u32) -> u8 {
    (hdr & 0xf) as u8
}

#[inline]
pub const fn nvdm_header_vendor_id(hdr: u32) -> u16 {
    ((hdr >> 8) & 0xffff) as u16
}

#[inline]
pub const fn nvdm_header_type(hdr: u32) -> u8 {
    ((hdr >> 24) & 0xff) as u8
}

/// Core `NV_VGPU_MSG_FUNCTION_*` IDs shared by R580 & R620 GSP-RM.
pub mod func {
    pub const NOP: u32 = 0x00;
    pub const ALLOC_ROOT: u32 = 0x02;
    pub const ALLOC_MEMORY: u32 = 0x04;
    pub const FREE: u32 = 0x0a;
    pub const MAP_MEMORY_DMA: u32 = 0x0e;
    pub const UNMAP_MEMORY_DMA: u32 = 0x0f;
    pub const DUP_OBJECT: u32 = 0x15;
    pub const UNLOADING_GUEST_DRIVER: u32 = 0x2f;
    pub const GET_GSP_STATIC_INFO: u32 = 0x41;
    pub const UPDATE_BAR_PDE: u32 = 0x46;
    pub const CONTINUATION_RECORD: u32 = 0x47;
    pub const GSP_SET_SYSTEM_INFO: u32 = 0x48;
    pub const SET_REGISTRY: u32 = 0x49;
    pub const GSP_INIT_POST_OBJGPU: u32 = 0x4a;
    pub const GSP_RM_CONTROL: u32 = 0x4c;
    pub const GSP_RM_ALLOC: u32 = 0x67;
    pub const NUM_FUNCTIONS_620: u32 = 233;
}

/// Core `NV_VGPU_MSG_EVENT_*` IDs shared by R580 & R620 GSP-RM.
pub mod event {
    pub const FIRST_EVENT: u32 = 0x1000;
    pub const GSP_INIT_DONE: u32 = 0x1001;
    pub const GSP_RUN_CPU_SEQUENCER: u32 = 0x1002;
    pub const POST_EVENT: u32 = 0x1003;
    pub const RC_TRIGGERED: u32 = 0x1004;
    pub const MMU_FAULT_QUEUED: u32 = 0x1005;
    pub const OS_ERROR_LOG: u32 = 0x1006;
    pub const UCODE_LIBOS_PRINT: u32 = 0x100c;
    pub const GSP_POST_NOCAT_RECORD: u32 = 0x1020;
    pub const BIND_BAR2: u32 = 0x1024;
    pub const FORCED_DRIVER_SHUTDOWN: u32 = 0x1025;
    pub const GSP_LOAD_EXEC_GENERIC_BOOTLOADER: u32 = 0x1026;
    pub const GSP_LOAD_EXEC_HS_BINARY: u32 = 0x1027;
    pub const NUM_EVENTS_620: u32 = 0x102e;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BootPhase {
    Reset,
    SystemInfoSent,
    RegistrySent,
    InitDoneReceived,
    StaticInfoReceived,
    Ready,
}

impl BootPhase {
    pub const fn next_outbound_rpc(self) -> Option<u32> {
        match self {
            Self::Reset => Some(func::GSP_SET_SYSTEM_INFO),
            Self::SystemInfoSent => Some(func::SET_REGISTRY),
            Self::RegistrySent => None,
            Self::InitDoneReceived => Some(func::GET_GSP_STATIC_INFO),
            Self::StaticInfoReceived => Some(func::GSP_INIT_POST_OBJGPU),
            Self::Ready => None,
        }
    }

    pub const fn advance(self, msg_id: u32) -> Option<Self> {
        match (self, msg_id) {
            (Self::Reset, func::GSP_SET_SYSTEM_INFO) => Some(Self::SystemInfoSent),
            (Self::SystemInfoSent, func::SET_REGISTRY) => Some(Self::RegistrySent),
            (Self::RegistrySent, event::GSP_INIT_DONE) => Some(Self::InitDoneReceived),
            (Self::InitDoneReceived, func::GET_GSP_STATIC_INFO) => Some(Self::StaticInfoReceived),
            (Self::StaticInfoReceived, func::GSP_INIT_POST_OBJGPU) => Some(Self::Ready),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    BufferTooSmall,
    BadVersion,
    BadSignature,
    BadLength,
    BadChecksum,
    StaleMessage,
}

/// Exact 32-byte `rpc_message_header_v`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RpcHeader {
    pub header_version: u32,
    pub signature: u32,
    pub length: u32,
    pub function: u32,
    pub rpc_result: u32,
    pub rpc_result_private: u32,
    pub sequence: u32,
    pub cpu_rm_gfid: u32,
}

impl RpcHeader {
    pub const fn request(function: u32, payload_bytes: u32, sequence: u32, gfid: u32) -> Self {
        Self {
            header_version: RPC_HEADER_VERSION,
            signature: RPC_SIGNATURE,
            length: payload_bytes.saturating_add(RPC_HEADER_BYTES as u32),
            function,
            rpc_result: RPC_RESULT_SENTINEL,
            rpc_result_private: RPC_RESULT_SENTINEL,
            sequence,
            cpu_rm_gfid: gfid,
        }
    }

    pub fn encode(&self, out: &mut [u8]) -> Result<(), Error> {
        if out.len() < RPC_HEADER_BYTES {
            return Err(Error::BufferTooSmall);
        }
        out[0..4].copy_from_slice(&self.header_version.to_le_bytes());
        out[4..8].copy_from_slice(&self.signature.to_le_bytes());
        out[8..12].copy_from_slice(&self.length.to_le_bytes());
        out[12..16].copy_from_slice(&self.function.to_le_bytes());
        out[16..20].copy_from_slice(&self.rpc_result.to_le_bytes());
        out[20..24].copy_from_slice(&self.rpc_result_private.to_le_bytes());
        out[24..28].copy_from_slice(&self.sequence.to_le_bytes());
        out[28..32].copy_from_slice(&self.cpu_rm_gfid.to_le_bytes());
        Ok(())
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, Error> {
        if bytes.len() < RPC_HEADER_BYTES {
            return Err(Error::BufferTooSmall);
        }
        let rd =
            |o: usize| u32::from_le_bytes([bytes[o], bytes[o + 1], bytes[o + 2], bytes[o + 3]]);
        let hdr = Self {
            header_version: rd(0),
            signature: rd(4),
            length: rd(8),
            function: rd(12),
            rpc_result: rd(16),
            rpc_result_private: rd(20),
            sequence: rd(24),
            cpu_rm_gfid: rd(28),
        };
        if hdr.header_version != RPC_HEADER_VERSION {
            return Err(Error::BadVersion);
        }
        if hdr.signature != RPC_SIGNATURE {
            return Err(Error::BadSignature);
        }
        if (hdr.length as usize) < RPC_HEADER_BYTES {
            return Err(Error::BadLength);
        }
        Ok(hdr)
    }

    pub const fn status(&self) -> NvStatus {
        NvStatus(self.rpc_result)
    }
}

/// 40-byte R620 `GMCAPI_HEADER`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GmcApiHeader {
    pub command: u32,
    pub size: u32,
    pub sequence: u64,
    pub param: u32,
}

impl GmcApiHeader {
    pub const fn request(command: u32, size: u32, sequence: u64, max_response_size: u32) -> Self {
        Self {
            command: command & GMCAPI_HEADER_COMMAND_ID_MASK,
            size,
            sequence,
            param: max_response_size,
        }
    }

    pub const fn response(command: u32, size: u32, sequence: u64, status: u32) -> Self {
        Self {
            command: (command & GMCAPI_HEADER_COMMAND_ID_MASK)
                | GMCAPI_HEADER_COMMAND_FLAGS_RESPONSE,
            size,
            sequence,
            param: status,
        }
    }

    pub const fn is_response(&self) -> bool {
        (self.command & GMCAPI_HEADER_COMMAND_FLAGS_RESPONSE) != 0
    }

    pub const fn command_id(&self) -> u32 {
        self.command & GMCAPI_HEADER_COMMAND_ID_MASK
    }

    pub fn encode(&self, out: &mut [u8]) -> Result<(), Error> {
        if out.len() < GMCAPI_HEADER_BYTES {
            return Err(Error::BufferTooSmall);
        }
        out[0x00..0x04].copy_from_slice(&self.command.to_le_bytes());
        out[0x04..0x08].copy_from_slice(&self.size.to_le_bytes());
        out[0x08..0x10].copy_from_slice(&self.sequence.to_le_bytes());
        out[0x10..0x14].copy_from_slice(&self.param.to_le_bytes());
        out[0x14..GMCAPI_HEADER_BYTES].fill(0);
        Ok(())
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, Error> {
        if bytes.len() < GMCAPI_HEADER_BYTES {
            return Err(Error::BufferTooSmall);
        }
        Ok(Self {
            command: u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
            size: u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]),
            sequence: u64::from_le_bytes([
                bytes[8], bytes[9], bytes[10], bytes[11], bytes[12], bytes[13], bytes[14],
                bytes[15],
            ]),
            param: u32::from_le_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]),
        })
    }
}

/// 32-bit folded 64-bit XOR checksum used by R580 `GSP_MSG_QUEUE_ELEMENT`.
pub fn message_checksum(bytes: &[u8]) -> u32 {
    let mut acc = 0u64;
    let (chunks, rem) = bytes.as_chunks::<8>();
    for chunk in chunks {
        acc ^= u64::from_le_bytes(*chunk);
    }
    if !rem.is_empty() {
        let mut tail = 0u64;
        for (i, &b) in rem.iter().enumerate() {
            tail |= u64::from(b) << (i * 8);
        }
        acc ^= tail;
    }
    (acc as u32) ^ ((acc >> 32) as u32)
}

/// Packs an R620 MCTP+NVDM `GSP_MSG_QUEUE_ELEMENT` frame carrying a vGPU RPC.
pub fn pack_message_620(
    frame: &mut [u8],
    nvdm_type: u8,
    rpc: &RpcHeader,
    payload: &[u8],
    encrypted: bool,
    auth_tag: Option<&[u8; 16]>,
) -> Result<(usize, u32), Error> {
    let hdr_bytes = if encrypted {
        MSG_ELEM_HDR_620_WITH_ENC
    } else {
        MSG_ELEM_HDR_620_NO_ENC
    };
    let rpc_len = rpc.length as usize;
    let rpc_max = if encrypted {
        RPC_MAX_LENGTH_620_ENCRYPTED
    } else {
        RPC_MAX_LENGTH_620
    };
    if !(RPC_HEADER_BYTES..=rpc_max).contains(&rpc_len) {
        return Err(Error::BadLength);
    }
    if rpc_len != RPC_HEADER_BYTES + payload.len() {
        return Err(Error::BufferTooSmall);
    }
    let total = hdr_bytes.checked_add(rpc_len).ok_or(Error::BadLength)?;
    let elem_count = total.div_ceil(MSG_PAGE_BYTES) as u32;
    let mctp_payload_size = if encrypted {
        (elem_count as usize) * MSG_PAGE_BYTES
    } else {
        total
    };
    if frame.len() < total {
        return Err(Error::BufferTooSmall);
    }
    frame[..hdr_bytes].fill(0);
    frame[0x00..0x04].copy_from_slice(&MCTP_MAGIC.to_le_bytes());
    frame[0x04..0x08].copy_from_slice(&(mctp_payload_size as u32).to_le_bytes());
    frame[0x08..0x0c].copy_from_slice(&mctp_create_transport_header(1, 1, 0, 0, 0).to_le_bytes());
    frame[0x0c..0x10].copy_from_slice(&mctp_create_nvdm_header(nvdm_type).to_le_bytes());
    if encrypted {
        if let Some(tag) = auth_tag {
            frame[0x10..0x20].copy_from_slice(tag);
        }
        frame[0x20..0x24].copy_from_slice(&(rpc_len as u32).to_le_bytes());
    } else {
        frame[0x10..0x14].copy_from_slice(&(rpc_len as u32).to_le_bytes());
    }
    rpc.encode(&mut frame[hdr_bytes..hdr_bytes + RPC_HEADER_BYTES])?;
    frame[hdr_bytes + RPC_HEADER_BYTES..total].copy_from_slice(payload);
    Ok((total, elem_count))
}

/// Validates and unpacks an R620 MCTP+NVDM `GSP_MSG_QUEUE_ELEMENT` frame.
pub fn unpack_message_620(frame: &[u8], encrypted: bool) -> Result<(u8, RpcHeader, &[u8]), Error> {
    let hdr_bytes = if encrypted {
        MSG_ELEM_HDR_620_WITH_ENC
    } else {
        MSG_ELEM_HDR_620_NO_ENC
    };
    if frame.len() < hdr_bytes + RPC_HEADER_BYTES {
        return Err(Error::BufferTooSmall);
    }
    let magic = u32::from_le_bytes([frame[0], frame[1], frame[2], frame[3]]);
    if magic == MCTP_MAGIC_SEEN {
        return Err(Error::StaleMessage);
    }
    if magic != MCTP_MAGIC {
        return Err(Error::BadSignature);
    }
    let mctp_payload_size = u32::from_le_bytes([frame[4], frame[5], frame[6], frame[7]]) as usize;
    let mctp_hdr = u32::from_le_bytes([frame[8], frame[9], frame[10], frame[11]]);
    let nvdm_hdr = u32::from_le_bytes([frame[12], frame[13], frame[14], frame[15]]);
    if mctp_header_version(mctp_hdr) != MCTP_HEADER_VERSION_1 as u8 {
        return Err(Error::BadVersion);
    }
    if nvdm_header_vendor_id(nvdm_hdr) != MCTP_MSG_HEADER_VENDOR_ID_NV as u16 {
        return Err(Error::BadSignature);
    }
    if mctp_payload_size < hdr_bytes || mctp_payload_size > frame.len() {
        return Err(Error::BadLength);
    }
    let nvdm_size_off = if encrypted { 0x20 } else { 0x10 };
    let nvdm_size = u32::from_le_bytes([
        frame[nvdm_size_off],
        frame[nvdm_size_off + 1],
        frame[nvdm_size_off + 2],
        frame[nvdm_size_off + 3],
    ]) as usize;
    let rpc = RpcHeader::decode(&frame[hdr_bytes..])?;
    let rpc_len = rpc.length as usize;
    let rpc_max = if encrypted {
        RPC_MAX_LENGTH_620_ENCRYPTED
    } else {
        RPC_MAX_LENGTH_620
    };
    if !(RPC_HEADER_BYTES..=rpc_max).contains(&rpc_len) || rpc_len > nvdm_size {
        return Err(Error::BadLength);
    }
    let total = hdr_bytes.checked_add(rpc_len).ok_or(Error::BadLength)?;
    if total > frame.len() {
        return Err(Error::BadLength);
    }
    Ok((
        nvdm_header_type(nvdm_hdr),
        rpc,
        &frame[hdr_bytes + RPC_HEADER_BYTES..total],
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn r620_mctp_nvdm_roundtrip_and_boot_phase() {
        let mut frame = [0u8; 256];
        let payload = [0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88];
        let rpc = RpcHeader::request(func::GSP_SET_SYSTEM_INFO, payload.len() as u32, 7, 0);
        let (total, elems) =
            pack_message_620(&mut frame, NVDM_TYPE_RM_RPC, &rpc, &payload, false, None).unwrap();
        assert_eq!(total, MSG_ELEM_HDR_620_NO_ENC + RPC_HEADER_BYTES + 8);
        assert_eq!(elems, 1);

        let (nvdm_type, decoded_rpc, decoded_payload) = unpack_message_620(&frame, false).unwrap();
        assert_eq!(nvdm_type, NVDM_TYPE_RM_RPC);
        assert_eq!(decoded_rpc, rpc);
        assert_eq!(decoded_payload, &payload);

        // Stale "SEEN" rejection
        frame[0..4].copy_from_slice(&MCTP_MAGIC_SEEN.to_le_bytes());
        assert_eq!(unpack_message_620(&frame, false), Err(Error::StaleMessage));

        // Boot phase progression
        let mut phase = BootPhase::Reset;
        for step in [
            func::GSP_SET_SYSTEM_INFO,
            func::SET_REGISTRY,
            event::GSP_INIT_DONE,
            func::GET_GSP_STATIC_INFO,
            func::GSP_INIT_POST_OBJGPU,
        ] {
            phase = phase.advance(step).unwrap();
        }
        assert_eq!(phase, BootPhase::Ready);

        // GMCAPI header roundtrip
        let mut gbuf = [0u8; GMCAPI_HEADER_BYTES];
        let g = GmcApiHeader::request(gmcapi_cmd::GSP_INIT, 0x40, 1, 0x100);
        g.encode(&mut gbuf).unwrap();
        let g2 = GmcApiHeader::decode(&gbuf).unwrap();
        assert_eq!(g2, g);
        assert!(!g2.is_response());
        assert_eq!(g2.command_id(), gmcapi_cmd::GSP_INIT);

        // Doorbell register offsets
        assert_eq!(cmdq_head_reg(0), Some(0x0011_0c00));
        assert_eq!(msgq_head_reg(0), Some(0x0011_0c80));
        assert_eq!(cmdq_head_reg(8), None);
    }
}
