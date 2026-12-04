# Golden Stock Captures

This directory mirrors `nvdriver/captures/golden/` and will hold canonical baseline transcripts captured from stock NVIDIA Windows drivers (`621.47` on RTX 5090 `PCI\VEN_10DE&DEV_2B85`):

- `d3dkmt-adapter-query-621.47.json` — `D3DKMTQueryAdapterInfo` responses (`UMDRIVERPRIVATE`, segment info, driver caps).
- `d3dkmt-escapes-621.47.tsv` — Canonical `D3DKMTEscape` RM control/alloc/free sequences during CUDA init, memory alloc, kernel launch, and `nvidia-smi`.
- `known-gaps.tsv` — Open parity gaps vs. stock `621.47` (must be driven to 0 per milestone).

No proprietary binaries are stored here.
