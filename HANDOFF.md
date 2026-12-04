# Engineering Handoff Log (`nvdriver-windows`)

Running engineering log for `nvdriver-windows` (latest status at the top). Update this file before any live VFIO Windows VM or bare-metal hardware bring-up run so exact commit SHAs, test environments, and artifact digests are persisted on disk before any potential bugcheck.

---

## 0. Latest Status (2026-12-03 — REA Wave 8 Complete; Waves 8–13 Push In Progress)

- **REA Wave 8 (Live `GB202` GSP-RM Boot, CPU Sequencer, Live RPC Forwarding & NT Spinlock IRQL Guards) complete and passing 6/6 `tools/validate_all.ps1` (`target/wddm/nvdriver_wddm.sys`: `55,808` bytes, SHA-256 `eb7e1ce798905012b8facdb7dbb15336f630e4cc70fa82520bf9641a1fe54685`, `ntoskrnl.exe` only (29 imports), `largest_stack: 760`, `simd_instructions: 0`, `25/25` Rust tests + `7/7` PE gate self-tests):**
  - **Ported `nvdriver` GSP-RM live/sequencer/pointer-control modules (`src/nvidia/src/gpu/{gsp_live.rs,gsp_sequencer.rs,gsp_pointer_controls.rs,gsp_split_turing.rs,ga10x_gsp.rs}`):** `#![no_std]` + `#![forbid(unsafe_code)]` implementations of `GspLiveQueue`, `LibosLogCursor`, `ConfidentialComputeState`, `execute_rpc_sequencer` (`GSP_RUN_CPU_SEQUENCER` `0x1002`, wired into `boot_gb202_fsp_and_gsp_rm`), `NVP64_CONTROLS_620`/`580` pointer-control filter, Turing runlist/engine exposure filter, and LibOS3 init-args builder.
  - **Live `DxgkDdiStartDevice` GSP-RM boot & teardown (`kernel-wddm/src/{gsp_session.rs,dxgk.rs,pci.rs,firmware.rs}`):** Extracts BAR0/BAR1/BAR2, verifies PCI admission via `NV_PCFG` (`0x88000`) -> `hardware::admit_pci_device`, loads DriverStore `gsp_ga10x.bin`/`gsp_tu10x.bin`, allocates coherent DMA surfaces (`cmdq`/`msgq`/Radix3/WPR2/LibOS3/FMC/log/crashcat) in NonPagedPool `GspRuntimeSession`, runs `boot_gb202_fsp_and_gsp_rm` + CPU sequencer, and cleanly frees every DMA surface in `StopDevice`/`RemoveDevice`.
  - **Live GSP-RM RPC forwarding (`src/nvidia/src/rmapi/mod.rs`):** Added `GspRpcForwarder` + `GspRingForwarder` (`CONTINUATION_RECORD` `0x47` fragmented TX/RX) forwarding flat `RM_ALLOC`, `RM_CONTROL`, `RM_FREE`, `MAP_MEMORY_DMA`, and `UNMAP_MEMORY_DMA` over the GSP ring while keeping pointer controls and local unlocks strictly CPU-RM local, verified offline (`[V]`).
  - **NT Spinlock IRQL guards (`kernel-wddm/src/{sync.rs,nt.rs}`, `defs/ntoskrnl.def`):** Added `SpinLock` RAII wrappers over `KeInitializeSpinLock`, `KeAcquireSpinLockRaiseToDpc`, `KeReleaseSpinLock`, `KeAcquireSpinLockAtDpcLevel`, `KeReleaseSpinLockFromDpcLevel`, and `KeGetCurrentIrql` (all verified in `621.47` `nvlddmkm.sys` imports `[A]`).

### Previous Milestone (2026-12-03 — REA Wave 7, `2a390a5`)

- **REA Wave 7 (WDDM 3.3 Device, Allocation, Context, Paging, Submission & Interrupt DDI Wiring + INF Audit + Wave 4–7 Report) complete and passing 6/6 `tools/validate_all.ps1` (`target/wddm/nvdriver_wddm.sys`: `26,624` bytes, SHA-256 `790fe2f66e502f445e3168aec6aa4f0e5069954f1f917480f09fdf44fa208334`, `ntoskrnl.exe` only (17 imports), `largest_stack: 144`, `simd_instructions: 0`, `19/19` Rust tests + `7/7` PE gate self-tests):**
  - **16 additional REA-verified WDDM 3.3 DDI slots wired (`kernel-wddm/src/dxgk.rs`, `[A][V]`):** Verified exact `DRIVER_INITIALIZATION_DATA` byte offsets directly in `621.47` `nvlddmkm.sys` (`0x1461f2e10` / `0x1461f3f70` backing table `0x1413e11c8`) with compile-time `offset_of!` proofs for all **29** wired callbacks including `QueryChildRelations` (`+0x040`), `QueryChildStatus` (`+0x048`), `SetPowerState` (`+0x058`), `CreateDevice` (`+0x090`), `CreateAllocation` (`+0x098`), `DestroyAllocation` (`+0x0a0`), `DescribeAllocation` (`+0x0a8`), `GetStandardAllocationDriverData` (`+0x0b0`), `SubmitCommand` (`+0x0d0` NP), `PreemptCommand` (`+0x0d8` NP), `BuildPagingBuffer` (`+0x0e0`), `ControlInterrupt` (`+0x180`), `DestroyDevice` (`+0x190`), `CreateContext` (`+0x1d0`), `DestroyContext` (`+0x1d8`), and `SubmitCommandVirtual` (`+0x2d0` NP, `0x140e087e0`).
  - **Clean-room `#![forbid(unsafe_code)]` WDDM resource state machine (`src/nvidia/src/wddm_state.rs`):** Tracks WDDM devices, allocations, contexts/channels, paging ops, standard + virtual command submissions, preemptions, interrupt enable masks, and D0–D3 power states in-place inside NonPagedPool `WddmAdapterContext` (zero stack bloat).
  - **Clean-room INF audit (`packaging/inf/nvdriver_wddm.inf`) & Milestone Report (`reports/rea-waves-4-7.md`):** Aligned INF OS floor (`NTamd64.10.0...17763`), `FeatureScore = CF`, MSI properties, and RTX 5090/5090 D/V100 hardware IDs against `621.47` `nv_dispi.inf`.

### Previous Milestone (2026-12-03 — REA Wave 6, `6a0ce89`)

- **REA Wave 6 (Core CUDA/NVML RM Controls, Full Maxwell–Rubin PCI Admission & R580 vs R620 Cross-Branch Audit) complete and passing 6/6 `tools/validate_all.ps1` (`target/wddm/nvdriver_wddm.sys`: `23,552` bytes, SHA-256 `69c6eb1612c606b1880eb51a8864cb2ac5be9220fa76fe8b780000f8798b8153`, `largest_stack: 144`, `simd_instructions: 0`, `18/18` Rust tests + `7/7` PE gate self-tests):**
  - **Core RM controls with `nvdriver` unlocks (`src/nvidia/src/rmapi/controls.rs`, `src/nvidia/src/rmapi/mod.rs`):** Ported `NV0000_CTRL_SYSTEM_*` / `NV0000_CTRL_GPU_*`, `NV0080_CTRL_*`, `NV2080_CTRL_GPU_*`, `NV2080_CTRL_FB_*`, `NV2080_CTRL_MC_*`, `NV2080_CTRL_BUS_*`, `NV2080_CTRL_FIFO_*`, `NV2080_CTRL_GR_*`, `NV2080_CTRL_THERMAL_*`, and `NV2080_CTRL_GSP_*`, wired into `0x0500002b` (`RM_CONTROL_INLINE`). Preserves Resizable BAR, unlocked PCIe/BAR1 P2P, unlimited NVENC sessions (`0xFFFF`), unprivileged profiling, and bare-metal virtualization reporting; unit-tested for both `GB202` (RTX 5090) and `GV100` (Tesla V100).
  - **Multi-gen PCI admission (`src/nvidia/src/hardware.rs`):** Expanded static PCI table across Maxwell 1/2, Pascal, Volta, Turing, Ampere, Ada, Hopper, Blackwell 1/2, Rubin, and unlocked CMP mining cards (`CMP 100-100/210`, `CMP 170HX`, `CMP 90HX/70HX/50HX/40HX/30HX`, `P102-100`).
  - **R580 vs R620 cross-branch REA audit (`analysis/closed-driver-582/r580-vs-r620-diff.md`, `[A]`):** Diffed `582.78`/`582.99` vs `621.14`/`621.47` (`nvlddmkm.sys` + `nvcuda64.dll`), confirming byte-identical WDDM 3.3 `0x11007`/`0x608` `DriverEntry`, `displib!DxgkInitialize`, `NvlEscapeHeader`, and `NvAdminDevice` `0x08DE0008`, while documenting the `UMDRIVERPRIVATE` size jump (`0x24a`/`0xC115` in R580 -> `0x24a`/`0xCDF8` in R620).

### Previous Milestone (2026-12-03 — REA Wave 5, `e9151af`)

- **REA Wave 5 (Complete `621.47` RM `0x0500_xxxx` & KMD `0x01000001` Escape Surface) complete and passing 6/6 `tools/validate_all.ps1` (`target/wddm/nvdriver_wddm.sys`: `16,384` bytes, SHA-256 `cf378301f988639499d33d7ce9603d4a1d9fcdc424480fee1c72c59b3cd63add`, `largest_stack: 144`, `simd_instructions: 0`, `17/17` Rust tests + `7/7` PE gate self-tests):**
  - **Complete REA documentation (`analysis/closed-driver-621/rm-escapes-0500.md`, `[A]`):** Verified exact buffer sizes, payload offsets, and transports for all 18 RM `0x0500_xxxx` escapes plus `0x01000001` (`KMD_ADAPTER_INFO`, `0xc0` B) directly in `621.47` `nvcuda64.dll` (`0x180285755..0x1802862f3`, `0x1804125a0..0x180414b80`). Discovered the critical `NvlEscapeHeader+0x2c` (`escape_result >= 1`) completion contract checked by `nvcuda64.dll` after `D3DKMTEscape`.
  - **Exact `Wire` codecs & layout tests (`src/common/abi/src/wddm.rs`):** Added `KmdAdapterInfo`, `RmConfigGet`, `RmVidHeapControl`, `RmI2cAccess`, `RmMapMemory`, `RmMapMemoryDma`, `RmUnmapMemoryDma`, `RmAllocContextDma2`, `RmBindContextDma`, `RmAllocMemory64`, `RmAllocInlineHeader` (`0x0500002a`), and `RmControlInlineHeader` (`0x0500002b`).
  - **Stateful `RmServer` escape handlers (`src/nvidia/src/rmapi.rs`):** Wired all 18 RM escapes + `KMD_ADAPTER_INFO` across both `DxgkDdiEscape` and `\\.\NvAdminDevice` `DeviceIoControl(0x08DE0008)` using `#[inline(never)]` helpers to keep kernel stack frames `<= 144` bytes, with stateful VRAM bump allocator and GPU VA DMA mapping table.

### Previous Milestone (2026-12-03 — REA Wave 4, `26bdb1f`)

- **REA Wave 4 (Windows Coherent DMA, R620 GSP-RM Transport & `GB202` End-to-End Boot Pipeline) complete and passing 6/6 `tools/validate_all.ps1` (`target/wddm/nvdriver_wddm.sys`: `12,800` bytes, SHA-256 `4432f1938ea540e4b5cd4b66a0f245901f6e5bef2b433ebcce38d7c6b38b47de`, `largest_stack: 120`, `simd_instructions: 0`, `15/15` Rust tests + `7/7` PE gate self-tests):**
  - **Windows coherent DMA allocator (`kernel-wddm/src/dma.rs`, `kernel-wddm/src/nt.rs`, `kernel-wddm/defs/ntoskrnl.def`):** Added `DmaAllocation` RAII wrapper over `MmAllocateContiguousMemorySpecifyCache`, `MmGetPhysicalAddress`, and `MmFreeContiguousMemorySpecifyCache` (all verified present in `621.47` `nvlddmkm.sys` static imports), with `PageRun` interop and volatile zero-fill (zero SIMD/CRT emissions).
  - **R620 GSP-RM transport & Radix3 builder (`src/nvidia/src/gpu/gsp_transport.rs`, `gsp_rpc.rs`, `gsp_boot.rs`):** Ported `QueueRing`, `RingIndices`, `ContinuationSplitter`/`ContinuationAssembler` (`0x47`), `GspSystemInfo` (`0x3a8` B), `GspStaticConfigInfo`, `GspUnlockRegistryConfig`/`pack_unlock_registry`, `GspRadix3Layout`/`PageRun`/`LibosMemoryRegionInitArgument`, and `boot_gb202_fsp_and_gsp_rm`.
  - **Offline end-to-end `GB202` fake-GSP boot test (`[V]`):** Proves 32 GiB RTX 5090 (`0x1b2`) executes `ELF64 parse + Radix3 + WPR2 -> FSP CoT -> GSP release -> GSP_SET_SYSTEM_INFO -> SET_REGISTRY (unlocks) -> GSP_INIT_DONE -> GET_GSP_STATIC_INFO -> GSP_INIT_POST_OBJGPU -> BootPhase::Ready` on synthetic ELF and real external `621.47` `gsp_ga10x.bin`.

### Previous Milestone (2026-12-03 — REA Wave 3 + Repo Governance Merged, `e4c2cce`)

- **Integrated `origin/main` governance, templates, GPU Support Matrix README, and Windows docs (`18977ef`, `576a066`, `89606a7`) with local Bootstrap + REA Waves 1–3 (`c58343f`..`2d7d800`).**
- **REA Wave 3 (`2d7d800` — `\Device\NvAdminDevice` `MajorFunction` hook-and-chain IRP dispatch, `DriverCaps`/`QuerySegment4`, `gsp_image` ELF64 parser verified against real `621.47` `gsp_ga10x.bin`, and `GB202` FSP Chain-of-Trust booter) complete and passing 6/6 `tools/validate_all.ps1` (`target/wddm/nvdriver_wddm.sys`: `12,800` bytes, SHA-256 `0dca6a106c71c54ba537d75056b76a97cbb74817e3b2f0818267b267e87d1218`, `ntoskrnl.exe` only (17 imports), `largest_stack: 120`, `simd_instructions: 0`, `13/13` Rust tests + `7/7` PE gate self-tests):**
  - **Exact `DriverObject->MajorFunction` hook-and-chain (`kernel-wddm/src/admin.rs`, `kernel-wddm/src/nt.rs`):** Verified x64 NT struct offsets directly against `621.47` `nvlddmkm.sys` (`0x141996c70`, `0x141997ed0`, `0x1461f05bd`) with compile-time `offset_of!` proofs (`DriverObject+0x70`, `DeviceObject+0x48`, `Irp+0x18/+0x30/+0xb8`, `IoStackLocation+0x00/+0x08/+0x10/+0x18`). `nvwin_major_dispatch` intercepts `DeviceType == 0x90DE` (`IRP_MJ_CREATE`/`CLOSE`/`DEVICE_CONTROL(0x08DE0008)` -> `RmServer::dispatch_admin_ioctl`) and chains all other IRPs directly to `dxgkrnl`'s saved `MajorFunction[mj]`.
  - **`DxgkDdiQueryAdapterInfo` (`Type = 1` `DriverCaps` & `Type = 24` `QuerySegment4`, `kernel-wddm/src/dxgk.rs`, `src/nvidia/src/rmapi.rs`):** Added WDDM 3.x `DriverCaps` (64-bit DMA ceiling, `VirtualAddressingSupported | GpuMmuSupported` bits 10..11 at `+0x44` verified from `nvlddmkm.sys` `0x14195f491`) and `QuerySegment4` header (`NbSegment = 2`, paging buffer segment 1).
  - **Ported `gsp_image.rs` & verified against real `621.47` `gsp_ga10x.bin` (`src/nvidia/src/gpu/gsp_image.rs`):** Zero-allocation `#![no_std]` `#![forbid(unsafe_code)]` ELF64 parser verified live against external `C:\Users\Eric\nvdriver-ref\621.47\Display.Driver\gsp_ga10x.bin` (`.fwversion = "620.85.01"`, `.fwsignature_gb20x` `0x1000` B, `.fwsignature_gr10x` `0x1000` B, `.fwimage` `> 16 MiB`).
  - **Ported `GB202` FSP Chain-of-Trust booter (`src/nvidia/src/gpu/fsp.rs`):** Exact `parse_fmc`, 868-byte `write_cot_packet`, 88-byte `write_fmc_args`, `program_sysmem_flush`, FSP EMEM queue `send`/`take_reply`, `boot_complete`, and `gsp_released` over `MmioAccess`.

### Previous Milestone (2026-12-03 — REA Wave 2, `39d37d2`)

- **REA Wave 2 (`0x0500_xxxx` RM escapes, `KMTQAITYPE_UMDRIVERPRIVATE`, `\Device\NvAdminDevice`, and `GB202` WPR2 metadata) complete and passing 6/6 `tools/validate_all.ps1` (`target/wddm/nvdriver_wddm.sys`: `11,264` bytes, SHA-256 `37f5db0b7f06910a1de66ec7f892921ab8842aef5f7af46750b0eceaec26ea62`, `largest_stack: 120`, `simd_instructions: 0`, `10/10` Rust unit/layout tests + `7/7` PE gate self-tests):**
  - **Decoded core RM `0x0500_xxxx` escapes (`src/common/abi/src/wddm.rs`, `src/nvidia/src/rmapi.rs`):** Verified `0x05000003` (`NVOS21` `RmAlloc21`), `0x0500000c` (`NVOS00` `RmFree`), `0x05000021` (`NVOS64` `RmAllocWithRights`), `0x05000024` (`NVOS54` `RmControl`), `0x05000026` (`NVOS55` `RmDupObject`), and `0x0500002c` (`NVOS57` `RmShare`) in `621.47` `nvcuda64.dll`, and implemented stateful `RmServer` + `dispatch_admin_ioctl` (`0x08DE0008`).
  - **Verified & wired `DxgkDdiQueryAdapterInfo` (`kernel-wddm/src/dxgk.rs`, `src/nvidia/src/rmapi.rs`):** Added `Type = 0` (`KMTQAITYPE_UMDRIVERPRIVATE`, `0xCDF8` bytes, `+0x1c`/`+0x3df8`/`+0x3e04` verified from `nvcuda64.dll` `0x180494d81`) and `Type = 29` (`DdiVersion` `0x3300`).
  - **Added `\Device\NvAdminDevice` lifecycle (`kernel-wddm/src/admin.rs`):** Creates/deletes `\Device\NvAdminDevice` (`DeviceType = 0x90DE`) and `\DosDevices\NvAdminDevice` symlink cleanly on unload.
  - **Ported `GB202` WPR2 metadata & heap sizing (`src/nvidia/src/gpu/gsp_boot.rs`):** Exact 256-byte `GspFwWprMeta`, `init_wpr_meta_gh100` (`_nv041391rm`), and `calculate_wpr_heap_size` (`_nv041332rm`, verified 99 MiB for 32 GiB RTX 5090).

### Previous Milestone (2026-12-03 — REA Wave 1, `27669c4`)

- **REA Wave 1 (`621.47` `nvlddmkm.sys` + `nvcuda64.dll` deep KMD/UMD contract recovery) + R620 GSP-RM (`GB202`) framing port complete and passing 6/6 `tools/validate_all.ps1` (`target/wddm/nvdriver_wddm.sys`: `7,168` bytes, SHA-256 `4470eef1a4b548a1dc8003ae10b61116332868c63d148ed4a9ee5d6bbc37fa9a`, `largest_stack: 120`, `simd_instructions: 0`, `10/10` Rust unit/layout tests + `7/7` PE gate self-tests):**
  - **Exact `displib!DxgkInitialize` & WDDM 3.3 `DRIVER_INITIALIZATION_DATA` (`kernel-wddm/src/dxgk.rs`, `src/common/abi/src/wddm.rs`):**
    - Verified from `nvlddmkm.sys` (`DriverEntry` `0x1461f00b0`, `0x1461f2e10`, `displib!DxgkInitialize` `0x1400e2b1c`): `DRIVER_INITIALIZATION_DATA` is `0x608` (1,544) bytes with `Version = 0x11007` (WDDM 3.3; WDDM 3.2 is `0x10004`) and compile-time `offset_of!` proofs for `+0x08..+0x110` (`AddDevice`, `StartDevice`, `StopDevice`, `RemoveDevice`, `DispatchIoRequest`, `InterruptRoutine`, `DpcRoutine`, `ResetDevice`, `Unload`, `QueryAdapterInfo`, `ResetFromTimeout`, `RestartFromTimeout`, `Escape`).
    - Replaced placeholder IOCTL call with the exact `displib!DxgkInitialize` sequence: validate version whitelist (`STATUS_REVISION_MISMATCH`), open `\Device\DxgKrnl`, send internal IOCTL `0x00230047` (fallback `0x0023003F` on `STATUS_INVALID_DEVICE_REQUEST`) with 0B input / 8B output to retrieve `pfnDxgkInitialize`, and invoke it directly. Allocated `DriverInitializationData` in NonPagedPool so max kernel stack frame dropped to **120 bytes**.
  - **Exact `NvlEscapeHeader` (`0x30` B) & `\\.\NvAdminDevice` (`0x08DE0008`) Contract (`src/common/abi/src/wddm.rs`, `src/nvidia/src/rmapi.rs`):**
    - Verified shared 48-byte `NvlEscapeHeader` (`+0x00 = 0x4E564441` `"NVDA"`, `+0x04 = 0x00010002`, `+0x08 = size`, `+0x0c = 0x4E562A2A` `"NV**"`, `+0x10 = escape_id`, `+0x20 = context_id`) used by both WDDM `D3DKMTEscape` and `\\.\NvAdminDevice` (`DeviceIoControl(0x08DE0008)` with 12-byte `NvAdminIoctlHeader` prefix).
    - Cataloged `57` distinct `escape_id` opcodes in `621.47` `nvcuda64.dll` (`37` KMD `0x0100_xxxx`, `2` Common `0x0200_xxxx`, `18` RM `0x0500_xxxx`).
  - **R620 GSP-RM Framing Ported from `nvdriver` (`src/nvidia/src/gpu/gsp_rpc.rs`):**
    - Ported `#![no_std]` `#![forbid(unsafe_code)]` R620 MCTP + NVDM + GMCAPI framing (`MCTP_MAGIC`, `NVDM_TYPE_RM_RPC = 0x25`, `NVDM_TYPE_GMCAPI = 0x26`, `RpcHeader`, `GmcApiHeader`, `BootPhase`, BAR0 doorbells `0x110c00`/`0x110c80`, `pack_message_620`/`unpack_message_620`).

### Previous Milestone (2026-12-03 — Bootstrap Milestone 0, `c58343f`)

- **Repository layout, REA baseline, pure-Rust `#![no_std]` WDDM miniport skeleton (`nvdriver_wddm.sys`), and full offline validation gate bootstrapped and passing.**
- **Repo organization aligned 1:1 with [`nvdriver`](https://github.com/nvdriver/nvdriver):**
  - `src/common/abi/` (`nv-win-abi`): `#![no_std]` `#![forbid(unsafe_code)]` wire codecs (`Wire`, `NvStatus`, `NtStatus`, `DxgkEscapeHeader`, `D3dKmtEscapeEnvelope`, `RmControl`, `RmAlloc`, `RmFree`, `PciResourceBar`) with exact `size_of` / `offset_of` layout tests.
  - `src/nvidia/` (`nv-win-core`): `#![no_std]` `#![forbid(unsafe_code)]` OS-agnostic GPU core (`hardware`, `gpu`, `gpu::chip_arch`, `gpu::gsp_boot`, `rmapi`) aligned directly with `nvdriver`'s `BootId::decode`, `ArchFamily` (`Maxwell1..Rubin`), `MmuFormat::Ver3`, and R620/R580 GSP-RM profiles, with RTX 5090 (`0x2b85`, `GB202`, `Blackwell2`) as primary test target.
  - `kernel-wddm/` (`nvdriver_wddm.sys`): **100% pure `#![no_std]` Rust** WDDM kernel-mode miniport skeleton implementing `DriverEntry`, `DxgkInitialize` over `\Device\DxgKrnl`, `DRIVER_INITIALIZATION_DATA` callback table, PCIe BAR0/BAR1 MMIO helpers (`PMC_BOOT_0` / `PMC_BOOT_42`), and runtime DriverStore GSP firmware loading (`ZwCreateFile`).
  - `tools/build_sys.ps1`, `tools/check_kernel_module.py`, `tests/kernel-module-gate/test_pe_gate_cases.py`, `tools/validate_all.ps1`: Full build + PE32+ kernel ABI/hygiene gate.
- **REA Reference Matrix Extracted (outside git at `C:\Users\Eric\nvdriver-ref\`):**
  - `621.47` GeForce Game Ready (R620 WDDM — primary RTX 5090 `GB202` target)
  - `621.14` Data Center / Tesla (R620 TCC — Hopper/Blackwell DC/Rubin)
  - `582.78` GeForce Legacy (R580 WDDM — Maxwell/Pascal/Volta consumer)
  - `582.99` Data Center / Tesla (R580 TCC — Volta V100/Pascal/Turing–Blackwell)
- **Host / Test Environment Observed:**
  - Windows 11 Pro Build `26300`, KVM/QEMU VM (`Red Hat VirtIO GPU DOD controller` active display).
  - Previously attached RTX 5090 PnP record: `PCI\VEN_10DE&DEV_2B85&SUBSYS_176119DA&REV_A1`.
  - Toolchain: `rustc 1.100.1`, LLVM (`clang`, `lld-link`, `llvm-dlltool`, `llvm-objdump`, `llvm-readobj`), MSVC BuildTools `link.exe`/`lib.exe`, Windows SDK `10.0.26100.0` (`signtool.exe`), Python 3.14.
  - Note: WDK `km` headers/libs (`10.0.26100.0\km\`) are not yet installed; `kernel-wddm/build.rs` auto-detects WDK when present and generates clean `.lib` import stubs from `kernel-wddm/defs/*.def` via `llvm-dlltool` in the meantime.

---

## 1. Next Engineering Steps (Waves 4–7 -> Phase 2)

1. **Wave 4 — Windows Coherent DMA + GSP-RM Transport Ring (`gsp_transport.rs`) & Offline `GB202` Boot Sequencer:**
   - Implement `kernel-wddm/src/dma.rs` (`MmAllocateContiguousMemorySpecifyCache` / `MmGetPhysicalAddress` / `MmFreeContiguousMemorySpecifyCache` + 2-level radix3 page table builder) and port `src/nvidia/src/gpu/gsp_transport.rs` with an offline fake-GSP `GB202` end-to-end boot test.
2. **Wave 5 — Complete Remaining RM (`0x0500_xxxx`) & KMD (`0x01000001`) Escape Opcodes:**
   - REA the remaining `12` `0x0500_xxxx` opcodes and `0x01000001` in `621.47` `nvcuda64.dll` / `nvlddmkm.sys` (memory alloc, map/unmap CPU & DMA, VID heap, I2C, version check).
3. **Wave 6 — Core RM Controls + Full Multi-Arch PCI Table (`Maxwell` -> `Rubin`) + R580 vs R620 Escape Diff:**
   - Port core `NV0000`/`NV0080`/`NV2080` RM controls, expand `src/nvidia/src/gpu/chip_arch.rs` with full discrete PCI IDs (Maxwell–Rubin), and cross-check `582.78` vs `621.47` escape contracts.
4. **Wave 7 — WDDM 3.3 Device / Allocation / Context / Paging / Submit / Interrupt DDI Slots:**
   - REA exact `DRIVER_INITIALIZATION_DATA` offsets (`+0x118..+0x608`) in `621.47` `nvlddmkm.sys` and wire clean pure-Rust WDDM stubs + `DxgkDdiInterruptRoutine`/`DpcRoutine` + `StartDevice` PCI resource parsing.
5. **Hardware Bring-Up Prep:** Install WDK `10.0.26100.0` (optional `inf2cat.exe` / `displib.lib`), attach RTX 5090 (`10DE:2B85`) via VFIO to a disposable Windows VM with KDNET WinDbg, and capture canonical stock `621.47` transcripts before first live `nvdriver_wddm.sys` load.
