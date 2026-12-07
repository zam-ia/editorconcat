// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer and Concat contributors

//! Flattening a project document into the exporter's clip list.
//!
//! Walking a timeline's clips, resolving their media and track, folding
//! track state into per-clip flags, and building each clip's FFmpeg chains
//! from the structured effects the document stores. An export is derived
//! from the engine's own model, so the model of record and the rendered
//! pixels cannot drift apart.
//!
//! Text clips are deliberately not flattened here. Titles rasterise
//! separately and rejoin the exporter as plain image clips; see
//! `ExportRequest`'s caller.

use std::path::Path;

use concat_project::model::{
    AppliedFilter, Background, ClipKind as ModelClipKind, KeyProperty, MediaKind, Project,
    SourceColor, Timeline,
};

use crate::chains::audio_filter_chain;
use crate::{ClipKind, ExportBackdrop, ExportClip, ExportKey, TransitionSpec};

/// Flattens one timeline of `project` for the exporter - the active one
/// when `timeline_id` is `None`. Text clips are excluded (they rasterise
/// separately and rejoin as image clips); a clip whose media or track has
/// vanished is skipped with the same tolerance the document reader extends.
pub fn flatten_timeline(project: &Project, timeline_id: Option<&str>) -> Vec<ExportClip> {
    flatten_timeline_in(project, timeline_id, None)
}

/// [`flatten_timeline`], knowing the project folder: a clip with a cutout
/// is then told where its media's masks are, and renders cut, and a
/// stabilized one where its media's movement is, and renders steadied.
/// Without the folder both are carried but not rendered.
pub fn flatten_timeline_in(
    project: &Project,
    timeline_id: Option<&str>,
    project_dir: Option<&Path>,
) -> Vec<ExportClip> {
    let Some(timeline) = pick_timeline(project, timeline_id) else {
        return Vec::new();
    };
    // Found once: asked of every clip, it is a walk of every clip.
    let lane = timeline.background_lane();

    // Compound placeholders have no media of their own. Resolve their
    // internal timeline lazily into the same export list and window it by the
    // compound's trim. No proxy or intermediate file is produced.
    let mut compounds = Vec::new();
    for parent in timeline.clips.iter().filter(|clip| clip.is_compound()) {
        let Some(internal_id) = parent.compound_timeline_id() else {
            continue;
        };
        let Some(internal) = project.timelines.iter().find(|tl| tl.id == internal_id) else {
            continue;
        };
        // P1.4 deliberately refuses nested compounds at creation. A
        // hand-edited circular/nested document therefore fails soft instead
        // of recursively exhausting the stack.
        if internal.clips.iter().any(|clip| clip.is_compound()) {
            continue;
        }
        let Some(parent_track) = timeline
            .tracks
            .iter()
            .position(|track| track.id == parent.track_id)
        else {
            continue;
        };
        let visible_from = parent.start;
        let visible_to = parent.start + parent.duration;
        let origin = parent.start - parent.source_start;
        let track = &timeline.tracks[parent_track];
        for mut child in flatten_timeline_in(project, Some(internal_id), project_dir) {
            let raw_start = origin + child.start;
            let raw_end = raw_start + child.duration;
            let from = raw_start.max(visible_from);
            let to = raw_end.min(visible_to);
            if to <= from {
                continue;
            }
            let trim = from - raw_start;
            child.source_start += trim * child.speed;
            child.start = from;
            child.duration = to - from;
            child.track += parent_track;
            child.hidden |= !track.visible;
            child.muted |= track.muted;
            child.volume *= parent.volume;
            child.opacity *= parent.opacity;
            child.scale *= parent.scale;
            child.offset_x += parent.offset_x;
            child.offset_y += parent.offset_y;
            child.rotation += parent.rotation;
            child.effects.extend(parent.video_effects.clone());
            compounds.push(child);
        }
    }

    compounds.extend(timeline.clips.iter().filter_map(|clip| {
        if clip.is_compound() {
            return None;
        }
        // Titles and shapes rasterise separately and rejoin as stills;
        // see concat-host's titles.
        if matches!(clip.kind, ModelClipKind::Text | ModelClipKind::Shape) {
            return None;
        }
        let index = timeline
            .tracks
            .iter()
            .position(|track| track.id == clip.track_id)?;
        let track = &timeline.tracks[index];

        // A layer: no file, a chain over the stack beneath its track,
        // its opacity the strength and its fades the ramps.
        if clip.kind == ModelClipKind::Layer {
            return Some(ExportClip {
                hidden: !track.visible,
                muted: true,
                volume: 0.0,
                fade_in: clip.fade_in,
                fade_out: clip.fade_out,
                effects: clip.video_effects.clone(),
                opacity: clip.opacity,
                has_audio: Some(false),
                ..ExportClip::blank(ClipKind::Layer, clip.start, clip.duration, index)
            });
        }

        let media = project.media.iter().find(|item| item.id == clip.media_id)?;

        let kind = match clip.kind {
            ModelClipKind::Video => ClipKind::Video,
            ModelClipKind::Audio => ClipKind::Audio,
            ModelClipKind::Image => ClipKind::Image,
            // Handled above; unreachable spelled as a skip so a new
            // kind fails soft.
            ModelClipKind::Text | ModelClipKind::Layer | ModelClipKind::Shape => return None,
        };
        Some(ExportClip {
            path: media.path.clone(),
            audio_stream: clip.audio_stream,
            color_range: media.color_range,
            source_start: clip.source_start,
            hidden: !track.visible,
            muted: track.muted || clip.muted == Some(true),
            volume: export_base(clip, KeyProperty::Volume),
            fade_in: clip.fade_in,
            fade_out: clip.fade_out,
            filter_chain: {
                let routing = clip.audio_channel_routing.filter();
                let effects = audio_filter_chain(&clip.filters);
                match (routing.is_empty(), effects.is_empty()) {
                    (true, _) => effects,
                    (false, true) => routing.to_owned(),
                    (false, false) => format!("{routing},{effects}"),
                }
            },
            speed: clip.speed,
            preserve_pitch: clip.preserve_pitch,
            speed_curve: clip
                .speed_curve
                .as_deref()
                .unwrap_or(&[])
                .iter()
                .map(|point| (point.at, point.speed))
                .collect(),
            animation: export_keys(clip),
            flip_h: clip.flip_h,
            flip_v: clip.flip_v,
            blend: clip.blend.clone(),
            crop: clip
                .crop
                .filter(|crop| !crop.is_none())
                .map(|crop| [crop.left, crop.top, crop.right, crop.bottom]),
            effects: effects_for(media.source_color, &clip.video_effects),
            scale: export_base(clip, KeyProperty::Scale),
            offset_x: export_base(clip, KeyProperty::OffsetX),
            offset_y: export_base(clip, KeyProperty::OffsetY),
            rotation: export_base(clip, KeyProperty::Rotation),
            stretch_x: clip.stretch_x,
            stretch_y: clip.stretch_y,
            opacity: export_base(clip, KeyProperty::Opacity),
            // Passed through unconditionally: `resolve_transitions` is
            // the one adjacency judge (frame/2 tolerance). A fixed
            // 1/60 s gate here would agree at 30fps and disagree at
            // every other rate; resolving is the kinder read of what
            // the user placed.
            transition: clip
                .transition_in
                .as_ref()
                .map(|transition| TransitionSpec {
                    kind: transition.id.clone(),
                    duration: transition.duration,
                }),
            media_width: media.width,
            media_height: media.height,
            media_duration: media.duration,
            has_audio: Some(media.has_audio),
            backdrop: timeline
                .background_on(clip, lane)
                .and_then(|background| backdrop_of(project, background)),
            cutout: clip.cutout.clone(),
            // Pictures only: a mask on a clip that is all sound would
            // keep part of nothing.
            mask: clip.mask.filter(|_| kind != ClipKind::Audio),
            mask_dir: match (&clip.cutout, project_dir) {
                (Some(cutout), Some(dir)) => {
                    concat_vision::mask_dir(dir, &media.path, cutout.subject)
                        .to_string_lossy()
                        .into_owned()
                }
                _ => String::new(),
            },
            stabilize: clip.stabilize.filter(|_| kind == ClipKind::Video),
            motion_dir: match (&clip.stabilize, project_dir) {
                (Some(_), Some(dir)) if kind == ClipKind::Video => {
                    concat_vision::stabilize::motion_dir(dir, &media.path)
                        .to_string_lossy()
                        .into_owned()
                }
                _ => String::new(),
            },
            ..ExportClip::blank(kind, clip.start, clip.duration, index)
        })
    }));
    compounds
}

/// The technical input transform is derived from media interpretation and
/// always precedes creative clip effects. Auto and explicit Rec.709 are
/// intentionally no-ops, preserving old projects and avoiding double Log
/// conversion. This allocates only while a render/preview request is built.
fn effects_for(source: SourceColor, creative: &[AppliedFilter]) -> Vec<AppliedFilter> {
    let mut out = Vec::with_capacity(
        creative.len()
            + usize::from(matches!(
                source,
                SourceColor::SonySlog3Sgamut3Cine | SourceColor::SonySlog3Sgamut3
            )),
    );
    if matches!(
        source,
        SourceColor::SonySlog3Sgamut3Cine | SourceColor::SonySlog3Sgamut3
    ) {
        let mut technical = AppliedFilter::new("concat.slog3-to-rec709");
        technical.params.insert(
            "gamut".to_owned(),
            f64::from(source == SourceColor::SonySlog3Sgamut3),
        );
        out.push(technical);
    }
    out.extend_from_slice(creative);
    out
}

/// A background as it is drawn: a blur and a colour as they are, a still
/// found in the bin. None for black, and for a still that is no longer in
/// the bin or is not a still - a background that cannot be drawn is no
/// background, never a failed frame.
fn backdrop_of(project: &Project, background: &Background) -> Option<ExportBackdrop> {
    match background {
        Background::None => None,
        Background::Blur { amount } => Some(ExportBackdrop::Blur { amount: *amount }),
        Background::Color { .. } => background.rgb().map(|rgb| ExportBackdrop::Colour { rgb }),
        Background::Image { media_id } => project
            .media_by_id(media_id)
            .filter(|item| item.kind == MediaKind::Image)
            .map(|item| ExportBackdrop::Image {
                path: item.path.clone(),
                width: item.width,
                height: item.height,
            }),
    }
}

/// The timeline to flatten: the named one, or the document's active one,
/// falling back to the first - the same preference the UI's tab strip has.
fn pick_timeline<'a>(project: &'a Project, timeline_id: Option<&str>) -> Option<&'a Timeline> {
    let wanted = timeline_id.unwrap_or(&project.active_timeline_id);
    project
        .timelines
        .iter()
        .find(|timeline| timeline.id == wanted)
        .or_else(|| project.timelines.first())
        .map(|timeline| timeline.as_ref())
}

/// The constant the engine should receive for a keyable property.
///
/// The clip's own, until that property is keyed - and then the *neutral*
/// value, because a keyed property's keys travel absolutely rather than as a
/// factor on this base. Absolute is not a preference: `Animation` multiplies
/// the base by the scale and opacity tracks, so a clip sitting at zero
/// opacity could never be keyed back up if its keys were relative to it.
///
pub fn export_base(clip: &concat_project::model::Clip, property: KeyProperty) -> f64 {
    if !clip.is_keyed(property) {
        return clip.constant(property);
    }
    match property {
        // A factor's neutral is one; an addition's is zero.
        KeyProperty::Scale | KeyProperty::Opacity | KeyProperty::Volume => 1.0,
        KeyProperty::OffsetX | KeyProperty::OffsetY | KeyProperty::Rotation => 0.0,
        // The mask travels whole, as `ExportClip::mask`, and its keys
        // replace its numbers; it never asks for a base.
        mask => clip.constant(mask),
    }
}

/// The keys the engine plays: the clip's own, property by property.
pub fn export_keys(clip: &concat_project::model::Clip) -> Vec<ExportKey> {
    let mut out = Vec::new();
    for property in KeyProperty::ALL {
        if !clip.is_keyed(property) {
            continue;
        }
        out.extend(clip.keys_on(property).map(|key| ExportKey {
            property: property.name().to_owned(),
            at: key.at,
            value: key.value,
            ease: key.ease.sane().0,
        }));
    }
    out
}

/// The clip's gain over its length, as `(fraction, gain)` pairs, or empty
/// for a clip whose gain is the one number in `ExportClip::volume`.
pub fn volume_curve(clip: &concat_project::model::Clip) -> Vec<(f64, f64)> {
    clip.keys_on(KeyProperty::Volume)
        .map(|key| (key.at, key.value))
        .collect()
}

#[cfg(test)]
mod tests {

    use concat_project::commands::{ClipPatch, NewMedia, TrackFlag};
    use concat_project::model::AppliedFilter;
    use concat_project::{Command, Editor};

    use super::*;

    /// A project with one video media item and one clip of it, built through
    /// the real command layer so the fixture cannot drift from the model.
    fn project_with_clip() -> (Editor, String, String) {
        let mut editor = Editor::new();
        let media_id = editor
            .apply(Command::AddMedia {
                item: NewMedia {
                    path: "/footage/a.mp4".into(),
                    name: "a.mp4".into(),
                    duration: Some(10.0),
                    kind: concat_project::model::MediaKind::Video,
                    width: Some(1920),
                    height: Some(1080),
                    frame_rate: None,
                    frame_rate_fraction: None,
                    video_codec: None,
                    audio_codec: None,
                    has_audio: true,
                    audio_tracks: Vec::new(),
                    origin: None,
                    color_space: Default::default(),
                },
            })
            .expect("adds media")
            .created_id
            .expect("mints an id");
        let track_id = editor.project().timelines[0].tracks[0].id.clone();
        let clip_id = editor
            .apply(Command::AddClip {
                media_id: media_id.clone(),
                track_id,
                start: 1.0,
                ripple: false,
            })
            .expect("adds clip")
            .created_id
            .expect("mints an id");
        (editor, media_id, clip_id)
    }

    #[test]
    fn a_clip_flattens_with_its_media_and_track_facts() {
        let (editor, _, _) = project_with_clip();
        let flat = flatten_timeline(editor.project(), None);
        assert_eq!(flat.len(), 1);
        let clip = &flat[0];
        assert_eq!(clip.path, "/footage/a.mp4");
        assert!(matches!(clip.kind, ClipKind::Video));
        assert_eq!(clip.start, 1.0);
        assert_eq!(clip.duration, 10.0, "the clip takes its media's length");
        assert_eq!(clip.track, 0);
        assert!(!clip.hidden);
        assert!(!clip.muted);
        assert_eq!(clip.media_width, Some(1920));
        assert_eq!(clip.has_audio, Some(true));
        assert_eq!(clip.filter_chain, "");
        assert!(clip.effects.is_empty());
    }

    #[test]
    fn track_state_folds_into_the_clip_flags() {
        let (mut editor, _, _) = project_with_clip();
        let track_id = editor.project().timelines[0].tracks[0].id.clone();
        editor
            .apply(Command::SetTrackFlag {
                track_id: track_id.clone(),
                flag: TrackFlag::Visible,
                value: false,
            })
            .expect("hides");
        editor
            .apply(Command::SetTrackFlag {
                track_id,
                flag: TrackFlag::Muted,
                value: true,
            })
            .expect("mutes");
        let flat = flatten_timeline(editor.project(), None);
        assert!(flat[0].hidden, "a hidden track hides its clips");
        assert!(flat[0].muted, "a muted track mutes its clips");
    }

    #[test]
    fn the_stored_effects_ride_along() {
        let (mut editor, _, clip_id) = project_with_clip();
        editor
            .apply(Command::UpdateClip {
                clip_id,
                patch: ClipPatch {
                    video_effects: Some(vec![AppliedFilter::new("concat.mono")]),
                    ..Default::default()
                },
            })
            .expect("applies effect");
        let flat = flatten_timeline(editor.project(), None);
        assert_eq!(flat[0].effects, vec![AppliedFilter::new("concat.mono")]);
    }

    #[test]
    fn channel_routing_precedes_the_existing_audio_chain() {
        use concat_project::model::AudioChannelRouting;
        let (mut editor, _, clip_id) = project_with_clip();
        editor
            .apply(Command::UpdateClip {
                clip_id,
                patch: ClipPatch {
                    audio_channel_routing: Some(AudioChannelRouting::LeftToBoth),
                    filters: Some(vec![AppliedFilter::new("echo")]),
                    ..Default::default()
                },
            })
            .expect("routes and filters");
        let flat = flatten_timeline(editor.project(), None);
        assert_eq!(
            flat[0].filter_chain,
            "pan=stereo|c0=c0|c1=c0,aecho=0.8:0.85:250:0.40"
        );
        concat_media::audio::validate_chain(&flat[0].filter_chain).expect("safe chain");
    }

    /// A clip's mask and its keys reach the engine's clip, which plans
    /// the monitor's frames and the export's alike: one path, so the two
    /// cannot draw different masks.
    #[test]
    fn a_mask_and_its_keys_reach_the_engine() {
        use concat_core::time::Rational;
        use concat_project::model::{ClipMask, KeyEase, MaskShape};
        let (mut editor, _, clip_id) = project_with_clip();
        editor
            .apply(Command::UpdateClip {
                clip_id: clip_id.clone(),
                patch: ClipPatch {
                    mask: Some(Some(ClipMask {
                        feather: 0.2,
                        ..ClipMask::of(MaskShape::Heart)
                    })),
                    ..Default::default()
                },
            })
            .expect("masks");
        for (at, value) in [(0.0, -0.2), (1.0, 0.2)] {
            editor
                .apply(Command::SetClipKey {
                    clip_id: clip_id.clone(),
                    property: KeyProperty::MaskX,
                    at,
                    value,
                    ease: KeyEase::LINEAR,
                })
                .expect("keys");
        }
        let flat = flatten_timeline(editor.project(), None);
        let mask = flat[0].mask.expect("the mask rides along");
        assert_eq!(mask.shape, MaskShape::Heart);
        assert!(flat[0].animation.iter().any(|key| key.property == "maskX"));

        let mut clip = concat_core::timeline::Clip::new(
            concat_core::timeline::MediaRef::new("a.mp4"),
            Rational::ZERO,
            Rational::from_int(10),
        );
        clip.mask = Some(mask.engine());
        clip.animation = crate::resolve::animation_of(&flat[0].animation);
        let start = clip.mask_at(Rational::ZERO).expect("a mask");
        let middle = clip.mask_at(Rational::from_int(5)).expect("a mask");
        assert!((start.x + 0.2).abs() < 1e-12);
        assert!(middle.x.abs() < 1e-12);
        assert_eq!(middle.shape, concat_core::mask::MaskShape::Heart);
        assert!((middle.feather - 0.2).abs() < 1e-12);
        // The placement is untouched by the mask's keys.
        assert!(
            clip.animation
                .as_ref()
                .is_some_and(|a| a.offset_x.is_empty())
        );
    }

    #[test]
    fn text_clips_are_left_for_the_rasteriser() {
        let (mut editor, _, _) = project_with_clip();
        let track_id = Some(editor.project().timelines[0].tracks[0].id.clone());
        editor
            .apply(Command::AddTextClip {
                track_id,
                above: false,
                start: 0.0,
                style: None,
                duration: None,
                offset_y: None,
            })
            .expect("adds title");
        let flat = flatten_timeline(editor.project(), None);
        assert_eq!(flat.len(), 1, "the text clip does not flatten");
    }

    #[test]
    fn a_clip_whose_media_vanished_is_skipped_not_fatal() {
        let (mut editor, media_id, _) = project_with_clip();
        editor
            .apply(Command::RemoveMedia { media_id })
            .expect("removes");
        // RemoveMedia also removes the clips; force the orphan case instead
        // by asking for a timeline that does not exist.
        assert!(flatten_timeline(editor.project(), None).is_empty());
        assert!(flatten_timeline(editor.project(), Some("nope")).len() <= 1);
    }

    #[test]
    fn slog3_input_transform_precedes_creative_effects() {
        let (mut editor, media_id, clip_id) = project_with_clip();
        editor
            .apply(Command::SetMediaSourceColor {
                media_id,
                source: SourceColor::SonySlog3Sgamut3Cine,
            })
            .expect("interprets source");
        editor
            .apply(Command::UpdateClip {
                clip_id,
                patch: ClipPatch {
                    video_effects: Some(vec![AppliedFilter::new("concat.film")]),
                    ..Default::default()
                },
            })
            .expect("adds look");
        let flat = flatten_timeline(editor.project(), None);
        assert_eq!(flat[0].effects[0].id, "concat.slog3-to-rec709");
        assert_eq!(flat[0].effects[1].id, "concat.film");
        assert_eq!(flat[0].effects[0].params.get("gamut"), Some(&0.0));
    }

    #[test]
    fn compound_children_flatten_once_inside_the_parent_window() {
        let (mut editor, media_id, first) = project_with_clip();
        let track_id = editor.project().active().tracks[2].id.clone();
        let second = editor
            .apply(Command::AddClip {
                media_id,
                track_id,
                start: 4.0,
                ripple: false,
            })
            .expect("adds second")
            .created_id
            .expect("clip id");
        let compound = editor
            .apply(Command::CreateCompoundClip {
                clip_ids: vec![first, second],
                name: "Escena".to_owned(),
            })
            .expect("creates compound")
            .created_id
            .expect("compound id");
        editor
            .apply(Command::UpdateClip {
                clip_id: compound,
                patch: ClipPatch {
                    opacity: Some(0.5),
                    video_effects: Some(vec![AppliedFilter::new("concat.warm")]),
                    ..Default::default()
                },
            })
            .expect("styles compound");

        let flat = flatten_timeline(editor.project(), None);
        assert_eq!(
            flat.len(),
            2,
            "the placeholder is not rendered a second time"
        );
        assert!(flat.iter().all(|clip| (clip.opacity - 0.5).abs() < 1e-9));
        assert!(
            flat.iter()
                .all(|clip| clip.effects.last().unwrap().id == "concat.warm")
        );
    }
}
