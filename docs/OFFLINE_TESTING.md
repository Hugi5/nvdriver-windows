# Offline Testing (`nvdriver-windows`)

Host-only tests that require no physical GPU, no Administrator privileges, and no loaded kernel driver. Per [AGENTS.md](../AGENTS.md), every algorithm and WDDM state machine must be verified offline before loading `nvdriver_wddm.sys` in a Windows VM or on physical hardware.

---

## Planned Offline Test Layers (Phase 1–2)

1. **Shared `#![no_std]` Rust GPU Core Unit Tests (`cargo test --workspace`)**
   - Architecture detection (`PMC_BOOT_42` -> family/MMU format), MMU V1/V2/V3 page-table builders, FIFO/runlist/channel encoding, RM control table dispatch, and Fake GSP page-ring transport models (shared with [`nvdriver/nvdriver`](https://github.com/nvdriver/nvdriver)).
2. **WDDM Miniport Adapter Mocks (Host-Side)**
   - Mock implementations of WDK / `dxgkrnl.sys` callback surfaces (`DxgkCb*` MMIO, DMA, interrupt queuing, VidPn topology negotiation, VidMm allocation lifecycle) so `nvdriver_wddm` state machines, error unwinding, and TDR reset logic can be unit-tested on any Linux or Windows host.
3. **PE/COFF `.sys` Binary Hygiene Gate**
   - Automated post-build static check on `nvdriver_wddm.sys` enforcing:
     - Zero unwind tables / `panic = "abort"`
     - Per-function stack frames `<= 1,024` bytes
     - Zero unintended SIMD/x87 instructions in kernel paths
     - No unexpected CRT or pageable-only imports in non-pageable sections
4. **Oracle Vectors (`*_vectors.rs`)**
   - Recorded outputs from stock driver disassembly/emulation oracles. Any disagreement between Rust output and an oracle vector fails the test and indicates a parity bug to investigate via REA.

---

## Running Offline Checks

Once the Cargo workspace lands in Phase 1:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```
