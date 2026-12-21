#!/usr/bin/env python3
"""
BalonixOS 3-Way SHA-256 User-Space Config Sync (ADR-0021).

Maintains writable copies of Class-B desktop configs (e.g., btop, yazi, starship.toml,
fastfetch, qt5ct, qt6ct, waycorner) under `~/.config/` while protecting user edits:
  - Untouched files (current_sha256 == base_sha256) are updated to the latest OS default.
  - User-modified files are NEVER overwritten; instead, the new OS default is written
    alongside as `<file>.balonix-new`.
  - Legacy symlinks pointing into `/etc/balonix/configs/`, `/nix/store/`, or
    `balonixOS/configs/` are materialized into writable copies. Custom user symlinks
    are left untouched.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import shutil
import sys
import tempfile

DEFAULT_ITEMS = (
    "btop",
    "yazi",
    "starship.toml",
    "fastfetch",
    "qt5ct",
    "qt6ct",
    "waycorner",
)

_OS_LINK_MARKERS = (
    "/etc/balonix/configs/",
    "/nix/store/",
    "balonixOS/configs/",
)


def _sha256_file(path: str) -> str:
    h = hashlib.sha256()
    with open(path, "rb") as fh:
        while chunk := fh.read(65536):
            h.update(chunk)
    return h.hexdigest()


def _is_legacy_os_symlink(path: str) -> bool:
    if not os.path.islink(path):
        return False
    try:
        link_target = os.readlink(path)
    except OSError:
        return False
    resolved = os.path.realpath(path)
    return any(marker in link_target or marker in resolved for marker in _OS_LINK_MARKERS)


def _read_manifest(state_file: str) -> dict:
    if not os.path.isfile(state_file):
        return {"version": 1, "files": {}}
    try:
        with open(state_file, "r", encoding="utf-8") as fh:
            data = json.load(fh)
        if isinstance(data, dict) and isinstance(data.get("files"), dict):
            return data
    except (OSError, ValueError):
        pass
    return {"version": 1, "files": {}}


def _write_manifest(state_file: str, data: dict) -> None:
    parent = os.path.dirname(os.path.abspath(state_file))
    os.makedirs(parent, exist_ok=True)
    fd, tmp_path = tempfile.mkstemp(dir=parent, prefix=".tmp_cfg_sync_", suffix=".json")
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as fh:
            json.dump(data, fh, indent=2, ensure_ascii=False, sort_keys=True)
            fh.write("\n")
        os.chmod(tmp_path, 0o644)
        os.replace(tmp_path, state_file)
    finally:
        if os.path.exists(tmp_path):
            try:
                os.remove(tmp_path)
            except OSError:
                pass


def _copy_writable(src_file: str, dst_file: str) -> None:
    parent = os.path.dirname(dst_file)
    if parent:
        os.makedirs(parent, exist_ok=True)
    shutil.copyfile(src_file, dst_file)
    os.chmod(dst_file, 0o644)


def _remove_stale_new(dst_file: str) -> None:
    new_path = f"{dst_file}.balonix-new"
    if os.path.exists(new_path) and not os.path.islink(new_path):
        try:
            os.remove(new_path)
        except OSError:
            pass


def _sync_single_file(src_file: str, dst_file: str, rel_key: str, files_meta: dict, stats: dict) -> None:
    os_hash = _sha256_file(src_file)

    if _is_legacy_os_symlink(dst_file):
        os.unlink(dst_file)
        _copy_writable(src_file, dst_file)
        files_meta[rel_key] = {"base_sha256": os_hash}
        _remove_stale_new(dst_file)
        stats["migrated"] += 1
        return

    if os.path.islink(dst_file):
        stats["skipped_custom_symlink"] += 1
        return

    if not os.path.exists(dst_file):
        _copy_writable(src_file, dst_file)
        files_meta[rel_key] = {"base_sha256": os_hash}
        _remove_stale_new(dst_file)
        stats["seeded"] += 1
        return

    if os.path.isdir(dst_file):
        stats["skipped_conflict"] += 1
        return

    cur_hash = _sha256_file(dst_file)
    prev_entry = files_meta.get(rel_key) if isinstance(files_meta.get(rel_key), dict) else {}
    base_hash = prev_entry.get("base_sha256")

    if cur_hash == os_hash:
        files_meta[rel_key] = {"base_sha256": os_hash}
        _remove_stale_new(dst_file)
        stats["unchanged"] += 1
        return

    if base_hash is not None and cur_hash == base_hash:
        _copy_writable(src_file, dst_file)
        files_meta[rel_key] = {"base_sha256": os_hash}
        _remove_stale_new(dst_file)
        stats["updated"] += 1
        return

    # User modified this file: preserve user file intact and write OS default as .balonix-new
    new_path = f"{dst_file}.balonix-new"
    if prev_entry.get("last_new_sha256") != os_hash or not os.path.exists(new_path):
        _copy_writable(src_file, new_path)
    new_entry = dict(prev_entry)
    new_entry["last_new_sha256"] = os_hash
    files_meta[rel_key] = new_entry
    stats["preserved_user"] += 1


def sync_configs(
    os_configs_dir: str,
    target_config_dir: str,
    state_file: str,
    items: tuple[str, ...] | list[str] = DEFAULT_ITEMS,
) -> dict:
    """Sync managed Class-B configs using 3-way SHA-256 verification."""
    manifest = _read_manifest(state_file)
    files_meta = manifest.setdefault("files", {})
    stats = {
        "seeded": 0,
        "updated": 0,
        "unchanged": 0,
        "migrated": 0,
        "preserved_user": 0,
        "skipped_custom_symlink": 0,
        "skipped_conflict": 0,
    }

    os.makedirs(target_config_dir, exist_ok=True)

    for item in items:
        item = item.strip().strip("/")
        if not item:
            continue
        src_item = os.path.join(os_configs_dir, item)
        dst_item = os.path.join(target_config_dir, item)

        if not os.path.exists(src_item):
            continue

        if _is_legacy_os_symlink(dst_item):
            os.unlink(dst_item)
            stats["migrated"] += 1
        elif os.path.islink(dst_item):
            stats["skipped_custom_symlink"] += 1
            continue

        if os.path.isfile(src_item):
            _sync_single_file(src_item, dst_item, item, files_meta, stats)
            continue

        if os.path.isdir(src_item):
            os.makedirs(dst_item, exist_ok=True)
            for root_dir, _dirs, filenames in os.walk(src_item):
                rel_sub = os.path.relpath(root_dir, src_item)
                for fname in sorted(filenames):
                    src_file = os.path.join(root_dir, fname)
                    rel_key = item if rel_sub == "." else os.path.join(item, rel_sub)
                    rel_key = os.path.join(rel_key, fname)
                    dst_file = os.path.join(target_config_dir, rel_key)
                    _sync_single_file(src_file, dst_file, rel_key, files_meta, stats)

    _write_manifest(state_file, manifest)
    return stats


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="BalonixOS 3-Way User Config Sync")
    parser.add_argument("--os-configs", required=True, help="Path to OS configs/ directory")
    parser.add_argument("--target-config", required=True, help="Path to target ~/.config directory")
    parser.add_argument("--state-file", required=True, help="Path to managed-configs.json manifest")
    parser.add_argument(
        "--items",
        default=",".join(DEFAULT_ITEMS),
        help="Comma-separated list of managed config entries",
    )
    args = parser.parse_args(argv)
    items = [p.strip() for p in args.items.split(",") if p.strip()]
    sync_configs(args.os_configs, args.target_config, args.state_file, items)
    return 0


if __name__ == "__main__":
    sys.exit(main())
