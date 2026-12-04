//! Clean-room RM escape dispatcher scaffold for Windows `DxgkDdiEscape`.
//! Mirrors `nvdriver/src/nvidia/src/rmapi.rs` with zero unsafe code.

use crate::gpu::ProbedIdentity;
use nv_win_abi::wddm::{EscapeHeader, NativeEscapeOp, NVWIN_ESCAPE_MAGIC};
use nv_win_abi::{NvStatus, Wire, DRIVER_VERSION};

/// Dispatches an internal `nvdriver-windows` escape buffer in-place.
///
/// Stock NVIDIA `nvcuda64.dll` private `D3DKMTEscape` framing will be added alongside
/// this router once its exact header/opcode layout is verified via REA on `621.47`.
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
    use super::*;
    use crate::gpu::chip_arch::{ArchFamily, BootId};
    use crate::gpu::gsp_boot::GspAbiVersion;

    #[test]
    fn dispatches_version_and_chip_identity() {
        let mut buf = [0u8; 64];
        EscapeHeader {
            magic: NVWIN_ESCAPE_MAGIC,
            op: NativeEscapeOp::QueryVersion as u32,
            payload_size: 0,
            status: 0,
        }
        .encode(&mut buf[..EscapeHeader::SIZE])
        .unwrap();

        let len = dispatch_native_escape(None, &mut buf).unwrap();
        assert_eq!(len, EscapeHeader::SIZE + DRIVER_VERSION.len());
        assert_eq!(&buf[EscapeHeader::SIZE..len], DRIVER_VERSION);

        let boot42 = (0x1b2 << 20) | (0xa << 16) | (0x1 << 12);
        let id = ProbedIdentity {
            boot0: 0,
            boot42,
            boot_id: BootId::decode(0, boot42),
            arch_family: ArchFamily::Blackwell2,
            gsp_abi: GspAbiVersion::R620,
            gsp_firmware: Some("gsp_ga10x.bin"),
        };

        let mut id_buf = [0u8; 32];
        EscapeHeader {
            magic: NVWIN_ESCAPE_MAGIC,
            op: NativeEscapeOp::QueryChipIdentity as u32,
            payload_size: 0,
            status: 0,
        }
        .encode(&mut id_buf[..EscapeHeader::SIZE])
        .unwrap();

        let n = dispatch_native_escape(Some(id), &mut id_buf).unwrap();
        assert_eq!(n, 32);
        let chip_id = u32::from_le_bytes(id_buf[24..28].try_into().unwrap());
        assert_eq!(chip_id, 0x1b2);
    }
}
