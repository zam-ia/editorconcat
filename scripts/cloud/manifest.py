#!/usr/bin/env python3
"""Local-only manifest prototype. No upload, no provider API, no credentials."""
import argparse
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import stat

CHUNK = 1024 * 1024


def safe_file(root, name):
    # A protocol path is POSIX relative even on Windows. Reject ADS,
    # drive letters, ambiguous separator forms and traversal before resolving.
    if not name or "\\" in name or ":" in name or "\x00" in name:
        raise ValueError("invalid relative asset path")
    path = PurePosixPath(name)
    if path.is_absolute() or any(p in ("", ".", "..") for p in name.split("/")):
        raise ValueError("invalid relative asset path")
    candidate = root
    for part in path.parts:
        if part.endswith((" ", ".")):
            raise ValueError("ambiguous Windows path component")
        candidate = candidate / part
        if candidate.is_symlink():
            raise ValueError("symlinks not permitted")
        is_junction = getattr(candidate, "is_junction", lambda: False)
        if is_junction():
            raise ValueError("junctions not permitted")
    resolved = candidate.resolve(strict=True)
    if not resolved.is_relative_to(root) or not resolved.is_file():
        raise ValueError("asset must be a regular file inside root")
    return resolved


def fingerprint(path):
    # Detect normal changes during a scan. Not a security boundary against
    # malicious concurrent filesystem mutation; worker must reverify bytes.
    with path.open("rb") as stream:
        before = os.fstat(stream.fileno())
        if not stat.S_ISREG(before.st_mode):
            raise ValueError("asset is not a regular file")
        digest = hashlib.sha256()
        size = 0
        while data := stream.read(CHUNK):
            digest.update(data)
            size += len(data)
        after = os.fstat(stream.fileno())
    current = path.stat()
    signature = lambda s: (s.st_dev, s.st_ino, s.st_size, s.st_mtime_ns)
    if signature(before) != signature(after) or signature(after) != signature(current) or size != after.st_size:
        raise ValueError("asset changed during scan; retry")
    return {"size": size, "sha256": digest.hexdigest()}


def build(root, names):
    root = Path(root).resolve(strict=True)
    if not root.is_dir():
        raise ValueError("root is not a directory")
    if not names:
        raise ValueError("explicit asset list required")
    files = []
    seen = set()
    for name in sorted(names):
        folded = name.casefold()
        if folded in seen:
            raise ValueError("duplicate or case-colliding asset path")
        seen.add(folded)
        path = safe_file(root, name)
        files.append({"path": name, **fingerprint(path)})
    unique = {}
    for item in files:
        unique[item["sha256"]] = item["size"]
    return {
        "schema": "concat.asset-manifest.v1",
        "assets": files,
        "logical_bytes": sum(f["size"] for f in files),
        "unique_bytes": sum(unique.values()),
    }


def publish_new(output, manifest):
    # Exclusive creation: never overwrite an existing file. Clean up
    # partial writes. This is a local prototype, not a durable job queue.
    created = False
    try:
        with Path(output).open("x", encoding="utf-8", newline="\n") as stream:
            created = True
            json.dump(manifest, stream, ensure_ascii=False, indent=2, sort_keys=True)
            stream.write("\n")
            stream.flush()
            os.fsync(stream.fileno())
    except BaseException:
        if created:
            Path(output).unlink(missing_ok=True)
        raise


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", required=True)
    parser.add_argument("--output", required=True)
    parser.add_argument("assets", nargs="+", help="Explicit root-relative POSIX paths")
    args = parser.parse_args()
    try:
        publish_new(args.output, build(args.root, args.assets))
    except (OSError, ValueError) as exc:
        parser.exit(2, f"manifest failed: {exc}\n")


if __name__ == "__main__":
    main()
