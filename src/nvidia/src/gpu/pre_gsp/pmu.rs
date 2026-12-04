//! Pre-GSP LS PMU boot and DMEM bootstrap INIT message parser
//! (aligned with `nvdriver/src/nvidia/src/gpu/pmu_init.rs`).
#![forbid(unsafe_code)]

use super::falcon::{FalconUnit, PMU_BASE};
use crate::gpu::MmioAccess;
use nv_win_abi::NvStatus;

pub const PMU_INIT_UNIT: u8 = 0x0f;
pub const PMU_INIT_MIN_LEN: usize = 4 + 0x23;
pub const PMU_QUEUE_HEAD0: u32 = PMU_BASE + 0x04a0;
pub const PMU_QUEUE_TAIL0: u32 = PMU_BASE + 0x04b0;
pub const PMU_MSGQ_HEAD: u32 = PMU_BASE + 0x04c8;
pub const PMU_MSGQ_TAIL: u32 = PMU_BASE + 0x04cc;

/// Decoded PMU queue descriptor from the PMU INIT message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PmuQueueDesc {
    pub index: u8,
    pub dmem_offset: u32,
    pub size_bytes: u32,
}

/// Decoded PMU bootstrap state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PmuInitState {
    pub queues: [PmuQueueDesc; 3],
    pub acknowledged: bool,
    pub msgq_tail: u32,
}

/// Starts LS PMU and validates a 39-byte (`0x0f` unit) PMU INIT DMEM message frame.
pub fn boot_and_parse_pmu_init(
    mmio: &mut impl MmioAccess,
    init_frame: &[u8],
) -> Result<PmuInitState, NvStatus> {
    if init_frame.len() < PMU_INIT_MIN_LEN {
        return Err(NvStatus::INVALID_ARGUMENT);
    }
    let unit = init_frame[0];
    let frame_len = usize::from(init_frame[1]);
    if unit != PMU_INIT_UNIT || frame_len < PMU_INIT_MIN_LEN || frame_len > init_frame.len() {
        return Err(NvStatus::INVALID_ARGUMENT);
    }

    // Start LS PMU (does not halt: enters RTOS event loop).
    let _ = FalconUnit::PMU.start(mmio, 0, false, 1)?;

    // Parse 3 standard queues (HPQ, LPQ, MSGQ) at fixed offsets inside the INIT payload.
    let mut queues = [PmuQueueDesc {
        index: 0,
        dmem_offset: 0,
        size_bytes: 0,
    }; 3];
    for (i, q) in queues.iter_mut().enumerate() {
        let base = 8 + i * 8;
        let off = u32::from_le_bytes([
            init_frame[base],
            init_frame[base + 1],
            init_frame[base + 2],
            init_frame[base + 3],
        ]);
        let sz = u32::from_le_bytes([
            init_frame[base + 4],
            init_frame[base + 5],
            init_frame[base + 6],
            init_frame[base + 7],
        ]);
        *q = PmuQueueDesc {
            index: i as u8,
            dmem_offset: off,
            size_bytes: sz,
        };
    }

    let aligned_tail = (frame_len as u32).next_multiple_of(4);
    mmio.write32(PMU_MSGQ_TAIL, aligned_tail);

    Ok(PmuInitState {
        queues,
        acknowledged: true,
        msgq_tail: aligned_tail,
    })
}

/// Builds a valid synthetic PMU INIT message frame for offline tests.
pub fn encode_pmu_init_frame(out: &mut [u8; 40], hpq_off: u32, lpq_off: u32, msgq_off: u32) {
    out.fill(0);
    out[0] = PMU_INIT_UNIT;
    out[1] = PMU_INIT_MIN_LEN as u8;
    let offs = [hpq_off, lpq_off, msgq_off];
    for (i, &off) in offs.iter().enumerate() {
        let b = 8 + i * 8;
        out[b..b + 4].copy_from_slice(&off.to_le_bytes());
        out[b + 4..b + 8].copy_from_slice(&0x100u32.to_le_bytes());
    }
}
