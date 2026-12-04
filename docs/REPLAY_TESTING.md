# Replay Testing Against Stock NVIDIA Windows Drivers

Planned methodology for capturing canonical user-mode / WDDM / RM transcripts on stock NVIDIA Windows drivers (`nvlddmkm.sys`) and replaying them against `nvdriver_wddm.sys` to catch behavioral divergences early (mirroring the Linux replay workflow in [`nvdriver/nvdriver`](https://github.com/nvdriver/nvdriver/blob/master/docs/REPLAY_TESTING.md)).

> **Status:** Planned for Phase 2+ once the WDDM miniport skeleton and `DxgkDdiEscape` / RM dispatch path are operational.

---

## Planned Three-Layer Replay Architecture

| Layer | Needs GPU / Windows VM | Goal |
|---|---|---|
| **1. Offline table & ABI check** | No | Verify `nvdriver-windows` RM/escape control tables and struct sizes match every control captured from stock Windows userspace (`nvcuda.dll`, `nvml.dll`, D3D/Vulkan ICD). |
| **2. Live VM replay gate** | Yes (VFIO Windows VM with `nvdriver_wddm.sys`) | Replay handle-normalized `DxgkDdiEscape` / RM / compute sequences against `nvdriver_wddm.sys` and fail on status, ordering, or output-digest regressions. |
| **3. Stock re-capture** | Yes (stock `nvlddmkm.sys` inside identical VM) | Refresh local `[O]` stock recordings and normalized golden transcripts when targeting a new Windows or stock driver baseline. |

---

## Evidence Hygiene

- Raw captures (`captures/stock/*.jsonl`, `captures/*.etl`) are classified as observed stock behavior (`[O]`) and are gitignored so machine-specific GPU UUIDs and host identifiers are never committed.
- Normalized, handle-free golden transcripts and control tables will live under `captures/golden/` once Phase 2 bring-up begins.
- Never silently ignore a missing or resized control: track every known gap explicitly so offline tests fail on any new regression or stale entry.
