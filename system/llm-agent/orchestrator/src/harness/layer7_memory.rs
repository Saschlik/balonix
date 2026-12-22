//! Layer 7: Memory & Continuity Store (Das Gedächtnis)
//!
//! - Strict `~/.local/share/balonix/state/` separation (never pollutes `~/balonixOS` git repo).
//! - 3 Memory Chambers:
//!     1. Working Memory (RAM / Session)
//!     2. Perceptual File & Media Index (`index.sqlite` with Zero-Ghost pruning & Idle-only indexing)
//!     3. User Preference & A/B Weight Store (`ab_preferences.json`, `privacy_blockout.json`, `harness_config.json`)
//! - Finish-to-Standby Result Cache (`finished_jobs.json`) for Smart Pill-Open.

use crate::harness::layer2_runtime::ComputeEndpoint;
use crate::harness::layer3_perception::{PerceptionEngine, PrivacyBlockOutApp};
use crate::harness::layer5_safety::state_io;
use serde::{Deserialize, Serialize};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RecentWorkContext {
    pub last_active_project: Option<String>,
    pub last_opened_file: Option<String>,
    pub recent_files: Vec<String>,
    pub updated_at_epoch: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LearnedAbPreference {
    pub id: String,
    pub pattern_tokens: Vec<String>,
    pub raw_phrase: String,
    pub chosen_talent_id: String,
    pub chosen_label: String,
    pub weight_boost: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HarnessConfig {
    /// Standard: false (Routing-Stufen arbeiten unsichtbar unter der Haube)
    pub show_routing_telemetry: bool,
    /// Watched project & media folders for `inotify` & perceptual search
    pub watched_folders: Vec<String>,
    /// Compute endpoint (Local On-Device vs. Home-Server / Desktop Offloading)
    pub compute_endpoint: ComputeEndpoint,
    /// Idle-only indexing guarantee (0% GPU while gaming/working)
    pub idle_only_indexing: bool,
}

impl HarnessConfig {
    pub fn default_for_home(home_dir: &str) -> Self {
        Self {
            show_routing_telemetry: false,
            watched_folders: vec![
                format!("{}/Projects", home_dir),
                format!("{}/Pictures", home_dir),
                format!("{}/Documents", home_dir),
                format!("{}/Downloads", home_dir),
                format!("{}/Notizen", home_dir),
            ],
            compute_endpoint: ComputeEndpoint::default(),
            idle_only_indexing: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FinishedStandbyJob {
    pub job_id: String,
    pub prompt: String,
    pub response_summary: String,
    pub timestamp_epoch: u64,
    pub delivered_to_ui: bool,
}

pub struct MemoryStore {
    pub home_dir: String,
    pub state_dir: PathBuf,
}

impl MemoryStore {
    pub fn new(home_dir: &str) -> Self {
        let state_dir = PathBuf::from(home_dir).join(".local/share/balonix/state");
        let _ = fs::create_dir_all(&state_dir);
        let _ = fs::set_permissions(&state_dir, fs::Permissions::from_mode(0o700));
        Self {
            home_dir: home_dir.to_string(),
            state_dir,
        }
    }

    pub fn config_path(&self) -> PathBuf {
        self.state_dir.join("harness_config.json")
    }

    pub fn ab_prefs_path(&self) -> PathBuf {
        self.state_dir.join("ab_preferences.json")
    }

    pub fn privacy_apps_path(&self) -> PathBuf {
        self.state_dir.join("privacy_blockout.json")
    }

    pub fn finished_jobs_path(&self) -> PathBuf {
        self.state_dir.join("finished_jobs.json")
    }

    fn load_json_or_preserve<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
        if fs::symlink_metadata(path).is_err() {
            return None;
        }
        let Ok(text) = state_io::read_no_follow(path) else {
            return None;
        };
        match serde_json::from_str::<T>(&text) {
            Ok(v) => Some(v),
            Err(_) => {
                // INV-S02: never silently wipe corrupt user state; preserve with timestamp.
                state_io::preserve_corrupt_file(path);
                None
            }
        }
    }

    fn save_json_atomic<T: Serialize>(path: &Path, val: &T) -> Result<(), String> {
        let json = serde_json::to_string_pretty(val)
            .map_err(|e| format!("Serialisierungsfehler {}: {}", path.display(), e))?;
        state_io::atomic_write_private(path, json.as_bytes())
    }

    fn lock_path_for(path: &Path) -> PathBuf {
        path.with_extension("lock")
    }

    pub fn load_config(&self) -> HarnessConfig {
        let p = self.config_path();
        if let Some(cfg) = Self::load_json_or_preserve::<HarnessConfig>(&p) {
            return cfg;
        }
        let cfg = HarnessConfig::default_for_home(&self.home_dir);
        self.save_config(&cfg);
        cfg
    }

    pub fn save_config(&self, cfg: &HarnessConfig) {
        if let Err(e) = Self::save_json_atomic(&self.config_path(), cfg) {
            eprintln!("[MemoryStore] save_config fehlgeschlagen: {}", e);
        }
    }

    pub fn load_ab_preferences(&self) -> Vec<LearnedAbPreference> {
        Self::load_json_or_preserve(&self.ab_prefs_path()).unwrap_or_default()
    }

    pub fn save_ab_preferences(&self, prefs: &[LearnedAbPreference]) {
        if let Err(e) = Self::save_json_atomic(&self.ab_prefs_path(), &prefs) {
            eprintln!("[MemoryStore] save_ab_preferences fehlgeschlagen: {}", e);
        }
    }

    /// Record a user's A/B choice so the next time they type a similar phrase,
    /// Stage 1 matches > 90% and fires immediately without ambiguity.
    pub fn record_ab_choice(
        &self,
        raw_phrase: &str,
        chosen_talent_id: &str,
        chosen_label: &str,
    ) -> LearnedAbPreference {
        let lock = Self::lock_path_for(&self.ab_prefs_path());
        state_io::with_file_lock(&lock, || {
            let mut prefs = self.load_ab_preferences();
            let tokens: Vec<String> = raw_phrase
                .to_lowercase()
                .split_whitespace()
                .map(|s| s.trim_matches(|c: char| !c.is_alphanumeric()).to_string())
                .filter(|s| s.len() >= 2)
                .collect();

            if let Some(existing) = prefs
                .iter_mut()
                .find(|p| p.raw_phrase.eq_ignore_ascii_case(raw_phrase))
            {
                existing.chosen_talent_id = chosen_talent_id.to_string();
                existing.chosen_label = chosen_label.to_string();
                existing.weight_boost = (existing.weight_boost + 0.25).min(0.85);
                let updated = existing.clone();
                if let Err(e) = Self::save_json_atomic(&self.ab_prefs_path(), &prefs) {
                    eprintln!(
                        "[MemoryStore] record_ab_choice speichern fehlgeschlagen: {}",
                        e
                    );
                }
                return updated;
            }

            // INV-S01: strictly monotonic ID (`max + 1`), never `prefs.len() + 1`.
            let next_num = prefs
                .iter()
                .filter_map(|p| p.id.strip_prefix("ab_")?.parse::<u64>().ok())
                .max()
                .unwrap_or(0)
                .saturating_add(1);
            let new_pref = LearnedAbPreference {
                id: format!("ab_{}", next_num),
                pattern_tokens: tokens,
                raw_phrase: raw_phrase.to_string(),
                chosen_talent_id: chosen_talent_id.to_string(),
                chosen_label: chosen_label.to_string(),
                weight_boost: 0.45,
            };
            prefs.push(new_pref.clone());
            if let Err(e) = Self::save_json_atomic(&self.ab_prefs_path(), &prefs) {
                eprintln!(
                    "[MemoryStore] record_ab_choice speichern fehlgeschlagen: {}",
                    e
                );
            }
            new_pref
        })
        .unwrap_or_else(|e| {
            eprintln!("[MemoryStore] Lock-Fehler bei record_ab_choice: {}", e);
            LearnedAbPreference {
                id: format!("ab_{}", state_io::random_nonce_hex()),
                pattern_tokens: Vec::new(),
                raw_phrase: raw_phrase.to_string(),
                chosen_talent_id: chosen_talent_id.to_string(),
                chosen_label: chosen_label.to_string(),
                weight_boost: 0.0,
            }
        })
    }

    pub fn delete_ab_preference(&self, pref_id: &str) -> bool {
        let lock = Self::lock_path_for(&self.ab_prefs_path());
        state_io::with_file_lock(&lock, || {
            let mut prefs = self.load_ab_preferences();
            let before = prefs.len();
            prefs.retain(|p| p.id != pref_id);
            let changed = prefs.len() != before;
            if changed && Self::save_json_atomic(&self.ab_prefs_path(), &prefs).is_err() {
                return false;
            }
            changed
        })
        .unwrap_or(false)
    }

    pub fn clear_all_memory(&self) {
        let _ = fs::remove_file(self.ab_prefs_path());
        let _ = fs::remove_file(self.finished_jobs_path());
        crate::harness::feedback_memory::FeedbackMemoryStore::new(&self.home_dir).clear_all();
    }

    pub fn load_finished_jobs(&self) -> Vec<FinishedStandbyJob> {
        Self::load_json_or_preserve(&self.finished_jobs_path()).unwrap_or_default()
    }

    /// INV-S03: lock-protected claim-and-mark-delivered so two consumers cannot receive the same job twice.
    pub fn pop_undelivered_finished_job(&self) -> Option<FinishedStandbyJob> {
        let p = self.finished_jobs_path();
        let lock = Self::lock_path_for(&p);
        state_io::with_file_lock(&lock, || {
            let mut jobs = self.load_finished_jobs();
            let mut found = None;
            for job in jobs.iter_mut() {
                if !job.delivered_to_ui {
                    job.delivered_to_ui = true;
                    found = Some(job.clone());
                    break;
                }
            }
            if found.is_some() && Self::save_json_atomic(&p, &jobs).is_err() {
                return None;
            }
            found
        })
        .ok()
        .flatten()
    }

    pub fn load_privacy_apps(&self) -> Vec<PrivacyBlockOutApp> {
        let p = self.privacy_apps_path();
        if let Some(apps) = Self::load_json_or_preserve::<Vec<PrivacyBlockOutApp>>(&p) {
            return apps;
        }
        let defaults = PerceptionEngine::default_privacy_apps();
        self.save_privacy_apps(&defaults);
        defaults
    }

    pub fn save_privacy_apps(&self, apps: &[PrivacyBlockOutApp]) {
        if let Err(e) = Self::save_json_atomic(&self.privacy_apps_path(), &apps) {
            eprintln!("[MemoryStore] save_privacy_apps fehlgeschlagen: {}", e);
        }
    }

    pub fn toggle_privacy_app(
        &self,
        app_id: &str,
        blocked: bool,
        label: Option<&str>,
    ) -> Vec<PrivacyBlockOutApp> {
        let lock = Self::lock_path_for(&self.privacy_apps_path());
        state_io::with_file_lock(&lock, || {
            let mut apps = self.load_privacy_apps();
            if let Some(existing) = apps
                .iter_mut()
                .find(|a| a.app_id.eq_ignore_ascii_case(app_id))
            {
                existing.blocked = blocked;
            } else {
                apps.push(PrivacyBlockOutApp {
                    app_id: app_id.to_string(),
                    label: label.unwrap_or(app_id).to_string(),
                    category: "Benutzerdefiniert".to_string(),
                    blocked,
                });
            }
            self.save_privacy_apps(&apps);
            let _ = PerceptionEngine::sync_niri_privacy_blockout_rules(&self.home_dir, &apps);
            apps
        })
        .unwrap_or_default()
    }

    pub fn remove_privacy_app(&self, app_id: &str) -> Vec<PrivacyBlockOutApp> {
        let lock = Self::lock_path_for(&self.privacy_apps_path());
        state_io::with_file_lock(&lock, || {
            let mut apps = self.load_privacy_apps();
            apps.retain(|a| !a.app_id.eq_ignore_ascii_case(app_id));
            self.save_privacy_apps(&apps);
            let _ = PerceptionEngine::sync_niri_privacy_blockout_rules(&self.home_dir, &apps);
            apps
        })
        .unwrap_or_default()
    }

    /// Zero-Ghost Guarantee: Filter out any search hits whose underlying file was deleted or moved.
    pub fn enforce_zero_ghost_files(artifacts: Vec<serde_json::Value>) -> Vec<serde_json::Value> {
        artifacts
            .into_iter()
            .filter(|item| {
                if let Some(p) = item.get("path").and_then(|v| v.as_str()) {
                    Path::new(p).exists()
                } else {
                    true
                }
            })
            .collect()
    }

    pub fn recent_context_path(&self) -> PathBuf {
        self.state_dir.join("recent_context.json")
    }

    pub fn load_recent_context(&self) -> RecentWorkContext {
        Self::load_json_or_preserve(&self.recent_context_path()).unwrap_or_default()
    }

    pub fn save_recent_context(&self, ctx: &RecentWorkContext) {
        if let Err(e) = Self::save_json_atomic(&self.recent_context_path(), ctx) {
            eprintln!("[MemoryStore] save_recent_context fehlgeschlagen: {}", e);
        }
    }

    /// Record a recently accessed or opened file or project into episodic continuity memory.
    pub fn record_recent_activity(&self, file_path: Option<&str>, project_name: Option<&str>) {
        let lock = Self::lock_path_for(&self.recent_context_path());
        let _ = state_io::with_file_lock(&lock, || {
            let mut ctx = self.load_recent_context();
            ctx.updated_at_epoch = state_io::now_epoch_secs();

            if let Some(proj) = project_name {
                if !proj.trim().is_empty() {
                    ctx.last_active_project = Some(proj.trim().to_string());
                }
            }

            if let Some(fpath) = file_path {
                let clean = fpath.trim();
                if !clean.is_empty() {
                    ctx.last_opened_file = Some(clean.to_string());
                    ctx.recent_files.retain(|p| p != clean);
                    ctx.recent_files.insert(0, clean.to_string());
                    if ctx.recent_files.len() > 20 {
                        ctx.recent_files.truncate(20);
                    }
                }
            }

            self.save_recent_context(&ctx);
        });
    }

    /// Retrieve the most relevant resume target for queries like "continue where I left off".
    /// Fallback: looks for most recently modified project directory in ~/Projects or ~/Documents.
    pub fn get_last_resume_target(&self) -> Option<(String, String)> {
        let ctx = self.load_recent_context();

        // 1. Last opened file
        if let Some(ref f) = ctx.last_opened_file {
            let p = Path::new(f);
            if p.exists() {
                let name = p.file_name().and_then(|n| n.to_str()).unwrap_or(f);
                return Some((f.clone(), format!("Datei: {}", name)));
            }
        }

        // 2. Recent files list
        for f in &ctx.recent_files {
            let p = Path::new(f);
            if p.exists() {
                let name = p.file_name().and_then(|n| n.to_str()).unwrap_or(f);
                return Some((f.clone(), format!("Datei: {}", name)));
            }
        }

        // 3. Last active project
        if let Some(ref proj) = ctx.last_active_project {
            let p = Path::new(proj);
            if p.exists() {
                let name = p.file_name().and_then(|n| n.to_str()).unwrap_or(proj);
                return Some((proj.clone(), format!("Projekt: {}", name)));
            }
        }

        // 4. Desktop standard: Check ~/.local/share/recently-used.xbel
        let xbel_path = Path::new(&self.home_dir).join(".local/share/recently-used.xbel");
        if xbel_path.exists() {
            if let Ok(content) = fs::read_to_string(&xbel_path) {
                for line in content.lines().rev() {
                    if let Some(idx) = line.find("href=\"file://") {
                        let rem = &line[idx + 13..];
                        if let Some(end) = rem.find('"') {
                            let decoded = rem[..end].replace("%20", " ");
                            let p = Path::new(&decoded);
                            if p.exists() && !p.is_dir() {
                                let name = p
                                    .file_name()
                                    .and_then(|n| n.to_str())
                                    .unwrap_or("Datei")
                                    .to_string();
                                return Some((decoded, format!("Datei: {}", name)));
                            }
                        }
                    }
                }
            }
        }

        // 5. Filesystem heuristic: Find newest project folder in ~/Projects
        let projects_dir = Path::new(&self.home_dir).join("Projects");
        if projects_dir.exists() {
            if let Ok(entries) = fs::read_dir(projects_dir) {
                let mut best: Option<(PathBuf, std::time::SystemTime)> = None;
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.is_dir() {
                        if let Ok(meta) = path.metadata() {
                            if let Ok(mtime) = meta.modified() {
                                if best.as_ref().map(|(_, t)| mtime > *t).unwrap_or(true) {
                                    best = Some((path, mtime));
                                }
                            }
                        }
                    }
                }
                if let Some((p, _)) = best {
                    let name = p
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("Projekt")
                        .to_string();
                    return Some((
                        p.to_string_lossy().to_string(),
                        format!("Projekt: {}", name),
                    ));
                }
            }
        }

        None
    }

    /// Prune dead ghost records from the persistent index.sqlite database.
    pub fn prune_database_ghosts(&self) -> usize {
        let helper_script = crate::harness::resolve_balonix_root(&self.home_dir)
            .join("scripts/desktop_apps/balonix_search_query.py");
        if helper_script.exists() {
            let py_bin = crate::harness::resolve_system_bin("python3");
            if let Ok(output) = Command::new(&py_bin)
                .args([&helper_script.to_string_lossy(), "--prune-ghosts"])
                .env("HOME", &self.home_dir)
                .output()
            {
                if output.status.success() {
                    if let Ok(text) = String::from_utf8(output.stdout) {
                        if let Ok(count) = text.trim().parse::<usize>() {
                            return count;
                        }
                    }
                }
            }
        }
        0
    }

    /// Check if system is idle for background perceptual indexing (GPU < 5%, no heavy gaming/creative load).
    pub fn is_system_idle_for_indexing() -> bool {
        !crate::harness::layer2_runtime::ComputeRuntimeManager::is_gaming_or_creative_workload_active()
    }
}
