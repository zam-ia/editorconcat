# Concat Ligero P4.4 — Windows release acceptance

**Date:** 6 December 2026
**Branch:** `feature/concat-p4-4-windows-release-acceptance`
**Base:** `072d96e5fa66f4c472dd748f60029ca5c8950229`

## Release decision

**REMOTE CANDIDATE PENDING — not installed.** The consolidated source tests
that could run safely pass, but this laptop did not complete either the
monolithic `concat` check or the Windows candidate build while retaining the
required 1 GiB of free physical memory. Windows CI completed the bounded
one-job compile and its general test run, but its isolated export regression
test exposed a stale test setup: it created a visual lane before inserting AAC.
That setup has been corrected to create an audio lane and is awaiting a new CI
candidate run. No new executable exists yet, so Whisper, GUI/SRT and H.264
release acceptance cannot honestly be marked as executed.

The installed executable was not changed.

## Memory diagnosis

The pressure is concentrated in the editor UI crate rather than Cargo
parallelism:

- Cargo used `-j1`; there was only one compiler/build-script job at a time.
- Earlier `cargo check -p concat -j1` runs reached approximately 4.34 GiB of
  `rustc` working set while checking the monolithic generated Slint module and
  were stopped at 0.80 and 0.91 GiB free RAM.
- The P4.4 `quick` build reused the existing target cache and did not run
  `cargo clean`. During `concat` generation, `build-script-build` reached about
  1.14 GiB working set. At the hand-off from Slint generation to the monolithic
  Rust crate, free physical RAM fell from 1.24 GiB to 0.01 GiB and the build was
  interrupted immediately.
- A second run started with 8.45 GiB free. With the configured 256 codegen units,
  `rustc` reached 8.13 GiB working set and 10.47 GiB private memory; the run was
  stopped at 0.93 GiB free.
- One bounded experiment changed only package `concat` to 16 codegen units and
  started with 9.57 GiB free. It delayed the peak but did not bound it: `rustc`
  ultimately reached 8.08 GiB working set / 9.39 GiB private and the run was
  stopped at exactly 1.00 GiB free. The unproven profile change was reverted.
- After explicit user authorization, all 14 Chrome processes were closed and
  free physical memory rose to 10.46 GiB. A third cached `quick` build with the
  original 256 codegen units still grew to 9.45 GiB working set / 11.77 GiB
  private memory and crossed the safety gate at 0.89 GiB free. It was stopped
  immediately. This confirms that closing the browser alone is insufficient.
- The machine had 16 GiB installed and a 29.44 GiB commit limit. Commit space
  was still available; the release gate is physical-memory headroom and severe
  paging risk, not page-file exhaustion.
- Chrome was closed only after the user explicitly allowed it. No other user
  application was terminated.

The expensive stages are therefore (1) Slint code generation/build-script
memory and (2) parsing/type-checking/code-generating the single large `concat`
crate. Dependency compilation remained below the safety threshold.

## Build configuration attempted

```text
cargo build --profile quick -p concat -j1
```

Environment used the existing portable dependencies:

- Rust toolchain `1.93.1-x86_64-pc-windows-msvc`.
- Existing unpacked FFmpeg in `.build-deps/ffmpeg`.
- Existing portable `libclang.dll`; LLVM was not installed or reinstalled.
- Existing ONNX Runtime and Sherpa DLL/lib directories.

`quick` inherits release for engine crates, disables LTO, enables incremental
compilation, uses 16 general codegen units and compiles package `concat` at
opt-level 0 with 256 codegen units. Because it is a separate Cargo profile, it
uses `target/quick`; modified workspace crates still required profile-specific
recompilation. This was not a clean rebuild and valid caches were retained.

The pre-existing `target/quick/concat.exe` is dated 4 December 2026 and has
SHA-256 `244389C9BEC52305D804ABDE133900F077F1699EFE085A07FF33EE3A4C367DFB`.
It predates P4.4 and is **not** a release candidate.

## Automated evidence

| Check | Result | Evidence |
|---|---:|---|
| `concat-project` full suite | PASS | 164 passed, 0 failed, 0 ignored |
| Consecutive-frame keyframes | PASS | two named keyframe precision tests in the 164-test run |
| Exact vertical move/swap/rejection | PASS | three named vertical placement tests |
| Audio L/R routing persistence | PASS | routing undo/redo/round-trip test |
| Audio lanes A2–A6 | PASS | overlapping audio lane test |
| SRT parsing/export round-trip | PASS | complete `srt::tests` group |
| P4.3 pure caption layout | PASS | 6 passed, 0 failed: 1/2/3 lines, Spanish punctuation, approximate word cues, minimum readable duration |
| Full `cargo check -p concat -j1` | NOT COMPLETED | stopped below the 1 GiB gate; it is not approved |
| `quick` Windows candidate | NOT BUILT | stopped at 0.01 GiB free RAM; old executable was not reused |
| Windows CI general suite | PASS | 1036 tests passed with one build job; the long export contract ran separately |
| `every_edit_still_exports` | FIX PENDING CI | failed after 80.84 s because the test created a visual lane for AAC; the test now creates the required audio lane |

The final authorized attempt started with 10.46 GiB free and was stopped at
0.89 GiB free; `rustc` had reached 9.45 GiB working set / 11.77 GiB private.
The branch now prepares the same one-job `quick` build as a non-release Windows
CI artifact so the laptop is not forced below the safety threshold.

The first CI run was blocked before compilation because Microsoft's former
GitHub release URL for ONNX Runtime 1.28.0 returned HTTP 404. The Windows job
now uses the official Microsoft NuGet 1.28.0 package, pinned to SHA-256
`769D1D3EA8AB6CD69F737C9DD4D4462AA4AD0CCFA106EAF506EFC40D7BEAD5DB`;
the package contains the required `win-x64` DLL and import library.
The Windows CI compile/test steps are also restricted to one build job so the
remote evidence follows the same bounded-concurrency requirement as the local
release gate.

The next Windows run reached the isolated export contract after the general
suite passed. It failed at `AddClip { media_id: "m5", track_id: "t17" }` with
`That clip type is not compatible with the destination track.` The P4 timeline
correctly rejects audio on a visual lane; only the older export fixture was
wrong. The fixture now calls `AddTrack { bottom: true }`, preserving explicit
V/A track safety. Locally, the focused A2–A6 test then executed one test and
passed, followed by the complete `concat-project` run: 164 passed, 0 failed.

The cuentagotas tests and text-animation isolation tests live in the monolithic
`concat` test target. They were written and Slint generation accepted the UI in
the earlier check, but the full target did not finish; they are not marked PASS.

## Acceptance not executed

The following require a newly built candidate and therefore remain pending:

- Real Spanish Whisper generation in 1, 2 and 3 line modes and approximate
  word-by-word mode.
- Visual line-count checks at 1080×1920, 1440×2560 and 1920×1080 with several
  fonts and sizes.
- Manual word edit, authored newline, duration edit, save/reopen and GUI
  undo/redo.
- SRT export and re-import through the Windows application.
- H.264 export containing video, audio, titles, effects and captions; resolution,
  FPS, duration, black-frame, audio-sync and Quick Sync/fallback checks.
- Launch and export from the installed version and shortcut verification.

Approximate word mode remains segment-derived and must not be described as exact
word alignment.

## Installation and rollback

Installed path:

```text
C:\Users\USER\AppData\Local\Programs\Concat-Ligero\concat.exe
```

Verified installed SHA-256:

```text
A2D2E066876EAC38C16E994D447C85DE0716F3F489A565971C721CB51324776D
```

Because there is no validated candidate, no additional executable backup was
needed and no file was replaced. Existing backups remain untouched. The current
installed executable is still the rollback version.

## Requirement to resume safely

The measured peak proves that 10.46 GiB free is insufficient. Build on a
Windows machine with 24–32 GiB RAM or use the branch's Windows CI acceptance
artifact. Keep `-j1`, portable dependencies and valid caches. Once a candidate
finishes, run every pending acceptance item above before installation.
