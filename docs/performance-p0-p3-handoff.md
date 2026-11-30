# Concat performance P0–P3 — candidate handoff

Base: 22318fa18cdc9b59edbbbe6475e330dd0628b847 (P1.4.2). Target: Lenovo V15 G3 IAP, i3-1215U, 16 GB RAM, Intel UHD, Windows 11. User reports system freezes at launch and export. Available RAM in screenshot was 4.73 GB; not an observation during a freeze.

Measured follow-up and the P1 memory-pressure implementation are recorded in
`docs/performance-p0-findings.md`.

## Status and isolation

This is an uncompiled candidate, not a release. Existing behaviour remains default. No Windows install, no cloud provisioning, no client uploads. Compare with the branch Codex is currently working on before cherry-picking. Never overwrite a running branch or force-push. Keep an executable backup. Do not merge until tests and the real Lenovo pass.

## P0 — reproduce and recover

1. Identify installed binary SHA256, version, source revision, driver, SSD free space, power/thermal state. Capture empty startup, opening a small project, opening G&A, and export separately. Run scripts/ci/collect-windows-performance.ps1 in a separate PowerShell window before launch; use distinct CSV files per run. It records RAM, commit, page input, process CPU, threads and UI responsiveness; not GPU, disk latency or temperatures. Add Task Manager GPU engine and disk activity, ETW/WPR if needed; redact paths and client data from logs.
2. Verify logs for actual adapter and compositor (Intel UHD/DX12 versus WARP), decoder and encoder (QSV versus CPU), startup tripwire and softwareGpu. Prior historical P1.4.2 reported 189.884 s QSV vs 252.832 s CPU for 66.263 s G&A; not a fresh baseline. Do not infer the installed version or that the freeze has the same cause.
3. Preserve safe_start recovery; add explicit, reversible retry of hardware with crash count, adapter identity, timestamps and user feedback. Do not blindly delete markers or disable Windows protections. If GPU driver crash, capture error and verify official driver before changes.
4. Measure event-loop heartbeat and duration of launch stages (preferences, project load, GPU device, effects, models, media). Avoid synchronous I/O, blocking GPU waits and thread joins on UI. Validate startup with zero, missing and corrupt media.
5. Abort tests if available RAM drops below 1 GB or machine is unresponsive; do not stress a live client project without a backup.

## P1 — opt-in implementation in this candidate

Set CONCAT_PERFORMANCE=ultralite or balanced before process launch; unset for baseline. Windows PowerShell example (adjust path): `$env:CONCAT_PERFORMANCE="ultralite"; & "$env:LOCALAPPDATA\Programs\Concat-Ligero\concat.exe"`. Close editor then `Remove-Item Env:CONCAT_PERFORMANCE -ErrorAction SilentlyContinue`. Existing, balanced, ultralite policies cap default/sized pools, reader threads, prefetch, preview default, and paced export decoder threads. Lite enables proxy requests for paused reduced-quality preview and proxy eligibility at Full HD. Full preview and final export retain originals. Proxy dimensions unchanged, so cache key format unchanged. No UI toggle yet; configuration read once per process. Limits apply to warm readers and frame cache, not total resident memory or actual global concurrent tasks; measure and enforce separately.

Remaining: implement hard permit budget across decoder lifetimes (avoid deadlock on eviction), memory pressure hysteresis using available physical RAM/commit and GPU budget, lazy scopes/cards/model initialization, responsive cancellation of prefetch, queue prioritization (playback before proxies), codec-based eligibility, persistent UI profile. Consider proxy generation with short GOP and fast hardware after benchmark; preserve HDR and rotation, verify proxy timestamp mapping. Existing monitor tests assume env unset. Add integration cases for both profiles in separate processes. Don't change proxy dimensions without versioning cache keys.

## P2 — export deep optimization

Candidate limits paced decoder threads in opt-in profiles. No speedup claimed; lower concurrency may trade throughput for responsiveness. Benchmark original settings versus profile, with identical output. Export profiler already splits preparation, composition/readback, encode, audio and mux. First measure frame copies and GPU stalls; then prototype bounded double/triple readback buffers with ordering, cancellation, backpressure and device-loss recovery; keep existing CPU fallback. Study direct D3D11/D3D12/FFmpeg interop as separate experimental feature: require compatible adapter, formats, fences, color metadata and fallback. No assumption that zero-copy is available.

Smart Render v1: plan only, default Full Render. Direct stream copy only with single unchanged video, identity transform, no effects/titles/transitions/compositing/speed change, compatible codec/profile/pixel format/timebase/resolution/color, verified keyframe cuts and mux, audio compatibility or separately encoded audio. Validate PTS/DTS, VFR, GOP and duration; on uncertainty use full render. v2 segment-level caching keyed by normalized render graph, source identity, timestamps, effect versions, fonts, color/output and encoder params; atomic publication and cache invalidation. Do not concatenate incompatible bitstreams; verify decoder continuity and A/V drift. Include negative tests (non-keyframe, rotation, HDR, subtitles, overlapping clips, mixed fps, audio offset). Compare with Kdenlive preview render, Shotcut proxies, FFmpeg stream copy and LosslessCut; review licenses first.

## P3 — local-first worker prototype, not deployed

The existing concat-host/examples/export_project.rs is a benchmark, not a production API (fixed H.264 SDR, duration trim, titles passed empty). Do not use it directly for paying clients. Create a headless runner that reconstructs the same ExportRequest as GUI including titles, effects, fonts, assets, color, audio and output settings. Build/test on Linux and Windows against same fixture; check WGPU adapter and encode hardware independently. Prefer local/LAN worker first to avoid fees and uploads. See docs/cloud-render-protocol.md and scripts/cloud/manifest.py.

## Acceptance / sequence

Run cargo fmt --check (format changed code), cargo check -p concat, cargo test -p concat-media performance::tests, cargo test -p concat-media, cargo test -p concat-host, cargo test -p concat-export, relevant GUI tests. Use unset profile for baseline suite. Test profiles in separate subprocesses. Build release with existing packaging SOP, smoke in isolated config, test rollback. Run A/B/A at least three trials per fixture after cooling; record medians and ranges, fps, p95 scrub latency, peak working set/private/commit, CPU/GPU, disk latency, free RAM and export phase times. Keep project, resolution, bitrate, codec, driver, power mode and background workload comparable. Validate via ffprobe, frame count, duration, A/V delta (<1 frame target), color and VMAF against baseline as appropriate; include cancellation and missing media. Aim for zero system hangs, responsive UI and lower peak RAM; performance targets are hypotheses, not pass claims. Keep no quality regressions and no automatic cloud spend as hard gates.

Commit candidate only after review; no installer replacement until local acceptance. P0 and P1 first, then P2 experiments, then P3 LAN and optional cloud.
