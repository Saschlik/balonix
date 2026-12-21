//! Precomputed `intent-index.f32` catalog vector index loader & matcher.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

use super::{SemanticDecision, CATALOG_DIRECT_FLOOR, CATALOG_TIE_MARGIN};
use crate::harness::layer2_runtime::ComputeRuntimeManager;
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
}

struct CachedCatalog {
    source_bin: PathBuf,
    mtime: SystemTime,
    catalog_sha256: Option<String>,
    index: CatalogVectorIndex,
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
    let dom = entry.domain.replace('.', " ");
    let dom = dom.trim();
    if !dom.is_empty() {
        texts.push(dom.to_string());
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

pub(super) fn try_load_index_from_dir(
    dir: &Path,
    expected_catalog_sha256: Option<&str>,
    require_hash_match: bool,
) -> Option<(PathBuf, SystemTime, Vec<CatalogItemVector>)> {
    let meta_path = dir.join("intent-index.json");
    let bin_path = dir.join("intent-index.f32");
    let mtime = fs::metadata(&bin_path).ok()?.modified().ok()?;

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

    let mut items = Vec::with_capacity(meta_file.count);
    for (idx, item) in meta_file.items.into_iter().enumerate() {
        let start = idx * meta_file.dim * 4;
        let mut vec = Vec::with_capacity(meta_file.dim);
        let mut norm_sq = 0.0f32;
        for &chunk in bytes[start..start + meta_file.dim * 4].as_chunks::<4>().0 {
            let val = f32::from_le_bytes(chunk);
            norm_sq += val * val;
            vec.push(val);
        }
        let norm = norm_sq.sqrt();
        if norm > 0.0 {
            for v in &mut vec {
                *v /= norm;
            }
        }
        items.push(CatalogItemVector {
            id: item.id,
            unit_vec: vec,
        });
    }

    Some((bin_path, mtime, items))
}

pub(super) fn load_catalog_index(home_dir: &str) -> Option<CatalogVectorIndex> {
    let catalog_path = resolve_catalog_path(home_dir);
    let catalog_bytes = catalog_path.as_ref().and_then(|p| fs::read(p).ok());
    let catalog_sha256 = catalog_bytes.as_deref().map(sha256_hex);

    let dirs = candidate_index_dirs(home_dir);

    // Fast path: check process cache if the winning bin file's mtime & catalog SHA are unchanged.
    if let Ok(guard) = catalog_cache().lock() {
        if let Some(cached) = guard.as_ref() {
            if cached.catalog_sha256 == catalog_sha256 {
                if let Ok(meta) = fs::metadata(&cached.source_bin) {
                    if meta.modified().ok() == Some(cached.mtime) {
                        return Some(cached.index.clone());
                    }
                }
            }
        }
    }

    // Pass 1: strict SHA-256 match against active catalog.json across all distro/user dirs.
    let mut loaded = None;
    for dir in &dirs {
        if let Some(found) = try_load_index_from_dir(dir, catalog_sha256.as_deref(), true) {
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
            if let Some(found) = try_load_index_from_dir(dir, catalog_sha256.as_deref(), false) {
                loaded = Some((found, false));
                break;
            }
        }
    }

    let ((source_bin, mtime, items), _verified) = loaded?;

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

    let index = CatalogVectorIndex {
        items,
        meta: entry_meta,
    };
    if let Ok(mut guard) = catalog_cache().lock() {
        *guard = Some(CachedCatalog {
            source_bin,
            mtime,
            catalog_sha256,
            index: index.clone(),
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
    let q_unit = normalize_unit(query_vec)?;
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
    if top_score < CATALOG_DIRECT_FLOOR {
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
        if (top_score - second_score) < CATALOG_TIE_MARGIN
            && is_safe_green_catalog_action(second_id, index)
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
        };
        assert!(allowlist_entry_is_green("theme_toggle", &index));
        // Zonen-Prüfung greift auch für Allowlist-Einträge:
        assert!(!allowlist_entry_is_green("notify_test", &index));
        // vpn_toggle (rot), ai_reindex_now (gelb) und idle_toggle (fehlt) entfernt:
        assert!(!allowlist_entry_is_green("vpn_toggle", &index));
        assert!(!allowlist_entry_is_green("ai_reindex_now", &index));
        assert!(!allowlist_entry_is_green("idle_toggle", &index));
    }
}
