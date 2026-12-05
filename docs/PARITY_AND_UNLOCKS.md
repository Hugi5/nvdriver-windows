# GPU Architecture Support, Parity Targets & Unlocked Restrictions (`nvdriver-windows`)

This document tracks the target NVIDIA discrete GPU architectures, Windows verification status, and artificial software restrictions targeted for removal in `nvdriver-windows` (`nvdriver_wddm.sys`).

Reference baselines:
- **R620 WDDM:** NVIDIA `621.47 WHQL` (RTX 5090 `GB202` primary test GPU)
- **R620 TCC:** NVIDIA `621.14` (Hopper / Blackwell DC / Rubin)
- **R580 WDDM/TCC:** NVIDIA `582.78` & `582.99` (Maxwell / Pascal / Volta V100)

For the series-level matrix and roadmap, see [README.md](../README.md). For the Waves 8–13 offline parity audit, see [reports/rea-waves-8-13-offline-parity.md](../reports/rea-waves-8-13-offline-parity.md). For the Wave 15 live RTX 5090 silicon bring-up report, see [reports/wave15-live-rtx5090-bringup.md](../reports/wave15-live-rtx5090-bringup.md).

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
| **Blackwell 2** | `0x1b` | GB202, GB203, GB205, GB206, GB207, GB20B (RTX 5050–5090, RTX PRO Blackwell) | GSP-RM (`620.x` / `580` compat) | V3 | **Wave 15 Live Silicon Verified `[H]` (`0x2b85` RTX 5090):** Full R620 FSP CoT -> GSP-FMC -> WPR2 -> `GMCAPI_CMD_GSP_INIT` (`NV_OK`, `32,607` MiB) -> `GspReady`, clean `GMCAPI_CMD_GSP_UNLOAD` + zero-SBR re-boot, live `\\.\NvAdminDevice` & `D3DKMTEscape` 100% pass; UMD workloads (NVML/CUDA/Vulkan/D3D) are Wave 16 |
| **Rubin** | `0x1c` | GR100 | GSP-RM (`620.x`) | V3 | *Offline chip decode + `.fwsignature_gr10x` + GMMU V3 `[V]`; live silicon pending* |

---

## Subsystem Status (Waves 1–15)

| Subsystem | Status | Evidence | Notes |
|---|---|---|---|
| Repo layout & clean-room policy | **Done** | `[V]` | 1:1 mirror of `nvdriver` layout; zero proprietary artifacts in git |
| PE32+ `.sys` build & kernel hygiene gate | **Done** | `[V][H]` | `tools/validate_all.ps1` + `tools/check_kernel_module.py` (`102,400` B, `largest_stack: 552`, `simd_instructions: 0`, `ntoskrnl.exe` only: 37 imports, `43/43` Rust tests) |
| `nv-win-abi` wire/WDDM/Escape codecs | **Wave 15** | `[A][O][V][H]` | Exact `0x608` B WDDM 3.3 `DRIVER_INITIALIZATION_DATA` (`0x11007`), `0x30` B `NvlEscapeHeader`, `NvAdminEnumAdapters` (`0x08DE0004`) + `NvAdminIoctlHeader` (`0x08DE0008`), live-verified `KmdAdapterInfo`, `KmdVramMemoryInfo`, `UMDRIVERPRIVATE` (`0xCDF8`/`0x040D`) |
| `nv-win-core` GSP-RM (`GB202`) & Pre-GSP (`GM200`/`GP102`/`GV100`) | **Wave 15** | `[A][V][H]` | Live RTX 5090 R620 FSP CoT -> GSP-FMC -> WPR2 -> `GMCAPI_CMD_GSP_INIT` (`NV_OK`, TLV decode) -> `GspReady` + clean `GMCAPI_CMD_GSP_UNLOAD` `[H]`; offline Pre-GSP Devinit/MC/ACR/PMU/GR `[V]` |
| `nv-win-core` VidMm/GMMU/VidSch/Display/Video | **Wave 12** | `[A][V]` | GMMU Ver1/2/3, HwQueue, GPFIFO, `SyncTimeline`, RC/TDR, 4-head Display/DCB/EDID/DP-AUX/VRR/HDCP/MPO3, NVDEC/NVENC (unlimited sessions)/OFA/NVJPG (offline `[V]`; live UMD backing is Wave 16) |
| `nv-win-core` RM server & CUDA/NVML/NVAPI controls | **Wave 15** | `[A][V][H]` | Live `\\.\NvAdminDevice` + `D3DKMTEscape` 19 RM controls + live GSP `32,607` MiB VRAM telemetry `[H]`; full Windows-to-GSP handle shadow table for stock `nvidia-smi` is Wave 16 |
| `kernel-wddm` WDDM 3.3 miniport (`nvdriver_wddm.sys`) | **Wave 15** | `[A][V][H]` | **56** compile-time `offset_of!`-proven WDDM 3.3 DDIs, real `DXGKRNL_INTERFACE`, NT spinlock IRQL guards, coherent DMA, `pci.sys` V2 SBR recovery, DriverStore firmware loader, `\Device\NvAdminDevice` live verified `[H]` |
| Live RTX 5090 Wire Probe (`tools/live_wire_probe`) | **Wave 15** | `[O][V][H]` | 100% live pass against both stock `621.01` (`[O]`, Wave 14) and `nvdriver_wddm.sys` `v0.4.0.0` (`[H]`, Wave 15; `reports/wave15-live-rtx5090-bringup.md`) |

---

## Verified Windows Workloads & Subsystem Parity

*(Wave 15 live silicon bring-up `[H]` verified `nvdriver_wddm.sys` `v0.4.0.0` end-to-end on VFIO RTX 5090 through `GspReady`, clean `GMCAPI_CMD_GSP_UNLOAD`, and `tools/live_wire_probe`. Full stock UMD workloads below remain Wave 16.)*

| Subsystem / Workload | Verification Scope | Result vs. Stock NVIDIA Windows Driver |
|---|---|---|
| **WDDM Miniport & GSP-RM Bring-Up (`nvdriver_wddm.sys`)** | `DriverEntry`, `DxgkInitialize`, BAR0/1/2, FSP CoT, WPR2, R620 `GMCAPI_CMD_GSP_INIT` -> `GspReady`, clean `GMCAPI_CMD_GSP_UNLOAD`, zero-SBR re-boot, `pci.sys` V2 SBR fallback | **Live Verified `[H]`** on RTX 5090 (`v0.4.0.0`, `oem88.inf`, `Status: OK`, `0` BSODs) |
| **Wire Surface (`\\.\NvAdminDevice` & `D3DKMTEscape`)** | `0x08DE0004`, `0x08DE0008`, 19 RM controls, KMD/Common escapes, `UMDRIVERPRIVATE (0xCDF8)`, live `32,607` MiB VRAM | **Live Verified `[H]`** (`tools/live_wire_probe` 100% pass on RTX 5090) |
| **NVML / `nvidia-smi` & Telemetry** | Clocks, power, thermals, VRAM, utilization, PCIe link telemetry | *Offline replay `[V]`; `nvidia-smi` connects to `\\.\NvAdminDevice` on live RTX 5090 `[H]` but full `nvidia-smi -q` requires Wave 16 handle shadow table + remaining NVML RM controls* |
| **CUDA & AI Compute** | CUDA parity suite, PyTorch, `llama.cpp`, NVENC/NVDEC | *Offline replay `[V]`; live UMD execution is Wave 16* |
| **Windows Desktop (WDDM VidPn / DWM)** | DCB connector enumeration, EDID, multi-monitor modesetting, HDR, VRR/G-Sync | *Offline multi-monitor 4K VRR/MPO3 `[V]`; live monitor output is Wave 16* |
| **3D Graphics & Gaming** | Direct3D 11/12, Vulkan, OpenGL user-mode layers + WDDM `VidMm`/`VidSch` | *Offline dual R620/R580 UMD handshakes `[V]`; live Vulkan/D3D12 ICD & command submission is Wave 16* |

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
