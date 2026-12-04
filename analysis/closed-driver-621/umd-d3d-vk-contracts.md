# Direct3D 11/12, Vulkan/OpenGL & NVENC/NVDEC UMD-to-KMD Contracts (`621.47` vs `582.78`)

**Reference Binaries (`C:\Users\Eric\nvdriver-ref\621.47\Display.Driver\`):** `nvwgf2umx.dll` (D3D11/12), `nvoglv64.dll` (Vulkan/OpenGL), `nvd3dumx.dll` (D3D9), `nvcuda64.dll` (CUDA), `nvencodeapi64.dll` (NVENC), `nvcuvid64.dll` (NVDEC), `nvlddmkm.sys` (KMD).  
**Evidence Tag:** `[A]` Static binary & disassembly verification (`0x4E564441` `"NVDA"`, `0x4E562A2A` `"NV**"`, `0xCDF8`/`0xC115` `UMDRIVERPRIVATE`, `DxgkDdiQueryAdapterInfo` `0x14195f100..0x14195f900`).

---

## 1. Shared Dual-Branch `KMTQAITYPE_UMDRIVERPRIVATE` (`Type = 0`) Contract (`[A]`)

All four primary user-mode stacks query `DxgkDdiQueryAdapterInfo(Type = 0)` using the identical `"NVDA"`/`"NV**"` envelope:
- `nvwgf2umx.dll` (D3D11/12): **6** verified `NVDA`/`NV**` + `0xCDF8` builders (`0x528def`, `0x528e28`, `0xa370cd`, ...)
- `nvoglv64.dll` (Vulkan/OpenGL): **12** verified `NVDA`/`NV**` + `0xCDF8` builders (`0xa655a6`, `0xa655cc`, `0xa65e66`, ...)
- `nvd3dumx.dll` (D3D9): **6** verified `NVDA`/`NV**` + `0xCDF8` builders (`0x1bce31`, `0x1bcea5`, `0x1bcebe`, ...)
- `nvcuda64.dll` (CUDA): **3** verified `NVDA`/`NV**` + `0xCDF8` builders (`0x494182`, `0x4941af`, `0x4941d7`)

Dual-branch buffer sizes supported simultaneously by `nvdriver_wddm.sys`:
- **R620 (`621.47` / `621.14`):** `0xCDF8` bytes (52,728 B), version `0x00010004` (`1.4`)
- **R580 (`582.78` / `582.99`):** `0xC115` bytes (49,429 B), version `0x00010004` (`1.4`)
- **Compact probe:** `0x040D` bytes (1,037 B)

Key verified fields:
- `+0x0000`: `NVL_ESC_SIGNATURE` (`0x4E564441`, `"NVDA"`)
- `+0x0004`: `UMDRIVERPRIVATE_VERSION_1_4` (`0x00010004`)
- `+0x0008`: buffer size (`0xCDF8` or `0xC115` or `0x040D`)
- `+0x000c`: `NVL_ESC_CLIENT_SIGNATURE` (`0x4E562A2A`, `"NV**"`)
- `+0x001c`: `adapter_id / chip_id` (`0x1b2` for `GB202`, `0x140` for `GV100`)
- `+0x3df8`: `gpu_count` (`1`) — present in both R580 (`0xC115`) and R620 (`0xCDF8`)
- `+0x3e04`: `gpu_ids[0]` (`0x0100`) — present in both R580 (`0xC115`) and R620 (`0xCDF8`)

---

## 2. Extended `DxgkDdiQueryAdapterInfo` Types Supported (`[A]`)

| `DXGK_QUERYADAPTERINFOTYPE` | Value | Purpose |
|---|---|---|
| `UMDRIVERPRIVATE` | `0` | Dual-branch `0xCDF8` (R620) / `0xC115` (R580) / `0x040D` UMD private info |
| `DRIVERCAPS` | `1` | 64-bit DMA ceiling + `VirtualAddressingSupported \| GpuMmuSupported` (`+0x44` bits 10..11) |
| `QUERYSEGMENT2` / `3` / `4` | `4`, `5`, `24` | Aperture segment 1 + Local VRAM segment 2 (with full ReBAR aperture) |
| `GPUMMUCAPS` | `13` | GMMU V1/V2/V3 `VirtualAddressBitCount` (`40`/`49`/`57`), `PageTableLevelCount` (`2`/`4`/`5`) |
| `PAGETABLELEVELDESC` | `14` | 4 KiB / 64 KiB / 2 MiB / 512 MiB page-table level descriptors |
| `PHYSICALADAPTERCAPS` | `15` | Node count (3D, Compute, Copy, Video Encode, Video Decode), paging node |
| `DRIVERCAPS_EXT` | `25` | WDDM 2.4+ hardware scheduling / monitored fence / virtual addressing flags |
| `WDDM_2_7_CAPS` / `3_0` / `3_2` | `26`, `27`, `34` | Hardware-accelerated GPU scheduling, WSL/CUDA paravirt, Work Graphs / Mesh Shaders |
| `DDI_VERSION` | `29` | Negotiated `0x3300` (WDDM 3.3, verified `nvlddmkm.sys` `0x14195f175`) |
| `NODEMETADATA` | `46` | Engine type (`3D`, `Compute`, `Copy`, `VideoEncode`, `VideoDecode`) + friendly name |

---

## 3. Verified D3D / Present DDI Slots in `621.47` `nvlddmkm.sys` (`[A]`)

From our alphabetical `PAGE_K` dump (`0x1461f2e10` / `0x1461f3f70`):
- `+0x1a8` (slot 53): `DxgkDdiRender` (`0x141893500`, `PAGE_K`)
- `+0x1b0` (slot 54): `DxgkDdiPresent` (`0x141890530`, `PAGE_K`)
- `+0x3a0` (slot 116): `DxgkDdiPresentToHwQueue` (`0x14189b440`, `PAGE_K`)
