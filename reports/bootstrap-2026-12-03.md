# Bootstrap Report — 2026-12-03

## Summary

Initial bootstrap of `nvdriver-windows` completed with a 1:1 repository layout match to [`nvdriver`](../../nvdriver), clean-room REA baseline across all four reference Windows driver packages (`621.47`, `621.14`, `582.78`, `582.99`), `#![no_std]` core crates (`nv-win-abi`, `nv-win-core`), pure-Rust `#![no_std]` WDDM miniport (`kernel-wddm` -> `nvdriver_wddm.sys`), and automated PE32+ kernel hygiene validation (`tools/validate_all.ps1`).

## Evidence Summary

- `[A]` **REA PE Analysis (`621.47`):** Verified `nvlddmkm.sys` PE imports (`ntoskrnl.exe`, `HAL.dll`, `NETIO.SYS`, `ksecdd.sys`; zero static `dxgkrnl.sys` imports), exports (`nvDumpConfig`, `wPreRelocCRCCopy`), hardening flags (`DYNAMIC_BASE`, `HIGH_ENTROPY_VA`, `NX_COMPAT`, `FORCE_INTEGRITY`, `GUARD_CF`), INF `Section095` (`PCI\VEN_10DE&DEV_2B85`, `FeatureScore = CF`), and `nvcuda64.dll`'s 25 dynamically resolved `D3DKMT*` thunks.
- `[A]` **Full Reference Matrix Staged Externally (`C:\Users\Eric\nvdriver-ref\`):** `621.47` (R620 WDDM), `621.14` (R620 TCC), `582.78` (R580 Maxwell–Volta WDDM), `582.99` (R580 TCC). Zero proprietary files committed to git.
- `[V]` **Offline Validation Gate (`tools/validate_all.ps1`):** **6/6 PASS**:
  - `cargo fmt --check` (workspace + `kernel-wddm`): PASS
  - `cargo clippy --workspace --all-targets -- -D warnings`: PASS (0 warnings)
  - `cargo test --workspace`: `3/3` `nv-win-abi` + `5/5` `nv-win-core` PASS
  - `tools/build_sys.ps1`: Built pure `#![no_std]` Rust `target/wddm/nvdriver_wddm.sys` (`6,656` bytes, SHA-256 `b0922ab424e54bef31824f86a2b47f071c6cc73b30e08a072d6d1cf7d0b4a0d1`)
  - `tools/check_kernel_module.py`: PASS (`machine: 0x8664`, `subsystem: 1` `IMAGE_SUBSYSTEM_NATIVE`, `dll_characteristics: 0x01e0`, `import_dlls: { ntoskrnl.exe: 12 }`, `largest_stack: 272`, `simd_instructions: 0`)
  - `tests/kernel-module-gate/test_pe_gate_cases.py`: `7/7` PASS
