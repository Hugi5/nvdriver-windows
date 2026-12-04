# Engineering Handoff Log (`nvdriver-windows`)

Running engineering log for `nvdriver-windows` (latest status at the top). Update this file before any live VFIO Windows VM or bare-metal hardware bring-up run so exact commit SHAs, test environments, and artifact digests are persisted on disk before any potential bugcheck.

---

## Current Status — Phase 1: Foundation & Architecture

- **Branch:** `main`
- **Status:** Early architecture, repository rules, governance, and documentation scaffolding. No installable `.sys` driver binary or verified Windows hardware bring-up yet.
- **Completed:**
  - Initial README, hero banner, MIT license, and architecture roadmap.
  - GPU Support Matrix added to `README.md` (all 31 discrete GPU series, progress cleared for Windows).
  - Cross-links established between `nvdriver/nvdriver` (Linux) and `nvdriver/nvdriver-windows` (Windows).
  - Windows-adapted agent/reviewer rules (`AGENTS.md`, `CLAUDE.md`, `.coderabbit.yaml`, `.greptile/`), GitHub issue/PR templates, and foundational Windows documentation (`docs/`).
- **Next Milestones (Phase 1):**
  1. Align and extract the OS-independent `#![no_std]` Rust GPU hardware core interface with [`nvdriver/nvdriver`](https://github.com/nvdriver/nvdriver).
  2. Stand up the 100% pure-Rust Windows WDK build pipeline (`windows-drivers-rs` / `cargo-wdk`) producing a test-signed `nvdriver_wddm.sys` + `.inf`.
  3. Add offline binary hygiene checks (zero unwind, stack frame `<= 1,024` B, no unintended SIMD/FP) and a disposable VFIO Windows VM + KDNET WinDbg harness.
