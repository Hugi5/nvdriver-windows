# Closed Driver Analysis Brief — NVIDIA R580 Windows (`582.78` / `582.99`)

## Purpose

R580 is the last NVIDIA Windows driver branch covering pre-Turing GPUs (**Maxwell**, **Pascal**, **Volta / Tesla V100**) alongside Turing–Blackwell. These reference packages mirror `nvdriver`'s `580.178.04` Linux baseline for cross-branch comparison.

## Reference Artifacts (Stored Outside Git)

- **`582.78` GeForce Legacy Security Update (R580 WDDM):**
  - `nvlddmkm.sys`: `110,691,560` bytes
  - `nvcuda64.dll`: `34,562,280` bytes
  - `nvml.dll`: `3,311,336` bytes
  - `gsp_ga10x.bin`: `75,024,368` bytes, `gsp_tu10x.bin`: `30,479,448` bytes
- **`582.99` Data Center / Tesla (R580 TCC + WDDM):**
  - `nvlddmkm.sys`: `110,684,904` bytes
  - `nvcuda64.dll`: `34,561,768` bytes
  - `nvml.dll`: `3,313,896` bytes
  - `gsp_ga10x.bin`: `74,995,696` bytes, `gsp_tu10x.bin`: `30,499,928` bytes

## Notable R580 vs. R620 Packaging Differences `[A]`

- R620 (`621.47` / `621.14`) reduces `gsp_ga10x.bin` from ~75 MB to ~18.3 MB and `nvcuda64.dll` from ~34.5 MB to ~11.35 MB compared to R580 (`582.78` / `582.99`), reflecting pre-Turing removal and split/compressed R620 packaging.
- Pre-GSP Maxwell/Pascal/Volta WDDM bring-up will be cross-checked against `582.78` / `582.99` after RTX 5090 (`GB202`, R620) bring-up is complete.
