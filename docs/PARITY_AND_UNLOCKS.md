# GPU Architecture Support, Parity Targets & Unlocked Restrictions (`nvdriver-windows`)

This document tracks the target NVIDIA discrete GPU architectures, Windows verification status, and artificial software restrictions targeted for removal in `nvdriver-windows` (`nvdriver_wddm.sys`).

For the series-level matrix and roadmap, see [README.md](../README.md). For the underlying static reverse-engineering evidence from NVIDIA's closed driver (`nv-kernel.o_binary`), see [`nvdriver/nvdriver`'s PARITY_AND_UNLOCKS.md](https://github.com/nvdriver/nvdriver/blob/master/docs/PARITY_AND_UNLOCKS.md), [blog-nvidia-artificial-restrictions.md](https://github.com/nvdriver/nvdriver/blob/master/docs/blog-nvidia-artificial-restrictions.md), and [nvidia-580-artificial-restrictions-rea.md](https://github.com/nvdriver/nvdriver/blob/master/reports/nvidia-580-artificial-restrictions-rea.md).

---

## GPU Architecture Support Matrix

Target coverage across all **43 discrete GPU chip tuples** (Maxwell 1 through Blackwell 2) plus **Rubin (`GR100`)**:

| Architecture Family | `PMC_BOOT_42` Arch | Representative GPUs | Boot Path | MMU Format | `nvdriver_wddm.sys` Status (Windows) |
|---|---|---|---|---|---|
| **Maxwell 1** | `0x11` | GM107, GM108 (GTX 750/750 Ti, Quadro K620/K2200) | Pre-GSP | V1 | *Not started on Windows* |
| **Maxwell 2** | `0x12` | GM200, GM204, GM206 (GTX 960–980 Ti, Titan X, Tesla M40/M60) | Pre-GSP | V1 | *Not started on Windows* |
| **Pascal** | `0x13` | GP100, GP102, GP104, GP106, GP107, GP108 (Tesla P100/P40/P4, GTX 1050–1080 Ti) | Pre-GSP | V2 | *Not started on Windows* |
| **Volta** | `0x14` | GV100 (Tesla V100 PCIe / SXM2 16GB & 32GB, Quadro GV100, Titan V) | Pre-GSP | V2 | *Not started on Windows* |
| **Turing** | `0x16` | TU102, TU104, TU106, TU116, TU117 (Tesla T4, RTX 2060–2080 Ti, GTX 1650–1660 Ti) | GSP-RM (`gsp_tu10x.bin`) | V2 | *Not started on Windows* |
| **Ampere** | `0x17` | GA100 (`gsp_tu10x.bin`), GA102–GA107 (`gsp_ga10x.bin`) (A100, A10/A30/A40, RTX 3050–3090 Ti) | GSP-RM | V2 | *Not started on Windows* |
| **Hopper** | `0x18` | GH100 (H100, H200) | GSP-RM (`gsp_ga10x.bin`) | V3 | *Not started on Windows* |
| **Ada Lovelace** | `0x19` | AD102–AD107 (L4, L40/L40S, RTX 4060–4090, RTX 6000 Ada) | GSP-RM (`gsp_ga10x.bin`) | V2 | *Not started on Windows* |
| **Blackwell 1** | `0x1a` | GB100, GB102, GB10B (B100, B200, GB200) | GSP-RM (`gsp_ga10x.bin`) | V3 | *Not started on Windows* |
| **Blackwell 2** | `0x1b` | GB202, GB203, GB205, GB206, GB207, GB20B (RTX 5050–5090, RTX PRO Blackwell) | GSP-RM (`620.x` / `580` compat) | V3 | *Not started on Windows* |
| **Rubin** | `0x1c` | GR100 | GSP-RM (`620.x`) | V3 | *Not started on Windows* |

---

## Verified Windows Workloads & Subsystem Parity

*(No workloads verified on Windows silicon yet — `nvdriver-windows` is in Phase 1 foundation. Entries will be added here only after reproducible VFIO Windows VM or bare-metal runs with recorded evidence and commit SHAs.)*

| Subsystem / Workload | Verification Scope | Result vs. Stock NVIDIA Windows Driver |
|---|---|---|
| **WDDM Miniport Bring-Up (`nvdriver_wddm.sys`)** | `DriverEntry`, `DxgkInitialize`, PCIe BAR/MMIO, MSI-X IRQ, clean unload | *Not started* |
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
