//! `balo-venti` — Inhaltsadressierte Semantische Zeitmaschine (Plan 9 × BalonixOS).
//!
//! - Speichert unveränderbare Blobs unter `~/.local/share/balonix/venti/scores/<aa>/<sha256>`.
//! - Dedupliziert bit-exakt per SHA-256-Score und schützt gegen Bit-Rot (`verify`).
//! - Erzwingt Secret- und `BlackForbidden`-Schutz bei Aufnahme (`seal`) und
//!   nicht-überschreibende Hash-Prüfung bei Wiederherstellung (`restore`).

pub mod daemon;
pub mod semantic;

use crate::harness::layer5_safety::{state_io, SafetyCage, SafetyZone};
use crate::harness::layer6_talents::clipboard_vault::looks_like_secret;
use crate::harness::layer6_talents::schedule::now_epoch_secs;
use crate::plan9::crypto::sha256_hex;
use crate::plan9::plumber::TextEmbedder;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Component, Path, PathBuf};

const MAX_FILES_PER_SEAL: usize = 5_000;
const MAX_SINGLE_FILE_BYTES: u64 = 64 * 1024 * 1024;
const SECRET_SCAN_MAX_BYTES: usize = 256 * 1024;
const SUMMARY_MAX_CHARS: usize = 1_500;
const EMBED_INPUT_MAX_CHARS: usize = 900;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VentiEntry {
    pub rel_path: String,
    pub score: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VentiSnapshot {
    pub id: String,
    pub epoch: u64,
    pub label: String,
    pub root_path: String,
    pub tree_score: String,
    pub total_bytes: u64,
    pub new_blobs: usize,
    pub reused_blobs: usize,
    pub skipped_secrets: usize,
    pub entries: Vec<VentiEntry>,
    pub summary_text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub embedding: Option<Vec<f32>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VentiSnapshotMeta {
    pub id: String,
    pub epoch: u64,
    pub label: String,
    pub root_path: String,
    pub tree_score: String,
    pub file_count: usize,
    pub total_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VentiSealReport {
    pub id: String,
    pub label: String,
    pub tree_score: String,
    pub file_count: usize,
    pub total_bytes: u64,
    pub new_blobs: usize,
    pub reused_blobs: usize,
    pub skipped_secrets: usize,
    pub has_embedding: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VentiDiff {
    pub id_a: String,
    pub id_b: String,
    pub added: Vec<String>,
    pub removed: Vec<String>,
    pub modified: Vec<String>,
    pub unchanged: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VentiVerifyReport {
    pub checked_blobs: usize,
    pub ok_blobs: usize,
    pub corrupted: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VentiStoreStatus {
    pub root_dir: String,
    pub blob_count: usize,
    pub snapshot_count: usize,
    pub btrfs_roots: Vec<String>,
}

pub struct VentiStore {
    root_dir: PathBuf,
}

impl VentiStore {
    pub fn new(root_dir: impl Into<PathBuf>) -> Self {
        Self {
            root_dir: root_dir.into(),
        }
    }

    pub fn default_for_home(home_dir: &str) -> Self {
        Self::new(Path::new(home_dir).join(".local/share/balonix/venti"))
    }

    pub fn root_dir(&self) -> &Path {
        &self.root_dir
    }

    pub fn scores_dir(&self) -> PathBuf {
        self.root_dir.join("scores")
    }

    pub fn snapshots_dir(&self) -> PathBuf {
        self.root_dir.join("snapshots")
    }

    fn ensure_dirs(&self) -> Result<(), String> {
        for dir in [&self.root_dir, &self.scores_dir(), &self.snapshots_dir()] {
            fs::create_dir_all(dir)
                .map_err(|e| format!("Verzeichnis {} nicht anlegbar: {}", dir.display(), e))?;
            let _ = fs::set_permissions(dir, fs::Permissions::from_mode(0o700));
        }
        Ok(())
    }

    fn blob_path(&self, score: &str) -> Result<PathBuf, String> {
        if score.len() != 64 || !score.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(format!("Ungültiger SHA-256-Score »{}«.", score));
        }
        Ok(self.scores_dir().join(&score[..2]).join(score))
    }

    fn write_blob_if_missing(&self, score: &str, data: &[u8]) -> Result<bool, String> {
        let target = self.blob_path(score)?;
        if fs::symlink_metadata(&target).is_ok() {
            return Ok(false);
        }
        let parent = target
            .parent()
            .ok_or_else(|| "Ungültiger Blob-Speicherpfad.".to_string())?;
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        let _ = fs::set_permissions(parent, fs::Permissions::from_mode(0o700));

        // INV-S11: unique temp name + create_new + O_NOFOLLOW + sync_all + non-clobbering hard_link.
        let tmp = parent.join(format!(
            ".{}.tmp.{}_{}",
            score,
            std::process::id(),
            state_io::random_nonce_hex()
        ));
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
            .mode(0o600)
            .open(&tmp)
            .map_err(|e| e.to_string())?;
        if let Err(e) = f.write_all(data).and_then(|_| f.sync_all()) {
            let _ = fs::remove_file(&tmp);
            return Err(e.to_string());
        }
        drop(f);
        match fs::hard_link(&tmp, &target) {
            Ok(()) => {
                let _ = fs::remove_file(&tmp);
                Ok(true)
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                let _ = fs::remove_file(&tmp);
                Ok(false)
            }
            Err(_) => {
                // Fallback for filesystems without hardlink support: check once more before rename.
                if fs::symlink_metadata(&target).is_ok() {
                    let _ = fs::remove_file(&tmp);
                    Ok(false)
                } else {
                    let res = fs::rename(&tmp, &target).map_err(|e| e.to_string());
                    if res.is_err() {
                        let _ = fs::remove_file(&tmp);
                    }
                    res.map(|()| true)
                }
            }
        }
    }

    /// Discovers existing Btrfs snapshot roots on the host (read-only metadata).
    pub fn discover_btrfs_roots(home_dir: &str) -> Vec<String> {
        let mut candidates = vec![
            PathBuf::from("/.snapshots"),
            PathBuf::from("/home/.snapshots"),
        ];
        if !home_dir.is_empty() {
            candidates.push(Path::new(home_dir).join(".snapshots"));
            candidates.push(Path::new(home_dir).join("balonix-backups"));
        }
        candidates
            .into_iter()
            .filter(|p| p.is_dir())
            .map(|p| p.to_string_lossy().to_string())
            .collect()
    }

    pub fn status(&self, home_dir: &str) -> VentiStoreStatus {
        let mut blob_count = 0usize;
        if let Ok(prefixes) = fs::read_dir(self.scores_dir()) {
            for prefix in prefixes.flatten() {
                if prefix.path().is_dir() {
                    if let Ok(files) = fs::read_dir(prefix.path()) {
                        blob_count += files.flatten().filter(|f| f.path().is_file()).count();
                    }
                }
            }
        }
        let snapshot_count = fs::read_dir(self.snapshots_dir())
            .map(|rd| {
                rd.flatten()
                    .filter(|e| e.path().extension().and_then(|s| s.to_str()) == Some("json"))
                    .count()
            })
            .unwrap_or(0);

        VentiStoreStatus {
            root_dir: self.root_dir.to_string_lossy().to_string(),
            blob_count,
            snapshot_count,
            btrfs_roots: Self::discover_btrfs_roots(home_dir),
        }
    }

    /// Seals a file or directory tree into immutable content-addressed blobs and a snapshot.
    pub fn seal(
        &self,
        target: &Path,
        label: &str,
        embedder: Option<&dyn TextEmbedder>,
    ) -> Result<VentiSealReport, String> {
        if target
            .components()
            .any(|c| matches!(c, Component::ParentDir))
        {
            return Err("Pfad-Traversal (`..`) ist in Venti blockiert.".to_string());
        }
        let target_str = target.to_string_lossy();
        if SafetyCage::classify_path_zone(&target_str) == SafetyZone::BlackForbidden
            || SafetyCage::is_sensitive_user_path(&target_str)
        {
            return Err("Sicherheits-Grenze: Geschützter Secret- oder Plattform-Pfad darf nicht versiegelt werden.".to_string());
        }

        let meta = fs::symlink_metadata(target)
            .map_err(|_| format!("Zielpfad existiert nicht: {}", target.display()))?;
        if meta.file_type().is_symlink() {
            return Err("Symlinks werden von Venti nicht direkt versiegelt.".to_string());
        }

        self.ensure_dirs()?;

        let mut files: Vec<(String, PathBuf)> = Vec::new();
        if meta.is_file() {
            let rel = target
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("file")
                .to_string();
            files.push((rel, target.to_path_buf()));
        } else if meta.is_dir() {
            collect_files_sorted(target, target, &mut files)?;
        } else {
            return Err("Ziel muss eine reguläre Datei oder ein Verzeichnis sein.".to_string());
        }

        files.sort_by(|a, b| a.0.cmp(&b.0));

        let mut entries = Vec::new();
        let mut total_bytes = 0u64;
        let mut new_blobs = 0usize;
        let mut reused_blobs = 0usize;
        let mut skipped_secrets = 0usize;
        let mut summary_parts = Vec::new();
        let mut summary_len = 0usize;
        let mut tree_manifest = String::new();

        for (rel_path, abs_path) in files {
            let abs_str = abs_path.to_string_lossy();
            if SafetyCage::classify_path_zone(&abs_str) == SafetyZone::BlackForbidden
                || SafetyCage::is_sensitive_user_path(&abs_str)
            {
                skipped_secrets += 1;
                continue;
            }
            let Ok(fmeta) = fs::symlink_metadata(&abs_path) else {
                continue;
            };
            if fmeta.file_type().is_symlink()
                || !fmeta.is_file()
                || fmeta.len() > MAX_SINGLE_FILE_BYTES
            {
                continue;
            }
            let Ok(bytes) = fs::read(&abs_path) else {
                continue;
            };

            if bytes.len() <= SECRET_SCAN_MAX_BYTES {
                if let Ok(text) = std::str::from_utf8(&bytes) {
                    if looks_like_secret(text) {
                        skipped_secrets += 1;
                        continue;
                    }
                    if summary_len < SUMMARY_MAX_CHARS {
                        let snippet: String = text
                            .split_whitespace()
                            .take(40)
                            .collect::<Vec<_>>()
                            .join(" ");
                        if !snippet.is_empty() {
                            let piece = format!("{}: {}", rel_path, snippet);
                            summary_len += piece.len();
                            summary_parts.push(piece);
                        }
                    }
                }
            }
            if summary_len < SUMMARY_MAX_CHARS
                && !summary_parts.iter().any(|p| p.starts_with(&rel_path))
            {
                summary_len += rel_path.len();
                summary_parts.push(rel_path.clone());
            }

            let score = sha256_hex(&bytes);
            if self.write_blob_if_missing(&score, &bytes)? {
                new_blobs += 1;
            } else {
                reused_blobs += 1;
            }

            let size_bytes = bytes.len() as u64;
            total_bytes += size_bytes;
            tree_manifest.push_str(&format!("{}:{}\n", rel_path, score));
            entries.push(VentiEntry {
                rel_path,
                score,
                size_bytes,
            });
        }

        let tree_score = sha256_hex(tree_manifest.as_bytes());
        let epoch = now_epoch_secs();
        let clean_label = if label.trim().is_empty() {
            target
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("snapshot")
                .to_string()
        } else {
            label.trim().to_string()
        };

        let summary_joined = summary_parts.join(" | ");
        let summary_text: String = summary_joined.chars().take(SUMMARY_MAX_CHARS).collect();

        let embed_raw = format!("{} | {} | {}", clean_label, target.display(), summary_text);
        let embed_input: String = embed_raw.chars().take(EMBED_INPUT_MAX_CHARS).collect();
        let embedding = embedder.and_then(|e| e.embed(&embed_input).ok());
        let has_embedding = embedding.is_some();

        // INV-S11: atomically claim snapshot ID via `create_new` before atomic JSON replacement.
        let (snap_id, snap_path) = self.reserve_snapshot_slot(epoch, &tree_score)?;
        let snapshot = VentiSnapshot {
            id: snap_id.clone(),
            epoch,
            label: clean_label.clone(),
            root_path: target.to_string_lossy().to_string(),
            tree_score: tree_score.clone(),
            total_bytes,
            new_blobs,
            reused_blobs,
            skipped_secrets,
            entries,
            summary_text,
            embedding,
        };

        let json = serde_json::to_string_pretty(&snapshot).map_err(|e| {
            let _ = fs::remove_file(&snap_path);
            e.to_string()
        })?;
        if let Err(e) = state_io::atomic_write_private(&snap_path, format!("{}\n", json).as_bytes())
        {
            let _ = fs::remove_file(&snap_path);
            return Err(e);
        }

        Ok(VentiSealReport {
            id: snap_id,
            label: clean_label,
            tree_score,
            file_count: snapshot.entries.len(),
            total_bytes,
            new_blobs,
            reused_blobs,
            skipped_secrets,
            has_embedding,
        })
    }

    fn reserve_snapshot_slot(
        &self,
        epoch: u64,
        tree_score: &str,
    ) -> Result<(String, PathBuf), String> {
        let base = format!("v-{}-{}", epoch, &tree_score[..8]);
        let try_claim = |id: String| -> Result<Option<(String, PathBuf)>, String> {
            let path = self.snapshots_dir().join(format!("{}.json", id));
            match OpenOptions::new()
                .write(true)
                .create_new(true)
                .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
                .mode(0o600)
                .open(&path)
            {
                Ok(_) => Ok(Some((id, path))),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(None),
                Err(e) => Err(format!("Snapshot-ID nicht reservierbar: {}", e)),
            }
        };
        if let Some(slot) = try_claim(base.clone())? {
            return Ok(slot);
        }
        for idx in 1..1000 {
            if let Some(slot) = try_claim(format!("{}-{}", base, idx))? {
                return Ok(slot);
            }
        }
        try_claim(format!("{}-{}", base, state_io::random_nonce_hex()))?
            .ok_or_else(|| "Konnte keine eindeutige Snapshot-ID reservieren.".to_string())
    }

    pub fn load_snapshot(&self, id: &str) -> Result<VentiSnapshot, String> {
        let clean = id.trim();
        if clean.is_empty() || clean.contains('/') || clean.contains('\\') || clean.contains("..") {
            return Err("Ungültige Snapshot-ID.".to_string());
        }
        let path = self.snapshots_dir().join(format!("{}.json", clean));
        let raw = fs::read_to_string(&path)
            .map_err(|_| format!("Snapshot »{}« nicht gefunden.", clean))?;
        serde_json::from_str(&raw).map_err(|e| format!("Snapshot-JSON beschädigt: {}", e))
    }

    pub fn load_all_snapshots(&self) -> Vec<VentiSnapshot> {
        let Ok(rd) = fs::read_dir(self.snapshots_dir()) else {
            return Vec::new();
        };
        let mut snaps = Vec::new();
        for entry in rd.flatten() {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) != Some("json") {
                continue;
            }
            if let Ok(raw) = fs::read_to_string(&path) {
                if let Ok(snap) = serde_json::from_str::<VentiSnapshot>(&raw) {
                    snaps.push(snap);
                }
            }
        }
        snaps.sort_by(|a, b| b.epoch.cmp(&a.epoch).then_with(|| b.id.cmp(&a.id)));
        snaps
    }

    pub fn list(&self, limit: usize) -> Vec<VentiSnapshotMeta> {
        self.load_all_snapshots()
            .into_iter()
            .take(limit.clamp(1, 100))
            .map(|s| VentiSnapshotMeta {
                id: s.id,
                epoch: s.epoch,
                label: s.label,
                root_path: s.root_path,
                tree_score: s.tree_score,
                file_count: s.entries.len(),
                total_bytes: s.total_bytes,
            })
            .collect()
    }

    pub fn diff(&self, id_a: &str, id_b: &str) -> Result<VentiDiff, String> {
        let a = self.load_snapshot(id_a)?;
        let b = self.load_snapshot(id_b)?;
        let map_a: BTreeMap<&str, &str> = a
            .entries
            .iter()
            .map(|e| (e.rel_path.as_str(), e.score.as_str()))
            .collect();
        let map_b: BTreeMap<&str, &str> = b
            .entries
            .iter()
            .map(|e| (e.rel_path.as_str(), e.score.as_str()))
            .collect();

        let mut added = Vec::new();
        let mut removed = Vec::new();
        let mut modified = Vec::new();
        let mut unchanged = 0usize;

        for (path, score_b) in &map_b {
            match map_a.get(path) {
                None => added.push((*path).to_string()),
                Some(score_a) if score_a != score_b => modified.push((*path).to_string()),
                Some(_) => unchanged += 1,
            }
        }
        for path in map_a.keys() {
            if !map_b.contains_key(path) {
                removed.push((*path).to_string());
            }
        }

        Ok(VentiDiff {
            id_a: a.id,
            id_b: b.id,
            added,
            removed,
            modified,
            unchanged,
        })
    }

    pub fn verify(&self) -> Result<VentiVerifyReport, String> {
        let mut checked_blobs = 0usize;
        let mut ok_blobs = 0usize;
        let mut corrupted = Vec::new();

        let Ok(prefixes) = fs::read_dir(self.scores_dir()) else {
            return Ok(VentiVerifyReport {
                checked_blobs: 0,
                ok_blobs: 0,
                corrupted: Vec::new(),
            });
        };

        for prefix in prefixes.flatten() {
            if !prefix.path().is_dir() {
                continue;
            }
            let Ok(files) = fs::read_dir(prefix.path()) else {
                continue;
            };
            for file in files.flatten() {
                let p = file.path();
                if !p.is_file() {
                    continue;
                }
                let Some(expected) = p.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                if expected.contains(".tmp.") {
                    continue;
                }
                checked_blobs += 1;
                match fs::read(&p) {
                    Ok(bytes) if sha256_hex(&bytes) == expected => ok_blobs += 1,
                    _ => corrupted.push(expected.to_string()),
                }
            }
        }

        Ok(VentiVerifyReport {
            checked_blobs,
            ok_blobs,
            corrupted,
        })
    }

    /// Restores one file from `snap_id` to `target_dir` non-clobbering after SHA-256 verification.
    pub fn restore(
        &self,
        snap_id: &str,
        rel_path: &str,
        target_dir: &Path,
    ) -> Result<PathBuf, String> {
        let rel_trimmed = rel_path.trim();
        if rel_trimmed.is_empty()
            || Path::new(rel_trimmed)
                .components()
                .any(|c| matches!(c, Component::ParentDir))
        {
            return Err("Ungültiger Dateipfad im Snapshot.".to_string());
        }
        let target_str = target_dir.to_string_lossy();
        if target_dir
            .components()
            .any(|c| matches!(c, Component::ParentDir))
            || SafetyCage::classify_path_zone(&target_str) == SafetyZone::BlackForbidden
            || SafetyCage::is_sensitive_user_path(&target_str)
        {
            return Err("Zielordner ist blockiert oder ungültig.".to_string());
        }
        if !target_dir.is_dir() {
            return Err(format!(
                "Zielordner existiert nicht: {}",
                target_dir.display()
            ));
        }
        let canon_target_dir = fs::canonicalize(target_dir)
            .map_err(|e| format!("Zielordner konnte nicht aufgelöst werden: {}", e))?;
        let canon_dir_str = canon_target_dir.to_string_lossy();
        if SafetyCage::classify_path_zone(&canon_dir_str) == SafetyZone::BlackForbidden
            || SafetyCage::is_sensitive_user_path(&canon_dir_str)
        {
            return Err("Zielordner verweist auf einen geschützten Pfad.".to_string());
        }

        let snap = self.load_snapshot(snap_id)?;
        let entry = snap
            .entries
            .iter()
            .find(|e| e.rel_path == rel_trimmed)
            .ok_or_else(|| format!("Datei »{}« nicht im Snapshot »{}«.", rel_trimmed, snap_id))?;

        let blob = self.blob_path(&entry.score)?;
        let bytes =
            fs::read(&blob).map_err(|e| format!("Content-Blob {} fehlt: {}", entry.score, e))?;
        if sha256_hex(&bytes) != entry.score {
            return Err(format!(
                "Integritätsfehler (Bit-Rot) bei Blob {} — Wiederherstellung abgebrochen.",
                entry.score
            ));
        }

        let file_name = Path::new(&entry.rel_path);
        let stem = file_name
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "restored".to_string());
        let ext = file_name
            .extension()
            .map(|e| e.to_string_lossy().to_string())
            .unwrap_or_default();

        // INV-F03: truly non-clobbering, symlink-safe restore via `create_new(true)` + `O_NOFOLLOW`.
        let mut created: Option<(PathBuf, fs::File)> = None;
        for attempt in 0..10_000usize {
            let suffix = if attempt == 0 {
                String::new()
            } else {
                format!("_{}", attempt)
            };
            let name = if ext.is_empty() {
                format!("{}_restored{}", stem, suffix)
            } else {
                format!("{}_restored{}.{}", stem, suffix, ext)
            };
            let candidate = canon_target_dir.join(name);
            match OpenOptions::new()
                .write(true)
                .create_new(true)
                .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
                .mode(0o600)
                .open(&candidate)
            {
                Ok(f) => {
                    created = Some((candidate, f));
                    break;
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(format!("Schreibfehler: {}", e)),
            }
        }
        let (out_path, mut out_file) = created.ok_or_else(|| {
            "Kein freier Zieldateiname für Wiederherstellung gefunden.".to_string()
        })?;
        if let Err(e) = out_file.write_all(&bytes).and_then(|_| out_file.sync_all()) {
            let _ = fs::remove_file(&out_path);
            return Err(format!("Schreibfehler: {}", e));
        }
        Ok(out_path)
    }
}

fn collect_files_sorted(
    root: &Path,
    current: &Path,
    out: &mut Vec<(String, PathBuf)>,
) -> Result<(), String> {
    let rd = fs::read_dir(current)
        .map_err(|e| format!("Ordner {} nicht lesbar: {}", current.display(), e))?;
    let mut children: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
    children.sort();

    for path in children {
        if out.len() >= MAX_FILES_PER_SEAL {
            break;
        }
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if name == ".git" || name == "target" || name == "node_modules" {
            continue;
        }
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            collect_files_sorted(root, &path, out)?;
        } else if meta.is_file() {
            let rel = path
                .strip_prefix(root)
                .map(|p| p.to_string_lossy().replace('\\', "/"))
                .unwrap_or_else(|_| name.to_string());
            out.push((rel, path));
        }
    }
    Ok(())
}
