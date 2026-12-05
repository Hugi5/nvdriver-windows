# Wave 14 Live RTX 5090 Silicon Baseline & Wire Verification Report (`nvdriver-windows`)

**Date:** 2026-12-04  
**Live Silicon Under Test:** NVIDIA GeForce RTX 5090 (`GB202-A`, `PCI\VEN_10DE&DEV_2B85&SUBSYS_176119DA&REV_A1`, Bus `00000000:06:00.0`) attached via VFIO alongside fallback `Red Hat VirtIO GPU DOD controller`  
**Active Stock Driver:** NVIDIA `621.01` (`32.0.16.2101`, `oem68.inf`, CUDA UMD `13.5`, WDDM, Vulkan `1.4.357`)  
**Tooling:** Clean-room read-only user-mode probe [tools/live_wire_probe/src/main.rs](../tools/live_wire_probe/src/main.rs) + [tools/capture_stock_baseline.ps1](../tools/capture_stock_baseline.ps1)  
**Mode:** Strictly read-only (`0` reboots, `0` `bcdedit` edits, `0` driver swaps)  

> **Evidence Tags:** `[O]` = directly observed live on VFIO RTX 5090 running stock NVIDIA `621.01`; `[A]` = static REA against live DriverStore `621.01` `nvcuda64.dll`; `[V]` = verified offline by `tools/validate_all.ps1` 6/6 (`42/42` Rust tests + `7/7` PE gate self-tests). Zero live `[H]` claims are made for `nvdriver_wddm.sys` yet (live KMD load is Wave 15).

---

## 1. Live Stock `621.01` RTX 5090 Hardware & DriverStore Baseline (`[O]`)

Captured under `target/captures/stock-621.01-rtx5090/` (excluded from git):

| Property | Live Observed Value (`[O]`) |
|---|---|
| PCI Device / Subsys / Rev | `10DE:2B85` / `19DA:1761` / `A1` (`GB202-A`, Part `2B85-300-A1`, VBIOS `98.02.2e.00.af`) |
| PCI BAR0 (MMIO Registers) | `0x0000000080000000`, size `0x0400_0000` (**64 MiB**, `CmResourceTypeMemory = 3`) |
| PCI BAR1 (VRAM / Full ReBAR) | `0x0000382800000000`, size `0x8_0000_0000` (**32,768 MiB = 32 GiB**, `CmResourceTypeMemoryLarge = 7`, `flags = 0x0284`, `CM_RESOURCE_MEMORY_LARGE_40`) |
| PCI BAR2 (Instance Memory) | `0x0000383000000000`, size `0x0200_0000` (**32 MiB**, `CmResourceTypeMemory = 3`) |
| PCI BAR3 (IO Port) & MSI-X | Port `0x6000` (`0x80` B), MSI/MSI-X vector `0xffffffd3` |
| VRAM / Power / Idle State | `32,607 MiB` total (`420 MiB` reserved, `69 MiB` used), `575 W` cap (`2 W` idle), `29°C`, `P8` |
| PCIe Link & Atomics | Gen 5 x16 capable (Gen 1 x16 idle), Inbound `FETCHADD/SWAP/CAS` 32 & 64-bit |
| Live DriverStore `gsp_ga10x.bin` | `nv_dispi.inf_amd64_20f49c6eb5c9b39b\gsp_ga10x.bin` (`18,262,168` B, `.fwversion = "620.67.01"`, `.fwsignature_gb20x` `0x1000` B, `.fwsignature_gr10x` `0x1000` B) |
| WDDM / Vulkan Surface | `KMT_DRIVERVERSION = 3200`, `KMTQAITYPE_UMDRIVERNAME = nvldumdx.dll`, `KMTQAITYPE_WDDM_2_7_CAPS = 0x0000000b`, Vulkan `1.4.357` (`NVIDIA GeForce RTX 5090`) |

---

## 2. Live Wire Probes Executed Against Real Silicon (`[O]`)

All probes ran cleanly against stock `621.01` with full handle teardown (`RmFree`, `D3DKMTDestroyDevice`, `D3DKMTCloseAdapter`, `CloseHandle`):

1. **`D3DKMTQueryAdapterInfo` (`gdi32.dll`):**
   - `KMTQAITYPE_UMDRIVERPRIVATE` (`0`): `0xCDF8` B -> `NTSTATUS = 0x0` (`1,869` non-zero dwords); `0x040D` B compact -> `NTSTATUS = 0x0` (`158` non-zero dwords); `0xC115` B (R580) -> `0xC000000D` (rejected by R620 KMD as expected).
   - `KMTQAITYPE_WDDM_2_7_CAPS` (`70`) -> `NTSTATUS = 0x0`, value `0x0000000b`.
2. **`D3DKMTEscape` (`gdi32.dll`, `NvlEscapeHeader` 48B + `+0x2c == 1`):**
   - `0x01000001` (`KMD_ADAPTER_INFO`, `0xc0` B) -> `NTSTATUS = 0x0`, `hdr+0x2c = 1`.
   - `0x01000012` (`KMD_GET_VRAM_MEMORY_INFO`, `0x54` B) -> `NTSTATUS = 0x0`, `hdr+0x2c = 1`.
   - Full adapter-level (`hDevice = 0`) RM session: `0x0500002a` (`RM_ALLOC_INLINE` `NV01_ROOT_CLIENT`, `0x4c` B) -> `0x0500002b` (`RM_CONTROL_INLINE` `GPU_GET_ATTACHED_IDS`, 128B -> `0x600`) -> `0x0500000c` (`RM_FREE`) — all `NTSTATUS = 0x0`, `hdr+0x2c = 1`, `rm_status = 0x0`.
3. **`\\.\NvAdminDevice` (`DeviceIoControl` `0x08DE0004` & `0x08DE0008`):**
   - `IOCTL 0x08DE0004` (`mode = 1` WDDM, `0x88` B) -> `count = 1`, `adapter_id = 0x00000600`; `mode = 2` (TCC) -> `count = 0`.
   - Complete read-only RM session over `IOCTL 0x08DE0008`:
     - `0x05000003` (`RM_ALLOC_NVOS21` `NV01_ROOT_CLIENT`, `pAllocParms = &hClient`) -> `ret = 92`, `h_new = *params = 0xc1d000d7`, `rm_status = 0x0`.
     - `0x0500002a` (`RM_ALLOC_INLINE`): `NV01_DEVICE_0` (`0x80`, 56B `NV0080_ALLOC_PARAMETERS`) -> `0x0`; `NV20_SUBDEVICE_0` (`0x2080`, 4B) -> `0x0`.
     - **17 live RM controls returned `rm_status = 0x00000000` (`NV_OK`):** `0x000001f0`, `0x00000201`, `0x00000205`, `0x00000214`, `0x00800280`, `0x00800289`, `0x20800110` (`68` B `"NVIDIA GeForce RTX 5090"`), `0x20800111` (`64` B `"GB202-A"` at `+0x00`), `0x20800119`, `0x20800142` (`0x600`), `0x2080014a` (`268` B ASCII `"GPU-..."` len `41`), `0x20801701` (`16` B `0x1b0/0x2/0xa1/0x1`), `0x20801801` (`16` B `0x2b8510de/0x176119da/0xa1/0x2b85`), `0x20801803` (`200` B 4 BARs), `0x2080182a` (`112` B), `0x20802068` (`0x100` = `1 << 8` P8 bitmask), `0x20803601` (`72` B).
     - `0x0500000c` (`RM_FREE`) -> `ret = 76`, `rm_status = 0x0`.

---

## 3. Real-Silicon Wire Deltas Discovered & Fixed (`[O]` -> `[V]`)

| # | Subsystem / File | Live Stock `621.01` Observation (`[O]`) | Fix Applied & Verified (`[V]`) |
|---|---|---|---|
| **1** | BAR0 MMIO map cap (`kernel-wddm/src/pci.rs`) | Live RTX 5090 `GB202` BAR0 is **64 MiB (`0x0400_0000`)**, not 16 MiB | Raised `MappedBar0::map` cap from `0x0100_0000` to `0x0400_0000` |
| **2** | `\\.\NvAdminDevice` enum IOCTL (`wddm.rs`, `rmapi/mod.rs`, `kernel-wddm/src/admin.rs`) | `nvcuda64.dll` (`0x1802830da`) calls `IOCTL 0x08DE0004` (`0x88` B) to discover `adapter_id` before any `0x08DE0008` call | Added `IOCTL_NV_ADMIN_ENUM_ADAPTERS`, `NvAdminEnumAdapters`, `dispatch_admin_enum_adapters`, and wired `0x08DE0004` in `admin.rs` |
| **3** | `UMDRIVERPRIVATE` `0xCDF8` & `0x040D` (`wddm.rs`, `rmapi/mod.rs`) | `621.01` overwrites `+0x0c` to `"NVKM"` (`0x4E564B4D`), writes status `1` at `+0x10`, PCI IDs at `+0x30..+0x3c`, arch at `+0xec`, count at `+0x3dfc`, board ID at `+0x3e24/+0x3e44`, version at `+0xbcc0`; `0x040D` needs no `"NVDA"` input header | Updated `fill_umdriver_private` for exact `0xCDF8` and `0x040D` live formats + updated `fill_wddm_ext_caps` to `0x0000000b` |
| **4** | `0x01000001` `KMD_ADAPTER_INFO` (`wddm.rs`, `rmapi/mod.rs`) | Payload `+0x00 = 62101` (decimal driver version), `+0x10` = 64B branch `"r620_97-3\0"`, `+0x50` = 64B name `"NVIDIA GeForce RTX 5090\0"` | Updated `KmdAdapterInfo` struct, codec, and `handle_kmd_adapter_info` to exact live offsets |
| **5** | `0x01000012` `KMD_GET_VRAM_MEMORY_INFO` (`wddm.rs`, `rmapi/mod.rs`) | Payload `+0x00/+0x04/+0x08/+0x10` are total/usable/free VRAM & shared sysmem in **KiB** (`33,389,568` KiB total = `32,607` MiB) | Added `KmdVramMemoryInfo` (`0x24` B) and updated `0x01000012` handler to return exact KiB counters |
| **6** | `0x2080_0111`, `0x2080_1701`, `0x2080_1801`, `0x2080_2068`, `0x2080_014a` (`controls.rs`) | Short name starts at `+0x00` (not `+0x04`); `MC_GET_ARCH_INFO+0x0c = 1`; `BUS_GET_PCI_INFO+0x0c = pci_dev_id`; `PERF_GET_CURRENT_PSTATE` is a bitmask `1 << N` (not raw int); `GID_INFO` supports ASCII `flags & 1` (len `41`) | Fixed all 5 control handlers in `src/nvidia/src/rmapi/controls.rs` |
| **7** | `0x0000_0214`, `0x0000_0205`, `0x2080_0142`, `0x2080_1803` (`controls.rs`) | `PROBED_IDS` (384B) fills `excludedGpuIds` `[32..64]` with `0xFFFFFFFF`; `GPU_GET_ID_INFO_V2` (32B), `GPU_GET_ID` (4B), and `BUS_GET_PCI_BAR_INFO` (200B) observed live | Added `0x0000_0205`, `0x2080_0142`, `0x2080_1803` handlers and fixed `PROBED_IDS` sentinel fill |

---

## 4. Final Validation Gate (`[V]`) & Wave 15 Readiness Checklist

- **`tools/validate_all.ps1`:** **6 / 6 PASS** (`0` clippy warnings, `cargo fmt --check` clean)
- **`target/wddm/nvdriver_wddm.sys`:** `73,728` bytes, SHA-256 `2c279024023b9cd2ebd300116365e5c628057de0f6c0bd6774f374b4243c7ddd`, `ntoskrnl.exe` only (**29** imports), `largest_stack: 760` (`<= 1024`), `simd_instructions: 0`
- **Tests:** **42 / 42** Rust tests (including `wave14_live_rtx5090_621_wire_parity_regression`) + **7 / 7** PE gate self-tests passing

### Exact Wave 15 Prerequisites (Before Live `nvdriver_wddm.sys` Load)
1. Install **WDK `10.0.26100.0`** so `inf2cat.exe` is available for `tools/package_driver.ps1 -Sign`.
2. Explicitly enable `bcdedit /set testsigning on` (and KDNET kernel debugging) inside this disposable VM and reboot.
3. Preserve stock `621.01` OEM INF (`oem68.inf`) in DriverStore and keep `Red Hat VirtIO GPU DOD controller` active as fallback display during `nvdriver_wddm.sys` bring-up.
