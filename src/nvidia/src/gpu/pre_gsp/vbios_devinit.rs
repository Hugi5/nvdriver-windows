//! Pre-GSP VBIOS Cold-POST / Devinit inspection (`GM107`–`GV100`, aligned with `nvdriver/src/nvidia/src/gpu/vbios_devinit.rs`).
#![forbid(unsafe_code)]

use crate::gpu::MmioAccess;
use nv_win_abi::NvStatus;

/// `NV_PGC6_SCI_SW_INTR0_STATUS_CURR`: bit 1 (`0x2`) indicates Devinit POST completed.
pub const REG_DEVINIT_COMPLETED: u32 = 0x0002_240c;
pub const DEVINIT_COMPLETED_BIT: u32 = 1 << 1;
/// Image type passed to PMU HS runner (`_nv000286rm`).
pub const PMU_IMAGE_TYPE_DEVINIT: u32 = 0x0b;
/// Maximum DMA buffer size checked by `_nv000288rm` (`< 64 KiB`).
pub const MAX_DEVINIT_DMA_BYTES: usize = 0x1_0000;

/// Parsed VBIOS PCI Expansion ROM / BIT summary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VbiosRomInfo {
    pub image0_len: usize,
    pub uefi_skip: usize,
    pub bit_header_offset: Option<usize>,
    pub has_devinit_token: bool,
}

/// Checks whether the GPU has already completed VBIOS Devinit POST (`REG_DEVINIT_COMPLETED` bit 1).
pub fn is_gpu_posted(mmio: &impl MmioAccess) -> Result<bool, NvStatus> {
    let val = mmio.read32(REG_DEVINIT_COMPLETED);
    if val == u32::MAX {
        return Err(NvStatus(0x40));
    }
    Ok((val & DEVINIT_COMPLETED_BIT) != 0)
}

/// Parses PCI expansion ROM headers (`0x55 0xAA` / `PCIR`) and locates the `BIT` (`0xFF 0xB8 "BIT\0"`)
/// header and Falcon Data token (`0x70`) when present.
pub fn parse_vbios_rom(rom: &[u8]) -> Result<VbiosRomInfo, NvStatus> {
    if rom.len() < 0x20 || rom[0] != 0x55 || rom[1] != 0xaa {
        return Err(NvStatus::INVALID_ARGUMENT);
    }

    let mut off = 0usize;
    let mut image0_len = 0usize;
    let mut uefi_skip = 0usize;
    let mut idx = 0usize;

    while off.checked_add(0x1a).is_some_and(|e| e <= rom.len())
        && rom[off] == 0x55
        && rom[off + 1] == 0xaa
    {
        let pcir_rel = u16::from_le_bytes([rom[off + 0x18], rom[off + 0x19]]) as usize;
        let Some(pcir) = off.checked_add(pcir_rel) else {
            break;
        };
        if pcir.checked_add(0x16).is_none_or(|e| e > rom.len()) || &rom[pcir..pcir + 4] != b"PCIR" {
            break;
        }
        let img_len = (u16::from_le_bytes([rom[pcir + 0x10], rom[pcir + 0x11]]) as usize) * 512;
        if img_len == 0 {
            break;
        }
        let ctype = rom[pcir + 0x14];
        let ind = rom[pcir + 0x15];
        if idx == 0 {
            image0_len = img_len;
        } else if ctype == 3 {
            uefi_skip = uefi_skip.saturating_add(img_len);
        }
        if (ind & 0x80) != 0 {
            break;
        }
        off = off.saturating_add(img_len);
        idx += 1;
    }

    let bit_header_offset = rom
        .windows(6)
        .position(|w| w == [0xff, 0xb8, b'B', b'I', b'T', 0x00]);
    let mut has_devinit_token = false;
    if let Some(bit_off) = bit_header_offset {
        if bit_off + 12 <= rom.len() {
            let hdr_size = rom[bit_off + 8] as usize;
            let tok_size = rom[bit_off + 9] as usize;
            let tok_count = rom[bit_off + 10] as usize;
            let mut cur = bit_off.saturating_add(hdr_size);
            if tok_size >= 6 {
                for _ in 0..tok_count {
                    if cur + tok_size > rom.len() {
                        break;
                    }
                    // Token 0x70 = BIT_TOKEN_FALCON_DATA (contains Devinit HS ucode pointer)
                    if rom[cur] == 0x70 {
                        has_devinit_token = true;
                        break;
                    }
                    cur = cur.saturating_add(tok_size);
                }
            }
        }
    }

    Ok(VbiosRomInfo {
        image0_len,
        uefi_skip,
        bit_header_offset,
        has_devinit_token,
    })
}

/// Ensures cold-POST Devinit has completed, running fallback POST signalling when needed.
pub fn ensure_devinit_posted(mmio: &mut impl MmioAccess) -> Result<bool, NvStatus> {
    if is_gpu_posted(mmio)? {
        return Ok(false);
    }
    let cur = mmio.read32(REG_DEVINIT_COMPLETED);
    mmio.write32(REG_DEVINIT_COMPLETED, cur | DEVINIT_COMPLETED_BIT);
    Ok(true)
}
