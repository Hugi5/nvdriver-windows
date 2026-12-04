//! Pure `#![no_std]` GA10x/TU10x/AD10x/GB20x GSP-RM boot layout helpers:
//! BAR1 identity extent, GR main-context sizing, VBIOS FWSEC locator, and LIBOS2/3 args.
//!
//! Ported from `nvdriver/src/nvidia/src/gpu/ga10x_gsp.rs` (`#![no_std]`, `#![forbid(unsafe_code)]`).

use crate::gpu::chip_arch::ArchFamily;
use crate::gpu::gsp_boot::{
    LibosMemoryRegionInitArgument, LibosMemoryRegionKind, LibosMemoryRegionLoc,
};

pub const GSP_PAGE: u64 = 0x1000;
/// Span covered by one BAR1 PD0 page: 256 PTEs of 2 MiB = 512 MiB.
pub const BAR1_PD0_SPAN: u64 = 512 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayoutError {
    Truncated,
    BadMagic,
    Unsupported,
    NotFound,
    BadLayout,
}

pub const fn is_turing(family: ArchFamily) -> bool {
    matches!(family, ArchFamily::Turing)
}

pub const fn align_up(v: u64, a: u64) -> u64 {
    (v + a - 1) & !(a - 1)
}

pub const fn align_down(v: u64, a: u64) -> u64 {
    v & !(a - 1)
}

/// Computes the 1:1 BAR1 video-memory identity window `(bytes, pd0_pages)` capped at 512 GiB.
pub const fn bar1_identity_extent(bar1_size: u64, fb_length: u64) -> Option<(u64, usize)> {
    let fb = align_up(fb_length, BAR1_PD0_SPAN);
    let len = if bar1_size < fb { bar1_size } else { fb };
    if len == 0 || len > (512 << 30) {
        return None;
    }
    Some((len, len.div_ceil(BAR1_PD0_SPAN) as usize))
}

/// Computes the main GR context buffer size (`kgraphicsGetMainCtxBufferSize_IMPL`).
pub const fn main_ctx_buffer_size(base_size: u32, max_subctx: u32, per_subctx_header: bool) -> u64 {
    let base = base_size as u64;
    if per_subctx_header {
        align_up(base, GSP_PAGE) + ((max_subctx as u64) << 12)
    } else {
        base
    }
}

/// Packed `LIBOS_MEMORY_REGION_INIT_ARGUMENTS` table (up to 6 entries: `LOGINIT`, `LOGINTR`,
/// `LOGRM`, `CMDQ`, `MSGQ`, `RMARGS`) matching GSP-RM LibOS3 handoff layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LibosInitArgsTable {
    pub count: usize,
    pub entries: [LibosMemoryRegionInitArgument; 6],
}

impl LibosInitArgsTable {
    pub const fn empty() -> Self {
        let z = LibosMemoryRegionInitArgument {
            id8: 0,
            pa: 0,
            size: 0,
            kind: 0,
            loc: 0,
            reserved: [0; 6],
        };
        Self {
            count: 0,
            entries: [z; 6],
        }
    }

    pub fn push(&mut self, entry: LibosMemoryRegionInitArgument) -> Result<(), LayoutError> {
        if self.count >= self.entries.len() {
            return Err(LayoutError::BadLayout);
        }
        self.entries[self.count] = entry;
        self.count += 1;
        Ok(())
    }

    /// Serializes all populated `LibosMemoryRegionInitArgument` entries (`32` bytes each) into `out`.
    pub fn write_le_bytes(&self, out: &mut [u8]) -> Result<usize, LayoutError> {
        let total = self.count * 32;
        if out.len() < total {
            return Err(LayoutError::Truncated);
        }
        for (i, e) in self.entries.iter().enumerate().take(self.count) {
            let base = i * 32;
            out[base..base + 8].copy_from_slice(&e.id8.to_le_bytes());
            out[base + 8..base + 16].copy_from_slice(&e.pa.to_le_bytes());
            out[base + 16..base + 24].copy_from_slice(&e.size.to_le_bytes());
            out[base + 24] = e.kind;
            out[base + 25] = e.loc;
            out[base + 26..base + 32].copy_from_slice(&e.reserved);
        }
        Ok(total)
    }
}

/// Builds the canonical `LOGINIT` / `LOGINTR` / `LOGRM` / `CMDQ` / `MSGQ` LibOS3 init-args table.
pub fn build_libos3_args(
    log_init_pa: u64,
    log_intr_pa: u64,
    log_rm_pa: u64,
    log_size: u64,
    cmdq_pa: u64,
    msgq_pa: u64,
    queue_size: u64,
) -> LibosInitArgsTable {
    let mut table = LibosInitArgsTable::empty();
    let _ = table.push(LibosMemoryRegionInitArgument::new(
        *b"LOGINIT\0",
        log_init_pa,
        log_size,
        LibosMemoryRegionKind::Contiguous,
        LibosMemoryRegionLoc::Sysmem,
    ));
    let _ = table.push(LibosMemoryRegionInitArgument::new(
        *b"LOGINTR\0",
        log_intr_pa,
        log_size,
        LibosMemoryRegionKind::Contiguous,
        LibosMemoryRegionLoc::Sysmem,
    ));
    let _ = table.push(LibosMemoryRegionInitArgument::new(
        *b"LOGRM\0\0\0",
        log_rm_pa,
        log_size,
        LibosMemoryRegionKind::Contiguous,
        LibosMemoryRegionLoc::Sysmem,
    ));
    let _ = table.push(LibosMemoryRegionInitArgument::new(
        *b"CMDQ\0\0\0\0",
        cmdq_pa,
        queue_size,
        LibosMemoryRegionKind::Contiguous,
        LibosMemoryRegionLoc::Sysmem,
    ));
    let _ = table.push(LibosMemoryRegionInitArgument::new(
        *b"MSGQ\0\0\0\0",
        msgq_pa,
        queue_size,
        LibosMemoryRegionKind::Contiguous,
        LibosMemoryRegionLoc::Sysmem,
    ));
    table
}

/// Locates the PCI expansion ROM signature (`0xAA55`) and BIT (`"BIT\0"`) header in a VBIOS slice.
pub fn find_vbios_bit_offset(vbios: &[u8]) -> Result<usize, LayoutError> {
    if vbios.len() < 0x100 || vbios[0] != 0x55 || vbios[1] != 0xAA {
        return Err(LayoutError::BadMagic);
    }
    let scan_limit = vbios.len().min(0x10000);
    let mut i = 2usize;
    while i + 6 <= scan_limit {
        if vbios[i] == 0xFF
            && vbios[i + 1] == 0xB8
            && vbios[i + 2] == b'B'
            && vbios[i + 3] == b'I'
            && vbios[i + 4] == b'T'
            && vbios[i + 5] == 0x00
        {
            return Ok(i);
        }
        i += 1;
    }
    Err(LayoutError::NotFound)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bar1_extent_main_ctx_and_libos3_args_match_expected() {
        // 32 GiB RTX 5090 with Resizable BAR enabled (32 GiB BAR1): 64 PD0 pages.
        assert_eq!(
            bar1_identity_extent(32u64 << 30, 32u64 << 30),
            Some((32u64 << 30, 64))
        );
        // 256 MiB non-ReBAR BAR1 -> 1 partial PD0 page.
        assert_eq!(
            bar1_identity_extent(256u64 << 20, 32u64 << 30),
            Some((256u64 << 20, 1))
        );
        assert_eq!(
            main_ctx_buffer_size(0x12340, 64, true),
            0x13000 + (64 << 12)
        );

        let tbl = build_libos3_args(0x1000, 0x2000, 0x3000, 0x10000, 0x40000, 0x50000, 0x10000);
        assert_eq!(tbl.count, 5);
        let mut raw = [0u8; 256];
        let written = tbl.write_le_bytes(&mut raw).unwrap();
        assert_eq!(written, 160);
        assert_eq!(
            u64::from_le_bytes(raw[0..8].try_into().unwrap()),
            crate::gpu::gsp_boot::encode_libos_id8(b"LOGINIT")
        );
        assert_eq!(u64::from_le_bytes(raw[8..16].try_into().unwrap()), 0x1000);
    }
}
