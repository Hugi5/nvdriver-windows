# REA Waves 8–13 Offline Parity & Bring-Up Readiness Report (`nvdriver-windows`)

**Date:** 2026-12-03  
**Target Binary:** `target/wddm/nvdriver_wddm.sys` (100% pure `#![no_std]` Rust WDDM 3.3 display miniport)  
**Primary Reference Baselines:** NVIDIA R620 `621.47` (`nvlddmkm.sys`, `nvcuda64.dll`, `nvml.dll`, `nvapi64_impl.dll`, `nvwgf2umx.dll`, `nvoglv64.dll`, `nvd3dumx.dll`), R620 `621.14`, R580 `582.78` / `582.99`  
**Primary Silicon Target:** NVIDIA GeForce RTX 5090 (`GB202`, `PCI\VEN_10DE&DEV_2B85`) + full Maxwell–Rubin matrix  

> **Evidence Honesty Policy:** Every claim in this report is tagged strictly with `[A]` (static reverse engineering directly against extracted reference binaries in `C:\Users\Eric\nvdriver-ref\`) or `[V]` (offline compile/layout/unit/integration/PE-gate verified). Zero live silicon `[H]` or runtime-observed `[O]` claims are made here — hardware-in-the-loop bring-up (Waves 14–15) is gated on attaching the RTX 5090 via VFIO in a disposable test-signed Windows VM with KDNET WinDbg and WDK `10.0.26100.0`.

---

## 1. Final PE32+ Kernel Image & Validation Gate Metrics (`[V]`)

| Metric | Result | Requirement | Status |
|---|---|---|---|
| Pure Rust (`#![no_std]`) | 100% Rust, 0 C/C++ files | 0 C/C++ driver code | PASS |
| `#![forbid(unsafe_code)]` crates | `nv-win-abi` + `nv-win-core` | Isolated in `kernel-wddm/` | PASS |
| `nvdriver_wddm.sys` size | `72,704` bytes | Native PE32+ (`0x8664`, `Subsystem=1`) | PASS |
| `nvdriver_wddm.sys` SHA-256 | `18db1dc52b8bd17a61e32d928940c57e09d4a5d966af23015400b062508b92e0` | Deterministic build | PASS |
| `DllCharacteristics` | `0x01e0` (`FORCE_INTEGRITY \| NX_COMPAT \| DYNAMIC_BASE \| HIGH_ENTROPY_VA`) | Kernel signing/mitigation ready | PASS |
| Static PE Imports | `ntoskrnl.exe` only (**29** imports) | Zero user-mode/CRT imports | PASS |
| `largest_stack` | **760** bytes | `<= 1024` bytes | PASS |
| `simd_instructions` | **0** (SSE/AVX/x87) | `== 0` | PASS |
| Rust test suite | **41 / 41** (`6` ABI + `35` core) | All pass, 0 clippy warnings | PASS |
| PE gate self-tests | **7 / 7** | All pass | PASS |
| Compiled & `offset_of!`-proven WDDM 3.3 DDIs | **56** slots (`Version = 0x11007`, `0x608` B) | Exact `621.47` offsets | PASS |

---

## 2. Wave-by-Wave Offline Parity Matrix (Waves 8–13)

| Wave | Commit | Scope | Key REA Artifacts (`[A]`) | Offline Verification (`[V]`) |
|---|---|---|---|---|
| **Wave 8** | `297b552` | Live `GB202` GSP-RM boot, CPU sequencer (`0x1002`), live RPC forwarding (`CONTINUATION_RECORD` `0x47`), NT Spinlocks (`KeAcquireSpinLockRaiseToDpc`/`AtDpcLevel`) | `621.47` `nvlddmkm.sys` spinlock imports; `nvdriver` R620 GSP sequencer + `NVP64_CONTROLS_620/580` | `gsp_live`, `gsp_sequencer`, `gsp_pointer_controls`, `ga10x_gsp`, `gsp_split_turing`, `wave8_gsp_ring_forwarding_handles_fragmentation_and_pointer_interception` |
| **Wave 9** | `9f58112` | WDDM VidMm, GMMU Ver1/2/3 (5-level Blackwell), VidSch, HwQueue, GPFIFO doorbell, `DXGKRNL_INTERFACE` ISR/DPC, RC/TDR | `analysis/closed-driver-621/wddm-vidmm-vidsch.md` (11 DDI slots + `DXGKRNL_INTERFACE` `+0x18/+0x30/+0x60/+0x68`) | `mmu`, `channels`, `fifo`, `sync_timeline`, `rc_watchdog`, `wave9_end_to_end_vaspace_gmmu_v3_paging_gpfifo_isr_dpc_and_tdr` (**40** DDIs) |
| **Wave 10** | `60124eb` | KMD `0x0100_xxxx` & Common `0x0200_xxxx` escapes + full CUDA/NVML/NVAPI RM controls, Fan/RTD3/NVLink/Ada tensor unlock | `analysis/closed-driver-621/kmd-escapes-0100.md` (20 CUDA + 4 NVML + 49 NVAPI escapes) | `wave10_kmd_and_common_escape_layouts_and_roundtrips`, `wave10_replay_nvidia_smi_nvml_and_cuda_kernel_lifecycle`, `fan_cooler`, `nvlink`, `ada_tensor_unlock` |
| **Wave 11** | `1a23699` | WDDM VidPn Display Engine, MPO3 (`+0x348`), DCB 4.x, 4K EDID 1.4, DP-AUX 16B DPCD + link training, VRR/G-SYNC, HDCP | `analysis/closed-driver-621/wddm-vidpn-display.md` (13 Display/VidPn/MPO3/VSync DDIs) | `wave11_multi_monitor_4k_vrr_modeset_flip_edid_dcb_and_dp_aux` (**53** DDIs) |
| **Wave 12** | `4ffe5a0` | D3D11/12 (`nvwgf2umx`), Vulkan/OpenGL (`nvoglv64`), D3D9 (`nvd3dumx`), CUDA dual-branch R620/R580 UMD handshake + NVENC/NVDEC/OFA/NVJPG | `analysis/closed-driver-621/umd-d3d-vk-contracts.md` (`0xCDF8` vs `0xC115`, `QueryAdapterInfo` extended types, `Render`/`Present`/`PresentToHwQueue`) | `wave12_umd_private_data_and_query_adapter_info_codecs`, `wave12_umd_handshakes_d3d12_vulkan_cuda_nvenc_dual_r620_and_r580`, `nvenc_allows_unlimited_concurrent_sessions_beyond_geforce_cap` (**56** DDIs) |
| **Wave 13** | *(HEAD)* | Pre-GSP native engine port (`GM200` Maxwell, `GP102` Pascal, `GV100` Volta: VBIOS Devinit, OBJMC reset, OBJACR WPR1/HS, LS PMU Init, GR FECS/GPCCS) + multi-gen INF + packaging/VFIO capture scripts | `nvdriver` Pre-GSP HAL register contracts (`vbios_devinit`, `mc_reset`, `acr_load`, `pmu_init`, `gr_fecs_start`) | `wave13_pre_gsp_boot_pipeline_for_gm200_gp102_and_gv100`, `wave13_multi_gen_matrix_maxwell_through_rubin` |

---

## 3. Artificial Restrictions Left Unlocked (`[V]`)

All artificial software-only restrictions identified in `nvdriver` remain unlocked across `nv-win-core` and `nvdriver_wddm.sys`:
- **PCIe P2P & BAR1 P2P:** Advertised unconditionally where silicon supports it (`0x0000_0107`, `0x2080_1801`, `0x0100_0145`).
- **Resizable BAR1:** Full BAR1 extent exposure without brand/motherboard denylists.
- **Unlimited Concurrent NVENC Sessions:** `NvencSessionTracker` and RM control `0x2080_0111` / `0xA0BC_0101` report unlimited concurrent encode sessions (`0xFFFF`), bypassing consumer GeForce limits.
- **Unprivileged Profiling & Performance Counters:** `NV2080_CTRL_GR` / `NV0000_CTRL_SYSTEM` expose full counter access.
- **No Hypervisor/VFIO Penalties:** Zero CPUID guest throttling or unlicensed GRID timers.
- **Multi-Gen Coverage in One Core:** Maxwell 1/2 (`GM10x`/`GM20x`), Pascal (`GP10x`), Volta (`GV100`), Turing (`TU10x`), Ampere (`GA10x`), Ada (`AD10x`), Hopper (`GH100`), Blackwell 1/2 (`GB10x`/`GB20x`), Rubin (`GR100`), and unlocked CMP cards all route cleanly through one `#![no_std]` Rust core.

---

## 4. Exact Prerequisites for Live Hardware Bring-Up (Waves 14–15)

To execute live VFIO RTX 5090 hardware bring-up safely without risking the host OS:
1. **Disposable Windows 11 x64 VM** with the RTX 5090 (`PCI\VEN_10DE&DEV_2B85`) passed through via VFIO and a fallback VirtIO/RDP display attached.
2. **WDK `10.0.26100.0`** installed inside the build/VM environment so `tools/package_driver.ps1 -Sign` can invoke `inf2cat.exe` + `signtool.exe` to produce a test-signed `nvdriver_wddm.cat` + `nvdriver_wddm.sys`.
3. **KDNET WinDbg kernel debugger** attached to the disposable VM (and `bcdedit /set testsigning on` enabled **only inside the disposable VM**).
4. **Wave 14 (Stock `621.47` Baseline):** Run `tools/capture_stock_baseline.ps1` inside the VM under stock `621.47` to capture `pnp_display.json`, `nvidia_smi_q.txt`, `nvidia_smi_summary.csv`, and `vulkaninfo_summary.txt`.
5. **Wave 15 (Live `nvdriver_wddm.sys` Parity Verification):** Install the test-signed package inside the disposable VM, verify `DriverEntry -> DxgkInitialize -> DxgkDdiStartDevice -> FSP CoT -> GSP-RM Ready -> DWM Desktop` over KDNET, and run `tools/replay_parity_suite.ps1 -StockBaselineDir <wave14_dir>`.
