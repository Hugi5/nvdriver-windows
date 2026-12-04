# GPU Architecture Support, Parity Targets & Unlocked Restrictions (`nvdriver-windows`)

This document tracks the target NVIDIA discrete GPU architectures, Windows verification status, and artificial software restrictions targeted for removal in `nvdriver-windows` (`nvdriver_wddm.sys`).

Reference baselines:
- **R620 WDDM:** NVIDIA `621.47 WHQL` (RTX 5090 `GB202` primary test GPU)
- **R620 TCC:** NVIDIA `621.14` (Hopper / Blackwell DC / Rubin)
- **R580 WDDM/TCC:** NVIDIA `582.78` & `582.99` (Maxwell / Pascal / Volta V100)

For the series-level matrix and roadmap, see [README.md](../README.md). For the underlying static reverse-engineering evidence from NVIDIA's closed driver (`nv-kernel.o_binary`), see [`nvdriver/nvdriver`'s PARITY_AND_UNLOCKS.md](https://github.com/nvdriver/nvdriver/blob/master/docs/PARITY_AND_UNLOCKS.md), [blog-nvidia-artificial-restrictions.md](https://github.com/nvdriver/nvdriver/blob/master/docs/blog-nvidia-artificial-restrictions.md), and [nvidia-580-artificial-restrictions-rea.md](https://github.com/nvdriver/nvdriver/blob/master/reports/nvidia-580-artificial-restrictions-rea.md).

---

## GPU Architecture Support Matrix

Target coverage across all **43 discrete GPU chip tuples** (Maxwell 1 through Blackwell 2) plus **Rubin (`GR100`)**:

| Architecture Family | `PMC_BOOT_42` Arch | Representative GPUs | Boot Path | MMU Format | `nvdriver_wddm.sys` Status (Windows) |
|---|---|---|---|---|---|
| **Maxwell 1** | `0x11` | GM107, GM108 (GTX 750/750 Ti, Quadro K620/K2200) | Pre-GSP | V1 | *Core chip decode `[V]`; silicon bring-up not started* |
| **Maxwell 2** | `0x12` | GM200, GM204, GM206 (GTX 960–980 Ti, Titan X, Tesla M40/M60) | Pre-GSP | V1 | *Core chip decode `[V]`; silicon bring-up not started* |
| **Pascal** | `0x13` | GP100, GP102, GP104, GP106, GP107, GP108 (Tesla P100/P40/P4, GTX 1050–1080 Ti) | Pre-GSP | V2 | *Core chip decode `[V]`; silicon bring-up not started* |
| **Volta** | `0x14` | GV100 (Tesla V100 PCIe / SXM2 16GB & 32GB, Quadro GV100, Titan V) | Pre-GSP | V2 | *Core chip decode `[V]`; silicon bring-up not started* |
| **Turing** | `0x16` | TU102, TU104, TU106, TU116, TU117 (Tesla T4, RTX 2060–2080 Ti, GTX 1650–1660 Ti) | GSP-RM (`gsp_tu10x.bin`) | V2 | *Core chip decode `[V]`; silicon bring-up not started* |
| **Ampere** | `0x17` | GA100 (`gsp_tu10x.bin`), GA102–GA107 (`gsp_ga10x.bin`) (A100, A10/A30/A40, RTX 3050–3090 Ti) | GSP-RM | V2 | *Core chip decode `[V]`; silicon bring-up not started* |
| **Hopper** | `0x18` | GH100 (H100, H200) | GSP-RM (`gsp_ga10x.bin`) | V3 | *Core chip decode + WPR2 `[V]`; silicon bring-up not started* |
| **Ada Lovelace** | `0x19` | AD102–AD107 (L4, L40/L40S, RTX 4060–4090, RTX 6000 Ada) | GSP-RM (`gsp_ga10x.bin`) | V2 | *Core chip decode `[V]`; silicon bring-up not started* |
| **Blackwell 1** | `0x1a` | GB100, GB102, GB10B (B100, B200, GB200) | GSP-RM (`gsp_ga10x.bin`) | V3 | *Core chip decode + WPR2 `[V]`; silicon bring-up not started* |
| **Blackwell 2** | `0x1b` | GB202, GB203, GB205, GB206, GB207, GB20B (RTX 5050–5090, RTX PRO Blackwell) | GSP-RM (`620.x` / `580` compat) | V3 | *Primary target (`0x2b85` RTX 5090): offline `gsp_image`/`fsp`/`wpr2`/`gsp_rpc` `[V]`; VM/silicon bring-up not started* |
| **Rubin** | `0x1c` | GR100 | GSP-RM (`620.x`) | V3 | *Core chip decode + `.fwsignature_gr10x` parse `[V]`; silicon bring-up not started* |

---

## Offline Foundation & Subsystem Status

| Subsystem | Status | Evidence | Notes |
|---|---|---|---|
| Repo layout & clean-room policy | **Done** | `[V]` | 1:1 mirror of `nvdriver` layout |
| PE32+ `.sys` build & kernel hygiene gate | **Done** | `[V]` | `tools/validate_all.ps1` + `tools/check_kernel_module.py` (`largest_stack: 144`, `simd_instructions: 0`) |
| `nv-win-abi` wire/WDDM/Escape codecs | **Wave 6** | `[A][V]` | Exact `0x608` B WDDM 3.3 `DRIVER_INITIALIZATION_DATA` (`0x11007`), `0x30` B `NvlEscapeHeader` (`+0x2c` status), `12` B `NvAdminIoctlHeader`, all 18 RM `0x0500_xxxx` + `0x01000001` codecs |
| `nv-win-core` chip identity, PCI admission & R620 GSP-RM (`GB202`) | **Wave 6** | `[A][V]` | Maxwell–Rubin + CMP PCI table, `gsp_rpc`, `gsp_boot` WPR2 + Radix3, `gsp_image` ELF64, `fsp` CoT booter, `gsp_transport` offline `GB202` fake-GSP boot (`[V]`) |
| `nv-win-core` RM server & core `NV0000`/`NV0080`/`NV2080` controls | **Wave 6** | `[A][V]` | All 18 RM escapes + core CUDA/NVML controls with ReBAR, unlocked P2P, unlimited NVENC, unpriv profiling (`GB202` & `GV100` `[V]`) |
| `kernel-wddm` WDDM miniport + DMA + `\Device\NvAdminDevice` | **Wave 7** | `[A][V]` | Pure `#![no_std]` Rust `.sys` (`26,624` B, `largest_stack: 144`, `simd_instructions: 0`), exact `displib!DxgkInitialize`, coherent DMA (`dma.rs`), `MajorFunction` hook-and-chain, `QueryAdapterInfo` (`Type 0/1/24/29`) |
| WDDM Device/Alloc/Context/Paging/Submit/Interrupt DDI slots | **Wave 7** | `[A][V]` | All 29 WDDM 3.3 `DRIVER_INITIALIZATION_DATA` callbacks wired with compile-time `offset_of!` proofs backed by `#![forbid(unsafe_code)]` `WddmState` (`src/nvidia/src/wddm_state.rs`) |

---

## Verified Windows Workloads & Subsystem Parity

*(No workloads verified on Windows silicon yet — `nvdriver-windows` is in Phase 1/2 offline REA & core bring-up. Entries will be added here only after reproducible VFIO Windows VM or bare-metal runs with recorded evidence and commit SHAs.)*

| Subsystem / Workload | Verification Scope | Result vs. Stock NVIDIA Windows Driver |
|---|---|---|
| **WDDM Miniport Bring-Up (`nvdriver_wddm.sys`)** | `DriverEntry`, `DxgkInitialize`, PCIe BAR/MMIO, MSI-X IRQ, clean unload | *Offline `.sys` gate passing `[V]`; VM/silicon bring-up not started* |
| **NVML / `nvidia-smi` & Telemetry** | Clocks, power, thermals, VRAM, utilization, PCIe link telemetry | *Not started* |
| **CUDA & AI Compute** | CUDA parity suite, PyTorch, `llama.cpp`, NVENC/NVDEC | *Not started* |
| **Windows Desktop (WDDM VidPn / DWM)** | DCB connector enumeration, EDID, multi-monitor modesetting, HDR, VRR/G-Sync | *Not started* |
| **3D Graphics & Gaming** | Direct3D 11/12, Vulkan, OpenGL user-mode layers + WDDM `VidMm`/`VidSch` | *Not started* |

---

## Target Artificial Restrictions to Leave Unlocked

Following [`nvdriver/nvdriver`](https://github.com/nvdriver/nvdriver), `nvdriver-windows` will **not** reproduce NVIDIA's software-only product-tier, brand, or virtualization lockouts where the underlying silicon supports the feature:

| Artificial Restriction in Stock NVIDIA Drivers | Target `nvdriver-windows` Policy |
|---|---|
| **PCIe P2P & BAR1 P2P Brand/Chipset/VFIO Gating** | Report hardware-supported PCIe & BAR1 P2P without GeForce/Titan brand denylists or VFIO VM blocks. |
| **Resizable BAR1 Gating** | Enable full Resizable BAR1 aperture support where firmware/platform exposes it. |
| **Pre-GSP / GSP-RM Generation Cutoffs** | Support Maxwell, Pascal, and Volta alongside Turing through Blackwell and Rubin in one shared `#![no_std]` Rust hardware core. |
| **vGPU / Hypervisor CPUID & Unlicensed GRID Timers** | No hypervisor CPUID penalties, no guest PCI ID allowlists, and no artificial throttling timers. |
| **Brand-Based NVENC Session & Telemetry Throttling** | No `bIsGeForce`/`bIsQuadro`/`bIsTesla` feature stripping, no consumer NVENC session cap, and full encoder telemetry. |
| **Workstation / Perf-Mode Brand Downgrades** | Enforce only genuine physical silicon limits, never artificial SKU masks. |
| **Opt-in Memory / Clock Tuning (e.g., GV100 HBM2)** | Keep safe stock clocks by default, with explicit opt-in controls and automatic rollback/restore where verified on silicon. |
