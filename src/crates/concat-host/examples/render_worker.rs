// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer and Concat contributors

//! A local, headless proof of the Concat Cloud render protocol.
//!
//! It opens no port and uploads nothing. The caller stages a project and all
//! of its inputs below one root, creates an asset manifest, then supplies a
//! small JSON job. The worker verifies every byte before the production
//! exporter is allowed to read it.

use std::collections::HashSet;
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use concat_export::{ExportBackdrop, ExportClip};
use concat_host::cloud::{AssetManifest, read_manifest, verify_manifest};
use concat_host::dirs::AppDirs;
use concat_host::export::{self, ExportSpec};
use concat_host::projects;
use concat_host::session::Session;
use concat_host::titles::Titles;
use concat_media::{ColorRange, RateMode, VideoCodec};
use serde::{Deserialize, Serialize};

const JOB_SCHEMA: &str = "concat.local-render-job.v1";
const MAX_JOB_BYTES: u64 = 1024 * 1024;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RenderJob {
    schema: String,
    asset_root: String,
    manifest: String,
    project: String,
    output: String,
    #[serde(default = "default_crf")]
    crf: u8,
    #[serde(default = "default_preset")]
    preset: String,
    #[serde(default = "default_codec")]
    codec: String,
    #[serde(default = "default_rate_mode")]
    rate_mode: String,
    #[serde(default)]
    bitrate_kbps: u32,
    #[serde(default)]
    ten_bit: bool,
    #[serde(default = "default_range")]
    color_range: String,
    #[serde(default)]
    hdr: bool,
    #[serde(default)]
    cancel_file: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Event<'a> {
    kind: &'a str,
    stage: &'a str,
    frame: i64,
    total: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    output: Option<&'a str>,
}

fn main() -> Result<(), String> {
    let job_path = std::env::args()
        .nth(1)
        .ok_or_else(|| "usage: render_worker JOB.json".to_owned())?;
    let job = read_job(Path::new(&job_path))?;
    if job.schema != JOB_SCHEMA {
        return Err(format!("unsupported job schema {:?}", job.schema));
    }

    let root = Path::new(&job.asset_root)
        .canonicalize()
        .map_err(|error| format!("asset root: {error}"))?;
    let manifest = read_manifest(Path::new(&job.manifest))?;
    verify_manifest(&root, &manifest)?;
    let allowed = allowed_files(&root, &manifest)?;

    let project = root.join(protocol_path(&job.project)?);
    let project = project
        .canonicalize()
        .map_err(|error| format!("project: {error}"))?;
    if !project.is_dir() || !project.starts_with(&root) {
        return Err("project must be a directory inside assetRoot".to_owned());
    }
    require_allowed(&root, &allowed, &projects::manifest_path(&project))?;

    let info = projects::open(&project.to_string_lossy())?;
    let session = Session::open_info(&info)?;
    validate_project_inputs(&root, &allowed, &session)?;

    let settings = session.settings();
    let titles = Titles::new(&AppDirs::locate()?)
        .clips(session.project(), settings.width, settings.height)
        .into_iter()
        .map(|title| title.clip)
        .collect();
    let spec = ExportSpec {
        output: job.output.clone(),
        crf: job.crf.min(51),
        preset: job.preset,
        codec: VideoCodec::parse(&job.codec)
            .ok_or_else(|| format!("unknown codec {:?}", job.codec))?,
        ten_bit: job.ten_bit,
        rate_mode: parse_rate_mode(&job.rate_mode)?,
        bitrate_kbps: job.bitrate_kbps,
        color_range: parse_range(&job.color_range)?,
        hdr: job.hdr,
    };
    let request = export::request(&session, &spec, titles);
    let cancel = AtomicBool::new(false);
    let cancel_path = job.cancel_file.map(PathBuf::from);
    export::run(&request, &cancel, |progress| {
        if cancel_path.as_deref().is_some_and(Path::exists) {
            cancel.store(true, Ordering::Release);
        }
        emit(Event {
            kind: "progress",
            stage: progress.stage,
            frame: progress.frame,
            total: progress.total,
            output: None,
        });
    })?;
    emit(Event {
        kind: "complete",
        stage: "complete",
        frame: 1,
        total: 1,
        output: Some(&job.output),
    });
    Ok(())
}

fn read_job(path: &Path) -> Result<RenderJob, String> {
    let file = File::open(path).map_err(|error| format!("open {}: {error}", path.display()))?;
    let size = file
        .metadata()
        .map_err(|error| format!("inspect {}: {error}", path.display()))?
        .len();
    if size > MAX_JOB_BYTES {
        return Err(format!("job is larger than {MAX_JOB_BYTES} bytes"));
    }
    serde_json::from_reader(BufReader::new(file))
        .map_err(|error| format!("parse {}: {error}", path.display()))
}

fn allowed_files(root: &Path, manifest: &AssetManifest) -> Result<HashSet<PathBuf>, String> {
    manifest
        .assets
        .iter()
        .map(|asset| {
            root.join(protocol_path(&asset.path)?)
                .canonicalize()
                .map_err(|error| format!("resolve {}: {error}", asset.path))
        })
        .collect()
}

fn protocol_path(value: &str) -> Result<PathBuf, String> {
    if value.is_empty() || value.contains(['\\', ':', '\0']) || value.starts_with('/') {
        return Err("invalid protocol path".to_owned());
    }
    let mut path = PathBuf::new();
    for part in value.split('/') {
        if part.is_empty() || matches!(part, "." | "..") || part.ends_with([' ', '.']) {
            return Err("invalid protocol path".to_owned());
        }
        path.push(part);
    }
    Ok(path)
}

fn require_allowed(root: &Path, allowed: &HashSet<PathBuf>, path: &Path) -> Result<(), String> {
    let path = path
        .canonicalize()
        .map_err(|error| format!("resolve {}: {error}", path.display()))?;
    if !path.starts_with(root) || !allowed.contains(&path) {
        return Err(format!(
            "input {} is outside the verified manifest",
            path.display()
        ));
    }
    Ok(())
}

fn validate_project_inputs(
    root: &Path,
    allowed: &HashSet<PathBuf>,
    session: &Session,
) -> Result<(), String> {
    for font in &session.project().fonts {
        if !font.path.is_empty() {
            require_allowed(root, allowed, Path::new(&font.path))?;
        }
    }
    for clip in session.flattened_clips() {
        validate_clip(root, allowed, &clip)?;
    }
    Ok(())
}

fn validate_clip(root: &Path, allowed: &HashSet<PathBuf>, clip: &ExportClip) -> Result<(), String> {
    if !clip.path.is_empty() {
        require_allowed(root, allowed, Path::new(&clip.path))?;
    }
    if let Some(ExportBackdrop::Image { path, .. }) = &clip.backdrop {
        require_allowed(root, allowed, Path::new(path))?;
    }
    if clip.cutout.is_some() || clip.stabilize.is_some() {
        return Err(
            "the P3 local worker does not yet accept cutout or stabilisation caches".to_owned(),
        );
    }
    Ok(())
}

fn parse_rate_mode(value: &str) -> Result<RateMode, String> {
    match value.trim().to_ascii_lowercase().as_str() {
        "vbr" => Ok(RateMode::Vbr),
        "cbr" => Ok(RateMode::Cbr),
        "average" | "abr" => Ok(RateMode::Average),
        _ => Err(format!("unknown rate mode {value:?}")),
    }
}

fn parse_range(value: &str) -> Result<ColorRange, String> {
    match value.trim().to_ascii_lowercase().as_str() {
        "limited" | "video" => Ok(ColorRange::Limited),
        "full" => Ok(ColorRange::Full),
        _ => Err(format!("unknown color range {value:?}")),
    }
}

fn emit(event: Event<'_>) {
    if let Ok(line) = serde_json::to_string(&event) {
        println!("{line}");
    }
}

fn default_crf() -> u8 {
    20
}

fn default_preset() -> String {
    "veryfast".to_owned()
}

fn default_codec() -> String {
    "h264".to_owned()
}

fn default_rate_mode() -> String {
    "average".to_owned()
}

fn default_range() -> String {
    "limited".to_owned()
}
