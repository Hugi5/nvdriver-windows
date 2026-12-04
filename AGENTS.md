# nvdriver-windows: agent rules

These rules apply to every agent and subagent working in this repository. They mirror [`nvdriver/AGENTS.md`](../nvdriver/AGENTS.md) so `nvdriver` contributors can move seamlessly between Linux and Windows driver development.

## Repository Layout Map (Aligned 1:1 with `nvdriver`)

- `src/common/abi/` (`nv-win-abi`) — `#![no_std]`, `#![forbid(unsafe_code)]` wire/WDDM/D3DKMTEscape ABI codecs and exact `size_of`/`offset_of` layout tests.
- `src/nvidia/` (`nv-win-core`) — `#![no_std]`, `#![forbid(unsafe_code)]` OS-agnostic GPU hardware, architecture, GSP-RM, and RM escape core aligned with `nvdriver`'s `nv-rs-core`.
- `kernel-wddm/` (`nvdriver_wddm.sys`) — **100% pure `#![no_std]` Rust** Windows WDDM kernel-mode miniport driver (Windows counterpart to `nvdriver/kernel-open/`, with zero C/C++ driver code).
- `abi/` — Clean-room provenance JSONs and verified ABI specifications (`abi/hardware/`, `abi/wddm/`).
- `analysis/` — REA reverse-engineering notes (`analysis/closed-driver-621/`, `analysis/closed-driver-582/`). Zero proprietary binaries or firmware blobs.
- `captures/` — Golden stock captures (`captures/golden/`).
- `docs/` — Architecture, Windows kernel compatibility, and parity/unlock tracking (`docs/WINDOWS_WDDM_ARCHITECTURE.md`, `docs/KERNEL_COMPAT.md`, `docs/PARITY_AND_UNLOCKS.md`).
- `packaging/` — Clean-room Windows INF and signing templates (`packaging/inf/nvdriver_wddm.inf`).
- `reports/` — Milestone, incident, and audit reports.
- `tests/` — PE kernel-module hygiene gate tests (`tests/kernel-module-gate/`).
- `tools/` — Build, PE hygiene verification, test-signing, and one-command validation (`tools/validate_all.ps1`, `tools/build_sys.ps1`, `tools/check_kernel_module.py`).

## Docs Pointer Map

- `docs/WINDOWS_WDDM_ARCHITECTURE.md` — WDDM KMD/UMD boundary and `nvdriver` core reuse plan.
- `docs/KERNEL_COMPAT.md` — Windows 10/11 WDDM 2.x–3.2, `displib`/`\Device\DxgKrnl`, WDK, and test-signing notes.
- `docs/PARITY_AND_UNLOCKS.md` — Parity status vs. stock `621.47` (RTX 5090) and `582.xx` (Maxwell–Volta) plus unlocks.

---

## 1. Exact-Logic Parity with Stock NVIDIA Windows Drivers (7-Step REA-First Loop)

We are building a clean-room, 100% Rust Windows WDDM driver matching the exact hardware and UMD/KMD contract of NVIDIA **621.47 WHQL** (R620, RTX 5090 `GB202` primary test target) alongside **621.14** (R620 TCC), **582.78** (R580 Maxwell–Volta WDDM), and **582.99** (R580 TCC) — never guesses or placeholder stubs.

### Mandatory 7-Step Development Loop

1. **REA to map the architecture first:** Inspect `nvlddmkm.sys`, `nvcuda64.dll`, `nvml.dll`, and INF metadata via REA MCP tools (stored outside this repo, e.g., `C:\Users\Eric\nvdriver-ref\`) to map the full call graph, DDI tables, lock hierarchy, and object ownership before writing code.
2. **REA the exact algorithm step-by-step for each function:** Verify struct layouts, field offsets, bitmasks, `NTSTATUS`/`NvStatus` mappings, `D3DKMTEscape` envelopes, and register sequences directly from the reference binaries.
3. **Implement faithfully and verify offline first:** Implement in `#![no_std]` Rust (`nv-win-abi` / `nv-win-core` / `kernel-wddm`) and pass `tools/validate_all.ps1` (unit tests, layout tests, `clippy -D warnings`, `.sys` build, PE hygiene gate) before touching physical hardware.
4. **Record canonical actions on the real GPU + stock driver:** Capture baseline `D3DKMT*` / `D3DKMTEscape` transcripts and compute output digests on the RTX 5090 (`PCI\VEN_10DE&DEV_2B85`).
5. **Replay recorded actions against `nvdriver_wddm.sys`:** Test in an isolated Windows VM with VFIO passthrough (VirtIO primary display, RTX 5090 secondary/passthrough) so a bugcheck costs a fast VM reboot rather than losing the host.
6. **For every divergence, REA the root cause:** Compare against `nvlddmkm.sys` / `nvcuda64.dll` via REA and fix the algorithm, never a one-off symptom.
7. **Keep evidence categories strictly separate:** Tag claims in `analysis/` and `reports/` as `[O]` observed stock runtime, `[A]` static REA analysis, `[V]` offline verification/unit tests, or `[H]` live replacement hardware execution.

---

## 2. Clean-Room & Windows Kernel Safety Rules

- **Strict clean-room repository:** Never commit proprietary NVIDIA binaries (`.exe`, `.sys`, `.dll`, `.bin`, `.fw`), decompiled C dumps, or proprietary SDK headers into this repository. Keep extracted reference files outside the git tree (`C:\Users\Eric\nvdriver-ref\`).
- **100% pure Rust (`#![no_std]`):** Zero C/C++ driver source files. Both the shared GPU core (`src/nvidia`) and the WDDM miniport (`kernel-wddm`) are pure `#![no_std]` Rust with `panic = "abort"`.
- **Kernel PE hygiene gate (`tools/check_kernel_module.py`):** Every `.sys` build must pass:
  - PE32+ AMD64 (`0x8664`), `Subsystem = IMAGE_SUBSYSTEM_NATIVE (1)`
  - `DllCharacteristics` includes `DYNAMIC_BASE`, `HIGH_ENTROPY_VA`, `NX_COMPAT`, `FORCE_INTEGRITY`
  - Zero user-mode or CRT DLL imports (`kernel32.dll`, `msvcrt.dll`, `vcruntime*.dll`, `api-ms-win-crt*`, `ntdll.dll`)
  - Zero unintended x87/SIMD floating-point instructions in kernel code
  - Per-function stack frame budget `<= 1,024` bytes (matching `nvdriver`'s gate)
- **Never reboot, modify `bcdedit`, install drivers, or reset PCIe devices without explicit user confirmation.** Always write progress to `HANDOFF.md` before any live driver load test.
- **Validation gate:** Always run `powershell -ExecutionPolicy Bypass -File tools/validate_all.ps1` and confirm 100% green before committing or loading a `.sys`.
