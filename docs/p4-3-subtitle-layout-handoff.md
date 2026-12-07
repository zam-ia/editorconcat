# P4.3 — Flexible subtitles (Codex integration handoff)

## Scope and branch

Feature branch: `feature/concat-p4-3-caption-layout`, stacked on the P4.2 keyframe branch. The branch is **not** `main`, does not alter the user's installed Concat Ligero, and has not been compiled or tested on the user's Windows laptop.

The user needs subtitles for wedding, interview and social-video editing. Existing auto-generated Whisper subtitles can wrap across three lines, while the editor should offer **1, 2 or 3 lines**, or **word-by-word** subtitles. The user also needs to edit manual line breaks and timing afterwards.

## Implemented source changes

- A new, pure Rust segment layout helper in `src/crates/concat/src/panes/captions/layout.rs`, with tests for 1–3 lines, content preservation, Unicode/punctuation, adjacent cue boundaries, short segments and word mode.
- A new layout selector in the Captions dialog: **1 line / 2 lines (default) / 3 lines / Word by word**. The 1–3 line modes create explicit line breaks; when a segment is too long for the selected format, it is split into sequential caption clips rather than producing more lines.
- The selected layout is captured **when transcription starts**, so an asynchronous completion cannot switch modes under the user's feet.
- All resulting captions use existing `AddSubtitleClip` commands in one undoable batch and preserve existing font styling, subtitle identification, SRT export and timeline editing.
- The new UI selection is threaded via `app.slint`, `lib.rs` and `panes/captions.rs`.
- New labels were added to each bundled locale to satisfy the project's locale inventory tests. Spanish and English have localized text; remaining locales currently contain English fallback text and need native translation in a future i18n pass.

## Accuracy and intentional limits

**Word mode timing is approximate.** The current `concat-speech/src/transcribe.rs` returns `Segment { start, end, text }` with time boundaries for a speech segment, not per-word timestamps. Inside each segment, P4.3 allocates time to the words by character count. This is useful as a first draft; it is not a validated forced aligner or word-timing model. The UI explicitly warns the user. Codex should evaluate Whisper token timestamps or a separately validated forced-alignment backend, and add it only after independent synchronization tests.

The 24-character target is conservative for vertical content but *does not guarantee pixel-perfect line counts for every font, font size or aspect ratio*. Codex must compare rendering dimensions and visual wrapping in the real Slint / text renderer, handle extra-long words and CJK appropriately, and create a measured max-text-width strategy for 9:16, 1:1 and 16:9. Do not silently shrink text or change the user's chosen font.

**Typed-script generation** uses its existing line segmentation; the new selector is intentionally shown only for auto-transcription. Codex may extend modes to scripts after testing, preserving authored newline boundaries. **Import SRT** does not reformat authored cues: external subtitle timing and explicit newlines must not be destroyed on import.

The current Text inspector has a multiline editor; after generating subtitles, each clip can be selected to edit words, manual line breaks, timing, size and placement. Add better split/merge controls only if actually needed, with full undo/redo.

## Required acceptance scenarios on Windows

1. Load a Spanish-speaking clip with a downloaded multilingual Whisper model.
2. Generate in **1 line** mode and verify no caption clip has multiple explicit lines. Inspect real pixels for inadvertent wrapping in portrait and landscape.
3. Generate in **2 lines** mode (default), verify no clip has more than two lines; adjust a manual line break.
4. Generate in **3 lines** mode and verify line breaks and actual text height.
5. Generate **word by word**, confirm correct word order, punctuation and estimated timing without gaps or overlaps from the editor's minimum clip duration. Verify a fast speaker and short segments.
6. Verify proper timing after clip trim, non-unity speed, source offsets and project seek; no subtitles may drift across segment boundaries.
7. Edit a generated subtitle's text, split timing, reposition and save/reopen.
8. Export SRT and verify subtitle ordering, punctuation, line breaks and timestamps. Import it back and compare.
9. Undo generation in one action; redo without losing clip IDs or styles; verify subtitle tracks remain explicit and do not replace video titles.
10. Render the same sequence with H.264 Quick Sync and CPU fallback, check caption visibility, size, line count and audio sync. Confirm no project corruption or UI regression.

Do not claim any of those Windows acceptance cases passed until actually executed. Run `cargo test -p concat`, `cargo test -p concat-project`, `cargo check -p concat`, Slint generation and the relevant export suites, using memory-safe compilation on the laptop. Cargo and Rust are not available in the current GitHub-only authoring environment, so P4.3 tests are **written but not executed**.

## Integration with the currently active Codex work

The user already has Codex working on P4.1 (vertical timeline placements, per-title animations, eyedropper, audio channels). P4.2 separately fixes adjacent-frame keyframe identity. First inspect each worktree and remote HEAD. Integrate by **cherry-picking the caption-specific commits/diff** onto the validated P4.1/P4.2 work branch; do not reset or replace Codex's active changes, force-push, or blindly merge the entire feature ancestry. Resolve Slint/Rust conflicts, regenerate build artifacts, rerun tests and run actual Windows GUI acceptance before replacing the installed executable.

Installation directory: `C:\Users\USER\AppData\Local\Programs\Concat-Ligero\concat.exe`. Build candidate separately, back up installed executable and project/prefs, test, then install and verify desktop shortcut and export; rollback on failure.

Do not merge into main or delete historical branches until the integrated candidate is tested, reviewed and the user confirms readiness. Branch cleanup requires verification of unique commits and explicit approval.

## Consolidation update — 5 December 2026

The caption-specific commits were cherry-picked after P4.1 and P4.2 onto
`feature/concat-p4-1-p4-3-consolidation`; no blind merge or ancestry duplicate
was used. The approximate word allocator now reserves a 120 ms readability
floor when the segment permits it and combines the tail of extremely short
segments rather than creating flickering cues.

The pure layout suite was executed locally: **6 passed, 0 failed**. The full
`concat-project` suite was also executed after integration: **164 passed, 0
failed**. Full `concat` checking and Windows GUI/export acceptance remain pending
because the two single-job attempts were stopped when free RAM crossed the
mandatory 1 GiB safety threshold. The installed application was not replaced.
