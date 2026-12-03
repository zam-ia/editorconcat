// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer and Concat contributors

//! Local asset manifests for a future LAN render worker.
//!
//! Nothing here uploads, listens on a port or provisions a machine. A caller
//! supplies an explicit list of root-relative files; the worker verifies the
//! same bytes again before opening a project.

use std::collections::{BTreeMap, HashSet};
use std::fs::{File, OpenOptions};
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Current asset manifest wire format.
pub const MANIFEST_SCHEMA: &str = "concat.asset-manifest.v1";
/// Maximum explicit files accepted from one job.
pub const MAX_ASSETS: usize = 10_000;
/// Maximum logical input bytes accepted from one manifest (4 TiB).
pub const MAX_LOGICAL_BYTES: u64 = 4 * 1024 * 1024 * 1024 * 1024;

/// One explicitly named input file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetEntry {
    /// POSIX-style path relative to the manifest root.
    pub path: String,
    /// File length in bytes.
    pub size: u64,
    /// Lower-case SHA-256 digest.
    pub sha256: String,
}

/// A deterministic inventory of every file a local render job may read.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetManifest {
    /// Must equal [`MANIFEST_SCHEMA`].
    pub schema: String,
    /// Files sorted by their protocol path.
    pub assets: Vec<AssetEntry>,
    /// Sum of file sizes, including duplicate content.
    pub logical_bytes: u64,
    /// Sum of unique content sizes by SHA-256.
    pub unique_bytes: u64,
}

/// Builds a manifest from an explicit list. It never discovers files or
/// follows links.
pub fn build_manifest(
    root: &Path,
    names: impl IntoIterator<Item = impl AsRef<str>>,
) -> Result<AssetManifest, String> {
    let root = root
        .canonicalize()
        .map_err(|error| format!("manifest root {}: {error}", root.display()))?;
    if !root.is_dir() {
        return Err("manifest root is not a directory".to_owned());
    }
    let mut names: Vec<String> = names
        .into_iter()
        .map(|name| name.as_ref().to_owned())
        .collect();
    if names.is_empty() {
        return Err("explicit asset list required".to_owned());
    }
    if names.len() > MAX_ASSETS {
        return Err(format!("asset count exceeds {MAX_ASSETS}"));
    }
    names.sort();
    let mut folded = HashSet::new();
    let mut assets = Vec::with_capacity(names.len());
    for name in names {
        if !folded.insert(name.to_lowercase()) {
            return Err(format!("duplicate or case-colliding asset path {name:?}"));
        }
        let file = safe_file(&root, &name)?;
        let (size, sha256) = fingerprint(&file)?;
        assets.push(AssetEntry {
            path: name,
            size,
            sha256,
        });
    }
    let logical_bytes = assets.iter().try_fold(0_u64, |sum, asset| {
        sum.checked_add(asset.size)
            .ok_or_else(|| "logical byte count overflow".to_owned())
    })?;
    if logical_bytes > MAX_LOGICAL_BYTES {
        return Err(format!("logical input exceeds {MAX_LOGICAL_BYTES} bytes"));
    }
    let mut unique = BTreeMap::new();
    for asset in &assets {
        unique.entry(asset.sha256.clone()).or_insert(asset.size);
    }
    let unique_bytes = unique.values().copied().sum();
    Ok(AssetManifest {
        schema: MANIFEST_SCHEMA.to_owned(),
        assets,
        logical_bytes,
        unique_bytes,
    })
}

/// Reads and verifies a manifest against the bytes under `root`.
pub fn verify_manifest(root: &Path, manifest: &AssetManifest) -> Result<(), String> {
    if manifest.schema != MANIFEST_SCHEMA {
        return Err(format!("unsupported manifest schema {:?}", manifest.schema));
    }
    let names: Vec<&str> = manifest
        .assets
        .iter()
        .map(|asset| asset.path.as_str())
        .collect();
    let actual = build_manifest(root, names)?;
    if &actual != manifest {
        return Err("asset manifest does not match the files on disk".to_owned());
    }
    Ok(())
}

/// Reads a JSON manifest with a bounded file size.
pub fn read_manifest(path: &Path) -> Result<AssetManifest, String> {
    const MAX_JSON: u64 = 16 * 1024 * 1024;
    let file = File::open(path).map_err(|error| format!("open {}: {error}", path.display()))?;
    let size = file
        .metadata()
        .map_err(|error| format!("inspect {}: {error}", path.display()))?
        .len();
    if size > MAX_JSON {
        return Err(format!("manifest is larger than {MAX_JSON} bytes"));
    }
    serde_json::from_reader(BufReader::new(file))
        .map_err(|error| format!("parse {}: {error}", path.display()))
}

/// Creates a JSON manifest without replacing an existing file.
pub fn write_manifest_new(path: &Path, manifest: &AssetManifest) -> Result<(), String> {
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|error| format!("create {}: {error}", path.display()))?;
    let result = (|| {
        let mut writer = BufWriter::new(file);
        serde_json::to_writer_pretty(&mut writer, manifest)
            .map_err(|error| format!("write {}: {error}", path.display()))?;
        writer
            .write_all(b"\n")
            .and_then(|()| writer.flush())
            .map_err(|error| format!("write {}: {error}", path.display()))?;
        writer
            .get_ref()
            .sync_all()
            .map_err(|error| format!("sync {}: {error}", path.display()))
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(path);
    }
    result
}

fn safe_file(root: &Path, name: &str) -> Result<PathBuf, String> {
    if name.is_empty() || name.contains(['\\', ':', '\0']) || name.starts_with('/') {
        return Err("invalid relative asset path".to_owned());
    }
    let mut candidate = root.to_path_buf();
    for part in name.split('/') {
        if part.is_empty() || matches!(part, "." | "..") || part.ends_with([' ', '.']) {
            return Err("invalid relative asset path".to_owned());
        }
        candidate.push(part);
        let metadata = std::fs::symlink_metadata(&candidate)
            .map_err(|error| format!("inspect {}: {error}", candidate.display()))?;
        if metadata.file_type().is_symlink() || reparse_point(&metadata) {
            return Err("links and reparse points are not permitted".to_owned());
        }
    }
    let resolved = candidate
        .canonicalize()
        .map_err(|error| format!("resolve {}: {error}", candidate.display()))?;
    if !resolved.starts_with(root) || !resolved.is_file() {
        return Err("asset must be a regular file inside root".to_owned());
    }
    Ok(resolved)
}

#[cfg(windows)]
fn reparse_point(metadata: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    metadata.file_attributes() & 0x400 != 0
}

#[cfg(not(windows))]
fn reparse_point(_: &std::fs::Metadata) -> bool {
    false
}

fn fingerprint(path: &Path) -> Result<(u64, String), String> {
    let mut file = File::open(path).map_err(|error| format!("open {}: {error}", path.display()))?;
    let before = file
        .metadata()
        .map_err(|error| format!("inspect {}: {error}", path.display()))?;
    if !before.is_file() {
        return Err("asset is not a regular file".to_owned());
    }
    let mut digest = Sha256::new();
    let mut buffer = vec![0_u8; 1024 * 1024];
    let mut size = 0_u64;
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|error| format!("read {}: {error}", path.display()))?;
        if read == 0 {
            break;
        }
        digest.update(&buffer[..read]);
        size = size
            .checked_add(read as u64)
            .ok_or_else(|| "asset size overflow".to_owned())?;
    }
    let after = file
        .metadata()
        .map_err(|error| format!("inspect {}: {error}", path.display()))?;
    let current = path
        .metadata()
        .map_err(|error| format!("inspect {}: {error}", path.display()))?;
    let signature = |metadata: &std::fs::Metadata| {
        (metadata.len(), metadata.modified().ok(), metadata.is_file())
    };
    if size != after.len()
        || signature(&before) != signature(&after)
        || signature(&after) != signature(&current)
    {
        return Err("asset changed during scan; retry".to_owned());
    }
    Ok((size, format!("{:x}", digest.finalize())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_is_deterministic_and_deduplicates_content() {
        let temp = tempfile::tempdir().expect("temp");
        std::fs::write(temp.path().join("a.mov"), b"sample").expect("a");
        std::fs::write(temp.path().join("b.mov"), b"sample").expect("b");
        let first = build_manifest(temp.path(), ["b.mov", "a.mov"]).expect("manifest");
        let second = build_manifest(temp.path(), ["a.mov", "b.mov"]).expect("manifest");
        assert_eq!(first, second);
        assert_eq!(first.logical_bytes, 12);
        assert_eq!(first.unique_bytes, 6);
        verify_manifest(temp.path(), &first).expect("verifies");
    }

    #[test]
    fn traversal_ambiguity_and_collisions_are_rejected() {
        let temp = tempfile::tempdir().expect("temp");
        std::fs::write(temp.path().join("a.mov"), b"x").expect("file");
        for name in [
            "../a.mov", "/a.mov", "a:stream", "./a.mov", "a//b", "a.mov.", "a\\b",
        ] {
            assert!(build_manifest(temp.path(), [name]).is_err(), "{name}");
        }
        assert!(build_manifest(temp.path(), ["a.mov", "A.MOV"]).is_err());
        assert!(build_manifest(temp.path(), ["missing.mov"]).is_err());
    }

    #[test]
    fn changed_content_fails_verification() {
        let temp = tempfile::tempdir().expect("temp");
        let asset = temp.path().join("a.mov");
        std::fs::write(&asset, b"before").expect("file");
        let manifest = build_manifest(temp.path(), ["a.mov"]).expect("manifest");
        std::fs::write(&asset, b"after").expect("changed");
        assert!(verify_manifest(temp.path(), &manifest).is_err());
    }

    #[test]
    fn publication_never_overwrites() {
        let temp = tempfile::tempdir().expect("temp");
        std::fs::write(temp.path().join("a.mov"), b"sample").expect("asset");
        let manifest = build_manifest(temp.path(), ["a.mov"]).expect("manifest");
        let output = temp.path().join("manifest.json");
        write_manifest_new(&output, &manifest).expect("first");
        assert!(write_manifest_new(&output, &manifest).is_err());
        assert_eq!(read_manifest(&output).expect("read"), manifest);
    }
}
