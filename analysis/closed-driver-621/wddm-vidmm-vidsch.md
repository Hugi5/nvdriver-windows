# WDDM 3.3 VidMm, GPU VA, VidSch, Hardware Queues & Interrupt Callbacks (`621.47`)

**Reference Binary:** `C:\Users\Eric\nvdriver-ref\621.47\Display.Driver\nvlddmkm.sys` (R620 WDDM 3.3, `0x11007`)  
**Evidence Tag:** `[A]` Static disassembly (`llvm-objdump -d -M intel` on `0x1461f2e10`, `0x1461f3f70`, `0x14198a420`, `0x1400bddd0`, `0x1400bdb30`).

---

## 1. Verified `DRIVER_INITIALIZATION_DATA` VidMm / VidSch / HwQueue Slots (`[A]`)

All offsets verified directly from `621.47` `nvlddmkm.sys` `0x1461f2e10` (trampoline assignment) and `0x1461f3f70` (backing function table in alphabetical `PAGE_K` / `_KTEXT` order):

| Byte Offset | Slot | WDDM DDI Name | `621.47` Trampoline | Backing VA | Section / IRQL |
|---|---|---|---|---|---|
| `+0x010` | 2 | `DxgkDdiStartDevice` | `0x141998be0` | `0x14198a420` | `PAGE_K` (PASSIVE) |
| `+0x030` | 6 | `DxgkDdiInterruptRoutine` | `0x140e75c80` | `0x1400bddd0` | `_KTEXT` (DIRQL) |
| `+0x038` | 7 | `DxgkDdiDpcRoutine` | `0x140e75c60` | `0x1400bdb30` | `_KTEXT` (DISPATCH) |
| `+0x0e0` | 28 | `DxgkDdiBuildPagingBuffer` | `0x141998c40` | `0x141887710` | `PAGE_K` (PASSIVE) |
| `+0x198` | 51 | `DxgkDdiOpenAllocation` | `0x141998ee0` | `0x14188fb70` | `PAGE_K` (PASSIVE) |
| `+0x2d0` | 90 | `DxgkDdiSubmitCommandVirtual` | `0x141999150` | `0x140e087e0` | `_KTEXT` (DISPATCH) |
| `+0x2d8` | 91 | `DxgkDdiSetRootPageTable` | `0x141999060` | `0x141895f10` | `PAGE_K` (PASSIVE) |
| `+0x2e0` | 92 | `DxgkDdiGetRootPageTableSize` | `0x141998e70` | `0x14188e300` | `PAGE_K` (PASSIVE) |
| `+0x2e8` | 93 | `DxgkDdiMapCpuHostAperture` | `0x141998eb0` | `0x14188f320` | `PAGE_K` (PASSIVE) |
| `+0x2f0` | 94 | `DxgkDdiUnmapCpuHostAperture` | `0x141999160` | `0x141899260` | `PAGE_K` (PASSIVE) |
| `+0x300` | 96 | `DxgkDdiCreateProcess` | `0x141998d40` | `0x14188afa0` | `PAGE_K` (PASSIVE) |
| `+0x308` | 97 | `DxgkDdiDestroyProcess` | `0x141998dc0` | `0x14188c1f0` | `PAGE_K` (PASSIVE) |
| `+0x380` | 112 | `DxgkDdiCreateHwQueue` | `0x1419991c0` | `0x14189a5c0` | `PAGE_K` (PASSIVE) |
| `+0x388` | 113 | `DxgkDdiDestroyHwQueue` | `0x1419991e0` | `0x14189ab60` | `PAGE_K` (PASSIVE) |
| `+0x390` | 114 | `DxgkDdiSubmitCommandToHwQueue` | `0x140e75da0` | `0x140e09d00` | `_KTEXT` (DISPATCH) |
| `+0x430` | 134 | `DxgkDdiSignalMonitoredFence` | `0x140e75d80` | `0x140e09430` | `_KTEXT` (DISPATCH) |

---

## 2. `DxgkDdiStartDevice` & `DXGKRNL_INTERFACE` Contract (`[A]`)

Verified from `0x14198a420` -> `0x1418b0910` -> `0x1418c1820`:
- `DxgkDdiStartDevice(rcx = MiniportDeviceContext, rdx = PDXGK_START_INFO, r8 = PDXGKRNL_INTERFACE, r9 = PULONG NumberOfVideoPresentSources, [rsp+0x28] = PULONG NumberOfChildren)`.
- Standard x64 `DXGKRNL_INTERFACE` (`dispmprt.h`) offsets used by `dxgkrnl.sys`:
  - `+0x00`: `Size: u32`, `+0x04`: `Version: u32`, `+0x08`: `DeviceHandle: HANDLE`
  - `+0x18`: `DxgkCbGetDeviceInformation(DeviceHandle, PDXGK_DEVICE_INFO) -> NTSTATUS`
  - `+0x30`: `DxgkCbQueueDpc(DeviceHandle) -> BOOLEAN`
  - `+0x60`: `DxgkCbNotifyInterrupt(DeviceHandle, PDXGKARGCB_NOTIFY_INTERRUPT_DATA)`
  - `+0x68`: `DxgkCbNotifyDpc(DeviceHandle)`
- `DXGK_DEVICE_INFO` (`0x50` bytes):
  - `+0x00`: `MiniportDeviceContext: PVOID`
  - `+0x08`: `PhysicalDeviceObject: PDEVICE_OBJECT`
  - `+0x10`: `DeviceRegistryPath: UNICODE_STRING` (`0x10` B)
  - `+0x20`: `TranslatedResourceList: PCM_RESOURCE_LIST`
  - `+0x28`: `SystemMemorySize: u64`
  - `+0x30`: `HighestPhysicalAddress: u64`

---

## 3. Verified `DXGKARG_SUBMITCOMMANDTOHWQUEUE` (`+0x390`, `0x140e09d00`, `[A]`)

Disassembly at `0x140e09d77..0x140e09dac` confirms `DXGKARG_SUBMITCOMMANDTOHWQUEUE` field offsets:
- `+0x00`: `hHwQueue: HANDLE` (first parameter `rcx` in `DxgkDdiSubmitCommandToHwQueue` is `hHwQueue`, or `rdx` arg carries `DmaBufferVirtualAddress` at `+0x08`, `DmaBufferSize` at `+0x10`, `DmaBufferPrivateData` at `+0x20`).
- `DxgkDdiBuildPagingBuffer` (`0x141887710`) checks `[rdx + 0x128]` (operation-specific handle / `hAllocation`) and dispatches `DXGK_OPERATION_UPDATE_PAGE_TABLE` (`11`), `DXGK_OPERATION_TRANSFER_VIRTUAL` (`13`), and `DXGK_OPERATION_FILL_VIRTUAL` (`14`).
