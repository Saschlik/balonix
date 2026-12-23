//! Precomputed `intent-index.f32` catalog vector index loader & matcher.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

use super::{SemanticDecision, CATALOG_DIRECT_FLOOR, CATALOG_TIE_MARGIN};
use crate::harness::layer2_runtime::ComputeRuntimeManager;
use crate::harness::layer4_intent::vector_head::{center_and_normalize, VectorHead};
use crate::harness::{resolve_balonix_root, sha256_hex};

/// Self-contained zero-argument green settings actions verified in
/// `scripts/desktop_apps/settings_modules/actions.py`.
/// This is an ABI/safety allowlist (no dynamic parameters needed), not an open-class phrase list.
pub(super) const SAFE_ZERO_ARG_CATALOG_ACTIONS: &[&str] = &[
    "audio_cycle_sink",
    "audio_cycle_source",
    "audio_toggle_mic_mute",
    "audio_toggle_mute",
    "bluetooth_scan",
    "calendar_sync_now",
    "display_toggle_nightlight",
    "network_rescan_wifi",
    "network_toggle_bluetooth",
    "network_toggle_wifi",
    "niri_anim_toggle",
    "niri_blur_toggle",
    "niri_toggle_focus_ring",
    "niri_toggle_shadows",
    "niri_toggle_skip_overlay",
    "notes_sync_now",
    "notify_test",
    "security_secret_scan",
    "theme_toggle",
];

#[derive(Debug, Clone)]
pub struct CatalogItemVector {
    pub id: String,
    pub unit_vec: Vec<f32>,
}

#[derive(Debug, Clone)]
pub struct CatalogEntryMeta {
    pub zone: String,
    pub title_de: String,
}

#[derive(Debug, Clone)]
pub struct CatalogVectorIndex {
    pub items: Vec<CatalogItemVector>,
    pub meta: HashMap<String, CatalogEntryMeta>,
    /// Optional `catalog_mean.f32` mean vector for anisotropy mean-centering in raw cosine mode.
    pub mean_vec: Option<Vec<f32>>,
}

struct CachedCatalog {
    source_bin: PathBuf,
    bin_mtime: SystemTime,
    bin_len: u64,
    catalog_path: Option<PathBuf>,
    catalog_mtime: Option<SystemTime>,
    catalog_len: Option<u64>,
    mean_mtime: Option<SystemTime>,
    mean_len: Option<u64>,
    head_sha256: Option<String>,
    index: Arc<CatalogVectorIndex>,
}

fn catalog_cache() -> &'static Mutex<Option<CachedCatalog>> {
    static CACHE: OnceLock<Mutex<Option<CachedCatalog>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

fn catalog_rebuild_attempted() -> &'static Mutex<HashSet<String>> {
    static ATTEMPTED: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    ATTEMPTED.get_or_init(|| Mutex::new(HashSet::new()))
}

#[derive(Deserialize, Serialize)]
pub(super) struct IndexMetaFile {
    #[serde(default)]
    pub(super) version: u32,
    pub(super) dim: usize,
    pub(super) count: usize,
    #[serde(default)]
    pub(super) source: String,
    #[serde(default)]
    pub(super) catalog_sha256: Option<String>,
    #[serde(default)]
    pub(super) bin_sha256: Option<String>,
    pub(super) items: Vec<IndexItemMeta>,
}

#[derive(Deserialize, Serialize)]
pub(super) struct IndexItemMeta {
    pub(super) id: String,
    #[serde(default)]
    pub(super) text: String,
}

#[derive(Deserialize)]
struct CatalogFile {
    entries: Vec<CatalogFileEntry>,
}

#[derive(Deserialize)]
struct CatalogFileEntry {
    id: String,
    #[serde(default)]
    zone: String,
    #[allow(dead_code)]
    #[serde(default)]
    domain: String,
    #[serde(default)]
    title: CatalogTitle,
    #[serde(default)]
    phrases: Vec<String>,
}

#[derive(Deserialize, Default)]
struct CatalogTitle {
    #[serde(default)]
    de: String,
    #[serde(default)]
    en: String,
}

const SYSTEM_CATALOG_PATH: &str = "/etc/balonixos/catalog.json";
const SYSTEM_INDEX_DIR: &str = "/etc/balonixos";

fn user_generated_index_dir(home_dir: &str) -> PathBuf {
    let base = std::env::var("XDG_DATA_HOME")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(home_dir).join(".local/share"));
    base.join("balonix/state/generated")
}

/// Resolves the active `catalog.json` path (local repo override first, then declarative `/etc/balonixos/catalog.json`).
fn resolve_catalog_path(home_dir: &str) -> Option<PathBuf> {
    let repo_cat = resolve_balonix_root(home_dir).join("state/generated/catalog.json");
    if repo_cat.exists() {
        return Some(repo_cat);
    }
    let sys_cat = PathBuf::from(SYSTEM_CATALOG_PATH);
    if sys_cat.exists() {
        return Some(sys_cat);
    }
    None
}

/// Ordered candidate directories for `intent-index.{json,f32}` (immutable store first):
/// 1. Declarative read-only NixOS system bundle (`/etc/balonixos`, root-owned in `/nix/store`)
/// 2. Tracked distro default inside repo (`<repo>/system/llm-agent/data`)
/// 3. Local repo write-fence (`<repo>/state/generated`, e.g. local dev catalog edits)
/// 4. User self-healed cache (`~/.local/share/balonix/state/generated`, fallback only)
///
/// Security rationale: prioritizing the read-only `/nix/store` bundle ensures user-space
/// malware cannot shadow a hash-verified system index via writable cache directories.
fn candidate_index_dirs(home_dir: &str) -> Vec<PathBuf> {
    let root = resolve_balonix_root(home_dir);
    let mut dirs = Vec::with_capacity(4);
    dirs.push(PathBuf::from(SYSTEM_INDEX_DIR));
    dirs.push(root.join("system/llm-agent/data"));
    dirs.push(root.join("state/generated"));
    if !home_dir.is_empty() {
        dirs.push(user_generated_index_dir(home_dir));
    }
    dirs
}

fn catalog_entry_texts(entry: &CatalogFileEntry) -> Vec<String> {
    let mut texts = Vec::new();
    for t in [entry.title.de.trim(), entry.title.en.trim()] {
        if !t.is_empty() {
            texts.push(t.to_string());
        }
    }
    for p in &entry.phrases {
        let p = p.trim();
        if !p.is_empty() {
            texts.push(p.to_string());
        }
    }
    texts
}

/// Non-blocking self-healing auto-rebuild for `intent-index.{f32,json}` into
/// `$XDG_DATA_HOME/balonix/state/generated/` whenever no prebuilt index matches
/// the active `catalog.json` SHA-256 (e.g. fresh install or local catalog update).
fn maybe_trigger_catalog_index_rebuild(
    home_dir: &str,
    catalog_path: PathBuf,
    catalog_bytes: Vec<u8>,
    catalog_sha256: String,
) {
    if home_dir.is_empty() || std::env::var_os("BALONIX_DISABLE_INDEX_AUTOREBUILD").is_some() {
        return;
    }
    if let Ok(mut attempted) = catalog_rebuild_attempted().lock() {
        if !attempted.insert(catalog_sha256.clone()) {
            return;
        }
    } else {
        return;
    }

    let home = home_dir.to_string();
    let _ = std::thread::Builder::new()
        .name("balonix-intent-index-rebuild".to_string())
        .spawn(move || {
            let Ok(cat) = serde_json::from_slice::<CatalogFile>(&catalog_bytes) else {
                return;
            };
            let mut items: Vec<(String, String)> = Vec::new();
            for entry in &cat.entries {
                for text in catalog_entry_texts(entry) {
                    items.push((entry.id.clone(), text));
                }
            }
            if items.is_empty() {
                return;
            }
            let runtime = ComputeRuntimeManager::new(Default::default());
            let texts: Vec<String> = items.iter().map(|(_, t)| t.clone()).collect();
            let Ok(vectors) = runtime.embed_texts(&home, &texts) else {
                // Embedding worker offline/standby — allow retry later in this process.
                if let Ok(mut attempted) = catalog_rebuild_attempted().lock() {
                    attempted.remove(&catalog_sha256);
                }
                return;
            };
            let Some(dim) = vectors.first().map(|v| v.len()).filter(|&d| d > 0) else {
                return;
            };
            if vectors.len() != items.len() || vectors.iter().any(|v| v.len() != dim) {
                return;
            }

            let mut raw_bytes = Vec::with_capacity(items.len() * dim * 4);
            for v in &vectors {
                for &f in v {
                    raw_bytes.extend_from_slice(&f.to_le_bytes());
                }
            }
            let bin_sha256 = sha256_hex(&raw_bytes);

            let out_dir = user_generated_index_dir(&home);
            if fs::create_dir_all(&out_dir).is_err() {
                return;
            }
            let bin_path = out_dir.join("intent-index.f32");
            let meta_path = out_dir.join("intent-index.json");
            let bin_tmp = out_dir.join("intent-index.f32.tmp");
            let meta_tmp = out_dir.join("intent-index.json.tmp");

            let meta_payload = IndexMetaFile {
                version: 2,
                dim,
                count: items.len(),
                source: catalog_path.to_string_lossy().to_string(),
                catalog_sha256: Some(catalog_sha256),
                bin_sha256: Some(bin_sha256),
                items: items
                    .into_iter()
                    .map(|(id, text)| IndexItemMeta { id, text })
                    .collect(),
            };
            let Ok(meta_json) = serde_json::to_string_pretty(&meta_payload) else {
                return;
            };

            if fs::write(&bin_tmp, &raw_bytes).is_ok()
                && fs::rename(&bin_tmp, &bin_path).is_ok()
                && fs::write(&meta_tmp, format!("{}\n", meta_json)).is_ok()
                && fs::rename(&meta_tmp, &meta_path).is_ok()
            {
                if let Ok(mut cache) = catalog_cache().lock() {
                    *cache = None;
                }
            }
        });
}

fn try_load_mean_vector(dir: &Path, dim: usize) -> Option<(Vec<f32>, SystemTime, u64)> {
    let mean_path = dir.join("catalog_mean.f32");
    let meta = fs::metadata(&mean_path).ok()?;
    let mtime = meta.modified().ok()?;
    let len = meta.len();
    let expected_bytes = dim.checked_mul(4)?;
    if len != expected_bytes as u64 {
        return None;
    }
    let bytes = fs::read(&mean_path).ok()?;
    if bytes.len() != expected_bytes {
        return None;
    }
    let mut vec = Vec::with_capacity(dim);
    for &chunk in bytes.as_chunks::<4>().0 {
        let v = f32::from_le_bytes(chunk);
        if !v.is_finite() {
            return None;
        }
        vec.push(v);
    }
    Some((vec, mtime, len))
}

fn dir_mean_stamp(dir: &Path) -> (Option<SystemTime>, Option<u64>) {
    fs::metadata(dir.join("catalog_mean.f32"))
        .ok()
        .map(|m| (m.modified().ok(), Some(m.len())))
        .unwrap_or((None, None))
}

type LoadedIndexTuple = (
    PathBuf,
    SystemTime,
    u64,
    Option<SystemTime>,
    Option<u64>,
    Vec<CatalogItemVector>,
    Option<Vec<f32>>,
);

#[cfg(test)]
pub(super) fn try_load_index_from_dir(
    dir: &Path,
    expected_catalog_sha256: Option<&str>,
    require_hash_match: bool,
) -> Option<(PathBuf, SystemTime, Vec<CatalogItemVector>)> {
    let (bin_path, mtime, _, _, _, items, _) =
        try_load_index_from_dir_with_mode(dir, expected_catalog_sha256, require_hash_match, None)?;
    Some((bin_path, mtime, items))
}

fn try_load_index_from_dir_with_mode(
    dir: &Path,
    expected_catalog_sha256: Option<&str>,
    require_hash_match: bool,
    head: Option<&VectorHead>,
) -> Option<LoadedIndexTuple> {
    let meta_path = dir.join("intent-index.json");
    let bin_path = dir.join("intent-index.f32");
    let bin_meta = fs::metadata(&bin_path).ok()?;
    let mtime = bin_meta.modified().ok()?;
    let bin_len = bin_meta.len();

    let meta_raw = fs::read_to_string(&meta_path).ok()?;
    let meta_file: IndexMetaFile = serde_json::from_str(&meta_raw).ok()?;
    if meta_file.dim == 0 || meta_file.items.len() != meta_file.count {
        return None;
    }

    if let Some(expected_sha) = expected_catalog_sha256 {
        match meta_file.catalog_sha256.as_deref() {
            Some(recorded) if recorded == expected_sha => {}
            Some(_) => return None,
            None if require_hash_match => return None,
            None => {}
        }
    }

    let bytes = fs::read(&bin_path).ok()?;
    let expected_bytes = meta_file.count.checked_mul(meta_file.dim)?.checked_mul(4)?;
    if bytes.len() != expected_bytes {
        return None;
    }

    if let Some(expected_bin_sha) = meta_file.bin_sha256.as_deref() {
        if sha256_hex(&bytes) != expected_bin_sha {
            return None;
        }
    }

    let (mean_vec, mean_mtime, mean_len) = if head.is_none() {
        match try_load_mean_vector(dir, meta_file.dim) {
            Some((mv, mt, ml)) => (Some(mv), Some(mt), Some(ml)),
            None => (None, None, None),
        }
    } else {
        let (mt, ml) = dir_mean_stamp(dir);
        (None, mt, ml)
    };

    let mut items = Vec::with_capacity(meta_file.count);
    for (idx, item) in meta_file.items.into_iter().enumerate() {
        let start = idx * meta_file.dim * 4;
        let mut raw_vec = Vec::with_capacity(meta_file.dim);
        for &chunk in bytes[start..start + meta_file.dim * 4].as_chunks::<4>().0 {
            raw_vec.push(f32::from_le_bytes(chunk));
        }
        let unit_vec = if let Some(h) = head {
            h.project(&raw_vec)?
        } else if let Some(mu) = mean_vec.as_deref() {
            center_and_normalize(&raw_vec, mu).or_else(|| normalize_unit(&raw_vec))?
        } else {
            normalize_unit(&raw_vec)?
        };
        items.push(CatalogItemVector {
            id: item.id,
            unit_vec,
        });
    }

    Some((
        bin_path, mtime, bin_len, mean_mtime, mean_len, items, mean_vec,
    ))
}

pub(super) fn load_catalog_index_for_head(
    home_dir: &str,
    head: Option<&VectorHead>,
) -> Option<Arc<CatalogVectorIndex>> {
    let catalog_path = resolve_catalog_path(home_dir);
    let (catalog_mtime, catalog_len) = catalog_path
        .as_ref()
        .and_then(|p| fs::metadata(p).ok())
        .map(|m| (m.modified().ok(), Some(m.len())))
        .unwrap_or((None, None));
    let head_sha = head.map(|h| h.weights_sha256.clone());

    // Fast path: check mtime+size stamps ONLY — never re-read, re-hash, or clone 1.2 MB.
    if let Ok(guard) = catalog_cache().lock() {
        if let Some(cached) = guard.as_ref() {
            if cached.catalog_path == catalog_path
                && cached.catalog_mtime == catalog_mtime
                && cached.catalog_len == catalog_len
                && cached.head_sha256 == head_sha
            {
                if let Ok(bin_meta) = fs::metadata(&cached.source_bin) {
                    let cur_mean = cached
                        .source_bin
                        .parent()
                        .map(dir_mean_stamp)
                        .unwrap_or((None, None));
                    if bin_meta.modified().ok() == Some(cached.bin_mtime)
                        && bin_meta.len() == cached.bin_len
                        && (head.is_some() || cur_mean == (cached.mean_mtime, cached.mean_len))
                    {
                        return Some(Arc::clone(&cached.index));
                    }
                }
            }
        }
    }

    let catalog_bytes = catalog_path.as_ref().and_then(|p| fs::read(p).ok());
    let catalog_sha256 = catalog_bytes.as_deref().map(sha256_hex);
    let dirs = candidate_index_dirs(home_dir);

    // Pass 1: strict SHA-256 match against active catalog.json across all distro/user dirs.
    let mut loaded = None;
    for dir in &dirs {
        if let Some(found) =
            try_load_index_from_dir_with_mode(dir, catalog_sha256.as_deref(), true, head)
        {
            loaded = Some((found, true));
            break;
        }
    }

    // Pass 2: if no hash-verified index exists yet, trigger non-blocking self-healing rebuild
    // and accept a legacy (pre-v2 without catalog_sha256) index as transitional fallback.
    if loaded.is_none() {
        if let (Some(cat_path), Some(cat_bytes), Some(cat_sha)) = (
            catalog_path.clone(),
            catalog_bytes.clone(),
            catalog_sha256.clone(),
        ) {
            maybe_trigger_catalog_index_rebuild(home_dir, cat_path, cat_bytes, cat_sha);
        }
        for dir in &dirs {
            if let Some(found) =
                try_load_index_from_dir_with_mode(dir, catalog_sha256.as_deref(), false, head)
            {
                loaded = Some((found, false));
                break;
            }
        }
    }

    let ((source_bin, bin_mtime, bin_len, mean_mtime, mean_len, items, mean_vec), _verified) =
        loaded?;

    let mut entry_meta = HashMap::new();
    if let Some(cat_bytes) = catalog_bytes.as_deref() {
        if let Ok(cat) = serde_json::from_slice::<CatalogFile>(cat_bytes) {
            for e in cat.entries {
                let title_de = if !e.title.de.trim().is_empty() {
                    e.title.de
                } else if !e.title.en.trim().is_empty() {
                    e.title.en
                } else {
                    e.id.clone()
                };
                entry_meta.insert(
                    e.id,
                    CatalogEntryMeta {
                        zone: e.zone,
                        title_de,
                    },
                );
            }
        }
    }

    let index = Arc::new(CatalogVectorIndex {
        items,
        meta: entry_meta,
        mean_vec,
    });
    if let Ok(mut guard) = catalog_cache().lock() {
        *guard = Some(CachedCatalog {
            source_bin,
            bin_mtime,
            bin_len,
            catalog_path,
            catalog_mtime,
            catalog_len,
            mean_mtime,
            mean_len,
            head_sha256: head_sha,
            index: Arc::clone(&index),
        });
    }
    Some(index)
}

fn normalize_unit(v: &[f32]) -> Option<Vec<f32>> {
    let norm_sq: f32 = v.iter().map(|x| x * x).sum();
    let norm = norm_sq.sqrt();
    if norm == 0.0 || v.is_empty() {
        return None;
    }
    Some(v.iter().map(|x| x / norm).collect())
}

pub(super) fn is_safe_green_catalog_action(action_id: &str, index: &CatalogVectorIndex) -> bool {
    if !SAFE_ZERO_ARG_CATALOG_ACTIONS.contains(&action_id) {
        return false;
    }
    index.meta.get(action_id).is_some_and(|m| m.zone == "green")
}

/// Test-/Gate-Helfer: jeder Allowlist-Eintrag muss im Katalog grün existieren.
#[cfg(test)]
pub(super) fn allowlist_entry_is_green(action_id: &str, index: &CatalogVectorIndex) -> bool {
    is_safe_green_catalog_action(action_id, index)
}

/// Scores a query vector against the precomputed `intent-index.f32` catalog vectors.
/// Pure function so it can be unit-tested without filesystem or network dependencies.
pub fn match_catalog_vectors(
    query_vec: &[f32],
    index: &CatalogVectorIndex,
) -> Option<SemanticDecision> {
    match_catalog_vectors_with_thresholds(
        query_vec,
        index,
        CATALOG_DIRECT_FLOOR,
        CATALOG_TIE_MARGIN,
    )
}

/// Returns the top-`k` unique catalog candidates as `(action_id, doc_text)` pairs for Stage-2 reranking.
pub fn top_catalog_candidates_for_rerank(
    query_vec: &[f32],
    index: &CatalogVectorIndex,
    k: usize,
) -> Vec<(String, String)> {
    let q_unit = match index.mean_vec.as_deref() {
        Some(mu) if mu.len() == query_vec.len() => match center_and_normalize(query_vec, mu) {
            Some(v) => v,
            None => return Vec::new(),
        },
        _ => match normalize_unit(query_vec) {
            Some(v) => v,
            None => return Vec::new(),
        },
    };
    let mut best_by_id: HashMap<&str, f32> = HashMap::new();
    for item in &index.items {
        if item.unit_vec.len() != q_unit.len() {
            continue;
        }
        let dot: f32 = q_unit
            .iter()
            .zip(item.unit_vec.iter())
            .map(|(a, b)| a * b)
            .sum();
        let entry = best_by_id
            .entry(item.id.as_str())
            .or_insert(f32::NEG_INFINITY);
        if dot > *entry {
            *entry = dot;
        }
    }
    let mut ranked: Vec<(&str, f32)> = best_by_id.into_iter().collect();
    ranked.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    ranked
        .into_iter()
        .take(k)
        .map(|(id, _)| {
            let doc = index
                .meta
                .get(id)
                .map(|m| m.title_de.clone())
                .filter(|t| !t.trim().is_empty())
                .unwrap_or_else(|| id.to_string());
            (id.to_string(), doc)
        })
        .collect()
}

/// Scores a query vector using explicit calibrated thresholds (used by active Vector-Head).
/// When `index.mean_vec` is present (`catalog_mean.f32`), subtracts `mu` and L2-normalizes query.
pub fn match_catalog_vectors_with_thresholds(
    query_vec: &[f32],
    index: &CatalogVectorIndex,
    direct_floor: f32,
    tie_margin: f32,
) -> Option<SemanticDecision> {
    let q_unit = match index.mean_vec.as_deref() {
        Some(mu) if mu.len() == query_vec.len() => center_and_normalize(query_vec, mu)?,
        _ => normalize_unit(query_vec)?,
    };
    let mut best_by_id: HashMap<&str, f32> = HashMap::new();
    for item in &index.items {
        if item.unit_vec.len() != q_unit.len() {
            continue;
        }
        let dot: f32 = q_unit
            .iter()
            .zip(item.unit_vec.iter())
            .map(|(a, b)| a * b)
            .sum();
        let entry = best_by_id
            .entry(item.id.as_str())
            .or_insert(f32::NEG_INFINITY);
        if dot > *entry {
            *entry = dot;
        }
    }

    let mut ranked: Vec<(&str, f32)> = best_by_id.into_iter().collect();
    ranked.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));

    let (top_id, top_score) = *ranked.first()?;
    if top_score < direct_floor {
        return None;
    }
    if !is_safe_green_catalog_action(top_id, index) {
        return None;
    }

    let title_for = |id: &str| -> String {
        index
            .meta
            .get(id)
            .map(|m| m.title_de.clone())
            .unwrap_or_else(|| id.to_string())
    };

    if let Some(&(second_id, second_score)) = ranked.get(1) {
        if (top_score - second_score) < tie_margin && is_safe_green_catalog_action(second_id, index)
        {
            return Some(SemanticDecision::CatalogAmbiguous {
                a_id: top_id.to_string(),
                a_title: title_for(top_id),
                b_id: second_id.to_string(),
                b_title: title_for(second_id),
            });
        }
    }

    Some(SemanticDecision::CatalogAction {
        action_id: top_id.to_string(),
        title: title_for(top_id),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meta(zone: &str) -> CatalogEntryMeta {
        CatalogEntryMeta {
            zone: zone.to_string(),
            title_de: "Test".to_string(),
        }
    }

    #[test]
    fn allowlist_only_passes_green_zero_arg_actions() {
        let index = CatalogVectorIndex {
            items: Vec::new(),
            meta: HashMap::from([
                ("theme_toggle".to_string(), meta("green")),
                ("notify_test".to_string(), meta("red")),
                ("vpn_toggle".to_string(), meta("red")),
                ("ai_reindex_now".to_string(), meta("yellow")),
            ]),
            mean_vec: None,
        };
        assert!(allowlist_entry_is_green("theme_toggle", &index));
        assert!(!allowlist_entry_is_green("notify_test", &index));
        assert!(!allowlist_entry_is_green("vpn_toggle", &index));
        assert!(!allowlist_entry_is_green("ai_reindex_now", &index));
        assert!(!allowlist_entry_is_green("idle_toggle", &index));
    }

    #[test]
    fn catalog_mean_centering_loads_and_centers_query_gracefully() {
        let tmp = std::env::temp_dir().join(format!("balonix-cat-mean-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        // Two vectors sharing strong common offset [10, 10, 0] -> orthogonal after centering!
        let v1 = [11.0f32, 10.0, 0.0];
        let v2 = [10.0f32, 11.0, 0.0];
        let mean = [10.0f32, 10.0, 0.0];
        let mut raw_bin = Vec::new();
        for f in v1.iter().chain(v2.iter()) {
            raw_bin.extend_from_slice(&f.to_le_bytes());
        }
        let mut raw_mean = Vec::new();
        for f in mean {
            raw_mean.extend_from_slice(&f.to_le_bytes());
        }
        let meta_file = IndexMetaFile {
            version: 2,
            dim: 3,
            count: 2,
            source: "catalog.json".into(),
            catalog_sha256: None,
            bin_sha256: Some(sha256_hex(&raw_bin)),
            items: vec![
                IndexItemMeta {
                    id: "theme_toggle".into(),
                    text: "a".into(),
                },
                IndexItemMeta {
                    id: "audio_toggle_mute".into(),
                    text: "b".into(),
                },
            ],
        };
        fs::write(tmp.join("intent-index.f32"), &raw_bin).unwrap();
        fs::write(tmp.join("catalog_mean.f32"), &raw_mean).unwrap();
        fs::write(
            tmp.join("intent-index.json"),
            serde_json::to_string(&meta_file).unwrap(),
        )
        .unwrap();

        let (_, _, _, _, _, items, loaded_mean) =
            try_load_index_from_dir_with_mode(&tmp, None, false, None).expect("loads with mean");
        assert_eq!(loaded_mean, Some(mean.to_vec()));
        assert!((items[0].unit_vec[0] - 1.0).abs() < 1e-6);
        assert!((items[1].unit_vec[1] - 1.0).abs() < 1e-6);

        let index = CatalogVectorIndex {
            items,
            meta: HashMap::from([
                ("theme_toggle".into(), meta("green")),
                ("audio_toggle_mute".into(), meta("green")),
            ]),
            mean_vec: loaded_mean,
        };
        assert_eq!(
            match_catalog_vectors(&[11.0, 10.0, 0.0], &index),
            Some(SemanticDecision::CatalogAction {
                action_id: "theme_toggle".into(),
                title: "Test".into(),
            })
        );
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn catalog_entry_texts_excludes_domain_boilerplate() {
        let entry = CatalogFileEntry {
            id: "display_toggle_nightlight".into(),
            zone: "green".into(),
            domain: "display.nightlight".into(),
            title: CatalogTitle {
                de: "Nachtlicht umschalten".into(),
                en: "Toggle Night Light".into(),
            },
            phrases: vec!["blaulichtfilter".into()],
        };
        let texts = catalog_entry_texts(&entry);
        assert_eq!(
            texts,
            vec![
                "Nachtlicht umschalten",
                "Toggle Night Light",
                "blaulichtfilter"
            ]
        );
        assert!(!texts.iter().any(|t| t == "display nightlight"));
    }
}
