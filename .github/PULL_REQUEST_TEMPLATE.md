## Summary

<!-- Briefly describe what this PR fixes or implements and reference related issues (e.g. Fixes #123 or Refs #123). -->

## Provenance & Clean-Room Parity

<!-- For any WDDM/RM/HAL logic change, cite exact WDK contracts and stock NVIDIA driver functions, registers, or struct layouts verified via static REA (`[A]`/`[D]`/`[E]`) or observed runtime captures (`[T]`/`[O]`). Keep evidence categories separate. -->

- Evidence category: `[ ] Static REA / disassembly` | `[ ] Offline unit / oracle tests` | `[ ] VFIO Windows VM` | `[ ] Physical silicon (specify GPU)`

## Validation Checklist

- [ ] `cargo fmt --all -- --check`
- [ ] `cargo clippy --workspace --all-targets -- -D warnings`
- [ ] `cargo test --workspace`
- [ ] Pure `#![no_std]` Rust only (zero C/C++ driver code, `panic = "abort"`, zero unwind tables)
- [ ] Windows kernel hygiene verified (stack frames `<= 1,024` B, IRQL discipline, no unintended SIMD/FP)
- [ ] VFIO Windows VM + WinDbg/KDNET smoke test (required for WDDM DDI / DMA / IRQ / VidPn / lifecycle changes)
- [ ] No artificial NVIDIA software locks reintroduced; strict clean-room MIT only
