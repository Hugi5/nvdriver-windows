# REA Cross-Branch Audit: R580 (`582.78` / `582.99`) vs. R620 (`621.14` / `621.47`)

Evidence tag: `[A]` Static PE/disassembly inspection across all four locally extracted NVIDIA Windows reference drivers (`C:\Users\Eric\nvdriver-ref\{582.78,582.99,621.14,621.47}\Display.Driver\{nvlddmkm.sys,nvcuda64.dll}`).

---

## 1. Binary Matrix Summary (`[A]`)

| Driver Package | Track | `nvlddmkm.sys` Size | `nvlddmkm.sys` SHA-256 (prefix) | Entry RVA | `DllCharacteristics` | Kernel Imports (`ntoskrnl` / `HAL` / `NETIO` / `ksecdd`) | `nvcuda64.dll` Size |
|---|---|---:|---|---|---|---|---:|
| **`582.78`** | R580 WDDM (Maxwell–Volta) | `110,691,560` B | `ae93846067fbb173` | `0x6b670e0` | `0x41e0` | `327` / `4` / `4` / `1` | `34,562,280` B |
| **`582.99`** | R580 TCC (Volta/DC) | `110,684,904` B | `0d7d65614d4de27e` | `0x6b650e0` | `0x41e0` | `327` / `4` / `4` / `1` | `34,561,768` B |
| **`621.14`** | R620 TCC (Hopper/Blackwell/Rubin) | `102,238,952` B | `447c10f368d19db5` | `0x61e60e0` | `0x41e0` | `325` / `4` / `4` / `3` | `11,348,712` B |
| **`621.47`** | R620 WDDM (RTX 5090 `GB202`) | `102,285,544` B | `65d6a3f5d8af3955` | `0x61f10d0` | `0x41e0` | `325` / `4` / `4` / `3` | `11,352,808` B |

---

## 2. Shared Invariants Across All 4 Drivers (`[A]`)

Every Windows WDDM kernel/user boundary constant recovered in Waves 1–5 is **byte-identical** between R580 (`582.78` / `582.99`) and R620 (`621.14` / `621.47`):

1. **`DriverEntry` & `DRIVER_INITIALIZATION_DATA`:**
   - In `582.78` (`0x146b660b0`, `0x146b66563..0x146b66589`) and `621.47` (`0x1461f00b0`, `0x1461f055d..0x1461f05a5`):
     - Windows OS floor: Build `>= 0x42ad` (`17069`, Windows 10 RS4+).
     - Exact struct size: **`0x608` (1,544) bytes**.
     - Version field: **`0x11007`** (`DXGKDDI_INTERFACE_VERSION_WDDM3_3`), with `0x10004` (WDDM 3.2) in the `displib!DxgkInitialize` whitelist.
   - `displib!DxgkInitialize` internal IOCTLs: **`0x00230047`** (`V2`) and **`0x0023003F`** (`V1` fallback) present in all four binaries.
   - `dxgkrnl.sys` is **never** statically imported in any of the four binaries.
2. **`NvlEscapeHeader` & `\\.\NvAdminDevice`:**
   - All four `nvcuda64.dll` binaries open `\\.\NvAdminDevice` and issue `DeviceIoControl(0x08DE0008)` with the 48-byte `NvlEscapeHeader` (`"NVDA"`, `0x00010002`, size, `"NV**"`).
   - Core RM escape opcodes (`0x05000024` `RM_CONTROL`, `0x0500002a` `RM_ALLOC_INLINE`, `0x0500002b` `RM_CONTROL_INLINE`, etc.) are present in all four `nvcuda64.dll` builds.
3. **`MajorFunction` Hook-and-Chain:**
   - Verified at `582.78` `0x146b665bd` (`lea rdi, [rsi + 0x70]`) matching `621.47` `0x1461f05bd`: identical `DRIVER_OBJECT+0x70` `MajorFunction[28]` hook-and-chain pattern.

---

## 3. Branch Differences Between R580 (`582.xx`) and R620 (`621.xx`) (`[A]`)

| Area | R580 (`582.78` / `582.99`) | R620 (`621.14` / `621.47`) | Driver Design Impact in `nvdriver-windows` |
|---|---|---|---|
| **Pre-GSP Silicon Support** | Includes full Maxwell / Pascal / Volta Pre-GSP RM (`110.7` MiB `nvlddmkm.sys`, `34.5` MiB `nvcuda64.dll` with embedded legacy PTX/SASS JIT). | Drops Maxwell–Volta Pre-GSP (`102.2` MiB `nvlddmkm.sys`, `11.3` MiB `nvcuda64.dll`). | `nvdriver-windows` keeps **one unified pure-Rust core** supporting both Pre-GSP (Maxwell–Volta) and GSP-RM (Turing–Rubin) with zero branch cutoffs. |
| **GSP-RM Wire Framing** | Legacy `0x30`-byte XOR-checksum `GSP_MSG_QUEUE_ELEMENT` (`gsp_rpc::GspAbiVersion::R580`). | MCTP + NVDM (`0x25` RM RPC / `0x26` GMCAPI) framing (`gsp_rpc::GspAbiVersion::R620`, `.fwversion = "620.85.01"`). | `nv-win-core` supports both `R580` and `R620` framing cleanly via `GspAbiVersion`. |
| **`KMTQAITYPE_UMDRIVERPRIVATE` (`Type = 0`) Sizes** | `nvcuda64.dll` sends compact **`0x24a`** (586 B, `0x18020bfe0`) and extended **`0xC115`** (`49,429` B); `nvlddmkm.sys` already accepts `0xCDF8`. | `nvcuda64.dll` sends compact **`0x24a`** and full **`0xCDF8`** (`52,728` B, `0x180494d81`). | `fill_umdriver_private` should validate header signature + `>= 0x24a` and populate GPU IDs cleanly for both R580 and R620 UMD buffer sizes. |
| **`ksecdd.sys` Crypto Imports** | `1` import (`BCryptGenRandom`). | `3` imports (`BCryptOpenAlgorithmProvider`, `BCryptGenRandom`, `BCryptCloseAlgorithmProvider`) for R620 Confidential Computing / GSP crypto. | Pure-Rust `nvdriver_wddm.sys` keeps minimal `ntoskrnl.exe`-only imports for bring-up. |
