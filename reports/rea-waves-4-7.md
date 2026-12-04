# REA Milestone Report: Waves 4–7 (`nvdriver-windows`)

**Date:** 2026-12-03 UTC  
**Target Silicon:** NVIDIA GeForce RTX 5090 (`GB202`, `Blackwell2`, `PCI\VEN_10DE&DEV_2B85`) + full Maxwell–Rubin multi-gen core  
**Reference Baselines (external, outside git):** NVIDIA `621.47 WHQL` (R620 WDDM), `621.14` (R620 TCC), `582.78` (R580 WDDM), `582.99` (R580 TCC)  
**Evidence Categories:** `[A]` Static REA against reference binaries; `[V]` Offline Rust unit/layout/fake-GSP tests & PE32+ kernel hygiene gate. *(Zero live VFIO VM or physical silicon runs claimed in this report.)*

---

## 1. Executive Summary

Waves 4 through 7 brought `nvdriver-windows` from a Wave 3 minimal escape skeleton to a complete, offline-verified **100% pure `#![no_std]` Rust** Windows WDDM 3.3 miniport (`nvdriver_wddm.sys`, zero C/C++ driver code) covering:

1. **Wave 4 (`26bdb1f`) — Windows Coherent DMA, R620 GSP-RM Transport & `GB202` Boot Pipeline:**
   - Added `DmaAllocation` RAII wrapper in `kernel-wddm/src/dma.rs` over `ntoskrnl.exe!MmAllocateContiguousMemorySpecifyCache`, `MmGetPhysicalAddress`, and `MmFreeContiguousMemorySpecifyCache` (all verified statically imported by `621.47` `nvlddmkm.sys` `[A]`).
   - Ported `#![no_std]`, `#![forbid(unsafe_code)]` R620 GSP-RM transport (`gsp_transport.rs`, `gsp_rpc.rs`, `gsp_boot.rs`): `QueueRing`, `RingIndices`, `ContinuationSplitter`/`ContinuationAssembler` (`0x47`), `GspSystemInfo` (`0x3a8` B), `GspStaticConfigInfo`, `GspUnlockRegistryConfig`/`pack_unlock_registry`, `GspRadix3Layout`/`PageRun`, and `boot_gb202_fsp_and_gsp_rm`.
   - Verified offline (`[V]`) end-to-end `GB202` (32 GiB RTX 5090, `0x1b2`) boot walking `ELF64 parse + Radix3 + WPR2 -> FSP CoT -> GSP release -> GSP_SET_SYSTEM_INFO -> SET_REGISTRY (unlocks) -> GSP_INIT_DONE -> GET_GSP_STATIC_INFO -> GSP_INIT_POST_OBJGPU -> BootPhase::Ready` against both a synthetic ELF and the real external `621.47` `gsp_ga10x.bin` (`.fwversion = "620.85.01"`, `.fwsignature_gb20x = 0x1000` B).

2. **Wave 5 (`e9151af`) — Complete `621.47` RM (`0x0500_xxxx`) & KMD (`0x01000001`) Escape Surface:**
   - REA-verified (`[A]`) all 18 RM `0x0500_xxxx` escape opcodes plus `0x01000001` (`KMD_ADAPTER_INFO`, `0xc0` B) in `621.47` `nvcuda64.dll` and documented every packet size & field offset in `analysis/closed-driver-621/rm-escapes-0500.md`.
   - Discovered the critical `NvlEscapeHeader+0x2c` (`escape_result >= 1`) completion flag checked by `nvcuda64.dll` (`0x1802857af`, `0x1802862ce`) after `D3DKMTEscape` returns `STATUS_SUCCESS`, and the inline-parameter D3DKMTEscape variants `0x0500002a` (`RM_ALLOC_INLINE`) & `0x0500002b` (`RM_CONTROL_INLINE`).
   - Implemented exact `Wire` codecs with `size_of`/`offset_of`/roundtrip tests in `src/common/abi/src/wddm.rs` and wired all handlers into `RmServer` (`src/nvidia/src/rmapi/mod.rs`) across both `DxgkDdiEscape` and `\\.\NvAdminDevice` `DeviceIoControl(0x08DE0008)`.

3. **Wave 6 (`6a0ce89`) — Core CUDA/NVML RM Controls, Multi-Gen Admission & R580 Cross-Branch Audit:**
   - Ported core `NV0000_CTRL_SYSTEM_*` / `NV0000_CTRL_GPU_*`, `NV0080_CTRL_*`, `NV2080_CTRL_GPU_*`, `NV2080_CTRL_FB_*`, `NV2080_CTRL_MC_*`, `NV2080_CTRL_BUS_*`, `NV2080_CTRL_FIFO_*`, `NV2080_CTRL_GR_*`, `NV2080_CTRL_THERMAL_*`, and `NV2080_CTRL_GSP_*` controls into `src/nvidia/src/rmapi/controls.rs`, preserving `nvdriver`'s unlocks (Resizable BAR, unrestricted PCIe/BAR1 P2P, unlimited NVENC sessions `0xFFFF`, unprivileged profiling, no hypervisor CPUID downgrade).
   - Expanded `src/nvidia/src/hardware.rs` with full Maxwell 1/2, Pascal, Volta, Turing, Ampere, Ada, Hopper, Blackwell 1/2, Rubin, and unlocked CMP mining SKU PCI admission (`admit_pci_device`, `pci_admitted`).
   - Diffed `582.78`/`582.99` vs `621.14`/`621.47` (`analysis/closed-driver-582/r580-vs-r620-diff.md` `[A]`): confirmed byte-identical `0x608` B WDDM 3.3 `0x11007` `DriverEntry`, `displib!DxgkInitialize` (`0x00230047`/`0x0023003F`), `NvlEscapeHeader`, and `\\.\NvAdminDevice` `0x08DE0008`, while documenting the `UMDRIVERPRIVATE` size evolution (`0x24a`/`0xC115` in R580 vs `0x24a`/`0xCDF8` in R620).

4. **Wave 7 — WDDM 3.3 Device, Allocation, Context, Paging, Submission & Interrupt DDI Wiring + INF Audit:**
   - REA-verified (`[A]`) all 16 additional `DRIVER_INITIALIZATION_DATA` offsets directly from `621.47` `nvlddmkm.sys` (`0x1461f2e10` trampoline filler & `0x1461f3f70` backing table at `0x1413e11c8`), including non-paged `_KTEXT` confirmation for `DxgkDdiSubmitCommand` (`+0x0d0`), `DxgkDdiPreemptCommand` (`+0x0d8`), and `DxgkDdiSubmitCommandVirtual` (`+0x2d0`, `0x140e087e0` reading `hContext` at `+0x00`, `SubmissionFenceId` at `+0x28`, `NodeOrdinal` at `+0x38`, `EngineAffinity` at `+0x3c`).
   - Built `#![forbid(unsafe_code)]` `WddmState` (`src/nvidia/src/wddm_state.rs`) and wired all **29** WDDM 3.3 callbacks with compile-time `offset_of!` proofs in `kernel-wddm/src/dxgk.rs`.
   - Audited `packaging/inf/nvdriver_wddm.inf` against `621.47` `nv_dispi.inf` (`TargetOSVersion = NTamd64.10.0...17763`, `FeatureScore = CF`, `MSISupported = 1`, `MessageNumberLimit = 1`, `ServiceBinary = %13%\nvdriver_wddm.sys`, `PCI\VEN_10DE&DEV_2B85` / `2B87` / `1DB5`).

---

## 2. Final Offline Validation Gate Summary (`[V]`)

Command: `powershell -NoProfile -ExecutionPolicy Bypass -File tools\validate_all.ps1`

| Gate | Result | Details |
|---|---|---|
| `1/6` `cargo fmt --check` (workspace) | **PASS** | 0 formatting diffs |
| `2/6` `cargo fmt --check` (`kernel-wddm`) | **PASS** | 0 formatting diffs |
| `3/6` `cargo clippy --workspace --all-targets -- -D warnings` | **PASS** | 0 warnings |
| `4/6` `cargo test --workspace` | **PASS** | **19/19 PASS** (`4` `nv-win-abi` + `15` `nv-win-core`, incl. real external `621.47` `gsp_ga10x.bin` ELF + fake-GSP `GB202` boot) |
| `5/6` `tools/build_sys.ps1` | **PASS** | `target/wddm/nvdriver_wddm.sys` — **`26,624` bytes**, SHA-256 `790fe2f66e502f445e3168aec6aa4f0e5069954f1f917480f09fdf44fa208334` |
| `6/6` `tools/check_kernel_module.py` + `test_pe_gate_cases.py` | **PASS** | AMD64 `0x8664`, `IMAGE_SUBSYSTEM_NATIVE (1)`, `DllCharacteristics = 0x01e0`, `ntoskrnl.exe` only (`17` imports), **`largest_stack: 144` bytes** (`<= 1024`), **`simd_instructions: 0`**, **7/7** PE gate self-tests |

---

## 3. Next Steps for Live VFIO Bring-Up (Phase 2)

1. Install Windows WDK `10.0.26100.0` (for `inf2cat.exe` catalog generation) inside a disposable test-signed VFIO Windows 11 VM with KDNET WinDbg attached and RTX 5090 (`PCI\VEN_10DE&DEV_2B85`) passed through (keeping VirtIO GPU as primary display).
2. Capture canonical stock `621.47` `D3DKMTEscape` / `\\.\NvAdminDevice` / `nvcuda64.dll` / `nvml.dll` transcripts on the passthrough RTX 5090.
3. Load test-signed `nvdriver_wddm.sys`, confirm `DriverEntry` -> `DxgkDdiAddDevice` -> `DxgkDdiStartDevice` (live `PMC_BOOT_42` `0x1b2` probe + FSP CoT -> GSP-RM boot) -> clean unload, and replay the canonical stock transcripts.
