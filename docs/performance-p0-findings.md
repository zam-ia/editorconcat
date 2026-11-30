# Concat performance P0/P1 — Windows findings

Date: 2026-11-30. Branch: `feature/concat-performance-p0-p1-integration`.
Target: Lenovo V15 G3 IAP, Intel Core i3-1215U, 16 GB RAM, Intel UHD,
Windows 11. This document records measurements, not projected speedups.

## Installed candidate and rollback boundary

- Installed executable: Concat 0.2.8, 143,730,688 bytes.
- SHA-256: `B0ED9BD1068A178E2E5D976BDE1DA4EF9A319593C4E86C3F035E303943755265`.
- The installed executable was not replaced during this investigation.
- Source work is isolated on the branch above. The preceding functional source
  remains at `22318fa18cdc9b59edbbbe6475e330dd0628b847`.
- Settings still have `softwareGpu=false` and proxies enabled. No startup crash
  marker was present after the controlled launch.

## P0 hardware and idle-start measurement

The installed editor was launched to its empty project screen for roughly 25
seconds. `scripts/ci/collect-windows-performance.ps1` sampled the process and
Windows externally; the app was then closed normally. Raw local evidence is in
`artifacts/performance/startup-default-20261130.csv` and is intentionally not
part of the source commit.

| Metric | Observed |
| --- | ---: |
| App samples / total samples | 11 / 15 |
| Peak working set | 429.3 MB |
| Peak private memory | 380.6 MB |
| Peak threads | 25 |
| Minimum free physical RAM | 3,306.6 MB |
| Peak system commit | 15,538.5 MB |
| Main-window round-trip average / maximum | 3.61 / 38 ms |
| Unresponsive samples | 0 |
| Peak GPU 3D / decode / encode | 27% / 4% / 0% |
| Peak shared GPU memory | 1,505.3 MB |
| Peak disk read / write | 61.69 / 2.34 MB/s |
| Peak disk queue | 2 |
| Peak page reads | 6,433/s |

The 2026-11-30 startup log identifies `Intel(R) UHD Graphics`, integrated GPU,
DX12, driver `32.0.101.7088`; it does not identify WARP. The empty launch did
not export, so zero encode utilization is expected. Historical installed logs
from 2026-11-20 and 2026-11-21 explicitly report `h264_qsv`,
`hardware=true`, 1440x2560 at 30 fps. That proves Quick Sync was selected in
those exports, not that the present branch has passed a fresh export.

The SSD is a Micron MTFDKCD256TFK and reports OK. Drive C had approximately
53.3 GiB free of 237.4 GiB. The active power plan was Balanced. This firmware
does not expose `MSAcpi_ThermalZoneTemperature`, so the collector records an
empty temperature field rather than inventing a reading. A vendor sensor or
ETW/HWiNFO capture is still needed for thermal correlation.

## Reproduced pressure condition

An unrestricted parallel `cargo check` previously reduced free physical RAM
to 427.2 MB and was stopped. A second check used one build job and no debug
information. It remained near 3.7–5.0 GB through most dependency work but was
stopped when free RAM reached 977.5 MB, following the handoff's mandatory 1 GB
safety gate. Memory recovered after cancellation. Therefore the full app check
is **not passed** on this branch yet.

This does not prove that Rust compilation and interactive editing share the
same allocation pattern. It does prove that the laptop can enter severe
physical-memory pressure even with one large workload and that concurrency
alone is insufficient protection. The empty editor itself did not freeze.

## P1 protections implemented

- `balanced` caps shared preview workers at two; `ultralite` caps them at one.
- Available physical RAM is sampled every five seconds using the native OS
  API. Hysteresis prevents rapid profile flapping.
- Below 2 GiB (or 12%) available memory, decode-ahead is reduced, cache growth
  is capped, readers idle for three seconds are closed, GPU monitor resources
  are shrunk and freed memory is returned.
- Below 1 GiB (or 6%), queued decode-ahead is cancelled, pinned prefetched
  frames are released, caches are emptied and unused readers are closed.
- User-requested artwork and proxy jobs are not silently dropped because their
  completion callbacks still need to execute.
- The collector now records UI-thread round-trip latency, GPU engine and memory
  counters, disk throughput/queue/latency, page reads and ACPI temperature when
  Windows exposes it.

No UI profile selector or installed candidate is claimed here. The environment
switch remains the reversible entry point until a full app build and smoke test
pass.

## Automated evidence

- `cargo test -p concat-media performance::tests`: 4 passed.
- `cargo test -p concat-media prefetch::tests`: 7 passed after adding explicit
  cancellation coverage.
- `cargo test -p concat-media --lib -- --test-threads=1`: 126 passed, 0 failed,
  1 Android-only test ignored.
- `cargo fmt --check`: clean after formatting the integrated handoff.
- Full `cargo check -p concat`: interrupted at the 1 GB safety gate; not passed.

## Blockers and next measurements

The recent-project entry for G&A still points to
`C:\Users\USER\Videos\G&A VIDEO`, but that directory and its `concat.json` are
no longer present. Other recent project paths are also missing or incomplete.
Consequently no fresh G&A, Full HD, 4K, H.264 or HEVC A/B/A export has been run
from this branch. Restore a backed-up project directory or provide a synthetic
fixture before claiming export speed, quality, sync or stability.

Next acceptance order: complete a low-memory full app check/build; smoke an
uninstalled candidate with isolated settings; capture baseline/balanced/
ultralite project-open and scrub metrics; then run three cooled export trials
per codec/resolution with `ffprobe`, frame count, A/V delta and visual-quality
comparison. Only after that should the installed editor or installer change.
