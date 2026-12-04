# Parity & Unlocks Tracker (`nvdriver-windows`)

Reference baselines:
- **R620 WDDM:** NVIDIA `621.47 WHQL` (RTX 5090 `GB202` primary test GPU)
- **R620 TCC:** NVIDIA `621.14` (Hopper / Blackwell DC / Rubin)
- **R580 WDDM/TCC:** NVIDIA `582.78` & `582.99` (Maxwell / Pascal / Volta V100)

## Subsystem Parity Matrix

| Subsystem | Status | Evidence | Notes |
|---|---|---|---|
| Repo layout & clean-room policy | **Done** | `[V]` | 1:1 mirror of `nvdriver` layout |
| PE32+ `.sys` build & kernel hygiene gate | **Done** | `[V]` | `tools/validate_all.ps1` + `tools/check_kernel_module.py` |
| `nv-win-abi` wire/WDDM codecs | **Bootstrap** | `[V]` | `Wire` trait, `NvStatus`/`NtStatus`, RM & escape envelopes |
| `nv-win-core` chip identity (`PMC_BOOT_0/42`) | **Bootstrap** | `[V]` | Exact `_nv030823rm` decode aligned with `nvdriver`; RTX 5090 `0x2b85` (`GB202`) |
| `kernel-wddm` `DriverEntry` + `DxgkDdi*` skeleton | **Bootstrap** | `[V]` | Pure `#![no_std]` Rust `.sys`, zero C/C++ |
| `D3DKMTEscape` ↔ `nvcuda64.dll` RM protocol | **Next (REA)** | `[A]` | 25 `D3DKMT*` thunks identified; exact escape envelope REA next |
| `GB202` R620 GSP-RM live boot | **Planned** | — | Port from `nvdriver`'s R620 GSP-RM core |
| CUDA compute parity (`nvcuda64.dll` / PyTorch / `llama.cpp`) | **Planned** | — | Target: 0-diff vs stock `621.47` on RTX 5090 |
| WDDM VidPn Display / DWM composition | **Planned** | — | Phase 3 |
| Direct3D 11/12 & Vulkan gaming | **Planned** | — | Phase 4 |

## Planned Unlocks (Carried Over from `nvdriver`)

- Resizable BAR enabled by default
- Unrestricted PCIe & Dynamic BAR1 P2P (no GeForce/Blackwell brand lockout)
- Unrestricted NVENC concurrent sessions
- Unrestricted hardware telemetry & unprivileged profiling
- Clean multi-generation Maxwell → Rubin support without artificial branch cutoffs
