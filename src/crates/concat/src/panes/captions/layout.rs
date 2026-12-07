// SPDX-License-Identifier: AGPL-3.0-or-later

//! Layout for automatically generated subtitles. Whisper currently supplies
//! *segment* timestamps, not reliable word timestamps. Cues inside each
//! segment therefore use approximate, character-weighted timing until a
//! validated word-alignment backend is available.

/// Fallback line length when no frame-specific estimate is available.
const DEFAULT_CHARS_PER_LINE: usize = 24;
/// A draft word cue shorter than this is not useful to read or drag on the
/// timeline. This is deliberately conservative rather than pretending the
/// segment-only Whisper result contains exact word boundaries.
const MIN_WORD_SECONDS: f64 = 0.12;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CaptionLayout {
    OneLine,
    #[default]
    TwoLines,
    ThreeLines,
    /// Every word is a separate, approximately timed subtitle clip.
    WordByWord,
}

impl CaptionLayout {
    pub fn from_index(index: usize) -> Self {
        match index {
            0 => Self::OneLine,
            2 => Self::ThreeLines,
            3 => Self::WordByWord,
            _ => Self::TwoLines,
        }
    }

    fn max_lines(self) -> usize {
        match self {
            Self::OneLine | Self::WordByWord => 1,
            Self::TwoLines => 2,
            Self::ThreeLines => 3,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TimedCaption {
    pub start: f64,
    pub end: f64,
    pub text: String,
}

/// Split a single Whisper segment into cues, respecting the requested maximum
/// number of explicit lines. Keeping each segment's original start/end avoids
/// cross-segment drift. The timing within a segment remains approximate.
pub fn layout_segment(
    text: &str,
    start: f64,
    end: f64,
    mode: CaptionLayout,
    max_chars_per_line: usize,
) -> Vec<TimedCaption> {
    if !start.is_finite() || !end.is_finite() || end <= start {
        return Vec::new();
    }
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.is_empty() {
        return Vec::new();
    }

    let mut chunks: Vec<String> = Vec::new();
    if mode == CaptionLayout::WordByWord {
        chunks.extend(words.iter().map(|word| (*word).to_owned()));
        // Extremely short segments cannot support arbitrarily many readable
        // cues. Combine the tail rather than create flickering, overlapping
        // or zero-time clips.
        let capacity = ((end - start) / MIN_WORD_SECONDS).floor().max(1.0) as usize;
        while chunks.len() > capacity {
            let last = chunks.pop().expect("len > capacity");
            if let Some(previous) = chunks.last_mut() {
                previous.push(' ');
                previous.push_str(&last);
            } else {
                chunks.push(last);
                break;
            }
        }
    } else {
        let mut lines = Vec::<String>::new();
        let mut line = String::new();
        for word in words {
            let added = if line.is_empty() {
                word.chars().count()
            } else {
                line.chars().count() + 1 + word.chars().count()
            };
            if !line.is_empty() && added > max_chars_per_line.max(1) {
                lines.push(std::mem::take(&mut line));
                if lines.len() == mode.max_lines() {
                    chunks.push(lines.join("\n"));
                    lines.clear();
                }
            }
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
        if !line.is_empty() {
            lines.push(line);
        }
        if !lines.is_empty() {
            chunks.push(lines.join("\n"));
        }
    }

    if chunks.is_empty() {
        return Vec::new();
    }
    let weights: Vec<usize> = chunks
        .iter()
        .map(|part| part.chars().filter(|c| !c.is_whitespace()).count().max(1))
        .collect();
    let total: usize = weights.iter().sum();
    let span = end - start;
    let word_floor = if mode == CaptionLayout::WordByWord && chunks.len() > 1 {
        MIN_WORD_SECONDS
    } else {
        0.0
    };
    let weighted_span = (span - word_floor * chunks.len() as f64).max(0.0);
    let mut elapsed = 0usize;
    let len = chunks.len();
    chunks
        .into_iter()
        .enumerate()
        .map(|(index, text)| {
            let first =
                start + word_floor * index as f64 + weighted_span * elapsed as f64 / total as f64;
            elapsed += weights[index];
            let last = if index + 1 == len {
                end
            } else {
                start
                    + word_floor * (index + 1) as f64
                    + weighted_span * elapsed as f64 / total as f64
            };
            TimedCaption {
                start: first,
                end: last,
                text,
            }
        })
        .collect()
}

/// A conservative character budget for the actual frame and caption size.
///
/// Text size is stored as a fraction of frame *height*, so the same 5% style
/// is much wider relative to the canvas on a 9:16 project than on 16:9. The
/// old fixed 24-character budget therefore produced two explicit lines that
/// the renderer wrapped into three on vertical video. This estimate reserves
/// 18% horizontal safe area and assumes a deliberately wide average glyph;
/// it favours one extra cue over violating the selected maximum line count.
pub fn chars_per_line(frame_width: u32, frame_height: u32, font_size: f64) -> usize {
    if frame_width == 0 || frame_height == 0 || !font_size.is_finite() || font_size <= 0.0 {
        return DEFAULT_CHARS_PER_LINE;
    }
    const USABLE_WIDTH: f64 = 0.82;
    const WIDE_GLYPH_EM: f64 = 0.62;
    let aspect_height_over_width = f64::from(frame_height) / f64::from(frame_width);
    (USABLE_WIDTH / (font_size * aspect_height_over_width * WIDE_GLYPH_EM))
        .floor()
        .clamp(8.0, 42.0) as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_two_and_three_lines_keep_cues_in_range_and_preserve_words() {
        let phrase = "Cuando llegamos a la ceremonia vimos a todos nuestros familiares celebrando juntos un día muy especial para nosotros.";
        for (mode, max_lines) in [
            (CaptionLayout::OneLine, 1),
            (CaptionLayout::TwoLines, 2),
            (CaptionLayout::ThreeLines, 3),
        ] {
            let cues = layout_segment(phrase, 5.0, 13.0, mode, DEFAULT_CHARS_PER_LINE);
            assert!(!cues.is_empty());
            assert_eq!(cues.first().unwrap().start, 5.0);
            assert_eq!(cues.last().unwrap().end, 13.0);
            let reconstructed = cues
                .iter()
                .flat_map(|cue| cue.text.split_whitespace())
                .collect::<Vec<_>>()
                .join(" ");
            assert_eq!(reconstructed, phrase);
            for cue in &cues {
                assert!(cue.start < cue.end);
                assert!(cue.text.lines().count() <= max_lines);
            }
            for pair in cues.windows(2) {
                assert!((pair[0].end - pair[1].start).abs() < 1e-10);
            }
        }
    }

    #[test]
    fn approximate_word_mode_keeps_punctuation_and_order() {
        let cues = layout_segment(
            "¡Hola, familia! Estamos aquí.",
            0.0,
            2.0,
            CaptionLayout::WordByWord,
            DEFAULT_CHARS_PER_LINE,
        );
        let words: Vec<&str> = cues.iter().map(|cue| cue.text.as_str()).collect();
        assert_eq!(words, ["¡Hola,", "familia!", "Estamos", "aquí."]);
        assert_eq!(cues.first().unwrap().start, 0.0);
        assert_eq!(cues.last().unwrap().end, 2.0);
    }

    #[test]
    fn no_invalid_or_empty_cues() {
        assert!(layout_segment(" ", 0.0, 1.0, CaptionLayout::OneLine, 24).is_empty());
        assert!(layout_segment("hola", 1.0, 1.0, CaptionLayout::TwoLines, 24).is_empty());
        assert!(layout_segment("hola", f64::NAN, 2.0, CaptionLayout::WordByWord, 24).is_empty());
    }

    #[test]
    fn short_segments_do_not_generate_zero_length_words() {
        let cues = layout_segment(
            "muy buen día a todos",
            0.0,
            0.05,
            CaptionLayout::WordByWord,
            DEFAULT_CHARS_PER_LINE,
        );
        assert!(cues.iter().all(|cue| cue.end > cue.start));
        assert!(cues.len() <= 3);
    }

    #[test]
    fn word_cues_keep_a_minimum_readable_duration_when_the_segment_allows_it() {
        let cues = layout_segment(
            "sí quiero para siempre",
            3.0,
            4.2,
            CaptionLayout::WordByWord,
            DEFAULT_CHARS_PER_LINE,
        );
        assert_eq!(cues.len(), 4);
        assert!(
            cues.iter()
                .all(|cue| cue.end - cue.start >= MIN_WORD_SECONDS - 1e-10)
        );
        assert_eq!(cues.first().unwrap().start, 3.0);
        assert_eq!(cues.last().unwrap().end, 4.2);
    }

    #[test]
    fn two_lines_is_the_stable_default_layout() {
        assert_eq!(CaptionLayout::default(), CaptionLayout::TwoLines);
        assert_eq!(CaptionLayout::from_index(1), CaptionLayout::TwoLines);
    }

    #[test]
    fn vertical_caption_budget_accounts_for_frame_and_selected_size() {
        assert_eq!(chars_per_line(1080, 1920, 0.05), 14);
        assert_eq!(chars_per_line(1440, 2560, 0.05), 14);
        assert_eq!(chars_per_line(1920, 1080, 0.05), 42);
        assert!(chars_per_line(1080, 1920, 0.065) < chars_per_line(1080, 1920, 0.04));
    }

    #[test]
    fn vertical_two_line_mode_splits_before_the_renderer_can_add_a_third_line() {
        let budget = chars_per_line(1080, 1920, 0.05);
        let cues = layout_segment(
            "proyecto y exportaremos el vídeo.",
            0.0,
            2.0,
            CaptionLayout::TwoLines,
            budget,
        );

        assert_eq!(cues.len(), 2);
        assert!(cues.iter().all(|cue| cue.text.lines().count() <= 2));
        assert!(
            cues.iter()
                .flat_map(|cue| cue.text.lines())
                .all(|line| line.chars().count() <= budget)
        );
        assert_eq!(
            cues.iter()
                .flat_map(|cue| cue.text.split_whitespace())
                .collect::<Vec<_>>()
                .join(" "),
            "proyecto y exportaremos el vídeo."
        );
    }
}
