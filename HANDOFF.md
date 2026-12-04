# nvdriver-windows: handoff

Written 2026-12-03 UTC for engineers and agents continuing the Windows port of `nvdriver`.

## 0. Latest Status (2026-12-03 — Bootstrap Milestone 0)

- **Repository layout, REA baseline, pure-Rust `#![no_std]` WDDM miniport skeleton (`nvdriver_wddm.sys`), and full offline validation gate bootstrapped and passing.**
- **Repo organization aligned 1:1 with [`nvdriver`](../nvdriver):**
  - `src/common/abi/` (`nv-win-abi`): `#![no_std]` `#![forbid(unsafe_code)]` wire codecs (`Wire`, `NvStatus`, `NtStatus`, `DxgkEscapeHeader`, `D3dKmtEscapeEnvelope`, `RmControl`, `RmAlloc`, `RmFree`, `PciResourceBar`) with exact `size_of` / `offset_of` layout tests.
  - `src/nvidia/` (`nv-win-core`): `#![no_std]` `#![forbid(unsafe_code)]` OS-agnostic GPU core (`hardware`, `gpu`, `gpu::chip_arch`, `gpu::gsp_boot`, `rmapi`) aligned directly with `nvdriver`'s `BootId::decode`, `ArchFamily` (`Maxwell1..Rubin`), `MmuFormat::Ver3`, and R620/R580 GSP-RM profiles, with RTX 5090 (`0x2b85`, `GB202`, `Blackwell2`) as primary test target.
  - `kernel-wddm/` (`nvdriver_wddm.sys`): **100% pure `#![no_std]` Rust** WDDM kernel-mode miniport skeleton implementing `DriverEntry`, `DxgkInitialize` over `\Device\DxgKrnl`, `DRIVER_INITIALIZATION_DATA` callback table (`DxgkDdiAddDevice`, `DxgkDdiStartDevice`, `DxgkDdiStopDevice`, `DxgkDdiRemoveDevice`, `DxgkDdiUnload`, `DxgkDdiQueryAdapterInfo`, `DxgkDdiEscape`, `DxgkDdiInterruptRoutine`, `DxgkDdiDpcRoutine`, `DxgkDdiResetFromTimeout`, `DxgkDdiRestartFromTimeout`, `DxgkDdiSetPowerState`, `DxgkDdiQueryChildRelations`, `DxgkDdiQueryChildStatus`), PCIe BAR0/BAR1 MMIO helpers (`PMC_BOOT_0` / `PMC_BOOT_42`), and runtime DriverStore GSP firmware loading (`ZwCreateFile`).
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

## 1. Next Engineering Steps (Phase 1 -> Phase 2)

1. **Deep REA of `621.47` `nvlddmkm.sys` + `nvcuda64.dll` `D3DKMTEscape` protocol:**
   - Open `nvcuda64.dll` (11.35 MB) in REA to recover exact `D3DKMTEscape` private header magic, command IDs, RM call dispatch envelope, and `D3DKMTQueryAdapterInfo` (`KMTQAITYPE_UMDRIVERPRIVATE`) struct layouts.
   - Cross-check against `nvlddmkm.sys`'s `DxgkDdiEscape` and `DxgkDdiQueryAdapterInfo` handlers.
2. **Verify `DxgkInitialize` exact IOCTL / `displib.lib` sequence via REA:**
   - Decompile `nvlddmkm.sys`'s `DriverEntry` and statically-linked `DxgkInitialize` to confirm exact `DXGK_INTERFACE_VERSION` (WDDM 3.2) and `DRIVER_INITIALIZATION_DATA` size/field offsets.
3. **Install Windows Driver Kit (WDK `10.0.26100.0`) on dev host** (optional for `displib.lib` + `inf2cat.exe` when ready to package & test-sign for VM RTX 5090 passthrough).
4. **Port shared `#![no_std]` Blackwell `GB202` R620 GSP-RM modules from `nvdriver`** (`gsp_rpc`, `gsp_boot`, `gsp_image`, `gsp_transport`, `rmapi`) behind `nv-win-core`'s Windows OS-abstraction traits, keeping zero unsafe code in `src/nvidia`.
5. **Attach RTX 5090 (`10DE:2B85`) via VFIO to this Windows VM** and capture canonical stock `621.47` baseline transcripts before first `nvdriver_wddm.sys` load.
