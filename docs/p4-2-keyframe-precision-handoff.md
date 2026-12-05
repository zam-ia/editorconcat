# P4.2 — Keyframe precision audit and Codex handoff

## Why this branch exists

A real user reports that, after adding a scale/zoom keyframe and stepping a few frames forward, Concat cannot add a second independent keyframe. The existing document model had a shared `KEY_EPSILON = 0.002`, measured as **a fraction of the whole clip duration**, not in frames. On a 60-second clip this equates to 120 ms (3.6 frames at 30 fps). A key requested near another could therefore be interpreted as the existing key by `Clip::key_at`, `AppliedFilter::key_at`, `toggle_key`, `toggle_adjust_key` and the keyframe controls.

## Implemented in this branch

- Reduced the shared normalized key identity tolerance from `0.002` to `0.000_001` in `src/crates/concat-project/src/model.rs`.
- Regression test: three consecutive 30-fps frame positions on a 60-second clip store independent scale keys, can be evaluated, and deleting the middle key preserves both neighbours.
- Regression test: adjacent frame positions on a 90-second adjustment layer retain independent effect parameter keys.

This is a **targeted source patch**, not yet a verified Windows fix. Neither full Cargo tests nor a GUI run/installation has been executed in this GitHub-only workflow. Codex must build, run, and verify on the local laptop before installation.

## Further investigation: keyframes

1. Reproduce the problem in a GUI timeline: select exactly one clip, add Scale key at 00:10:00, step 1–3 frames, add key, change Scale, and inspect both diamonds. Repeat for OffsetX, OffsetY, Rotation, Opacity, crop/mask and Adjust parameters. Repeat in 30, 60 and 120 s clips and for 24/25/30/60 fps. Repeat with a compound clip open, and after trim/split/speed changes.
2. Inspect `Studio::key_point`: it disables keyframe buttons when the playhead is outside the selected clip, and `Keyframes.available` also depends on sole selection. This may be a second reason the control appears disabled. Provide clear, non-intrusive UI feedback instead of silently refusing. Confirm boundary handling at a clip's first and final displayable frames, including `f32` seek rounding.
3. Review `Keyframes.toggle` and `Keyframes.toggle-param`: the same diamond adds or removes a key depending on whether one exists under the playhead. Distinguish the visual states; consider a dedicated 'Add key at playhead' action that never deletes an existing key and an explicit Remove action. Do not alter historical shortcuts unexpectedly.
4. Reconcile the meaning of `KEY_EPSILON` for serialization, trim/split remapping and key navigation. A single constant used for both *identity* and *time-window* operations is risky. Consider narrowly scoped comparisons based on canonical output-frame indices, with a separate small floating-point tolerance and project FPS, preserving old saved project data.
5. Ensure `Clip::write_at` and inspector gestures add a new key after animation is active rather than replacing the previous one; ensure an unapplied inspector commit is flushed correctly before moving the playhead. Confirm UI preview/export parity.
6. Verify independent keys of different properties at the same instant, selection changes, multi-title styling, effects and undo/redo. No accidental keyframes should be added to other clips.

## Other P4.1 fixes Codex is already implementing — do not duplicate blindly

- Timeline: vertical clip movement should keep its timestamp; safe swap / explicit ripple / new overlay tracks, with the drag preview matching commit.
- Per-title animation isolation: effects and keyframes scoped to the title, not a global adjustment layer.
- Eyedropper: sample the rendered viewer pixel, correct pixel coordinates and color space, cancel with Escape.
- Audio channel routing: original, left→dual mono, right→dual mono, swap L/R, controlled mono downmix, parity between preview and export.

## Production acceptance gate

- Run `cargo test -p concat-project` and the appropriate existing editor, render and export regression suites. Run `cargo check -p concat` and actual Windows GUI tests.
- Demonstrate adding 3–5 frame-adjacent keyframes to Scale while manipulating a clip, re-open project and check interpolation/curve view, undo/redo and visual export.
- Preserve existing titles/animation presets, color, compounding, audio, memory management and safe Quick Sync fallback.
- Do not build multiple heavy Rust profiles concurrently on the 16 GiB laptop; prevent RAM exhaustion. Do not rerun the previously problematic LLVM installer.
- Before replacing `C:\Users\USER\AppData\Local\Programs\Concat-Ligero\concat.exe`, verify code provenance, build an independent candidate, run smoke tests, save hash and backup, then install and validate. Roll back automatically on a failed acceptance check.
- Important: active P4.1 work may have advanced since this branch's base commit. Cherry-pick or rebase this small change and tests into its validated branch rather than overwriting independent work; check code conflicts and rerun all tests.

## Merge / branches hygiene

Do not merge into main until integrated P4.1+P4.2 has completed tests, Windows smoke, export, and user workflow checks. If approved by the repo's maintainers, merge through an ordinary reviewable PR after resolving main's older state and security advisories. Do not delete older or unmerged branches merely to reduce their count: list each branch, verify unique commits/PRs and backups, and remove only branches proven merged or superseded and explicitly approved for deletion.
