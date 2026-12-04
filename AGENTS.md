# nvdriver-windows: agent rules

These rules apply to every agent and subagent working in this directory. Put them in every subagent brief that could touch hardware, the original NVIDIA Windows driver, or driver logic.

## Docs pointer map

- `docs/WDK_COMPAT.md` — Windows 10/11 WDDM & WDK (`windows-drivers-rs`) compatibility rules and IRQL constraints (read before adding OS-version checks or kernel DDI bindings).
- `docs/PARITY_AND_UNLOCKS.md` — target architecture coverage, Windows verification status, and unlocked hardware capabilities (read before claiming any parity).
- `docs/GPU_BRINGUP_GUIDE.md` — disposable VFIO Windows VM testing, WinDbg/KDNET kernel debugging, and hardware safety procedures.

---

## 1. Exact-logic parity with stock NVIDIA drivers (7-step REA-first loop)

We are building a **100% pure-Rust (`#![no_std]`), clean-room** Windows WDDM driver (`nvdriver_wddm.sys`) that shares the OS-independent Rust hardware core with [`nvdriver/nvdriver`](https://github.com/nvdriver/nvdriver) and matches the **exact hardware and WDDM behavior** of stock NVIDIA Windows drivers (`nvlddmkm.sys` + user-mode stacks) across Maxwell through Blackwell and Rubin — not approximations, guesses, or placeholder stubs.

### Mandatory 7-step development loop (never "guess -> try -> watch it BSOD -> patch symptom")

1. **REA to map the architecture first:** Understand the subsystem's full call graph, WDDM DDI contract (`dxgkrnl.sys`), object ownership, IRQL boundaries, and lock hierarchy before writing any code.
2. **REA the exact algorithm step-by-step for each function:** Decompile/disassemble the target hardware/RM/GSP-RM/WDDM sequence completely (struct layouts, field offsets, bitmasks, `NTSTATUS` / `NV_STATUS` error ordering, hardware register sequences). Cross-reference against `nvdriver/nvdriver`'s verified hardware core where shared.
3. **Implement the full algorithm faithfully in pure `#![no_std]` Rust and verify offline first:** Match the derived algorithm exactly — **zero C/C++ driver code** — and verify against host unit tests, Fake GSP / hardware-core oracles, and WDDM mock harnesses before touching a Windows VM or real hardware.
4. **Record canonical actions on a real card + stock NVIDIA Windows driver:** Capture baseline `DxgkDdiEscape` / RM / WDDM / CUDA / graphics transcripts and output digests in a test environment.
5. **Replay those exact recorded actions against `nvdriver_wddm.sys`:** Run side-by-side inside disposable VFIO QEMU/KVM or Hyper-V DDA Windows VMs before any bare-metal run.
6. **For every failed or diverging scenario, REA what the stock driver does differently:** Fix the root algorithm/architecture, never a one-off symptom.
7. **Keep hardware testing isolated in disposable Windows VMs:** Always prefer VFIO passthrough Windows VMs with WinDbg over KDNET so a bugcheck (BSOD) or GPU hang costs a fast VM restart + crash dump analysis instead of a bare-metal host power cycle. Never silently rebind a GPU back to stock `nvlddmkm.sys` after an unclean crash without verifying hardware state.

### Rules for REA and verification

1. **Plan with REA before implementing.**
   - Before writing or changing any WDDM DDI handler (`DxgkDdi*`), `DxgkDdiEscape` / RM control, class constructor/destructor, VidMm/VidSch paging or scheduling path, VidPn display/modesetting path, MMU/page-table format, FIFO/runlist sequence, or Pre-GSP/GSP-RM firmware protocol, inspect the corresponding Windows WDK contract (`dxgkrnl.sys`) and stock driver behavior (`nvlddmkm.sys` / `nvdriver/nvdriver` REA notes) first.
   - Do **not** guess struct layouts, field offsets, bitfields, IRQL levels, `NTSTATUS`/`NV_STATUS` codes, error ordering, or hardware register sequences.
   - Treat any shared Ghidra / reverse-engineering project as **read-only**: never call project-mutating or destructive tools.
   - **Strict clean-room boundary:** Never copy proprietary NVIDIA binaries, firmware blobs, SDK headers, or decompiled code into this repository. Any required signed firmware (such as GSP firmware) is loaded from the user's own system at runtime.

2. **100% Pure Rust (`#![no_std]`) End-to-End.**
   - Do **not** introduce C/C++ driver code. Both the shared GPU hardware core and the Windows WDDM kernel miniport (`nvdriver_wddm.sys`) must be written in `#![no_std]` Rust using [`windows-drivers-rs`](https://github.com/microsoft/windows-drivers-rs).
   - Keep `unsafe` confined strictly to thin WDK FFI, MMIO/DMA, and interrupt boundaries; keep hardware and driver logic safe and `forbid(unsafe_code)` wherever possible.

3. **Verify exact logic after implementing.**
   - Cross-check every implemented handler, bit encoding, error status, IRQL requirement, and register write sequence directly against REA / WDK documentation and offline oracle tests.
   - Whenever a live VM or hardware probe diverges, bugchecks, or returns a non-zero `NTSTATUS`/`NV_STATUS`, capture the WinDbg stack/dump and inspect the failing path via REA before patching.
   - Keep evidence categories strictly separate in commits, PRs, notes, and reports:
     - `[T]` / `[O]` — observed stock NVIDIA Windows driver behavior
     - `[A]` / `[D]` / `[E]` — static analysis, disassembly, or offline emulation
     - Offline unit / mock / oracle tests
     - Disposable VFIO Windows VM execution
     - Bare-metal physical silicon execution
   - Never claim physical-silicon or Windows-VM verification that was not actually run.

4. **Windows kernel-driver hygiene & validation gate.**
   - Every PR must pass the offline Rust checks (`cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`) plus the WDK `.sys` build & binary hygiene gate once wired:
     - `#![no_std]` with `panic = "abort"` and zero unwind tables
     - Stack frames `<= 1,024` bytes per function (Windows kernel stacks are tiny — 24 KiB on x64)
     - Strict IRQL compliance: never allocate paged pool, acquire pageable locks (`FAST_MUTEX`/`ERESOURCE`), or touch pageable code/data at `>= DISPATCH_LEVEL` or `DIRQL`
     - No unintended floating-point/SIMD instructions in kernel paths (any necessary extended state must be guarded with `KeSaveExtendedProcessorState` / `KeRestoreExtendedProcessorState`)
     - Explicit DMA / MDL / MMIO lifetimes and full cleanup on every error and `DxgkDdiRemoveDevice` / `DriverUnload` path
     - No artificial NVIDIA software locks reintroduced (see `docs/PARITY_AND_UNLOCKS.md`)

---

## 2. Machine & Windows test safety rules

A kernel bug in a WDDM miniport causes an immediate Windows bugcheck (BSOD) or a wedged GPU that requires a full power cycle. Treat bare-metal hosts as high-risk.

### Never do these

- Never run `shutdown`, `Restart-Computer`, `reboot`, or force-restart a host machine yourself. Rebooting a host is always the user's decision.
- Never modify host Secure Boot, BitLocker, or `bcdedit` (`testsigning`, `debug`) on a bare-metal machine without explicit user confirmation for that specific change. Test-signing and kernel debugging belong inside disposable test VMs.
- Never force a PCI bus reset on a GPU shared with or bound to stock `nvlddmkm.sys` (or Linux `nvidia.ko` on a VFIO host). Many boards cannot recover without a cold power cycle.
- Never bypass Windows driver signing, HVCI, or OS security boundaries using undocumented hacks or exploits. Use Microsoft's documented test-signing mode inside a dedicated test VM (or properly signed builds).
- Never run a bare-metal hardware experiment whose failure mode could leave the GPU unrecoverable without first warning the user and getting explicit approval.

### Before any action that touches a GPU or loads `nvdriver_wddm.sys`

1. **Prefer a disposable VFIO Windows VM** (QEMU/KVM on Linux host or Hyper-V DDA) with KDNET WinDbg attached and automatic memory dump collection enabled.
2. **Verify the offline gate passes first** on a clean tree before loading any `.sys` binary.
3. **Bound every test command with an explicit timeout** and treat a timeout, TDR hang (`VIDEO_TDR_FAILURE`), or bugcheck as a stop signal — inspect the WinDbg trace / minidump (`%SystemRoot%\Minidump` or `MEMORY.DMP`) before retrying.
4. **Update `HANDOFF.md` before each hardware run** so progress and exact commit SHAs are persisted on disk before any possible BSOD.

---

## 3. PR review and merge gate

- **Automated review approval is required before merging code changes.** Agents are only allowed to merge PRs containing code changes after an approved automated review on the latest head commit with no unresolved actionable findings.
- **Primary reviewer (CodeRabbit):** Wait for CodeRabbit to complete its review (never merge while CodeRabbit is `Review in progress`, unreviewed, or has unresolved actionable findings).
- **Rate-limit fallback (Greptile):** When CodeRabbit is `Review rate limited`, do not merge unreviewed — either wait for CodeRabbit quota to refill (`@coderabbitai review`) **or** trigger `@greptileai` and confirm a completed Greptile review on the latest head commit with all actionable findings resolved before merging.
