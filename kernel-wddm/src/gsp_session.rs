//! NonPagedPool live GSP-RM DMA session (`cmdq`/`msgq`/Radix3/WPR2/LibOS3/Crashcat)
//! for `DxgkDdiStartDevice` boot, live RPC forwarding, and `StopDevice`/`RemoveDevice` teardown.

use crate::dma::{DmaAllocation, DEFAULT_DMA_MAX_PHYS};
use crate::firmware::load_driver_store_gsp;
use crate::nt::{ExAllocatePool2, ExFreePoolWithTag, NVWIN_POOL_TAG, POOL_FLAG_NON_PAGED};
use crate::pci::MappedBar0;
use core::mem::size_of;
use nv_win_abi::NvStatus;
use nv_win_core::gpu::chip_arch::ArchFamily;
use nv_win_core::gpu::fsp;
use nv_win_core::gpu::ga10x_gsp::build_libos3_args;
use nv_win_core::gpu::gsp_live::{ConfidentialComputeState, GspLiveQueue, LibosLogCursor};
use nv_win_core::gpu::gsp_rpc::{
    BootPhase, GspStaticConfigInfo, GspSystemInfo, GspUnlockRegistryConfig, MSG_PAGE_BYTES,
};
use nv_win_core::gpu::gsp_transport::{
    boot_gb202_fsp_and_gsp_rm, Gb202BootConfig, GspBootHost, RingIndices,
};
use nv_win_core::gpu::{MmioAccess, ProbedIdentity};
use nv_win_core::rmapi::{dispatch_escape_with_gsp, GspRingForwarder, RmServer};

/// Number of 4 KiB pages per GSP command/message queue ring (16 pages = 64 KiB).
const GSP_RING_PAGES: u32 = 16;
const GSP_RING_BYTES: usize = (GSP_RING_PAGES as usize) * MSG_PAGE_BYTES;
const GSP_LOG_BYTES: usize = 0x1_0000;

/// Live kernel-mode BAR0 `GspBootHost` adapter.
struct LiveBar0BootHost<'a> {
    bar0: &'a mut MappedBar0,
}

impl MmioAccess for LiveBar0BootHost<'_> {
    fn read32(&self, offset: u32) -> u32 {
        self.bar0.read32(offset)
    }
    fn write32(&mut self, offset: u32, value: u32) {
        self.bar0.write32(offset, value);
    }
}

impl GspBootHost for LiveBar0BootHost<'_> {
    fn step_device(&mut self, _cmdq_ring: &[u8], _msgq_ring: &mut [u8]) {
        // On real silicon, GSP-RM executes asynchronously on the RISC-V core;
        // issue a single MMIO read barrier to flush posted PCIe writes.
        let _ = self.bar0.read32(0x0);
    }
}

/// NonPagedPool-allocated coherent DMA state for an active GSP-RM session.
/// Kept strictly off the kernel stack to preserve `largest_stack <= 1024`.
pub struct GspRuntimeSession {
    pub ready: bool,
    pub indices: RingIndices,
    pub live_queue: GspLiveQueue,
    pub log_cursor: LibosLogCursor,
    pub cc_state: ConfidentialComputeState,
    pub static_info: GspStaticConfigInfo,
    pub cmdq_dma: Option<DmaAllocation>,
    pub msgq_dma: Option<DmaAllocation>,
    pub radix3_dma: Option<DmaAllocation>,
    pub wpr_meta_dma: Option<DmaAllocation>,
    pub libos_args_dma: Option<DmaAllocation>,
    pub fmc_args_dma: Option<DmaAllocation>,
    pub sysmem_flush_dma: Option<DmaAllocation>,
    pub log_init_dma: Option<DmaAllocation>,
    pub log_intr_dma: Option<DmaAllocation>,
    pub log_rm_dma: Option<DmaAllocation>,
    pub crash_report_dma: Option<DmaAllocation>,
    pub boot_cfg: Gb202BootConfig,
    pub scratch: [u8; MSG_PAGE_BYTES],
}

impl GspRuntimeSession {
    /// Allocates and zero-initializes a `GspRuntimeSession` in NonPagedPool.
    #[inline(never)]
    pub unsafe fn alloc_uninit() -> *mut Self {
        let raw =
            unsafe { ExAllocatePool2(POOL_FLAG_NON_PAGED, size_of::<Self>(), NVWIN_POOL_TAG) };
        if raw.is_null() {
            return core::ptr::null_mut();
        }
        let ptr = raw.cast::<Self>();
        unsafe {
            core::ptr::write_bytes(ptr, 0, 1);
            (*ptr).indices = RingIndices::new(GSP_RING_PAGES);
            (*ptr).live_queue = GspLiveQueue::new(GSP_RING_PAGES);
            (*ptr).log_cursor = LibosLogCursor::new();
            (*ptr).cc_state = ConfidentialComputeState::new();
            (*ptr).static_info = GspStaticConfigInfo::default();
        }
        ptr
    }

    /// Releases all coherent DMA buffers owned by this session.
    #[inline(never)]
    pub fn release_dma(&mut self) {
        self.ready = false;
        self.indices.phase = BootPhase::Reset;
        if let Some(mut d) = self.cmdq_dma.take() {
            d.free();
        }
        if let Some(mut d) = self.msgq_dma.take() {
            d.free();
        }
        if let Some(mut d) = self.radix3_dma.take() {
            d.free();
        }
        if let Some(mut d) = self.wpr_meta_dma.take() {
            d.free();
        }
        if let Some(mut d) = self.libos_args_dma.take() {
            d.free();
        }
        if let Some(mut d) = self.fmc_args_dma.take() {
            d.free();
        }
        if let Some(mut d) = self.sysmem_flush_dma.take() {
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
        if let Some(mut d) = self.crash_report_dma.take() {
            d.free();
        }
    }

    /// Destroys a NonPagedPool `GspRuntimeSession` pointer safely.
    #[inline(never)]
    pub unsafe fn destroy(ptr: *mut Self) {
        if !ptr.is_null() {
            unsafe {
                (*ptr).release_dma();
                ExFreePoolWithTag(ptr.cast(), NVWIN_POOL_TAG);
            }
        }
    }

    /// Allocates coherent DMA rings/metadata, loads DriverStore GSP firmware, probes CC state,
    /// and executes `boot_gb202_fsp_and_gsp_rm` + CPU sequencer on `GB202` hardware.
    ///
    /// On error (e.g. firmware not staged yet or Pre-GSP SKU), cleans up every DMA allocation
    /// and leaves `self.ready = false` so `RmServer` can continue in local fallback mode.
    #[inline(never)]
    pub unsafe fn try_start_live(
        &mut self,
        bar0: &mut MappedBar0,
        identity: ProbedIdentity,
        fb_size: u64,
    ) -> Result<(), NvStatus> {
        self.release_dma();

        if identity.gsp_firmware.is_none() {
            return Err(NvStatus::NOT_SUPPORTED);
        }

        let _ = self.cc_state.probe_hw(bar0);

        let fw_buf = match unsafe { load_driver_store_gsp(identity.arch_family) } {
            Ok(b) => b,
            Err(_) => return Err(NvStatus::OBJECT_NOT_FOUND),
        };

        // Allocate coherent DMA surfaces for GSP-RM boot & RPC transport.
        self.cmdq_dma =
            unsafe { DmaAllocation::alloc_coherent(GSP_RING_BYTES, DEFAULT_DMA_MAX_PHYS) };
        self.msgq_dma =
            unsafe { DmaAllocation::alloc_coherent(GSP_RING_BYTES, DEFAULT_DMA_MAX_PHYS) };
        self.radix3_dma = unsafe { DmaAllocation::alloc_coherent(0x1_0000, DEFAULT_DMA_MAX_PHYS) };
        self.wpr_meta_dma = unsafe { DmaAllocation::alloc_coherent(0x1000, DEFAULT_DMA_MAX_PHYS) };
        self.libos_args_dma =
            unsafe { DmaAllocation::alloc_coherent(0x1000, DEFAULT_DMA_MAX_PHYS) };
        self.fmc_args_dma = unsafe { DmaAllocation::alloc_coherent(0x1000, DEFAULT_DMA_MAX_PHYS) };
        self.sysmem_flush_dma =
            unsafe { DmaAllocation::alloc_coherent(0x1000, DEFAULT_DMA_MAX_PHYS) };
        self.log_init_dma =
            unsafe { DmaAllocation::alloc_coherent(GSP_LOG_BYTES, DEFAULT_DMA_MAX_PHYS) };
        self.log_intr_dma =
            unsafe { DmaAllocation::alloc_coherent(GSP_LOG_BYTES, DEFAULT_DMA_MAX_PHYS) };
        self.log_rm_dma =
            unsafe { DmaAllocation::alloc_coherent(GSP_LOG_BYTES, DEFAULT_DMA_MAX_PHYS) };
        self.crash_report_dma =
            unsafe { DmaAllocation::alloc_coherent(0x1000, DEFAULT_DMA_MAX_PHYS) };

        let (
            Some(cmdq),
            Some(msgq),
            Some(radix3),
            Some(wpr_meta),
            Some(libos_args),
            Some(fmc_args),
            Some(sysmem_flush),
            Some(log_init),
            Some(log_intr),
            Some(log_rm),
            Some(crash_report),
        ) = (
            self.cmdq_dma.as_mut(),
            self.msgq_dma.as_mut(),
            self.radix3_dma.as_ref(),
            self.wpr_meta_dma.as_ref(),
            self.libos_args_dma.as_mut(),
            self.fmc_args_dma.as_ref(),
            self.sysmem_flush_dma.as_ref(),
            self.log_init_dma.as_ref(),
            self.log_intr_dma.as_ref(),
            self.log_rm_dma.as_ref(),
            self.crash_report_dma.as_ref(),
        )
        else {
            self.release_dma();
            return Err(NvStatus::INSUFFICIENT_RESOURCES);
        };

        // Populate LibOS3 memory region init arguments into coherent DMA.
        let libos_tbl = build_libos3_args(
            log_init.phys_addr(),
            log_intr.phys_addr(),
            log_rm.phys_addr(),
            GSP_LOG_BYTES as u64,
            cmdq.phys_addr(),
            msgq.phys_addr(),
            GSP_RING_BYTES as u64,
        );
        if libos_tbl
            .write_le_bytes(unsafe { libos_args.as_bytes_mut() })
            .is_err()
        {
            self.release_dma();
            return Err(NvStatus::INVALID_ARGUMENT);
        }

        // Only Blackwell2 FSP CoT boot is invoked live here; other GSP families remain queued
        // until their VBIOS FWSEC/Booter path runs in live bring-up.
        if identity.arch_family != ArchFamily::Blackwell2 {
            return Err(NvStatus::NOT_SUPPORTED);
        }

        let fmc = match fsp::parse_fmc(fw_buf.as_slice()) {
            Ok(f) => f,
            Err(_) => {
                self.release_dma();
                return Err(NvStatus::INVALID_DATA);
            }
        };

        self.boot_cfg.boot_id = identity.boot_id;
        self.boot_cfg.fb_size = if fb_size != 0 { fb_size } else { 32u64 << 30 };
        self.boot_cfg.sysmem_flush_dma = sysmem_flush.phys_addr();
        self.boot_cfg.fmc_dma = radix3.phys_addr();
        self.boot_cfg.fmc_args_dma = fmc_args.phys_addr();
        self.boot_cfg.wpr_meta_dma = wpr_meta.phys_addr();
        self.boot_cfg.libos_args_dma = libos_args.phys_addr();
        self.boot_cfg.radix3_elf_dma = radix3.phys_addr();
        self.boot_cfg.signature_dma = radix3.phys_addr();
        self.boot_cfg.crash_report_dma = crash_report.phys_addr();
        self.boot_cfg.ring_pages = GSP_RING_PAGES;
        self.boot_cfg.max_poll_iters = 1024;
        self.boot_cfg.confidential_compute = self.cc_state.hw_cc_enabled;
        self.boot_cfg.sys_info = GspSystemInfo::default();
        self.boot_cfg.unlock_cfg = GspUnlockRegistryConfig::default();

        let mut host = LiveBar0BootHost { bar0 };
        let res = boot_gb202_fsp_and_gsp_rm(
            &mut host,
            fw_buf.as_slice(),
            &fmc,
            &self.boot_cfg,
            unsafe { cmdq.as_bytes_mut() },
            unsafe { msgq.as_bytes_mut() },
            &mut self.scratch,
        );
        match res {
            Ok(outcome) => {
                self.indices = outcome.indices;
                self.static_info = outcome.static_info;
                self.ready = true;
                Ok(())
            }
            Err(e) => {
                self.release_dma();
                Err(e)
            }
        }
    }

    /// Dispatches a WDDM escape through `RmServer`, forwarding flat RM RPCs to live GSP-RM
    /// whenever `self.ready` is true and both DMA rings are mapped.
    #[inline(never)]
    pub unsafe fn dispatch_escape(
        &mut self,
        bar0: &mut MappedBar0,
        rm_server: &mut RmServer,
        identity: Option<ProbedIdentity>,
        buf: &mut [u8],
    ) -> Result<usize, NvStatus> {
        if self.ready {
            if let (Some(cmdq), Some(msgq)) = (self.cmdq_dma.as_mut(), self.msgq_dma.as_mut()) {
                let mut host = LiveBar0BootHost { bar0 };
                let mut fwd = GspRingForwarder {
                    host: &mut host,
                    indices: &mut self.indices,
                    cmdq_ring: unsafe { cmdq.as_bytes_mut() },
                    msgq_ring: unsafe { msgq.as_bytes_mut() },
                    scratch: &mut self.scratch,
                    max_rpc_bytes: MSG_PAGE_BYTES - 0x40,
                    max_poll_iters: 1024,
                };
                return dispatch_escape_with_gsp(rm_server, identity, Some(&mut fwd), buf);
            }
        }
        dispatch_escape_with_gsp(rm_server, identity, None, buf)
    }
}
