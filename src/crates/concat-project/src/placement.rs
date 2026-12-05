// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer and Concat contributors

//! Where a clip may go: no clip ever covers another on its lane.
//!
//! Lanes exist so two pieces of media never share a span of one lane. A
//! clip can sit beside another, between two, or anywhere a lane is empty;
//! it never lands on top of one. Every command that places, moves or
//! lengthens a clip asks these, and so does the window's drag, so what the
//! drag shows is what the drop does.

use std::collections::HashSet;

use crate::commands::ClipMove;
use crate::model::Timeline;

/// The exact result of a predominantly vertical drag.
#[derive(Clone, Debug, PartialEq)]
pub enum VerticalMove {
    /// The selected clip changes lane and nothing else moves.
    Move(Vec<ClipMove>),
    /// The selected clip and the one under it exchange lanes.
    Swap(Vec<ClipMove>),
    /// The requested lanes cannot hold the clips at their original times.
    Invalid,
}

impl VerticalMove {
    /// The exact moves the preview and command must apply.
    pub fn moves(self) -> Option<Vec<ClipMove>> {
        match self {
            VerticalMove::Move(moves) | VerticalMove::Swap(moves) => Some(moves),
            VerticalMove::Invalid => None,
        }
    }
}

/// How far two clips may run into each other and still count as touching:
/// float seconds that should meet exactly sometimes miss by a hair.
pub const TOUCH: f64 = 1e-6;

/// Whether `[a_start, a_end)` and `[b_start, b_end)` share more than an edge.
fn covers(a_start: f64, a_end: f64, b_start: f64, b_end: f64) -> bool {
    a_start < b_end - TOUCH && b_start < a_end - TOUCH
}

impl Timeline {
    /// Whether `[start, start + duration)` on `track_id` is clear of every
    /// clip but the ones in `ignore`.
    pub fn is_free(&self, track_id: &str, start: f64, duration: f64, ignore: &[&str]) -> bool {
        let end = start + duration;
        !self.clips.iter().any(|clip| {
            clip.track_id == track_id
                && !ignore.contains(&clip.id.as_str())
                && covers(start, end, clip.start, clip.start + clip.duration)
        })
    }

    /// The start nearest `start` where `duration` fits on `track_id`
    /// without covering anything but `ignore`: `start` itself when it is
    /// clear, otherwise the closest gap before or after, never before zero.
    /// There is always one, after the lane's last clip.
    pub fn nearest_free_start(
        &self,
        track_id: &str,
        start: f64,
        duration: f64,
        ignore: &[&str],
    ) -> f64 {
        let start = start.max(0.0);
        let others = self
            .clips
            .iter()
            .filter(|clip| clip.track_id == track_id && !ignore.contains(&clip.id.as_str()));
        // Every place a gap can begin: the wanted start, the lane's start,
        // just after a clip, or just before one.
        let mut candidates = vec![start, 0.0];
        for clip in others {
            candidates.push(clip.start + clip.duration);
            candidates.push(clip.start - duration);
        }
        candidates
            .into_iter()
            .filter(|&at| at >= 0.0 && self.is_free(track_id, at, duration, ignore))
            .min_by(|a, b| (a - start).abs().total_cmp(&(b - start).abs()))
            .unwrap_or(start)
    }

    /// `moves` exactly as requested when every destination is valid.
    ///
    /// This never searches for a distant gap. A drag preview and the final
    /// command therefore agree: a collision is refused unless the caller
    /// explicitly planned an insertion or swap that includes every displaced
    /// clip. An unknown clip is dropped, and an unknown track leaves its clip
    /// on its current lane.
    pub fn resolve_moves(&self, moves: &[ClipMove]) -> Option<Vec<ClipMove>> {
        let wanted: Vec<(ClipMove, f64)> = moves
            .iter()
            .filter_map(|wanted| {
                let clip = self.clip(&wanted.clip_id)?;
                let track_id = if self.track(&wanted.track_id).is_some() {
                    wanted.track_id.clone()
                } else {
                    clip.track_id.clone()
                };
                Some((
                    ClipMove {
                        clip_id: wanted.clip_id.clone(),
                        start: wanted.start.max(0.0),
                        track_id,
                    },
                    clip.duration,
                ))
            })
            .collect();
        if wanted.is_empty() {
            return Some(Vec::new());
        }
        for (i, (a, a_len)) in wanted.iter().enumerate() {
            for (b, b_len) in &wanted[i + 1..] {
                if a.track_id == b.track_id
                    && covers(a.start, a.start + a_len, b.start, b.start + b_len)
                {
                    return None;
                }
            }
        }

        let moving: HashSet<&str> = wanted.iter().map(|(m, _)| m.clip_id.as_str()).collect();
        let staying: Vec<_> = self
            .clips
            .iter()
            .filter(|clip| !moving.contains(clip.id.as_str()))
            .collect();
        let fits = wanted.iter().all(|(wanted, duration)| {
            !staying.iter().any(|clip| {
                clip.track_id == wanted.track_id
                    && covers(
                        wanted.start,
                        wanted.start + duration,
                        clip.start,
                        clip.start + clip.duration,
                    )
            })
        });
        fits.then(|| wanted.into_iter().map(|(wanted, _)| wanted).collect())
    }

    /// Plans a single vertical move without changing either clip's time.
    /// A clear destination is a move; exactly one compatible obstruction may
    /// exchange lanes with the dragged clip when both resulting lanes remain
    /// collision-free. Every other collision is invalid.
    pub fn resolve_vertical_move(&self, wanted: &ClipMove) -> VerticalMove {
        let Some(moving) = self.clip(&wanted.clip_id) else {
            return VerticalMove::Invalid;
        };
        let Some(target) = self.track(&wanted.track_id) else {
            return VerticalMove::Invalid;
        };
        if !target.accepts(moving.kind) {
            return VerticalMove::Invalid;
        }
        let wanted = ClipMove {
            clip_id: moving.id.clone(),
            start: wanted.start.max(0.0),
            track_id: target.id.clone(),
        };
        let ignore_moving = [moving.id.as_str()];
        if self.is_free(
            &wanted.track_id,
            wanted.start,
            moving.duration,
            &ignore_moving,
        ) {
            return VerticalMove::Move(vec![wanted]);
        }

        let colliding: Vec<_> = self
            .clips
            .iter()
            .filter(|clip| {
                clip.id != moving.id
                    && clip.track_id == wanted.track_id
                    && covers(
                        wanted.start,
                        wanted.start + moving.duration,
                        clip.start,
                        clip.start + clip.duration,
                    )
            })
            .collect();
        let [struck] = colliding.as_slice() else {
            return VerticalMove::Invalid;
        };
        let Some(source) = self.track(&moving.track_id) else {
            return VerticalMove::Invalid;
        };
        if !source.accepts(struck.kind) {
            return VerticalMove::Invalid;
        }
        let ignore_pair = [moving.id.as_str(), struck.id.as_str()];
        if !self.is_free(
            &wanted.track_id,
            wanted.start,
            moving.duration,
            &ignore_pair,
        ) || !self.is_free(
            &moving.track_id,
            struck.start,
            struck.duration,
            &ignore_pair,
        ) {
            return VerticalMove::Invalid;
        }
        VerticalMove::Swap(vec![
            wanted,
            ClipMove {
                clip_id: struck.id.clone(),
                start: struck.start,
                track_id: moving.track_id.clone(),
            },
        ])
    }

    /// A single clip as an insertion rather than a search for an empty gap.
    ///
    /// An ordinary move into clear space is left exactly where it was
    /// dropped. When it covers another clip, the nearer half of that clip
    /// chooses the insertion edge and only the contiguous clips that no
    /// longer fit are pushed ahead. A later real gap therefore absorbs the
    /// ripple instead of moving the rest of the lane. The returned list
    /// contains the dragged clip and every clip the insertion displaced, so
    /// a preview and the eventual command can apply the same arrangement.
    pub fn resolve_insert_move(&self, wanted: &ClipMove) -> Option<Vec<ClipMove>> {
        let clip = self.clip(&wanted.clip_id)?;
        let track_id = if self.track(&wanted.track_id).is_some() {
            wanted.track_id.clone()
        } else {
            clip.track_id.clone()
        };
        let wanted = ClipMove {
            clip_id: wanted.clip_id.clone(),
            start: wanted.start.max(0.0),
            track_id,
        };
        let ignore = [wanted.clip_id.as_str()];
        if self.is_free(&wanted.track_id, wanted.start, clip.duration, &ignore) {
            return Some(vec![wanted]);
        }

        let mut lane: Vec<_> = self
            .clips
            .iter()
            .filter(|other| other.track_id == wanted.track_id && other.id != wanted.clip_id)
            .collect();
        lane.sort_by(|a, b| a.start.total_cmp(&b.start));
        let wanted_end = wanted.start + clip.duration;
        let struck = lane.iter().copied().find(|other| {
            covers(
                wanted.start,
                wanted_end,
                other.start,
                other.start + other.duration,
            )
        })?;
        let midpoint = struck.start + struck.duration / 2.0;
        let insertion = if wanted.start >= midpoint {
            struck.start + struck.duration
        } else {
            struck.start
        };

        let mut moves = vec![ClipMove {
            start: insertion,
            ..wanted
        }];
        let mut cursor = insertion + clip.duration;
        for other in lane {
            let other_end = other.start + other.duration;
            if other_end <= insertion + TOUCH {
                continue;
            }
            if other.start >= cursor - TOUCH {
                break;
            }
            moves.push(ClipMove {
                clip_id: other.id.clone(),
                start: cursor,
                track_id: other.track_id.clone(),
            });
            cursor += other.duration;
        }
        Some(moves)
    }

    /// The gap a clip sits in on its lane: where the clip before it ends
    /// (zero when there is none) and where the clip after it starts
    /// (infinity when there is none). A trim stays inside it.
    pub fn room_around(&self, clip_id: &str) -> Option<(f64, f64)> {
        let clip = self.clip(clip_id)?;
        let end = clip.start + clip.duration;
        let neighbours = self
            .clips
            .iter()
            .filter(|other| other.track_id == clip.track_id && other.id != clip.id);
        let mut before = 0.0_f64;
        let mut after = f64::INFINITY;
        for other in neighbours {
            let other_end = other.start + other.duration;
            if other_end <= clip.start + TOUCH {
                before = before.max(other_end);
            }
            if other.start >= end - TOUCH {
                after = after.min(other.start);
            }
        }
        Some((before, after))
    }
}
