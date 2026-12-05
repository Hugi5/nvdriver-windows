# GPU Architecture Support, Parity Targets & Unlocked Restrictions (`nvdriver-windows`)

This document tracks the target NVIDIA discrete GPU architectures, Windows verification status, and artificial software restrictions targeted for removal in `nvdriver-windows` (`nvdriver_wddm.sys`).

Reference baselines:
- **R620 WDDM:** NVIDIA `621.47 WHQL` (RTX 5090 `GB202` primary test GPU)
- **R620 TCC:** NVIDIA `621.14` (Hopper / Blackwell DC / Rubin)
- **R580 WDDM/TCC:** NVIDIA `582.78` & `582.99` (Maxwell / Pascal / Volta V100)

For the series-level matrix and roadmap, see [README.md](../README.md). For the Waves 8–13 offline parity audit, see [reports/rea-waves-8-13-offline-parity.md](../reports/rea-waves-8-13-offline-parity.md).

---

## GPU Architecture Support Matrix

Target coverage across all **43 discrete GPU chip tuples** (Maxwell 1 through Blackwell 2) plus **Rubin (`GR100`)**:

| Architecture Family | `PMC_BOOT_42` Arch | Representative GPUs | Boot Path | MMU Format | `nvdriver_wddm.sys` Status (Windows) |
|---|---|---|---|---|---|
| **Maxwell 1** | `0x11` | GM107, GM108 (GTX 750/750 Ti, Quadro K620/K2200) | Pre-GSP | V1 | *Offline Pre-GSP engine pipeline + GMMU V1 `[V]`; live silicon pending* |
| **Maxwell 2** | `0x12` | GM200, GM204, GM206 (GTX 960–980 Ti, Titan X, Tesla M40/M60) | Pre-GSP | V1 | *Offline Pre-GSP boot (`GM200` Devinit/MC/ACR/PMU/GR) `[V]`; live silicon pending* |
| **Pascal** | `0x13` | GP100, GP102, GP104, GP106, GP107, GP108 (Tesla P100/P40/P4, GTX 1050–1080 Ti) | Pre-GSP | V2 | *Offline Pre-GSP boot (`GP102` SEC2 ACR/PMU/GR) `[V]`; live silicon pending* |
| **Volta** | `0x14` | GV100 (Tesla V100 PCIe / SXM2 16GB & 32GB, Quadro GV100, Titan V) | Pre-GSP | V2 | *Offline Pre-GSP cold-POST + R580 `0xC115` UMD + RM unlocks `[V]`; live silicon pending* |
| **Turing** | `0x16` | TU102, TU104, TU106, TU116, TU117 (Tesla T4, RTX 2060–2080 Ti, GTX 1650–1660 Ti) | GSP-RM (`gsp_tu10x.bin`) | V2 | *Offline `gsp_split_turing` + GMMU V2 + multi-gen matrix `[V]`; live silicon pending* |
| **Ampere** | `0x17` | GA100 (`gsp_tu10x.bin`), GA102–GA107 (`gsp_ga10x.bin`) (A100, A10/A30/A40, RTX 3050–3090 Ti) | GSP-RM | V2 | *Offline `ga10x_gsp` + GMMU V2 + Ada/Ampere unlock `[V]`; live silicon pending* |
| **Hopper** | `0x18` | GH100 (H100, H200) | GSP-RM (`gsp_ga10x.bin`) | V3 | *Offline WPR2 + GMMU V3 + NVLink `[V]`; live silicon pending* |
| **Ada Lovelace** | `0x19` | AD102–AD107 (L4, L40/L40S, RTX 4060–4090, RTX 6000 Ada) | GSP-RM (`gsp_ga10x.bin`) | V2 | *Offline `ga10x_gsp` + `ada_tensor_unlock` `[V]`; live silicon pending* |
| **Blackwell 1** | `0x1a` | GB100, GB102, GB10B (B100, B200, GB200) | GSP-RM (`gsp_ga10x.bin`) | V3 | *Offline WPR2 + FSP CoT + GMMU V3 `[V]`; live silicon pending* |
| **Blackwell 2** | `0x1b` | GB202, GB203, GB205, GB206, GB207, GB20B (RTX 5050–5090, RTX PRO Blackwell) | GSP-RM (`620.x` / `580` compat) | V3 | *Primary target (`0x2b85` RTX 5090): Wave 14 live stock `621.01` wire contracts verified on VFIO silicon `[O]` + all 7 real-silicon deltas fixed `[V]`; live `nvdriver_wddm.sys` load is Wave 15* |
| **Rubin** | `0x1c` | GR100 | GSP-RM (`620.x`) | V3 | *Offline chip decode + `.fwsignature_gr10x` + GMMU V3 `[V]`; live silicon pending* |

---

## Offline Foundation & Subsystem Status (Waves 1–13 Complete)

| Subsystem | Status | Evidence | Notes |
|---|---|---|---|
| Repo layout & clean-room policy | **Done** | `[V]` | 1:1 mirror of `nvdriver` layout; zero proprietary artifacts in git |
| PE32+ `.sys` build & kernel hygiene gate | **Done** | `[V]` | `tools/validate_all.ps1` + `tools/check_kernel_module.py` (`73,728` B, `largest_stack: 760`, `simd_instructions: 0`, `ntoskrnl.exe` only: 29 imports) |
| `nv-win-abi` wire/WDDM/Escape codecs | **Wave 14** | `[A][O][V]` | Exact `0x608` B WDDM 3.3 `DRIVER_INITIALIZATION_DATA` (`0x11007`), `0x30` B `NvlEscapeHeader`, `NvAdminEnumAdapters` (`0x08DE0004`) + `NvAdminIoctlHeader` (`0x08DE0008`), live-verified `KmdAdapterInfo`, `KmdVramMemoryInfo`, `UMDRIVERPRIVATE` (`0xCDF8`/`0x040D`) |
| `nv-win-core` GSP-RM (`GB202`) & Pre-GSP (`GM200`/`GP102`/`GV100`) | **Wave 13** | `[A][V]` | Live `GspRuntimeSession`, FSP CoT, WPR2, Radix3, `GSP_RUN_CPU_SEQUENCER` (`0x1002`), `CONTINUATION_RECORD` (`0x47`) RPC forwarding, and full Pre-GSP Devinit/MC/ACR/PMU/GR pipeline |
| `nv-win-core` VidMm/GMMU/VidSch/Display/Video | **Wave 12** | `[A][V]` | GMMU Ver1/2/3, HwQueue, GPFIFO, `SyncTimeline`, RC/TDR, 4-head Display/DCB/EDID/DP-AUX/VRR/HDCP/MPO3, NVDEC/NVENC (unlimited sessions)/OFA/NVJPG |
| `nv-win-core` RM server & CUDA/NVML/NVAPI controls | **Wave 10** | `[A][V]` | Full RM/KMD/Common escape surface + telemetry/clocks/power/fan/NVLink/ECC/MIG/NVENC controls with all `nvdriver` unlocks preserved |
| `kernel-wddm` WDDM 3.3 miniport (`nvdriver_wddm.sys`) | **Wave 13** | `[A][V]` | **56** compile-time `offset_of!`-proven WDDM 3.3 DDIs, real `DXGKRNL_INTERFACE` (`+0x18/+0x30/+0x60/+0x68`), NT spinlock IRQL guards, coherent DMA, DriverStore firmware loader, `\Device\NvAdminDevice` hook-and-chain |
| Live RTX 5090 Stock `621.01` Wire Probe (`tools/live_wire_probe`) | **Wave 14** | `[O][V]` | Live read-only `D3DKMTQueryAdapterInfo`, `D3DKMTEscape`, `\\.\NvAdminDevice` (`0x08DE0004`/`0x08DE0008`) verification on VFIO RTX 5090; 7 real-silicon wire deltas closed (`reports/wave14-live-rtx5090-wire-verification.md`) |

---

## Verified Windows Workloads & Subsystem Parity

*(Waves 1–13 represent complete offline REA + pure-Rust engineering verification `[A][V]`. Live silicon/VM rows below remain pending until Waves 14–15 are executed inside a disposable VFIO RTX 5090 Windows VM with KDNET WinDbg and WDK `10.0.26100.0`.)*

| Subsystem / Workload | Verification Scope | Result vs. Stock NVIDIA Windows Driver |
|---|---|---|
| **WDDM Miniport Bring-Up (`nvdriver_wddm.sys`)** | `DriverEntry`, `DxgkInitialize`, PCIe BAR/MMIO, MSI-X IRQ, clean unload | *Offline `.sys` gate passing `[V]`; live VFIO VM bring-up is Wave 15* |
| **NVML / `nvidia-smi` & Telemetry** | Clocks, power, thermals, VRAM, utilization, PCIe link telemetry | *Offline replay passing `[V]`; live VFIO VM comparison is Wave 14–15* |
| **CUDA & AI Compute** | CUDA parity suite, PyTorch, `llama.cpp`, NVENC/NVDEC | *Offline replay passing `[V]`; live VFIO VM comparison is Wave 14–15* |
| **Windows Desktop (WDDM VidPn / DWM)** | DCB connector enumeration, EDID, multi-monitor modesetting, HDR, VRR/G-Sync | *Offline multi-monitor 4K VRR/MPO3 passing `[V]`; live VFIO VM is Wave 15* |
| **3D Graphics & Gaming** | Direct3D 11/12, Vulkan, OpenGL user-mode layers + WDDM `VidMm`/`VidSch` | *Offline dual R620/R580 UMD handshakes passing `[V]`; live VFIO VM is Wave 15* |

---

## Target Artificial Restrictions to Leave Unlocked

Following [`nvdriver/nvdriver`](https://github.com/nvdriver/nvdriver), `nvdriver-windows` does **not** reproduce NVIDIA's software-only product-tier, brand, or virtualization lockouts where the underlying silicon supports the feature:

| Artificial Restriction in Stock NVIDIA Drivers | `nvdriver-windows` Policy |
|---|---|
| **PCIe P2P & BAR1 P2P Brand/Chipset/VFIO Gating** | Report hardware-supported PCIe & BAR1 P2P without GeForce/Titan brand denylists or VFIO VM blocks. |
| **Resizable BAR1 Gating** | Enable full Resizable BAR1 aperture support where firmware/platform exposes it. |
| **Pre-GSP / GSP-RM Generation Cutoffs** | Support Maxwell, Pascal, and Volta alongside Turing through Blackwell and Rubin in one shared `#![no_std]` Rust hardware core. |
| **vGPU / Hypervisor CPUID & Unlicensed GRID Timers** | No hypervisor CPUID penalties, no guest PCI ID allowlists, and no artificial throttling timers. |
| **Brand-Based NVENC Session & Telemetry Throttling** | No `bIsGeForce`/`bIsQuadro`/`bIsTesla` feature stripping, no consumer NVENC session cap, and full encoder telemetry. |
| **Workstation / Perf-Mode Brand Downgrades** | Enforce only genuine physical silicon limits, never artificial SKU masks. |
| **Opt-in Memory / Clock Tuning (e.g., GV100 HBM2)** | Keep safe stock clocks by default, with explicit opt-in controls and automatic rollback/restore where verified on silicon. |
