//! NonPagedPool live GSP-RM DMA session (`shm` cmdq/msgq, Radix3, WPR2, LibOS3, FSP CoT,
//! CPU sequencer, and clean teardown) for `DxgkDdiStartDevice` and `DxgkDdiStopDevice`.

use crate::dma::{DmaAllocation, DEFAULT_DMA_MAX_PHYS};
use crate::firmware::{
    load_driver_store_bootloader_gb202, load_driver_store_fmc_gb202, load_driver_store_gsp,
};
use crate::klog;
use crate::nt::{
    ExAllocatePool2, ExFreePoolWithTag, KeDelayExecutionThread, KeQueryUnbiasedInterruptTime,
    NVWIN_POOL_TAG, POOL_FLAG_NON_PAGED,
};
use crate::pci::MappedBar0;
use core::mem::size_of;
use core::ptr;
use nv_win_abi::wddm::PciResourceBar;
use nv_win_abi::NvStatus;
use nv_win_core::gpu::chip_arch::ArchFamily;
use nv_win_core::gpu::fsp::{self, COT_PACKET_BYTES, FRTS_BYTES};
use nv_win_core::gpu::ga10x_gsp::{
    align_up, build_libos3_rmargs_r620, parse_riscv_bootloader, write_log_ptes, Queues, GSP_PAGE,
    LIBOS_LOG_BYTES,
};
use nv_win_core::gpu::gsp_boot::{
    calculate_wpr_heap_size, init_wpr_meta_gh100, poll_gh100_bcr_boot_done, Gh100WprInputs,
    GspRadix3Layout, PageRun, GB20X_HEAP_EXTRA_BYTES, GB20X_NON_WPR_HEAP_SIZE, GB20X_PMU_RESERVED,
    NV_PFB_PRI_MMU_WPR2_ADDR_HI, NV_PFB_PRI_MMU_WPR2_ADDR_LO, NV_PGSP_FALCON_HWCFG2,
    NV_PGSP_FALCON_MAILBOX0, NV_PGSP_FALCON_MAILBOX1, NV_PGSP_FALCON_OS, NV_PGSP_RISCV_CPUCTL,
    RISCV_CPUCTL_ACTIVE, RISCV_CPUCTL_HALTED,
};
use nv_win_core::gpu::gsp_image::GspElfImage;
use nv_win_core::gpu::gsp_live::{ConfidentialComputeState, LibosLogCursor};
use nv_win_core::gpu::gsp_rpc::{
    event, func, pack_message_620, pack_unlock_registry, unpack_message_620, BootPhase,
    GspStaticConfigInfo, GspSystemInfo, GspUnlockRegistryConfig, RpcHeader,
    GSP_SET_SYSTEM_INFO_BYTES, MSG_ELEM_HDR_620_NO_ENC, MSG_PAGE_BYTES, NVDM_TYPE_RM_RPC,
    NV_PGSP_QUEUE_HEAD_0, RPC_HEADER_BYTES,
};
use nv_win_core::gpu::gsp_sequencer::{self, SequencerHost, REG_SAVE_AREA_LEN};
use nv_win_core::gpu::{MmioAccess, ProbedIdentity};
use nv_win_core::rmapi::{dispatch_escape_with_gsp, RmServer};

/// Per-queue shared memory size (`256 KiB` = 1 header page + 63 ring pages of 4 KiB).
const GSP_QUEUE_BYTES: u64 = 0x4_0000;
/// Maximum coherent DMA chunks for `.fwimage` (`24 * 1 MiB = 24 MiB` > 18 MiB `gsp_ga10x.bin`).
const MAX_IMAGE_RUNS: usize = 24;
const IMAGE_RUN_BYTES: usize = 0x10_0000;
/// Maximum single R620 RPC element size staged in NonPagedPool scratch (16 KiB = 4 pages).
const SCRATCH_BYTES: usize = 4 * MSG_PAGE_BYTES;
/// `NV_USABLE_FB_SIZE_IN_MB` register (`kmemsysReadUsableFbSize_GA102`).
const NV_USABLE_FB_SIZE_IN_MB: u32 = 0x0011_83a4;
/// R620 `GET_GSP_STATIC_INFO` (`0x41`) payload size observed in `621.01` `nvlddmkm.sys` (`0x1402fad26`).
const GET_GSP_STATIC_INFO_REQ_BYTES: usize = 0x650;

/// Sleeps for `us` microseconds at `PASSIVE_LEVEL` using `ntoskrnl.exe!KeDelayExecutionThread`.
#[inline(never)]
fn sleep_us(us: u64) {
    let ticks_100ns = -((us.max(1) as i64).saturating_mul(10));
    unsafe {
        let _ = KeDelayExecutionThread(0, 0, &ticks_100ns);
    }
}

/// Returns current kernel interrupt time in microseconds (`ntoskrnl.exe!KeQueryUnbiasedInterruptTime`).
#[inline]
fn now_us() -> u64 {
    unsafe { KeQueryUnbiasedInterruptTime() / 10 }
}

/// Volatile byte copy to coherent DMA memory (avoids SIMD/CRT memcpy).
#[inline(never)]
unsafe fn copy_to_dma(dst: *mut u8, src: &[u8]) {
    let mut i = 0usize;
    while i < src.len() {
        unsafe { ptr::write_volatile(dst.add(i), src[i]) };
        i += 1;
    }
}

/// Volatile zero-fill (avoids SIMD/CRT memset).
#[inline(never)]
fn zero_bytes(buf: &mut [u8]) {
    let mut i = 0usize;
    while i < buf.len() {
        buf[i] = 0;
        i += 1;
    }
}

/// Sequencer host for `EVENT_RUN_CPU_SEQUENCER (0x1002)` over live BAR0 MMIO.
struct LiveSequencerHost<'a> {
    bar0: &'a mut MappedBar0,
    saved: [u32; REG_SAVE_AREA_LEN],
}

impl MmioAccess for LiveSequencerHost<'_> {
    fn read32(&self, offset: u32) -> u32 {
        self.bar0.read32(offset)
    }
    fn write32(&mut self, offset: u32, value: u32) {
        self.bar0.write32(offset, value);
    }
}

impl SequencerHost for LiveSequencerHost<'_> {
    fn delay_us(&mut self, us: u32) {
        sleep_us(u64::from(us.min(10_000)));
    }
    fn store_reg(&mut self, index: u32, value: u32) -> Result<(), NvStatus> {
        if (index as usize) >= self.saved.len() {
            return Err(NvStatus::INVALID_ARGUMENT);
        }
        self.saved[index as usize] = value;
        Ok(())
    }
    fn core_op(&mut self, op: u32) -> Result<(), NvStatus> {
        klog::record(b"GspSeqOp", u64::from(op), 0, 0, 0);
        Ok(())
    }
}

/// NonPagedPool-allocated coherent DMA state for an active live `GB202` GSP-RM session.
/// Kept strictly off the kernel stack to preserve `largest_stack <= 1024`.
pub struct GspRuntimeSession {
    pub ready: bool,
    pub fsp_sent: bool,
    pub phase: BootPhase,
    pub queues: Queues,
    pub rpc_seq: u32,
    pub log_cursor: LibosLogCursor,
    pub cc_state: ConfidentialComputeState,
    pub static_info: GspStaticConfigInfo,
    pub shm_dma: Option<DmaAllocation>,
    pub rmargs_dma: Option<DmaAllocation>,
    pub libos_args_dma: Option<DmaAllocation>,
    pub log_init_dma: Option<DmaAllocation>,
    pub log_intr_dma: Option<DmaAllocation>,
    pub log_rm_dma: Option<DmaAllocation>,
    pub radix3_dma: Option<DmaAllocation>,
    pub signature_dma: Option<DmaAllocation>,
    pub bootloader_dma: Option<DmaAllocation>,
    pub wpr_meta_dma: Option<DmaAllocation>,
    pub fmc_dma: Option<DmaAllocation>,
    pub fmc_args_dma: Option<DmaAllocation>,
    pub sysmem_flush_dma: Option<DmaAllocation>,
    pub oom_report_dma: Option<DmaAllocation>,
    pub crash_report_dma: Option<DmaAllocation>,
    pub image_runs: [Option<DmaAllocation>; MAX_IMAGE_RUNS],
    pub image_run_count: usize,
    pub page_runs: [PageRun; MAX_IMAGE_RUNS],
    pub scratch: [u8; SCRATCH_BYTES],
    pub wire_buf: [u8; 2048],
}

impl GspRuntimeSession {
    /// Allocates and zero-initializes a `GspRuntimeSession` in NonPagedPool.
    #[inline(never)]
    pub unsafe fn alloc_uninit() -> *mut Self {
        let raw =
            unsafe { ExAllocatePool2(POOL_FLAG_NON_PAGED, size_of::<Self>(), NVWIN_POOL_TAG) };
        if raw.is_null() {
            return ptr::null_mut();
        }
        let ptr = raw.cast::<Self>();
        unsafe {
            ptr::write_bytes(ptr, 0, 1);
            (*ptr).phase = BootPhase::Reset;
            (*ptr).queues = Queues::new(GSP_QUEUE_BYTES);
            (*ptr).log_cursor = LibosLogCursor::new();
            (*ptr).cc_state = ConfidentialComputeState::new();
            (*ptr).static_info = GspStaticConfigInfo::default();
        }
        ptr
    }

    /// Reads a 32-bit word from `shm_dma` at byte offset `off` with a volatile load.
    #[inline]
    fn shm_rd32(&self, off: u64) -> u32 {
        let Some(shm) = self.shm_dma.as_ref() else {
            return 0;
        };
        if (off as usize) + 4 > shm.size() {
            return 0;
        }
        unsafe { ptr::read_volatile(shm.as_ptr().add(off as usize).cast::<u32>()) }
    }

    /// Writes a 32-bit word into `shm_dma` at byte offset `off` with a volatile store.
    #[inline]
    fn shm_wr32(&mut self, off: u64, val: u32) {
        let Some(shm) = self.shm_dma.as_mut() else {
            return;
        };
        if (off as usize) + 4 > shm.size() {
            return;
        }
        unsafe { ptr::write_volatile(shm.as_mut_ptr().add(off as usize).cast::<u32>(), val) };
    }

    /// Number of occupied 4 KiB pages waiting in `msgq`.
    #[inline]
    pub fn msgq_used(&self) -> u32 {
        let cnt = self.queues.count;
        if cnt == 0 {
            return 0;
        }
        let w = self.shm_rd32(self.queues.msgq_write_ptr()) % cnt;
        let r = self.shm_rd32(self.queues.msgq_read_ptr()) % cnt;
        (w + cnt - r) % cnt
    }

    /// Enqueues one R620 MCTP+NVDM RM RPC into `shm` `cmdq` and optionally rings `NV_PGSP_QUEUE_HEAD_0`.
    #[inline(never)]
    fn push_rpc(
        &mut self,
        bar0: Option<&mut MappedBar0>,
        function: u32,
        payload: &[u8],
    ) -> Result<u32, NvStatus> {
        let seq = self.rpc_seq;
        self.rpc_seq = self.rpc_seq.wrapping_add(1);
        let rpc = RpcHeader::request(function, payload.len() as u32, seq, 0);
        let (total, pages) = pack_message_620(
            &mut self.scratch,
            NVDM_TYPE_RM_RPC,
            &rpc,
            payload,
            false,
            None,
        )
        .map_err(|_| NvStatus::INVALID_ARGUMENT)?;

        let q = self.queues;
        let cnt = q.count;
        let mut wptr = self.shm_rd32(q.cmdq_write_ptr());
        if wptr >= cnt {
            return Err(NvStatus::INVALID_DATA);
        }

        let deadline = now_us().saturating_add(2_000_000);
        loop {
            let rptr = self.shm_rd32(q.cmdq_read_ptr()) % cnt;
            let mut free = rptr + cnt - wptr - 1;
            if free >= cnt {
                free -= cnt;
            }
            if free >= pages {
                break;
            }
            if now_us() >= deadline {
                return Err(NvStatus::TIMEOUT);
            }
            sleep_us(500);
        }

        let Some(shm) = self.shm_dma.as_mut() else {
            return Err(NvStatus::INSUFFICIENT_RESOURCES);
        };
        let shm_ptr = shm.as_mut_ptr();
        let mut src_off = 0usize;
        for _ in 0..pages {
            let dst_off = q.cmdq_entry(wptr) as usize;
            let chunk = (total - src_off).min(MSG_PAGE_BYTES);
            unsafe {
                copy_to_dma(
                    shm_ptr.add(dst_off),
                    &self.scratch[src_off..src_off + chunk],
                );
                let mut z = chunk;
                while z < MSG_PAGE_BYTES {
                    ptr::write_volatile(shm_ptr.add(dst_off + z), 0);
                    z += 1;
                }
            }
            src_off += chunk;
            wptr = (wptr + 1) % cnt;
        }
        core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
        self.shm_wr32(q.cmdq_write_ptr(), wptr);
        core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
        if let Some(b0) = bar0 {
            b0.write32(NV_PGSP_QUEUE_HEAD_0, 0);
        }
        Ok(seq)
    }

    /// Receives one R620 MCTP+NVDM message from `shm` `msgq` into `self.scratch`, returning `(rpc, plen)`.
    #[inline(never)]
    fn recv_rpc(&mut self, timeout_us: u64) -> Result<Option<(RpcHeader, usize)>, NvStatus> {
        let deadline = now_us().saturating_add(timeout_us);
        while self.msgq_used() == 0 {
            if now_us() >= deadline {
                return Ok(None);
            }
            sleep_us(1000);
        }

        let q = self.queues;
        let cnt = q.count;
        let rptr = self.shm_rd32(q.msgq_read_ptr()) % cnt;
        let Some(shm) = self.shm_dma.as_ref() else {
            return Err(NvStatus::INSUFFICIENT_RESOURCES);
        };
        let shm_ptr = shm.as_ptr();

        // Copy first page to inspect MCTP frame length.
        let first_off = q.msgq_entry(rptr) as usize;
        let mut i = 0usize;
        while i < MSG_PAGE_BYTES {
            self.scratch[i] = unsafe { ptr::read_volatile(shm_ptr.add(first_off + i)) };
            i += 1;
        }

        let mctp_sz = u32::from_le_bytes([
            self.scratch[4],
            self.scratch[5],
            self.scratch[6],
            self.scratch[7],
        ]) as usize;
        let pages = mctp_sz
            .max(MSG_ELEM_HDR_620_NO_ENC + RPC_HEADER_BYTES)
            .div_ceil(MSG_PAGE_BYTES) as u32;
        if pages == 0 || (pages as usize) * MSG_PAGE_BYTES > SCRATCH_BYTES {
            klog::record(
                b"GspBadMsg",
                u64::from(rptr),
                mctp_sz as u64,
                u64::from(u32::from_le_bytes([
                    self.scratch[0],
                    self.scratch[1],
                    self.scratch[2],
                    self.scratch[3],
                ])),
                u64::from(pages),
            );
            return Err(NvStatus::INVALID_DATA);
        }

        // Wait until all pages of a multi-page message are published.
        let page_deadline = now_us().saturating_add(1_000_000);
        while self.msgq_used() < pages {
            if now_us() >= page_deadline {
                return Err(NvStatus::TIMEOUT);
            }
            sleep_us(500);
        }

        for p in 1..pages {
            let idx = (rptr + p) % cnt;
            let src_off = q.msgq_entry(idx) as usize;
            let dst_off = (p as usize) * MSG_PAGE_BYTES;
            let mut j = 0usize;
            while j < MSG_PAGE_BYTES {
                self.scratch[dst_off + j] = unsafe { ptr::read_volatile(shm_ptr.add(src_off + j)) };
                j += 1;
            }
        }

        let total_bytes = (pages as usize) * MSG_PAGE_BYTES;
        let (_nvdm_type, rpc, payload) = unpack_message_620(&self.scratch[..total_bytes], false)
            .map_err(|_| NvStatus::INVALID_DATA)?;
        let plen = payload.len();
        core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
        self.shm_wr32(q.msgq_read_ptr(), (rptr + pages) % cnt);
        Ok(Some((rpc, plen)))
    }

    /// Dumps key FSP / GSP / WPR2 / queue / log diagnostic registers to `klog`.
    #[inline(never)]
    fn log_hw_state(&self, tag: &[u8], bar0: &mut MappedBar0) {
        let q = self.queues;
        let cmd_r = u64::from(self.shm_rd32(q.cmdq_read_ptr()));
        let cmd_w = u64::from(self.shm_rd32(q.cmdq_write_ptr()));
        let msg_r = u64::from(self.shm_rd32(q.msgq_read_ptr()));
        let msg_w = u64::from(self.shm_rd32(q.msgq_write_ptr()));
        klog::record(
            tag,
            u64::from(bar0.read32(NV_PGSP_RISCV_CPUCTL)),
            u64::from(bar0.read32(NV_PGSP_FALCON_HWCFG2)),
            u64::from(bar0.read32(NV_PGSP_FALCON_MAILBOX0)),
            u64::from(bar0.read32(NV_PGSP_FALCON_MAILBOX1)),
        );
        klog::record(
            b"GspWprQ",
            u64::from(bar0.read32(NV_PFB_PRI_MMU_WPR2_ADDR_LO)),
            u64::from(bar0.read32(NV_PFB_PRI_MMU_WPR2_ADDR_HI)),
            (cmd_r << 16) | cmd_w,
            (msg_r << 16) | msg_w,
        );
        // Log LibOS LOGINIT / LOGRM put pointers (first u64 of each log buffer).
        let log_init_put = self.log_init_dma.as_ref().map_or(0u64, |d| unsafe {
            ptr::read_volatile(d.as_ptr().cast::<u64>())
        });
        let log_rm_put = self.log_rm_dma.as_ref().map_or(0u64, |d| unsafe {
            ptr::read_volatile(d.as_ptr().cast::<u64>())
        });
        klog::record(
            b"GspLogPut",
            log_init_put,
            log_rm_put,
            u64::from(bar0.read32(fsp::FSP_SCRATCH_GROUP_2)),
            u64::from(bar0.read32(0x0011_0804)),
        );
        if let Some(wm) = self.wpr_meta_dma.as_ref() {
            let p = wm.as_ptr();
            let wpr_start = unsafe { ptr::read_volatile(p.add(0x70).cast::<u64>()) };
            let wpr_end = unsafe { ptr::read_volatile(p.add(0xa8).cast::<u64>()) };
            let fb_sz = unsafe { ptr::read_volatile(p.add(0xb0).cast::<u64>()) };
            let verified = unsafe { ptr::read_volatile(p.add(0xf8).cast::<u64>()) };
            klog::record_u64x2(b"GspWm0", wpr_start, wpr_end);
            klog::record_u64x2(b"GspWm1", fb_sz, verified);
        }
        klog::record(
            b"GspDbg0",
            u64::from(bar0.read32(0x0011_165c)), // NV_PGSP_RISCV_BR_RETCODE
            u64::from(bar0.read32(0x0011_0094)), // NV_PGSP_FALCON_DEBUGINFO
            u64::from(bar0.read32(0x0011_00d0)), // NV_PGSP_FALCON_EXCI
            u64::from(bar0.read32(0x0011_0240)), // NV_PGSP_FALCON_SCTL
        );
        klog::record(
            b"GspFspSc",
            u64::from(bar0.read32(fsp::FSP_SCRATCH_GROUP_2)),
            u64::from(bar0.read32(fsp::FSP_SCRATCH_GROUP_2 + 4)),
            u64::from(bar0.read32(fsp::FSP_SCRATCH_GROUP_2 + 8)),
            u64::from(bar0.read32(fsp::FSP_SCRATCH_GROUP_2 + 12)),
        );
        klog::record(
            b"GspScr0",
            u64::from(bar0.read32(0x0011_0804)),
            u64::from(bar0.read32(0x0011_0808)),
            u64::from(bar0.read32(0x0011_080c)),
            u64::from(bar0.read32(0x0011_0810)),
        );
        klog::record(
            b"GspErr0",
            u64::from(bar0.read32(0x0000_14dc)), // NV_PBUS_VBIOS_SCRATCH (kfspDumpDebugState)
            u64::from(bar0.read32(0x0000_14fc)), // NV_PBUS_VBIOS_SCRATCH
            u64::from(bar0.read32(0x0011_0040)),
            u64::from(bar0.read32(0x0011_0044)),
        );
        // Dump first 4 telemetry words from 0x8aa374/0x8aa378 (`kfspDumpDebugState_GB202` 0x140bb5e83).
        let mut t = [0u32; 4];
        for (i, slot) in t.iter_mut().enumerate() {
            bar0.write32(0x008a_a374, 0x50 + (i as u32));
            *slot = bar0.read32(0x008a_a378);
        }
        klog::record(
            b"GspTel0",
            u64::from(t[0]),
            u64::from(t[1]),
            u64::from(t[2]),
            u64::from(t[3]),
        );
        klog::record(
            b"GspPmc0",
            u64::from(bar0.read32(0x0000_0600)),
            u64::from(bar0.read32(0x0000_0604)),
            u64::from(bar0.read32(0x0011_0080)), // NV_PGSP_FALCON_OS
            u64::from(bar0.read32(0x0011_1660)),
        );
        if let Some(bl) = self.bootloader_dma.as_ref() {
            let b0 = unsafe { ptr::read_volatile(bl.as_ptr().cast::<u64>()) };
            let s0 = self.signature_dma.as_ref().map_or(0, |s| unsafe {
                ptr::read_volatile(s.as_ptr().cast::<u64>())
            });
            klog::record_u64x2(b"GspBlSig", b0, s0);
        }
        klog::record(
            b"GspCcatQ",
            u64::from(bar0.read32(0x0011_0c38)),
            u64::from(bar0.read32(0x0011_0c3c)),
            u64::from(bar0.read32(0x0011_0108)), // NV_PGSP_FALCON_HWCFG
            u64::from(bar0.read32(0x0011_012c)), // NV_PGSP_FALCON_HWCFG1
        );
        if let Some(cr) = self.crash_report_dma.as_ref() {
            let p = cr.as_ptr();
            let c0 = unsafe { ptr::read_volatile(p.cast::<u64>()) };
            let c1 = unsafe { ptr::read_volatile(p.add(8).cast::<u64>()) };
            let c2 = unsafe { ptr::read_volatile(p.add(16).cast::<u64>()) };
            let c3 = unsafe { ptr::read_volatile(p.add(24).cast::<u64>()) };
            klog::record_u64x2(b"GspCr0", c0, c1);
            klog::record_u64x2(b"GspCr1", c2, c3);
        }
    }

    /// Cleanly tears down a live `GB202` GSP-RM session (`UNLOADING_GUEST_DRIVER` -> wait HALTED)
    /// and frees DMA only once GSP RISC-V is confirmed halted (preventing DMA-after-free).
    #[inline(never)]
    pub unsafe fn stop_live(&mut self, bar0: &mut MappedBar0) {
        if !self.fsp_sent && !self.ready {
            self.release_dma();
            return;
        }
        if bar0.read32(0) == u32::MAX {
            self.ready = false;
            self.fsp_sent = false;
            self.release_dma();
            return;
        }
        if self.ready {
            let un = [0u8; 8];
            let _ = self.push_rpc(Some(bar0), func::UNLOADING_GUEST_DRIVER, &un);
            let dl = now_us().saturating_add(2_000_000);
            while now_us() < dl {
                if bar0.read32(NV_PGSP_FALCON_MAILBOX0) == 0x8000_0000 {
                    break;
                }
                sleep_us(2_000);
            }
            self.ready = false;
        }
        let mut halted = false;
        let dl = now_us().saturating_add(2_000_000);
        while now_us() < dl {
            let cpuctl = bar0.read32(NV_PGSP_RISCV_CPUCTL);
            if cpuctl != u32::MAX && (cpuctl & RISCV_CPUCTL_HALTED) != 0 {
                halted = true;
                break;
            }
            sleep_us(2_000);
        }
        klog::record(
            b"GspUnload",
            u64::from(halted),
            u64::from(bar0.read32(NV_PGSP_RISCV_CPUCTL)),
            u64::from(bar0.read32(NV_PGSP_FALCON_MAILBOX0)),
            u64::from(bar0.read32(NV_PGSP_FALCON_MAILBOX1)),
        );
        if halted {
            fsp::program_sysmem_flush(bar0, 0);
            self.fsp_sent = false;
            self.release_dma();
        } else {
            // Keep DMA pinned rather than freeing memory while GSP could still touch it.
            klog::record(b"GspLeakDm", 1, 0, 0, 0);
            self.phase = BootPhase::Reset;
        }
    }

    /// Releases all coherent DMA buffers owned by this session.
    #[inline(never)]
    pub fn release_dma(&mut self) {
        self.ready = false;
        self.fsp_sent = false;
        self.phase = BootPhase::Reset;
        let mut i = 0usize;
        while i < MAX_IMAGE_RUNS {
            if let Some(mut d) = self.image_runs[i].take() {
                d.free();
            }
            self.page_runs[i] = PageRun::new(0, 0);
            i += 1;
        }
        self.image_run_count = 0;
        if let Some(mut d) = self.shm_dma.take() {
            d.free();
        }
        if let Some(mut d) = self.rmargs_dma.take() {
            d.free();
        }
        if let Some(mut d) = self.libos_args_dma.take() {
            d.free();
        }
        if let Some(mut d) = self.log_init_dma.take() {
            d.free();
        }
        if let Some(mut d) = self.log_intr_dma.take() {
            d.free();
        }
        if let Some(mut d) = self.log_rm_dma.take() {
            d.free();
        }
        if let Some(mut d) = self.radix3_dma.take() {
            d.free();
        }
        if let Some(mut d) = self.signature_dma.take() {
            d.free();
        }
        if let Some(mut d) = self.bootloader_dma.take() {
            d.free();
        }
        if let Some(mut d) = self.wpr_meta_dma.take() {
            d.free();
        }
        if let Some(mut d) = self.fmc_dma.take() {
            d.free();
        }
        if let Some(mut d) = self.fmc_args_dma.take() {
            d.free();
        }
        if let Some(mut d) = self.sysmem_flush_dma.take() {
            d.free();
        }
        if let Some(mut d) = self.oom_report_dma.take() {
            d.free();
        }
        if let Some(mut d) = self.crash_report_dma.take() {
            d.free();
        }
    }

    /// Destroys a NonPagedPool `GspRuntimeSession` pointer safely.
    #[inline(never)]
    pub unsafe fn destroy(ptr: *mut Self) {
        if !ptr.is_null() {
            unsafe {
                // Only free DMA if `stop_live` already cleared `fsp_sent`.
                if !(*ptr).fsp_sent {
                    (*ptr).release_dma();
                }
                ExFreePoolWithTag(ptr.cast(), NVWIN_POOL_TAG);
            }
        }
    }

    /// Live `GB202` (RTX 5090) FSP CoT -> WPR2 -> LibOS3 -> R620 MCTP -> GSP-RM bring-up.
    #[inline(never)]
    pub unsafe fn try_start_live(
        &mut self,
        bar0: &mut MappedBar0,
        identity: ProbedIdentity,
        bar0_info: PciResourceBar,
        bar1_info: PciResourceBar,
        bar2_info: PciResourceBar,
        pci_bus: u32,
    ) -> Result<(), NvStatus> {
        self.release_dma();

        // Always record pre-boot FSP/GSP/WPR2 silicon snapshot for live diagnostics.
        let pre_fsp_done = bar0.read32(fsp::THERM_FSP_BOOT_COMPLETE);
        let pre_qh = bar0.read32(fsp::FSP_QUEUE_HEAD);
        let pre_qt = bar0.read32(fsp::FSP_QUEUE_TAIL);
        let pre_mh = bar0.read32(fsp::FSP_MSGQ_HEAD);
        let pre_mt = bar0.read32(fsp::FSP_MSGQ_TAIL);
        let pre_hwcfg2 = bar0.read32(NV_PGSP_FALCON_HWCFG2);
        let pre_wpr_lo = bar0.read32(NV_PFB_PRI_MMU_WPR2_ADDR_LO);
        let pre_wpr_hi = bar0.read32(NV_PFB_PRI_MMU_WPR2_ADDR_HI);
        let pre_cpuctl = bar0.read32(NV_PGSP_RISCV_CPUCTL);
        let pre_mb0 = bar0.read32(NV_PGSP_FALCON_MAILBOX0);
        let pre_mb1 = bar0.read32(NV_PGSP_FALCON_MAILBOX1);
        let usable_fb_mb = bar0.read32(NV_USABLE_FB_SIZE_IN_MB);
        klog::record(
            b"GspPre0",
            u64::from(pre_fsp_done),
            u64::from(pre_qh),
            u64::from(pre_qt),
            u64::from(pre_mh),
        );
        klog::record(
            b"GspPre1",
            u64::from(pre_mt),
            u64::from(pre_hwcfg2),
            u64::from(pre_wpr_lo),
            u64::from(pre_wpr_hi),
        );
        klog::record(
            b"GspPre2",
            u64::from(pre_cpuctl),
            u64::from(pre_mb0),
            u64::from(pre_mb1),
            u64::from(usable_fb_mb),
        );
        klog::record(
            b"GspPre3",
            u64::from(bar0.read32(0x0000_0200)),
            u64::from(bar0.read32(0x0000_0600)),
            u64::from(bar0.read32(fsp::FBHUB0_FLUSH_SYSMEM_LO)),
            u64::from(bar0.read32(0x0000_14dc)),
        );
        klog::record(
            b"GspPre4",
            u64::from(bar0.read32(fsp::FBHUB0_FLUSH_SYSMEM_HI)),
            u64::from(bar0.read32(0x0010_0c10)),
            u64::from(bar0.read32(0x0010_0c40)),
            u64::from(bar0.read32(0x0011_165c)),
        );
        klog::record(
            b"GspPre5",
            u64::from(bar0.read32(fsp::FSP_SCRATCH_GROUP_2)),
            u64::from(bar0.read32(fsp::FSP_SCRATCH_GROUP_2 + 12)),
            u64::from(bar0.read32(0x0011_0c38)),
            u64::from(bar0.read32(0x0011_0c3c)),
        );

        if identity.gsp_firmware.is_none() || identity.arch_family != ArchFamily::Blackwell2 {
            return Err(NvStatus::NOT_SUPPORTED);
        }

        let _ = self.cc_state.probe_hw(bar0);

        // 1. Load staged DriverStore firmware blobs (gsp_ga10x.bin, bootloader_gb202.bin, fmc_gb202.bin).
        let fw_buf = match unsafe { load_driver_store_gsp(identity.arch_family) } {
            Ok(b) => b,
            Err(nt) => {
                klog::record(b"GspNoFw", u64::from(nt.raw() as u32), 1, 0, 0);
                return Err(NvStatus::OBJECT_NOT_FOUND);
            }
        };
        let bl_buf = match unsafe { load_driver_store_bootloader_gb202() } {
            Ok(b) => b,
            Err(nt) => {
                klog::record(b"GspNoFw", u64::from(nt.raw() as u32), 2, 0, 0);
                return Err(NvStatus::OBJECT_NOT_FOUND);
            }
        };
        let fmc_buf = match unsafe { load_driver_store_fmc_gb202() } {
            Ok(b) => b,
            Err(nt) => {
                klog::record(b"GspNoFw", u64::from(nt.raw() as u32), 3, 0, 0);
                return Err(NvStatus::OBJECT_NOT_FOUND);
            }
        };

        let img = GspElfImage::parse(
            fw_buf.as_slice(),
            ArchFamily::Blackwell2,
            self.cc_state.hw_cc_enabled,
        )
        .map_err(|_| NvStatus::INVALID_DATA)?;
        let (bl_img, bl_code_off, bl_data_off, bl_manifest_off) =
            parse_riscv_bootloader(bl_buf.as_slice()).map_err(|_| NvStatus::INVALID_DATA)?;
        let fmc = fsp::parse_fmc(fmc_buf.as_slice()).map_err(|_| NvStatus::INVALID_DATA)?;

        klog::record(
            b"GspFwOk",
            img.fw_image.len() as u64,
            img.signature.len() as u64,
            bl_img.len() as u64,
            fmc.image.len() as u64,
        );

        // 2. Allocate & program sysmem flush page (`FBHUB0_FLUSH_SYSMEM_HI/LO`).
        let boot_max_phys = 0xffff_ffffu64;
        self.sysmem_flush_dma = unsafe {
            DmaAllocation::alloc_coherent(GSP_PAGE as usize, boot_max_phys)
                .or_else(|| DmaAllocation::alloc_coherent(GSP_PAGE as usize, DEFAULT_DMA_MAX_PHYS))
        };
        let Some(flush_dma) = self.sysmem_flush_dma.as_ref().map(|d| d.phys_addr()) else {
            self.release_dma();
            return Err(NvStatus::INSUFFICIENT_RESOURCES);
        };
        fsp::program_sysmem_flush(bar0, flush_dma);

        // 3. Stage RISC-V bootloader into coherent DMA.
        let bl_alloc_len = align_up(bl_img.len() as u64, GSP_PAGE) as usize;
        self.bootloader_dma = unsafe {
            DmaAllocation::alloc_coherent(bl_alloc_len, boot_max_phys)
                .or_else(|| DmaAllocation::alloc_coherent(bl_alloc_len, DEFAULT_DMA_MAX_PHYS))
        };
        let Some(bl_dma_addr) = self.bootloader_dma.as_mut().map(|d| {
            unsafe { copy_to_dma(d.as_mut_ptr(), bl_img) };
            d.phys_addr()
        }) else {
            self.release_dma();
            return Err(NvStatus::INSUFFICIENT_RESOURCES);
        };

        // 4. Stage `.fwimage` (~18 MiB) in 1 MiB coherent runs + build 3-level Radix3 page tables.
        let radix3 =
            GspRadix3Layout::compute(img.fw_image.len() as u64).ok_or(NvStatus::INVALID_DATA)?;
        let runs = img.fw_image.len().div_ceil(IMAGE_RUN_BYTES);
        if runs == 0 || runs > MAX_IMAGE_RUNS {
            self.release_dma();
            return Err(NvStatus::INSUFFICIENT_RESOURCES);
        }
        for run in 0..runs {
            let off = run * IMAGE_RUN_BYTES;
            let raw_len = (img.fw_image.len() - off).min(IMAGE_RUN_BYTES);
            let alloc_len = align_up(raw_len as u64, GSP_PAGE) as usize;
            let Some(mut d) = (unsafe {
                DmaAllocation::alloc_coherent(alloc_len, boot_max_phys)
                    .or_else(|| DmaAllocation::alloc_coherent(alloc_len, DEFAULT_DMA_MAX_PHYS))
            }) else {
                klog::record(b"GspImgOom", run as u64, alloc_len as u64, 0, 0);
                self.release_dma();
                return Err(NvStatus::INSUFFICIENT_RESOURCES);
            };
            unsafe { copy_to_dma(d.as_mut_ptr(), &img.fw_image[off..off + raw_len]) };
            self.page_runs[run] = PageRun::new(d.phys_addr(), alloc_len as u64);
            self.image_runs[run] = Some(d);
            self.image_run_count = run + 1;
        }
        self.radix3_dma = unsafe {
            DmaAllocation::alloc_coherent(radix3.pt_bytes as usize, boot_max_phys).or_else(|| {
                DmaAllocation::alloc_coherent(radix3.pt_bytes as usize, DEFAULT_DMA_MAX_PHYS)
            })
        };
        let Some(radix3_addr) = self.radix3_dma.as_mut().and_then(|d| {
            let phys = d.phys_addr();
            radix3
                .build_page_tables(
                    unsafe { d.as_bytes_mut() },
                    phys,
                    &self.page_runs[..self.image_run_count],
                )
                .map(|()| phys)
        }) else {
            self.release_dma();
            return Err(NvStatus::INSUFFICIENT_RESOURCES);
        };

        // 5. Stage `.fwsignature_gb20x` (4 KiB) into coherent DMA.
        let sig_len = align_up(img.signature.len() as u64, 256);
        let sig_alloc_len = align_up(sig_len, GSP_PAGE) as usize;
        self.signature_dma = unsafe {
            DmaAllocation::alloc_coherent(sig_alloc_len, boot_max_phys)
                .or_else(|| DmaAllocation::alloc_coherent(sig_alloc_len, DEFAULT_DMA_MAX_PHYS))
        };
        let Some(sig_addr) = self.signature_dma.as_mut().map(|d| {
            unsafe { copy_to_dma(d.as_mut_ptr(), img.signature) };
            d.phys_addr()
        }) else {
            self.release_dma();
            return Err(NvStatus::INSUFFICIENT_RESOURCES);
        };

        let real_fb_size = if usable_fb_mb != 0 && usable_fb_mb != u32::MAX {
            u64::from(usable_fb_mb) << 20
        } else {
            bar1_info.size.max(0x1_0000_0000)
        };
        let (wpr_meta_addr, libos_pa) = self.stage_libos_and_wpr_meta(
            img.fw_image.len() as u64,
            radix3_addr,
            bl_dma_addr,
            bl_alloc_len as u64,
            bl_code_off,
            bl_data_off,
            bl_manifest_off,
            sig_addr,
            sig_len,
            real_fb_size,
        )?;

        // 8. Stage GSP-FMC image + `GSP_FMC_BOOT_PARAMS` (`88` B) into coherent DMA.
        let fmc_alloc_len = align_up(fmc.image.len() as u64, GSP_PAGE) as usize;
        self.fmc_dma =
            unsafe { DmaAllocation::alloc_coherent(fmc_alloc_len, DEFAULT_DMA_MAX_PHYS) };
        self.fmc_args_dma =
            unsafe { DmaAllocation::alloc_coherent(GSP_PAGE as usize, DEFAULT_DMA_MAX_PHYS) };
        let (Some(fmc_addr), Some(fmc_args_addr)) = (
            self.fmc_dma.as_mut().map(|d| {
                unsafe { copy_to_dma(d.as_mut_ptr(), fmc.image) };
                d.phys_addr()
            }),
            self.fmc_args_dma.as_mut().and_then(|d| {
                let phys = d.phys_addr();
                let b = unsafe { d.as_bytes_mut() };
                fsp::write_fmc_args_r620(b, wpr_meta_addr, libos_pa)
                    .ok()
                    .map(|()| phys)
            }),
        ) else {
            self.release_dma();
            return Err(NvStatus::INSUFFICIENT_RESOURCES);
        };

        let shm_pa = self.shm_dma.as_ref().map_or(0, |d| d.phys_addr());
        klog::record_u64x2(b"GspDma0", wpr_meta_addr, libos_pa);
        klog::record_u64x2(b"GspDma1", fmc_addr, fmc_args_addr);
        klog::record_u64x2(b"GspDma2", radix3_addr, shm_pa);
        if let Some(r3) = self.radix3_dma.as_ref() {
            let p = r3.as_ptr();
            let l0_0 = unsafe { ptr::read_volatile(p.cast::<u64>()) };
            let l1_0 = unsafe { ptr::read_volatile(p.add(0x1000).cast::<u64>()) };
            let l2_0 = unsafe { ptr::read_volatile(p.add(0x2000).cast::<u64>()) };
            let l2_1 = unsafe { ptr::read_volatile(p.add(0x2008).cast::<u64>()) };
            klog::record_u64x2(b"GspR3_0", l0_0, l1_0);
            klog::record_u64x2(b"GspR3_2", l2_0, l2_1);
        }

        // 9. Pre-queue `GSP_SET_SYSTEM_INFO (0x48)` + `SET_REGISTRY (0x49)` into `shm` `cmdq`.
        self.queue_boot_sysinfo_and_registry(bar0_info, bar1_info, bar2_info, pci_bus)?;

        // 10-14. Execute FSP CoT -> GSP release -> BCR done -> GSP_INIT_DONE -> STATIC_INFO -> POST_OBJGPU.
        self.execute_fsp_and_gsp_handshake(bar0, &fmc, fmc_addr, fmc_args_addr)
    }

    #[allow(clippy::too_many_arguments)]
    #[inline(never)]
    fn stage_libos_and_wpr_meta(
        &mut self,
        fw_image_len: u64,
        radix3_addr: u64,
        bl_dma_addr: u64,
        bl_alloc_len: u64,
        bl_code_off: u32,
        bl_data_off: u32,
        bl_manifest_off: u32,
        sig_addr: u64,
        sig_len: u64,
        real_fb_size: u64,
    ) -> Result<(u64, u64), NvStatus> {
        // 6. Allocate & populate LibOS3 log rings (`LOGINIT`/`LOGINTR`/`LOGRM`), `shm` queues, `RMARGS`, and `libos_args`.
        self.log_init_dma = unsafe {
            DmaAllocation::alloc_coherent(LIBOS_LOG_BYTES as usize, DEFAULT_DMA_MAX_PHYS)
        };
        self.log_intr_dma = unsafe {
            DmaAllocation::alloc_coherent(LIBOS_LOG_BYTES as usize, DEFAULT_DMA_MAX_PHYS)
        };
        self.log_rm_dma = unsafe {
            DmaAllocation::alloc_coherent(LIBOS_LOG_BYTES as usize, DEFAULT_DMA_MAX_PHYS)
        };
        self.queues = Queues::new(GSP_QUEUE_BYTES);
        self.shm_dma = unsafe {
            DmaAllocation::alloc_coherent(self.queues.total_bytes() as usize, DEFAULT_DMA_MAX_PHYS)
        };
        self.rmargs_dma =
            unsafe { DmaAllocation::alloc_coherent(GSP_PAGE as usize, DEFAULT_DMA_MAX_PHYS) };
        self.libos_args_dma =
            unsafe { DmaAllocation::alloc_coherent(GSP_PAGE as usize, DEFAULT_DMA_MAX_PHYS) };
        self.oom_report_dma =
            unsafe { DmaAllocation::alloc_coherent(0x4000, DEFAULT_DMA_MAX_PHYS) };
        self.crash_report_dma =
            unsafe { DmaAllocation::alloc_coherent(GSP_PAGE as usize, DEFAULT_DMA_MAX_PHYS) };

        let (
            Some(log_init),
            Some(log_intr),
            Some(log_rm),
            Some(shm),
            Some(rmargs),
            Some(libos_args),
            Some(oom_report),
            Some(crash_report),
        ) = (
            self.log_init_dma.as_mut(),
            self.log_intr_dma.as_mut(),
            self.log_rm_dma.as_mut(),
            self.shm_dma.as_mut(),
            self.rmargs_dma.as_mut(),
            self.libos_args_dma.as_mut(),
            self.oom_report_dma.as_ref(),
            self.crash_report_dma.as_ref(),
        )
        else {
            klog::record(b"GspShmOom", self.queues.total_bytes(), 0, 0, 0);
            self.release_dma();
            return Err(NvStatus::INSUFFICIENT_RESOURCES);
        };

        let log_init_pa = log_init.phys_addr();
        let log_intr_pa = log_intr.phys_addr();
        let log_rm_pa = log_rm.phys_addr();
        let shm_pa = shm.phys_addr();
        let rmargs_pa = rmargs.phys_addr();
        let libos_pa = libos_args.phys_addr();
        let oom_pa = oom_report.phys_addr();
        let crash_pa = crash_report.phys_addr();

        if write_log_ptes(
            unsafe { log_init.as_bytes_mut() },
            log_init_pa,
            LIBOS_LOG_BYTES,
        )
        .is_err()
            || write_log_ptes(
                unsafe { log_intr.as_bytes_mut() },
                log_intr_pa,
                LIBOS_LOG_BYTES,
            )
            .is_err()
            || write_log_ptes(unsafe { log_rm.as_bytes_mut() }, log_rm_pa, LIBOS_LOG_BYTES).is_err()
            || self
                .queues
                .write_headers(unsafe { shm.as_bytes_mut() }, shm_pa)
                .is_err()
            || self
                .queues
                .write_rm_args_r620(unsafe { rmargs.as_bytes_mut() }, shm_pa)
                .is_err()
        {
            self.release_dma();
            return Err(NvStatus::INVALID_ARGUMENT);
        }

        let libos_tbl = build_libos3_rmargs_r620(
            log_init_pa,
            log_intr_pa,
            log_rm_pa,
            LIBOS_LOG_BYTES,
            rmargs_pa,
            oom_pa,
            0x4000,
        );
        if libos_tbl
            .write_le_bytes(unsafe { libos_args.as_bytes_mut() })
            .is_err()
        {
            self.release_dma();
            return Err(NvStatus::INVALID_ARGUMENT);
        }

        // 7. Build & stage `GspFwWprMeta` (256 B) for GB202 (`init_wpr_meta_gh100`).
        let wpr_heap_size =
            calculate_wpr_heap_size(real_fb_size, 0, 96, 512, 512, GB20X_HEAP_EXTRA_BYTES, 0);
        klog::record(
            b"GspBlOff",
            u64::from(bl_code_off),
            u64::from(bl_data_off),
            u64::from(bl_manifest_off),
            bl_alloc_len,
        );
        let wpr_meta = init_wpr_meta_gh100(&Gh100WprInputs {
            pmu_reserved_size: GB20X_PMU_RESERVED as u32,
            sysmem_addr_of_radix3_elf: radix3_addr,
            size_of_radix3_elf: fw_image_len,
            sysmem_addr_of_bootloader: bl_dma_addr,
            size_of_bootloader: bl_alloc_len,
            bootloader_code_offset: u64::from(bl_code_off),
            bootloader_data_offset: u64::from(bl_data_off),
            bootloader_manifest_offset: u64::from(bl_manifest_off),
            sysmem_addr_of_signature: sig_addr,
            size_of_signature: sig_len,
            non_wpr_heap_size: GB20X_NON_WPR_HEAP_SIZE,
            gsp_fw_heap_size: wpr_heap_size,
            frts_size: u64::from(FRTS_BYTES),
            vf_partition_count: 0,
            sysmem_addr_of_crash_report: crash_pa,
            size_of_crash_report: GSP_PAGE as u32,
            sriov_enabled: false,
        });
        self.wpr_meta_dma =
            unsafe { DmaAllocation::alloc_coherent(GSP_PAGE as usize, DEFAULT_DMA_MAX_PHYS) };
        let Some(wpr_meta_addr) = self.wpr_meta_dma.as_mut().and_then(|d| {
            wpr_meta
                .write_le_bytes(unsafe { d.as_bytes_mut() })
                .map(|_| d.phys_addr())
        }) else {
            self.release_dma();
            return Err(NvStatus::INSUFFICIENT_RESOURCES);
        };
        Ok((wpr_meta_addr, libos_pa))
    }

    #[inline(never)]
    fn queue_boot_sysinfo_and_registry(
        &mut self,
        bar0_info: PciResourceBar,
        bar1_info: PciResourceBar,
        bar2_info: PciResourceBar,
        pci_bus: u32,
    ) -> Result<(), NvStatus> {
        self.rpc_seq = 0;
        let sys_info = GspSystemInfo {
            gpu_phys_addr: bar0_info.physical_address,
            gpu_phys_fb_addr: bar1_info.physical_address,
            gpu_phys_inst_addr: bar2_info.physical_address,
            gpu_phys_io_addr: 0,
            nv_domain_bus_device_func: u64::from((pci_bus & 0xff) << 8),
            max_user_va: 0x0000_7fff_ffff_0000,
            pci_config_mirror_base: 0,
            pci_config_mirror_size: 0,
            pci_vendor_device_id: (0x2b85 << 16) | 0x10de,
            pci_sub_id: (0x1761 << 16) | 0x19da,
            pci_rev_id: 0xa1,
            cl_pdb_properties: 1,
            behind_bridge: true,
            flr_supported: true,
            bar0_64b: true,
            is_passthru: true,
            link_cap: 0,
            host_page_size: 0x1000,
        };
        sys_info
            .encode(&mut self.wire_buf[..GSP_SET_SYSTEM_INFO_BYTES])
            .map_err(|_| NvStatus::INVALID_ARGUMENT)?;
        self.push_wire_rpc(None, func::GSP_SET_SYSTEM_INFO, GSP_SET_SYSTEM_INFO_BYTES)?;

        let reg_len = pack_unlock_registry(
            GspUnlockRegistryConfig::default(),
            &mut self.wire_buf[..512],
        )
        .map_err(|_| NvStatus::INVALID_ARGUMENT)?;
        self.push_wire_rpc(None, func::SET_REGISTRY, reg_len)?;
        self.phase = BootPhase::RegistrySent;
        Ok(())
    }

    #[inline(never)]
    fn execute_fsp_and_gsp_handshake(
        &mut self,
        bar0: &mut MappedBar0,
        fmc: &fsp::Fmc<'_>,
        fmc_addr: u64,
        fmc_args_addr: u64,
    ) -> Result<(), NvStatus> {
        // 10. Wait for FSP secure boot complete & queue idle, then submit 868B `NVDM_TYPE_COT`.
        let dl_fsp = now_us().saturating_add(5_000_000);
        while !fsp::boot_complete(bar0) {
            if now_us() >= dl_fsp {
                klog::record(
                    b"GspFspTo",
                    u64::from(bar0.read32(fsp::THERM_FSP_BOOT_COMPLETE)),
                    0,
                    0,
                    0,
                );
                self.release_dma();
                return Err(NvStatus::TIMEOUT);
            }
            sleep_us(2_000);
        }
        let dl_can = now_us().saturating_add(1_000_000);
        while !fsp::can_send(bar0) {
            if now_us() >= dl_can {
                klog::record(
                    b"GspFspBsy",
                    u64::from(bar0.read32(fsp::FSP_QUEUE_HEAD)),
                    u64::from(bar0.read32(fsp::FSP_QUEUE_TAIL)),
                    u64::from(bar0.read32(fsp::FSP_MSGQ_HEAD)),
                    u64::from(bar0.read32(fsp::FSP_MSGQ_TAIL)),
                );
                self.release_dma();
                return Err(NvStatus::STATE_IN_USE);
            }
            sleep_us(1_000);
        }

        // 621.01 `kfspCreateAndPopulateCotPayload_GB202` (`0x140bb45f9`) aligns FRTS offset from
        // FB end to 128 KiB (`0x20000`): `0x20000 + 0x200000 + 0x00900000 = 0x00b20000`.
        let frts_off = (0x22_0000u64 + GB20X_PMU_RESERVED + 0x1_ffff) & !0x1_ffff;
        fsp::write_cot_packet(
            &mut self.wire_buf[..COT_PACKET_BYTES],
            &fmc,
            fmc_addr,
            fmc_args_addr,
            frts_off,
        )
        .map_err(|_| NvStatus::INVALID_ARGUMENT)?;

        // Clear `NV_PBUS_SW_SCRATCH(55)` (`0x14dc`, matching `gpuClearGspFmcErrorCode_GH100`
        // `0x140687660`), CrashCat queue 7, and any stale MAILBOX0/1 before sending FSP CoT.
        bar0.write32(0x0000_14dc, 0);
        bar0.write32(0x0011_0c38, 0);
        bar0.write32(0x0011_0c3c, 0);
        bar0.write32(NV_PGSP_FALCON_MAILBOX0, 0);
        bar0.write32(NV_PGSP_FALCON_MAILBOX1, 0);
        let clr_mb0 = bar0.read32(NV_PGSP_FALCON_MAILBOX0);
        klog::record(
            b"GspClrMb",
            u64::from(clr_mb0),
            u64::from(bar0.read32(NV_PGSP_FALCON_HWCFG2)),
            u64::from(bar0.read32(NV_PGSP_RISCV_CPUCTL)),
            0,
        );

        core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
        self.fsp_sent = true;
        fsp::send(bar0, &self.wire_buf[..COT_PACKET_BYTES])?;

        // Poll FSP reply up to 5 seconds.
        let mut reply = None;
        let dl_rep = now_us().saturating_add(5_000_000);
        while now_us() < dl_rep {
            match fsp::take_reply(bar0) {
                Ok(Some(r)) => {
                    reply = Some(r);
                    break;
                }
                Ok(None) => sleep_us(1_000),
                Err(e) => {
                    klog::record(b"GspRepErr", u64::from(e.0), 0, 0, 0);
                    return Err(e);
                }
            }
        }
        let Some(r) = reply else {
            klog::record(
                b"GspRepTo",
                u64::from(bar0.read32(fsp::FSP_SCRATCH_GROUP_2)),
                u64::from(bar0.read32(fsp::FSP_SCRATCH_GROUP_2 + 4)),
                u64::from(bar0.read32(fsp::FSP_SCRATCH_GROUP_2 + 8)),
                u64::from(bar0.read32(fsp::FSP_SCRATCH_GROUP_2 + 12)),
            );
            return Err(NvStatus::TIMEOUT);
        };
        klog::record(
            b"GspFspRep",
            u64::from(r.task_id),
            u64::from(r.command),
            u64::from(r.error),
            u64::from(bar0.read32(fsp::FSP_SCRATCH_GROUP_2)),
        );
        if r.error != 0 {
            return Err(NvStatus::INVALID_DATA);
        }

        // 11. Wait for GSP target mask release & FMC BCR boot completion.
        let dl_rel = now_us().saturating_add(5_000_000);
        while !fsp::gsp_released(bar0) {
            if now_us() >= dl_rel {
                self.log_hw_state(b"GspRelTo", bar0);
                return Err(NvStatus::TIMEOUT);
            }
            sleep_us(1_000);
        }
        let t_rel = now_us();
        let rel_mb0 = bar0.read32(NV_PGSP_FALCON_MAILBOX0);
        klog::record(
            b"GspRelOk",
            u64::from(rel_mb0),
            u64::from(bar0.read32(NV_PFB_PRI_MMU_WPR2_ADDR_HI)),
            u64::from(bar0.read32(0x0000_0200)), // NV_PMC_ENABLE
            u64::from(bar0.read32(NV_PFB_PRI_MMU_WPR2_ADDR_LO)),
        );
        // Wait for GSP-FMC to finish (only apply stale-mailbox grace if MAILBOX0 was still
        // non-zero at release time).
        let stale_grace_dl = now_us().saturating_add(200_000);
        let dl_bcr = now_us().saturating_add(5_000_000);
        let mut bcr_done = false;
        let mut next_sample_us = t_rel.saturating_add(10_000);
        let mut sample_idx = 0u64;
        while now_us() < dl_bcr {
            if sample_idx < 8 && now_us() >= next_sample_us {
                klog::record(
                    b"GspSmpl",
                    now_us().saturating_sub(t_rel),
                    u64::from(bar0.read32(0x0000_14dc)),
                    u64::from(bar0.read32(0x0010_a040)), // PMU MAILBOX0
                    u64::from(bar0.read32(0x0084_0040)), // SEC2 MAILBOX0
                );
                sample_idx += 1;
                next_sample_us = next_sample_us.saturating_add(15_000);
            }
            match poll_gh100_bcr_boot_done(bar0, fmc_args_addr) {
                Ok(true) => {
                    bcr_done = true;
                    break;
                }
                Ok(false) => sleep_us(1_000),
                Err(mb0) => {
                    if rel_mb0 != 0 && mb0 == rel_mb0 && now_us() < stale_grace_dl {
                        sleep_us(2_000);
                        continue;
                    }
                    klog::record(
                        b"GspBcrErr",
                        u64::from(mb0),
                        now_us().saturating_sub(t_rel),
                        u64::from(bar0.read32(NV_PGSP_FALCON_HWCFG2)),
                        u64::from(bar0.read32(NV_PGSP_RISCV_CPUCTL)),
                    );
                    self.log_hw_state(b"GspBcrSt", bar0);
                    return Err(NvStatus::INVALID_DATA);
                }
            }
        }
        if !bcr_done {
            self.log_hw_state(b"GspBcrTo", bar0);
            return Err(NvStatus::TIMEOUT);
        }
        bar0.write32(NV_PGSP_FALCON_OS, 0);
        let cpuctl = bar0.read32(NV_PGSP_RISCV_CPUCTL);
        klog::record(
            b"GspRiscv",
            u64::from(cpuctl),
            u64::from(bar0.read32(NV_PFB_PRI_MMU_WPR2_ADDR_LO)),
            u64::from(bar0.read32(NV_PFB_PRI_MMU_WPR2_ADDR_HI)),
            u64::from(bar0.read32(NV_PGSP_FALCON_HWCFG2)),
        );
        if (cpuctl & RISCV_CPUCTL_ACTIVE) == 0 {
            return Err(NvStatus::INVALID_DATA);
        }

        // 12. Ring GSP cmdq doorbell & wait up to 10s for `EVENT_GSP_INIT_DONE (0x1001)`.
        bar0.write32(NV_PGSP_QUEUE_HEAD_0, 0);
        let dl_init = now_us().saturating_add(10_000_000);
        let mut init_done = false;
        while now_us() < dl_init {
            let left = dl_init.saturating_sub(now_us());
            match self.recv_rpc(left.min(250_000))? {
                None => {}
                Some((rpc, plen)) => {
                    klog::record(
                        b"GspRx",
                        u64::from(rpc.function),
                        u64::from(rpc.rpc_result),
                        plen as u64,
                        u64::from(rpc.sequence),
                    );
                    if rpc.function == event::GSP_RUN_CPU_SEQUENCER {
                        let pstart = MSG_ELEM_HDR_620_NO_ENC + RPC_HEADER_BYTES;
                        let mut seq_host = LiveSequencerHost {
                            bar0,
                            saved: [0; REG_SAVE_AREA_LEN],
                        };
                        let seq_res = gsp_sequencer::execute_rpc_sequencer(
                            &mut seq_host,
                            &self.scratch[pstart..pstart + plen],
                        );
                        klog::record(
                            b"GspSeqDn",
                            seq_res.as_ref().copied().unwrap_or(0) as u64,
                            seq_res.err().map_or(0, |e| u64::from(e.0)),
                            0,
                            0,
                        );
                    } else if rpc.function == event::GSP_INIT_DONE {
                        if rpc.rpc_result != 0 {
                            self.log_hw_state(b"GspInitEr", bar0);
                            return Err(NvStatus(rpc.rpc_result));
                        }
                        self.phase = BootPhase::InitDoneReceived;
                        init_done = true;
                        break;
                    }
                }
            }
        }
        if !init_done {
            self.log_hw_state(b"GspInitTo", bar0);
            return Err(NvStatus::TIMEOUT);
        }

        // 13. Send `GET_GSP_STATIC_INFO (0x41)` (0x650 zeroed payload matching 621.01) and wait reply.
        zero_bytes(&mut self.wire_buf[..GET_GSP_STATIC_INFO_REQ_BYTES]);
        let static_seq = self.push_wire_rpc(
            Some(bar0),
            func::GET_GSP_STATIC_INFO,
            GET_GSP_STATIC_INFO_REQ_BYTES,
        )?;
        let mut got_static = false;
        let dl_st = now_us().saturating_add(5_000_000);
        while now_us() < dl_st {
            if let Some((rpc, plen)) = self.recv_rpc(250_000)? {
                klog::record(
                    b"GspRxSt",
                    u64::from(rpc.function),
                    u64::from(rpc.rpc_result),
                    plen as u64,
                    u64::from(rpc.sequence),
                );
                if rpc.function == func::GET_GSP_STATIC_INFO && rpc.sequence == static_seq {
                    if rpc.rpc_result != 0 {
                        return Err(NvStatus(rpc.rpc_result));
                    }
                    let pstart = MSG_ELEM_HDR_620_NO_ENC + RPC_HEADER_BYTES;
                    if plen >= nv_win_core::gpu::gsp_rpc::GSP_STATIC_CONFIG_INFO_BYTES {
                        if let Ok(info) =
                            GspStaticConfigInfo::decode(&self.scratch[pstart..pstart + plen])
                        {
                            self.static_info = info;
                        }
                    }
                    self.phase = BootPhase::StaticInfoReceived;
                    got_static = true;
                    break;
                }
            }
        }
        if !got_static {
            self.log_hw_state(b"GspStatTo", bar0);
            return Err(NvStatus::TIMEOUT);
        }

        // 14. Send `GSP_INIT_POST_OBJGPU (0x4a)` and mark `BootPhase::Ready`!
        let post_seq = self.push_rpc(Some(bar0), func::GSP_INIT_POST_OBJGPU, &[])?;
        let mut got_post = false;
        let dl_post = now_us().saturating_add(5_000_000);
        while now_us() < dl_post {
            if let Some((rpc, plen)) = self.recv_rpc(250_000)? {
                klog::record(
                    b"GspRxPo",
                    u64::from(rpc.function),
                    u64::from(rpc.rpc_result),
                    plen as u64,
                    u64::from(rpc.sequence),
                );
                if rpc.function == func::GSP_INIT_POST_OBJGPU && rpc.sequence == post_seq {
                    if rpc.rpc_result != 0 {
                        return Err(NvStatus(rpc.rpc_result));
                    }
                    got_post = true;
                    break;
                }
            }
        }
        if !got_post {
            self.log_hw_state(b"GspPostTo", bar0);
            return Err(NvStatus::TIMEOUT);
        }

        self.phase = BootPhase::Ready;
        self.ready = true;
        klog::record(
            b"GspReady",
            self.static_info.fb_length,
            u64::from(self.static_info.sm_count),
            u64::from(bar0.read32(NV_PFB_PRI_MMU_WPR2_ADDR_LO)),
            u64::from(bar0.read32(NV_PFB_PRI_MMU_WPR2_ADDR_HI)),
        );
        Ok(())
    }

    /// Helper that encodes `self.wire_buf[..len]` into `self.scratch` and pushes to `cmdq`
    /// without borrowing `self` twice or copying onto the kernel stack.
    #[inline(never)]
    fn push_wire_rpc(
        &mut self,
        bar0: Option<&mut MappedBar0>,
        function: u32,
        len: usize,
    ) -> Result<u32, NvStatus> {
        let seq = self.rpc_seq;
        self.rpc_seq = self.rpc_seq.wrapping_add(1);
        let rpc = RpcHeader::request(function, len as u32, seq, 0);
        let (total, pages) = pack_message_620(
            &mut self.scratch,
            NVDM_TYPE_RM_RPC,
            &rpc,
            &self.wire_buf[..len],
            false,
            None,
        )
        .map_err(|_| NvStatus::INVALID_ARGUMENT)?;

        let q = self.queues;
        let cnt = q.count;
        let mut wptr = self.shm_rd32(q.cmdq_write_ptr());
        if wptr >= cnt {
            return Err(NvStatus::INVALID_DATA);
        }
        let deadline = now_us().saturating_add(2_000_000);
        loop {
            let rptr = self.shm_rd32(q.cmdq_read_ptr()) % cnt;
            let mut free = rptr + cnt - wptr - 1;
            if free >= cnt {
                free -= cnt;
            }
            if free >= pages {
                break;
            }
            if now_us() >= deadline {
                return Err(NvStatus::TIMEOUT);
            }
            sleep_us(500);
        }
        let Some(shm) = self.shm_dma.as_mut() else {
            return Err(NvStatus::INSUFFICIENT_RESOURCES);
        };
        let shm_ptr = shm.as_mut_ptr();
        let mut src_off = 0usize;
        for _ in 0..pages {
            let dst_off = q.cmdq_entry(wptr) as usize;
            let chunk = (total - src_off).min(MSG_PAGE_BYTES);
            unsafe {
                copy_to_dma(
                    shm_ptr.add(dst_off),
                    &self.scratch[src_off..src_off + chunk],
                );
                let mut z = chunk;
                while z < MSG_PAGE_BYTES {
                    ptr::write_volatile(shm_ptr.add(dst_off + z), 0);
                    z += 1;
                }
            }
            src_off += chunk;
            wptr = (wptr + 1) % cnt;
        }
        core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
        self.shm_wr32(q.cmdq_write_ptr(), wptr);
        core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
        if let Some(b0) = bar0 {
            b0.write32(NV_PGSP_QUEUE_HEAD_0, 0);
        }
        Ok(seq)
    }

    /// Dispatches a WDDM escape through `RmServer`.
    #[inline(never)]
    pub unsafe fn dispatch_escape(
        &mut self,
        _bar0: &mut MappedBar0,
        rm_server: &mut RmServer,
        identity: Option<ProbedIdentity>,
        buf: &mut [u8],
    ) -> Result<usize, NvStatus> {
        dispatch_escape_with_gsp(rm_server, identity, None, buf)
    }
}
