# REA Baseline: `621.47` Windows WDDM KMD / CUDA UMD Boundary

Evidence tag: `[A]` Static REA inspection (`inspect_pe_imports`, `inspect_native_exports`, `inspect_binary_hardening`, `inspect_pe_load_config`, INF text inspection). No proprietary code or disassembly copied.

## 1. Kernel-Mode Miniport (`nvlddmkm.sys`, 621.47)

- **Format:** PE32+ AMD64 (`0x8664`), ImageBase `0x140000000`, `102,285,544` bytes.
- **SHA-256:** `65d6a3f5d8af3955a3e7026fe650343c9c3101b94c14224164a9d27af6e03774`.
- **Static PE Imports (`4` kernel modules, `336` total functions):**
  - `ntoskrnl.exe`: `325` functions
  - `HAL.dll`: `4` functions (`KeStallExecutionProcessor`, `HalGetBusDataByOffset`, `HalSetBusDataByOffset`, `KeQueryPerformanceCounter`)
  - `NETIO.SYS`: `4` functions (`NmrRegisterProvider`, `NmrDeregisterProvider`, `NmrWaitForProviderDeregisterComplete`, `NmrProviderDetachClientComplete`)
  - `ksecdd.sys`: `3` functions (`BCryptOpenAlgorithmProvider`, `BCryptGenRandom`, `BCryptCloseAlgorithmProvider`)
  - **Key architectural observation:** `dxgkrnl.sys` is **not** statically imported. Like standard WDDM miniports linked with WDK `displib.lib`, `DxgkInitialize` binds dynamically to `\Device\DxgKrnl`.
- **Exports (`2`):** `nvDumpConfig`, `wPreRelocCRCCopy`.
- **Kernel Hardening & Load Config:**
  - `DYNAMIC_BASE`, `HIGH_ENTROPY_VA`, `NX_COMPAT`, `FORCE_INTEGRITY`, `GUARD_CF` enabled.
  - `LoadConfig` size `328` bytes, `guard_cf_function_count = 28,062`, `Authenticode` and `Debug` directories present.

## 2. INF Registration for RTX 5090 (`nv_dispi.inf`, 621.47)

- `DriverVer = 11/28/2026, 32.0.16.2147`
- Hardware ID: `PCI\VEN_10DE&DEV_2B85` -> `Section094` / `Section095`
- `FeatureScore = CF` (WDDM 3.2)
- Service installation (`nv_nvlddmkm_serviceInstallRS__02`):
  - `ServiceBinary = %13%\nvlddmkm.sys` (DriverStore run-from-store)
  - `ServiceType = 1` (`SERVICE_KERNEL_DRIVER`), `StartType = 3` (`SERVICE_DEMAND_START`), `LoadOrderGroup = Video`
- Interrupts (`nv_msiSupport_addreg`):
  - `Interrupt Management\MessageSignaledInterruptProperties`: `MSISupported = 1`, `MessageNumberLimit = 1`
- Runtime GSP firmware deployed alongside KMD in DriverStore: `gsp_ga10x.bin`, `gsp_tu10x.bin`.

## 3. CUDA User-Mode Driver (`nvcuda64.dll`, 621.47)

- **Static PE Imports:** `KERNEL32.dll` (`195`), `ADVAPI32.dll` (`25`), `VERSION.dll` (`3`), `bcrypt.dll` (`3`), `SHLWAPI.dll` (`2`), `GDI32.dll` (`2`: `CreateDCA`, `DeleteDC`), `USER32.dll` (`1`: `EnumDisplayDevicesA`), `ntdll.dll` (`1`: `RtlConvertSidToUnicodeString`).
- **Dynamic WDDM Thunk Surface (`25` `D3DKMT*` symbols resolved at runtime):**
  - Adapter discovery/info: `D3DKMTEnumAdapters2`, `D3DKMTEnumAdapters3`, `D3DKMTOpenAdapterFromDeviceName`, `D3DKMTOpenAdapterFromHdc`, `D3DKMTCloseAdapter`, `D3DKMTQueryAdapterInfo`
  - Device & RM escape transport: `D3DKMTCreateDevice`, `D3DKMTDestroyDevice`, **`D3DKMTEscape`**
  - Memory/residency/paging: `D3DKMTCreateAllocation`, `D3DKMTCreateAllocation2`, `D3DKMTDestroyAllocation`, `D3DKMTCreatePagingQueue`, `D3DKMTMakeResident`, `D3DKMTQueryAllocationResidency`, `D3DKMTSetAllocationPriority`, `D3DKMTLock`, `D3DKMTLock2`, `D3DKMTUnlock`, `D3DKMTUnlock2`, `D3DKMTOpenResource`, `D3DKMTQueryResourceInfo`, `D3DKMTGetSharedPrimaryHandle`
  - Command submission & sync: `D3DKMTRender`, `D3DKMTWaitForSynchronizationObjectFromCpu`

## 4. Open REA Questions (Next Wave)

- Exact `D3DKMTEscape` private header magic, version, and RM opcode layout (`NV_ESC_RM_*` mapping inside `DxgkDdiEscape`).
- Exact `KMTQAITYPE_UMDRIVERPRIVATE` private adapter data struct returned by `DxgkDdiQueryAdapterInfo` and checked by `nvcuda64.dll`.
- Exact `DRIVER_INITIALIZATION_DATA` size and `DXGK_INTERFACE_VERSION` passed to `DxgkInitialize` in `621.47`.
