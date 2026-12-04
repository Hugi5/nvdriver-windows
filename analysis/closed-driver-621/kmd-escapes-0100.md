# `621.47` KMD (`0x0100_xxxx`) & Common (`0x0200_xxxx`) Escape Catalog

**Reference Binaries (`C:\Users\Eric\nvdriver-ref\621.47\Display.Driver\`):** `nvcuda64.dll`, `nvml.dll`, `nvapi64_impl.dll`, `nvlddmkm.sys`  
**Evidence Tag:** `[A]` Static PE/disassembly scan (`NV**` `0x4E562A2A` escape constructors + `llvm-objdump -d -M intel`).

All escapes share the 48-byte (`0x30`) `NvlEscapeHeader` (`+0x00 = "NVDA"`, `+0x04 = 0x00010002`, `+0x08 = total_size`, `+0x0c = "NV**"`, `+0x10 = escape_id`, `+0x2c = NVL_ESC_STATUS_SUCCESS (1)`).

---

## 1. Verified `nvcuda64.dll` KMD (`0x0100_xxxx`) & Common (`0x0200_xxxx`) Escapes (`[A]`)

| Escape ID | Category | Verified Packet Size | Call-Site VA (`nvcuda64.dll`) | Role / Notes |
|---|---|---|---|---|
| `0x01000001` | KMD | `0xc0` (192 B) | `0x180412634`, `0x180494cdd` | `KMD_ADAPTER_INFO` (adapter/chip ID, GPU count, LUID/BDF) |
| `0x01000077` | KMD | `0x3c` (60 B) | `0x1804c11b3`, `0x1804c129b` | `KMD_GET_REGISTRY_DWORD` / feature toggle query (`+0x30` key, `+0x34` value, `+0x38` status) |
| `0x0100013e` | KMD | `0x34` (52 B) | `0x1804c74bf` | `KMD_QUERY_WDDM_CAPS` (4B caps flags at `+0x30`) |
| `0x01000140` | KMD | `0x36` (54 B) | `0x1804c730b` | `KMD_QUERY_TCC_MODE` (2B/6B mode state at `+0x30`) |
| `0x01000144` | KMD | `0x3c` (60 B) | `0x1803f357e` | `KMD_CUDA_INIT_ADAPTER` (12B handle/status block) |
| `0x01000145` | KMD | `0x38` (56 B) | `0x1803f379b` | `KMD_CUDA_QUERY_GPU_VA_CAPS` (8B VA caps) |
| `0x01000146` | KMD | `0x48` (72 B) | `0x1803f3b57` | `KMD_CUDA_ALLOC_SYNC_OBJ` (24B sync object / fence VA) |
| `0x01000147` | KMD | `0x38` (56 B) | `0x1803f3d9b` | `KMD_CUDA_FREE_SYNC_OBJ` (8B sync handle) |
| `0x01000149` | KMD | `0x38` (56 B) | `0x1803f4063` | `KMD_CUDA_SET_CONTEXT_ATTR` (8B context/attr) |
| `0x0100014a` | KMD | `0xcc8` (3,272 B) | `0x1803f41b7` | `KMD_CUDA_QUERY_ENGINE_CAPS` (variable engine/channel caps blob) |
| `0x0100014d` | KMD | `0x3c` (60 B) | `0x1803f4c8a` | `KMD_CUDA_RESERVE_VA` (12B base/flags) |
| `0x0100014e` | KMD | `0x1308` (4,872 B) | `0x1803f4e7c`, `0x1803f50fb` | `KMD_CUDA_BATCH_MAP_OP` (batch mapping table) |
| `0x01000150` | KMD | `0x34` (52 B) | `0x1803f32f3` | `KMD_CUDA_GET_API_VERSION` (4B API version) |
| `0x01000164` | KMD | `0x404d` (16,461 B) | `0x1803f54d7` | `KMD_CUDA_GET_STATIC_TOPOLOGY` (SM/TPC/L2/FB topology blob) |
| `0x01000165` | KMD | `0x44` (68 B) | `0x1804c1ef3` | `KMD_CUDA_REGISTER_RESOURCE` (20B handle/VA/flags) |
| `0x01000166` | KMD | `0x44` (68 B) | `0x1804c2039`, `0x1804c7089` | `KMD_CUDA_UNREGISTER_RESOURCE` (20B handle/flags) |
| `0x0100016b` | KMD | `0x38` (56 B) | `0x1804c1b2f`, `0x1804c6d35` | `KMD_CUDA_GET_P2P_CAPS` (8B P2P token/caps — unlocked in `nvdriver-windows`) |
| `0x0100016c` | KMD | `0x38` (56 B) | `0x1804c18af`, `0x1804c6c15` | `KMD_CUDA_ACQUIRE_CONTEXT` (8B ctx handle/flags) |
| `0x0100016d` | KMD | `0x38` (56 B) | `0x1804c19ef`, `0x1804c6e55` | `KMD_CUDA_RELEASE_CONTEXT` (8B ctx handle/flags) |
| `0x0200001e` | Common | `>= 0x38` | `nvcuda64.dll` | `COMMON_QUERY_EVENT_STATE` |
| `0x02000026` | Common | `0xdc` (220 B) | `0x1804c6505` | `COMMON_GET_PROCESS_ADAPTER_INFO` (172B process/adapter identity block) |

---

## 2. Verified `nvml.dll` KMD Escapes (`[A]`)

| Escape ID | Category | Verified Packet Size | Call-Site VA (`nvml.dll`) | Role / Notes |
|---|---|---|---|---|
| `0x01000001` | KMD | `0xc0` (192 B) | `nvml.dll` | `KMD_ADAPTER_INFO` |
| `0x01000012` | KMD | `0x54` (84 B) | `0x18016939a` | `KMD_GET_DRIVER_VERSION` (`+0x30`: major/minor/branch/build, shared with `nvapi64_impl.dll` `0x18002c8bf`) |
| `0x01000176` | KMD | `0x36` (54 B) | `0x18016d046` | `KMD_NVML_QUERY_POWER_STATE` (D0–D3 / RTD3 state) |
| `0x01000177` | KMD | `0x78` (120 B) | `0x18016ce0e` | `KMD_NVML_GET_TELEMETRY_SNAPSHOT` (temp/power/fan/clocks/PCIe) |
| `0x0100017b` | KMD | `0x50` (80 B) | `0x18016cf56` | `KMD_NVML_GET_UTILIZATION` (GPU/mem/encoder/decoder util) |

---

## 3. Verified `nvapi64_impl.dll` Core KMD Escapes (`[A]`)

Selected verified fixed-size escapes in `nvapi64_impl.dll` (49 total KMD opcodes observed):
- `0x01000001` (`0xc0` B @ `0x18004b47c`): `KMD_ADAPTER_INFO`
- `0x0100000d` (`0xfc0` B @ `0x18002d078`): `KMD_DISPLAY_CONFIG_GET`
- `0x01000012` (`0x54` B @ `0x18002c8bf`): `KMD_GET_DRIVER_VERSION`
- `0x0100001b` (`0x608` B @ `0x18002e34c`): `KMD_GET_GPU_BRAND_CAPS`
- `0x0100002f` (`0xd0` B @ `0x18002f922`): `KMD_GET_PCI_TOPOLOGY`
- `0x0100003e` (`0x130` B @ `0x1800303d8`): `KMD_GET_THERMAL_INFO`
- `0x0100003f` (`0xf0` B @ `0x1800355b8`): `KMD_GET_COOLER_INFO`
- `0x01000046` (`0x3c` B @ `0x180041c50`): `KMD_QUERY_FEATURE_MASK`
- `0x01000080` (`0x34` B @ `0x180041e98`): `KMD_QUERY_REBAR_STATE`
- `0x01000083` (`0x120` B @ `0x18039cd00`): `KMD_QUERY_PERF_STATS`
- `0x01000103` (`0x170` B @ `0x180030c00`): `KMD_QUERY_DISPLAY_TIMING`
- `0x0100010e` (`0x34` B @ `0x18004c217`): `KMD_QUERY_NVENC_CAPS`
