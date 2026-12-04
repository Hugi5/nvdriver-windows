# Closed Driver Analysis Brief — NVIDIA R620 Windows (`621.47` / `621.14`)

## Reference Artifacts (Stored Outside Git)

- **Primary consumer WDDM target (RTX 5090 `GB202`):**
  - Package: `621.47-desktop-win10-win11-64bit-international-dch-whql.exe`
  - KMD: `nvlddmkm.sys` (`102,285,544` bytes, SHA-256 `65d6a3f5d8af3955a3e7026fe650343c9c3101b94c14224164a9d27af6e03774`)
  - CUDA UMD: `nvcuda64.dll` (`11,352,808` bytes), `nvcuda_loader64.dll` (`4,835,048` bytes)
  - NVML: `nvml.dll` (`3,987,688` bytes)
  - GSP firmware: `gsp_ga10x.bin` (`18,294,936` bytes), `gsp_tu10x.bin` (`16,708,496` bytes)
  - INF: `nv_dispi.inf` (`DriverVer = 11/28/2026, 32.0.16.2147`, `FeatureScore = CF`)
- **R620 Data Center / TCC comparison target:**
  - Package: `621.14-data-center-tesla-desktop-win10-win11-64bit-dch-international.exe`
  - KMD: `nvlddmkm.sys` (`102,238,952` bytes)
  - CUDA UMD: `nvcuda64.dll` (`11,348,712` bytes)
  - GSP firmware: `gsp_ga10x.bin` (`18,262,168` bytes), `gsp_tu10x.bin` (`16,688,016` bytes)

## Priority REA Targets for RTX 5090 Bring-Up

1. `nvlddmkm.sys` `DriverEntry` -> `DxgkInitialize` -> `DRIVER_INITIALIZATION_DATA` callback table and `DXGK_INTERFACE_VERSION`.
2. `nvlddmkm.sys` `DxgkDdiAddDevice` / `DxgkDdiStartDevice` PCIe BAR0/BAR1 mapping, MSI-X setup, and `GB202` (`PMC_BOOT_42` arch `0x1b`) GSP-RM R620 boot sequence (`gsp_ga10x.bin` load via `ZwCreateFile`).
3. `nvcuda64.dll` -> `D3DKMTEscape` / `D3DKMTQueryAdapterInfo` / `D3DKMTCreateAllocation2` / `D3DKMTRender` exact wire structures and RM control dispatch envelope.
4. `nvml.dll` -> `D3DKMTEscape` telemetry queries (`nvidia-smi` parity).
