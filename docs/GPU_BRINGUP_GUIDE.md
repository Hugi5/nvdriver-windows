# Windows GPU Bring-Up & Hardware Testing Guide

This guide explains how contributors can safely test `nvdriver-windows` (`nvdriver_wddm.sys`) on physical NVIDIA GPUs (Maxwell through Blackwell and Rubin), attach WinDbg over KDNET, capture actionable bugcheck/bring-up reports, and follow the REA-first parity workflow.

> **Current Status:** `nvdriver-windows` is in **Phase 1 (Early Architecture & Foundation)** and does not yet ship an installable `.sys` driver. These procedures define the safety rules and VM/debugger harness used as Phase 1–2 driver bring-up lands.

---

## 1. Bricking Risk & Hardware Safety

- **No permanent bricking risk:** `nvdriver-windows` **never** flashes VBIOS, InfoROM, SPI ROM, or fuses. All GPU register writes are volatile and cleared on a cold power cycle.
- **Worst-case failure mode:** On untested silicon or early WDDM code, a bug in `DxgkDdiStartDevice`, MMIO/DMA setup, or Pre-GSP/GSP-RM boot can cause a Windows bugcheck (BSOD), a `VIDEO_TDR_FAILURE` (`0x116`), or leave the GPU in a state that requires a full system power cycle before stock `nvlddmkm.sys` can re-initialize it.
- **Golden rules for safe testing:**
  1. **Always prefer a disposable VFIO Windows VM** (QEMU/KVM on a Linux host with `vfio-pci`, or Hyper-V Discrete Device Assignment) with **KDNET WinDbg** attached. A guest BSOD leaves your host untouched and gives you a live kernel stack trace in seconds.
  2. **Never force a PCI bus reset** on a GPU bound to stock `nvlddmkm.sys` (or Linux `nvidia.ko` on a VFIO host). Many boards cannot recover without a cold power cycle.
  3. **Keep an iGPU or secondary display adapter** for the Windows desktop when testing bare metal on a dedicated test machine so a display driver crash never locks you out of diagnostics.
  4. **Never enable `testsigning` or alter Secure Boot on a daily-driver host** — isolate test-signing inside a disposable test VM or dedicated lab machine.
  5. **Bound every test run with an explicit timeout** and treat any hang, TDR, or bugcheck as a stop signal: save the WinDbg trace and crash dump before retrying.

---

## 2. Recommended Test Harness: Disposable VFIO Windows VM + WinDbg (KDNET)

1. **Host setup (Linux KVM/VFIO or Hyper-V DDA):**
   - Pass a single isolated IOMMU-group NVIDIA GPU into a Windows 11 guest VM (UEFI/OVMF + Q35, ReBAR optional/explicitly noted).
   - Keep a virtual display (e.g., QXL / VirtIO-GPU / Hyper-V synthetic video) attached during Phase 2 compute/core bring-up so the guest stays reachable even if the GPU miniport fails to start.
2. **Guest test-signing & kernel debugging (inside the VM only):**
   ```powershell
   bcdedit /set testsigning on
   bcdedit /debug on
   bcdedit /dbgsettings net hostip:<HOST_IP> port:50000 key:1.2.3.4
   ```
   Also enable **Kernel Memory Dump** (`SystemPropertiesAdvanced` -> Startup and Recovery -> Kernel memory dump, `%SystemRoot%\MEMORY.DMP`).
3. **Attach WinDbg from the host/debugger machine:**
   - Connect over KDNET (`port 50000`, matching key) before installing or starting `nvdriver_wddm.sys`.
   - Enable driver verifier checks selectively during targeted debugging (`verifier /standard /driver nvdriver_wddm.sys` — expect strict IRQL/pool validation).

---

## 3. Capturing Actionable Bring-Up Reports

Before filing a [Real-Silicon GPU Bring-up Report](../.github/ISSUE_TEMPLATE/gpu_bringup_report.yml), collect:

1. **Exact GPU identity:** PCI Vendor/Device/Subsystem ID, die family, VRAM size, and VBIOS version.
2. **Exact environment:** Windows build (`winver`), WDDM version (`dxdiag`), WDK/rustc version, VM vs. bare metal, and exact `nvdriver-windows` commit SHA (`git rev-parse --short HEAD`).
3. **WinDbg output:** `DbgPrint` bring-up trace from `DriverEntry` through `DxgkDdiStartDevice`, plus `!analyze -v` and `kp` stack trace if a bugcheck occurred.
4. **Stock driver comparison:** Confirm whether the same GPU works cleanly under stock `nvlddmkm.sys` inside the exact same VM configuration.

Update [HANDOFF.md](../HANDOFF.md) before each hardware/VM run so commit SHAs and hardware state are logged on disk before loading experimental driver code.
