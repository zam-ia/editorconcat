// SPDX-License-Identifier: AGPL-3.0-or-later

//! Layout for automatically generated subtitles. Whisper currently supplies
//! *segment* timestamps, not reliable word timestamps. Cues inside each
//! segment therefore use approximate, character-weighted timing until a
//! validated word-alignment backend is available.

/// A conservative target for vertical videos. This is *not* a pixel-perfect
/// font metric: the editor must still allow manual line breaks and inspection.
const MAX_CHARS_PER_LINE: usize = 24;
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
pub fn layout_segment(text: &str, start: f64, end: f64, mode: CaptionLayout) -> Vec<TimedCaption> {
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
            if !line.is_empty() && added > MAX_CHARS_PER_LINE {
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
            let cues = layout_segment(phrase, 5.0, 13.0, mode);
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
        );
        let words: Vec<&str> = cues.iter().map(|cue| cue.text.as_str()).collect();
        assert_eq!(words, ["¡Hola,", "familia!", "Estamos", "aquí."]);
        assert_eq!(cues.first().unwrap().start, 0.0);
        assert_eq!(cues.last().unwrap().end, 2.0);
    }

    #[test]
    fn no_invalid_or_empty_cues() {
        assert!(layout_segment(" ", 0.0, 1.0, CaptionLayout::OneLine).is_empty());
        assert!(layout_segment("hola", 1.0, 1.0, CaptionLayout::TwoLines).is_empty());
        assert!(layout_segment("hola", f64::NAN, 2.0, CaptionLayout::WordByWord).is_empty());
    }

    #[test]
    fn short_segments_do_not_generate_zero_length_words() {
        let cues = layout_segment("muy buen día a todos", 0.0, 0.05, CaptionLayout::WordByWord);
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
}
