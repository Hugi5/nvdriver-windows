# nvdriver-windows — The Official Unofficial NVIDIA Windows Driver

<img width="1376" height="768" alt="nvdriver-windows — The Official Unofficial NVIDIA Windows Driver" src="assets/hero.jpg" />

**A 100% Rust, clean-room, open-source, high-performance Windows GPU driver for CUDA, Desktop, and Gaming — built on the architecture and hardware research of [`QuixiAI/nvdriver`](https://github.com/QuixiAI/nvdriver).**

> **Project Status: Early Architecture & Planning**
> `nvdriver-windows` is in its initial design and foundation phase. It is **not** yet installable or ready for daily-driver desktop, gaming, or CUDA use.

---

## Vision & Goals

[`QuixiAI/nvdriver`](https://github.com/QuixiAI/nvdriver) proved that a clean-room `#![no_std]` Rust kernel driver can achieve full hardware parity — and unlock artificial software limits — on real NVIDIA silicon on Linux.

**`nvdriver-windows`** builds on that foundation with one ambitious goal: **deliver a complete, fast, 100% Rust, open-source NVIDIA driver for Windows covering CUDA, Desktop, and Gaming.**

### Core Objectives

1. **Full CUDA, Desktop & Gaming Driver**
   - **Desktop:** Native Windows Display Driver Model (WDDM) kernel miniport interfacing with `dxgkrnl.sys`, targeting smooth Desktop Window Manager (DWM) composition, multi-monitor output, HDR, high refresh rates, and VRR / G-Sync.
   - **Gaming:** Low-latency command submission and hardware-accelerated Direct3D 11/12, Vulkan, and OpenGL through clean-room / open user-mode driver layers.
   - **CUDA & AI Compute:** Full GPU compute, PyTorch, `llama.cpp`, NVENC/NVDEC media acceleration, and hardware telemetry without artificial restrictions.
2. **100% All-Rust (`#![no_std]`) End-to-End**
   - Built **entirely in Rust** — no C/C++ driver code. Both the shared GPU hardware core and the Windows WDDM kernel-mode miniport driver (`nvdriver_wddm.sys`) are written in `#![no_std]` Rust using Microsoft's [`windows-drivers-rs`](https://github.com/microsoft/windows-drivers-rs) WDK bindings.
3. **Strict Kernel Hygiene & Memory Safety**
   - Follows `nvdriver`'s strict kernel-mode engineering standards: `#![no_std]`, zero unwind/panic-abort enforcement, strict per-function stack-frame limits, no unintended floating-point/SIMD in kernel paths, explicit DMA/MMIO lifetimes, and reproducible offline verification before touching physical hardware.
4. **Shared `#![no_std]` Rust Hardware Core**
   - Reuse and collaborate on the OS-independent Rust GPU core from `nvdriver` (MMIO, MMU/page tables, FIFO/runlists, GSP-RM transport, power/thermal telemetry, and pre-GSP bring-up) behind a clean OS abstraction boundary.
5. **No Artificial Software Locks**
   - Follow `nvdriver`'s principle of giving users full control of hardware they own: Resizable BAR enabled by default, unlocked NVENC sessions, unrestricted hardware telemetry, PCIe P2P where supported by silicon, and broad multi-generation coverage across Maxwell through Blackwell.

---

## High-Level Architecture

```mermaid
flowchart TD
    UM["Windows User-Mode Clients<br/>(Desktop / DWM · Direct3D 11/12 · Vulkan · OpenGL · CUDA / AI)"]
    UMD["Open User-Mode Driver Layer (UMD)<br/>(WDDM Graphics UMD · Vulkan ICD · CUDA / Compute Runtime)"]
    DXG["Windows Graphics Kernel<br/>(dxgkrnl.sys — WDDM)"]
    KMD["nvdriver-windows KMD (.sys) — Pure #![no_std] Rust<br/>(WDDM Miniport via windows-drivers-rs: PCIe/DMA/IRQ, VidPn Display, VidMm/VidSch)"]
    CORE["Shared #![no_std] Rust GPU Core<br/>(from QuixiAI/nvdriver: HALs, MMU, FIFO, GSP-RM, NVENC/NVDEC, Telemetry)"]
    HW["NVIDIA Discrete PCIe GPUs<br/>(Maxwell · Pascal · Volta · Turing · Ampere · Ada · Blackwell)"]

    UM --> UMD --> DXG --> KMD --> CORE --> HW
```

---

## Roadmap

- **Phase 1 — Foundation & All-Rust WDK Build Infrastructure**
  - Extract / align the OS-agnostic `#![no_std]` Rust core interface with `QuixiAI/nvdriver`.
  - Set up a 100% Rust Windows Driver Kit (WDK) build pipeline (`windows-drivers-rs` / `cargo-wdk`), kernel ABI/stack hygiene checks, and a test-signed VM / VFIO passthrough harness.
- **Phase 2 — Device Bring-Up, Telemetry & CUDA Compute**
  - Pure-Rust WDDM miniport skeleton (`DriverEntry`, `DxgkInitialize`, PCIe BAR/MMIO mapping, DMA, MSI-X interrupts).
  - GSP-RM & pre-GSP hardware bring-up on Windows, GPU virtual memory & command submission, CUDA/AI compute execution, live thermal/clock/power telemetry, and clean unload/reset recovery.
- **Phase 3 — Desktop Display Output**
  - VBIOS DCB connector enumeration, EDID parsing, VidPn topology negotiation, multi-monitor modesetting, VRR, and smooth Windows Desktop Window Manager (DWM) composition.
- **Phase 4 — Full Gaming & Hardware-Accelerated Graphics**
  - Full WDDM `VidMm` / `VidSch` paging & scheduling integration, hardware-accelerated Vulkan, Direct3D 11/12, and OpenGL user-mode layers, NVENC/NVDEC media acceleration, and real-world gaming & CUDA benchmarks.

---

## Clean-Room Policy & Disclaimer

- **Strict clean-room development:** This repository contains **zero** proprietary NVIDIA binaries, firmware blobs, SDK headers, or copied/decompiled code. Any firmware required by the hardware (such as signed GSP firmware) is loaded from the user's own system at runtime and is never redistributed here.
- **Independent project:** `nvdriver-windows` is an independent, unofficial open-source project and is **not** affiliated with, endorsed by, or sponsored by NVIDIA Corporation or Microsoft Corporation. All trademarks belong to their respective owners.

---

## Contributing & Credits

Interested in pure-Rust Windows WDDM kernel drivers, `#![no_std]` systems programming, GPU bring-up, CUDA compute, or open-source graphics/gaming stacks? Open an issue or PR to help shape Phase 1!

Built upon the pioneering open-source work of **[`QuixiAI/nvdriver`](https://github.com/QuixiAI/nvdriver)** (Eric Hartford and all `nvdriver` contributors).

## License

Released under the [MIT License](LICENSE).
