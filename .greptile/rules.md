# Greptile Review Rules (`nvdriver-windows`)

This repository is a 100% pure-Rust (`#![no_std]`), clean-room Windows WDDM NVIDIA GPU driver (`nvdriver_wddm.sys`) built on [`windows-drivers-rs`](https://github.com/microsoft/windows-drivers-rs) and the shared hardware core from [`nvdriver/nvdriver`](https://github.com/nvdriver/nvdriver). Focus reviews on correctness, Windows kernel safety, WDDM/hardware parity, and regression risks rather than cosmetic style nits.

## 1. Pure-Rust Clean-Room & Exact Hardware/WDDM Parity
- Flag any C/C++ driver code (the driver is 100% pure `#![no_std]` Rust end-to-end) or any proprietary NVIDIA binaries, firmware blobs, or copied/decompiled code.
- Flag guessed struct layouts, field offsets, bitmasks, WDDM DDI contracts, register sequences, or `NTSTATUS`/`NV_STATUS` codes that contradict WDK specifications or adjacent RM/HAL definitions.
- Flag silent placeholder stubs or partial no-ops presented as complete implementations.

## 2. Windows Kernel-Mode (`nvdriver_wddm.sys`) & ABI Hygiene
- `#![no_std]` with `panic = "abort"` and zero unwind tables across WDK / `dxgkrnl.sys` FFI boundaries.
- Keep kernel stack frames `<= 1,024` bytes (flag large stack arrays or structs passed/allocated by value — Windows x64 kernel stacks are ~24 KiB).
- Enforce strict IRQL discipline: flag paged pool allocations, pageable locks (`FAST_MUTEX`/`ERESOURCE`), waits, or pageable code/data access at `DISPATCH_LEVEL` or `DIRQL` (ISR / DPC / `DxgkDdiInterruptRoutine` / `DxgkDdiDpcRoutine`).
- Flag unintended floating-point or SIMD instructions in kernel paths not guarded by `KeSaveExtendedProcessorState` / `KeRestoreExtendedProcessorState`.
- Check WDDM / WDK version compatibility against `docs/WDK_COMPAT.md` when adding OS-version checks or DDI version fields.

## 3. Concurrency, Memory, DMA, and Teardown Safety
- Verify every acquired spinlock/mutex, MDL, DMA mapping, BAR/MMIO mapping, `DxgkCb*` allocation, VidMm/VidSch handle, and interrupt registration is released cleanly on all error, TDR reset (`DxgkDdiResetFromTimeout`), stop, and unload paths.
- Check all user-supplied `DxgkDdiEscape` / IOCTL / VidMm sizes, counts, offsets, and indices for integer overflow, underflow, out-of-bounds access, unvalidated pointers, and TOCTOU races (double-fetch from user memory).
- Verify ring-buffer, MMIO, and GSP/Falcon transport paths handle partial failures, timeouts, and wraparound cleanly without hanging or triggering `VIDEO_TDR_FAILURE`.

## 4. Hardware & Test-Machine Safety
- Flag any unguarded PCI bus resets on GPUs bound to stock drivers, automated host reboot commands (`Restart-Computer`, `shutdown`, `reboot`), or unguarded modifications to host `bcdedit` / Secure Boot / driver-signing policy.
- Test harnesses and VM runners should enforce explicit timeouts and fail closed on errors.

## 5. Tooling & Tests
- Python/PowerShell tooling and oracles must be portable (no hardcoded host-specific paths) and Python scripts must be `-O` safe (never rely on `assert` for required side effects or runtime validation).
