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

## 4. Deep REA Findings — `DriverEntry`, `displib!DxgkInitialize`, and Escape Framing (`[A]`)

### 4.1 `nvlddmkm.sys` `DriverEntry` & `displib!DxgkInitialize`
- PE Entry Point (`GsDriverEntry`): `0x1461f10d0` (`INIT`) -> calls `__security_init_cookie` (`0x1461f4dfc`) -> jumps to `DriverEntry` (`0x1461f00b0`).
- `DriverEntry` OS floor (`0x1461f0129`): requires Windows 10 (`dwMajorVersion >= 10`, `dwBuildNumber >= 0x42ad` = 17069), else returns `STATUS_NOT_SUPPORTED` (`0xC00000BB`).
- `DRIVER_INITIALIZATION_DATA` (`0x1461f055d..0x1461f05a5`):
  - Exact size: **`0x608` (1,544) bytes**.
  - Version: **`0x11007`** (`DXGKDDI_INTERFACE_VERSION_WDDM3_3`).
  - Populated by `0x1461f2e10` (trampolines) and `0x1461f3f70` (backing table at `0x1413e11c8`).
  - Verified callback offsets: `+0x08` `DxgkDdiAddDevice` (`0x1419873b0`), `+0x10` `DxgkDdiStartDevice` (`0x14198a420`), `+0x18` `DxgkDdiStopDevice` (`0x14198a820`), `+0x20` `DxgkDdiRemoveDevice` (`0x141989c40`), `+0x28` `DxgkDdiDispatchIoRequest` (`0x1419876e0`), `+0x30` `DxgkDdiInterruptRoutine` (`0x1400bddd0`, non-paged), `+0x38` `DxgkDdiDpcRoutine` (non-paged), `+0x68` `DxgkDdiResetDevice` (non-paged), `+0x70` `DxgkDdiUnload`, `+0x88` `DxgkDdiQueryAdapterInfo` (`0x141890db0`), `+0x100` `DxgkDdiResetFromTimeout`, `+0x108` `DxgkDdiRestartFromTimeout`, `+0x110` `DxgkDdiEscape` (`0x14188d3b0`).
- `displib!DxgkInitialize` (`0x1400e2b1c`):
  - Validates `init_data->Version` against whitelist `{0x1052, 0x1053, 0x2005, 0x300e, 0x4002, 0x4003, 0x5023, 0x6003, 0x6010, 0x6011, 0x700a, 0x8001, 0x9006, 0xa00b, 0xb004, 0xc004, 0xd001, 0xe003, 0xf003, 0x10004}` or `>= 0x11007`, else returns `STATUS_REVISION_MISMATCH` (`0xC0000059`).
  - Opens `\Device\DxgKrnl` (`0x140ece930`, access `0xC0000000`).
  - Sends internal IOCTL **`0x00230047`** (`IOCTL_DXGK_INITIALIZE_V2`, fallback **`0x0023003F`** on `STATUS_INVALID_DEVICE_REQUEST` `0xC0000010`) with **0-byte input and 8-byte output** to retrieve `pfnDxgkInitialize`, then calls `pfnDxgkInitialize(DriverObject, RegistryPath, DriverInitializationData)`.

### 4.2 `\\.\NvAdminDevice` & Shared 48-Byte `NvlEscapeHeader`
- `nvlddmkm.sys` (`0x1419969c0`) creates `\Device\NvAdminDevice` and symbolic link `\DosDevices\NvAdminDevice` via `IoCreateDeviceSecure` (`DeviceType = 0x90de`).
- `nvcuda64.dll` (`0x1804954cf`) opens `\\.\NvAdminDevice` via `CreateFileA` and sends `DeviceIoControl` with **`dwIoControlCode = 0x08DE0008`** (`0x18028517b`), wrapping the escape payload with a 12-byte prefix (`adapter_id: u32`, `flags: u32`, `escape_size: u32`).
- Both WDDM `D3DKMTEscape` (`0x18041260c`) and `\\.\NvAdminDevice` share the exact **48-byte (`0x30`) `NvlEscapeHeader`** (validated by `nvlddmkm.sys` `0x140e4d16c`):
  - `+0x00`: `0x4E564441` (`"NVDA"`)
  - `+0x04`: `0x00010002` (version 1.2)
  - `+0x08`: total escape size in bytes (`>= 0x30`)
  - `+0x0c`: `0x4E562A2A` (`"NV**"`)
  - `+0x10`: `escape_id` (`57` distinct opcodes cataloged in `nvcuda64.dll`: `37` KMD `0x0100_xxxx`, `2` Common `0x0200_xxxx`, `18` RM `0x0500_xxxx`)
  - `+0x20`: `context_id` (preserved across zeroing in `0x180283f74`)

## 5. Next REA Targets

- Exact payload layouts for the `18` RM `0x0500_xxxx` escapes (starting with `0x05000003`, `0x0500000c`, `0x05000024`, `0x0500002a`, `0x0500002b`, `0x0500002c`) and key `0x0100_xxxx` adapter/allocation escapes (`0x01000001`).
- Exact `KMTQAITYPE_UMDRIVERPRIVATE` (`Type = 0`) struct size & fields inside `0x14195f0e0` (`DxgkDdiQueryAdapterInfo`).
