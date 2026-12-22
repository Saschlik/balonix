//! Closed-Loop Feedback & Contradiction Memory (ADR-0019, Phase 1).
//!
//! Captures explicit user contradictions (`Strg+Z` / `Undo` and discarded preview cards)
//! in `~/.local/share/balonix/state/feedback_memory.json` and surfaces an honest,
//! transparent notice + A/B confirmation whenever the user later issues the same or a
//! semantically very similar mutating command (`embeddinggemma-2` cosine or token overlap).
//!
//! Invariants:
//! - Single authoritative matching function (`match_contradiction`, R-01).
//! - Zero background LLM / 0 MB VRAM standby (only reuses already-computed query vectors).
//! - Ring-0 privacy guard: never persists phrases or summaries referencing sensitive vaults.
//! - Anti-nag guarantee: entries expire after 7 days and calm down once explicitly confirmed.

use crate::harness::layer4_intent::cosine;
use crate::harness::layer4_scheduler::helpers::finalize_response;
use crate::harness::layer4_scheduler::types::{AbChoiceOption, HarnessRouteResponse};
use crate::harness::layer5_safety::{state_io, SafetyCage, SafetyZone, UndoTransaction};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// Minimum cosine similarity over `embeddinggemma-2` vectors to recognize a
/// rephrased previously-reverted command.
pub const VECTOR_CONTRADICTION_FLOOR: f32 = 0.82;

/// Minimum Jaccard overlap over normalized content tokens when no vector is available.
pub const TOKEN_OVERLAP_FLOOR: f32 = 0.70;

/// Retention window for active contradiction notices (7 days).
pub const FEEDBACK_TTL_SECS: u64 = 7 * 24 * 3600;

/// Cooldown after an explicit `[A] Trotzdem jetzt ausführen` override (10 minutes).
pub const OVERRIDE_COOLDOWN_SECS: u64 = 600;

/// Maximum time gap to correlate an `Undo` transaction with the preceding user prompt.
pub const LAST_ACTION_LINK_WINDOW_SECS: u64 = 30 * 60;

/// Maximum persisted entries in `feedback_memory.json`.
pub const MAX_FEEDBACK_ENTRIES: usize = 64;

/// A/B talent-id prefixes handled directly by `layer8_ipc` (`record-ab`).
pub const CONFIRM_PREFIX: &str = "feedback_confirm:";
pub const CANCEL_PREFIX: &str = "feedback_cancel:";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FeedbackKind {
    Undone,
    Discarded,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MatchMethod {
    Exact,
    SemanticVector,
    TokenOverlap,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LastExecutedAction {
    pub raw_phrase: String,
    pub summary: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action_id: Option<String>,
    pub timestamp_epoch: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub query_vec: Option<Vec<f32>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FeedbackMemoryEntry {
    pub id: String,
    pub kind: FeedbackKind,
    pub raw_phrase: String,
    pub normalized_tokens: Vec<String>,
    pub action_summary: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action_id: Option<String>,
    pub revert_count: u32,
    pub confirmed_override_count: u32,
    pub suppressed_until_epoch: u64,
    pub last_reverted_epoch: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub query_vec: Option<Vec<f32>>,
}

/// Compact, vector-free view exposed in `balo-harness status` and `feedback-list`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FeedbackMemorySummary {
    pub id: String,
    pub kind: FeedbackKind,
    pub raw_phrase: String,
    pub action_summary: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action_id: Option<String>,
    pub revert_count: u32,
    pub confirmed_override_count: u32,
    pub last_reverted_epoch: u64,
    pub has_vector: bool,
    pub active: bool,
}

#[derive(Debug, Clone)]
pub struct FeedbackMatch {
    pub entry: FeedbackMemoryEntry,
    pub similarity: f32,
    pub matched_via: MatchMethod,
}

fn now_epoch() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Canonicalizes a phrase for exact comparison (lowercase, trimmed, collapsed spaces).
pub fn normalize_phrase(input: &str) -> String {
    input
        .split_whitespace()
        .map(|w| {
            w.trim_matches(|c: char| !c.is_alphanumeric() && c != '-' && c != '_')
                .to_lowercase()
        })
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Closed-class grammatical filler words (ADR-0015 R2) excluded from content-token overlap.
const CLOSED_FILLER_TOKENS: &[&str] = &[
    "der", "die", "das", "den", "dem", "des", "ein", "eine", "einen", "einem", "einer", "eines",
    "ich", "du", "wir", "mir", "mich", "dir", "dich", "mein", "meine", "meinen", "bitte", "mal",
    "jetzt", "und", "oder", "auf", "an", "in", "im", "mit", "von", "zu", "zum", "zur", "für",
    "fuer", "the", "a", "an", "my", "me", "please", "now", "and", "or", "to", "for", "of", "on",
    "with",
];

/// Extracts sorted, deduplicated meaningful tokens (`len >= 2`) for fallback overlap matching.
pub fn extract_meaningful_tokens(input: &str) -> Vec<String> {
    let mut set: HashSet<String> = HashSet::new();
    for raw in input.split(|c: char| !c.is_alphanumeric() && c != '-' && c != '_') {
        let tok = raw.trim_matches(['-', '_']).to_lowercase();
        if tok.chars().count() < 2 {
            continue;
        }
        if CLOSED_FILLER_TOKENS.contains(&tok.as_str()) {
            continue;
        }
        set.insert(tok);
    }
    let mut out: Vec<String> = set.into_iter().collect();
    out.sort();
    out
}

/// Jaccard similarity over two sorted/deduplicated token slices.
pub fn token_jaccard(a: &[String], b: &[String]) -> f32 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let set_a: HashSet<&str> = a.iter().map(String::as_str).collect();
    let set_b: HashSet<&str> = b.iter().map(String::as_str).collect();
    let inter = set_a.intersection(&set_b).count();
    let union = set_a.union(&set_b).count();
    if union == 0 {
        0.0
    } else {
        inter as f32 / union as f32
    }
}

/// Ring-0 privacy guard (ADR-0018): refuses to persist phrases/summaries referencing secrets.
pub fn is_safe_to_remember(raw_phrase: &str, action_summary: &str) -> bool {
    let p = raw_phrase.trim();
    let s = action_summary.trim();
    if p.is_empty() && s.is_empty() {
        return false;
    }
    for text in [p, s] {
        if SafetyCage::classify_path_zone(text) == SafetyZone::BlackForbidden
            || SafetyCage::is_sensitive_user_path(text)
        {
            return false;
        }
        for token in text.split_whitespace() {
            let cleaned = token.trim_matches(|c: char| {
                matches!(c, '"' | '\'' | '`' | '»' | '«' | '(' | ')' | ',' | '.')
            });
            if SafetyCage::classify_path_zone(cleaned) == SafetyZone::BlackForbidden
                || SafetyCage::is_sensitive_user_path(cleaned)
            {
                return false;
            }
        }
    }
    true
}

/// Returns `true` when an entry is still active (within TTL, outside override cooldown,
/// and not yet calmed down by matching explicit confirmations).
pub fn is_entry_active(entry: &FeedbackMemoryEntry, now: u64) -> bool {
    if entry.revert_count == 0 {
        return false;
    }
    if now > entry.last_reverted_epoch.saturating_add(FEEDBACK_TTL_SECS) {
        return false;
    }
    if now < entry.suppressed_until_epoch {
        return false;
    }
    entry.confirmed_override_count < entry.revert_count
}

/// Single authoritative contradiction matcher (R-01): checks exact phrase,
/// `embeddinggemma-2` cosine similarity, and normalized content-token overlap.
pub fn match_contradiction(
    query: &str,
    query_vec: Option<&[f32]>,
    entries: &[FeedbackMemoryEntry],
    now: u64,
) -> Option<FeedbackMatch> {
    let q_norm = normalize_phrase(query);
    if q_norm.is_empty() {
        return None;
    }
    let q_tokens = extract_meaningful_tokens(query);

    let mut best: Option<FeedbackMatch> = None;

    for entry in entries {
        if !is_entry_active(entry, now) {
            continue;
        }
        let candidate = score_entry_against_query(&q_norm, &q_tokens, query_vec, entry);
        if let Some((sim, method)) = candidate {
            let replace = match &best {
                None => true,
                Some(cur) => {
                    sim > cur.similarity + 1e-4
                        || ((sim - cur.similarity).abs() <= 1e-4
                            && entry.last_reverted_epoch > cur.entry.last_reverted_epoch)
                }
            };
            if replace {
                best = Some(FeedbackMatch {
                    entry: entry.clone(),
                    similarity: sim,
                    matched_via: method,
                });
            }
        }
    }

    best
}

fn score_entry_against_query(
    q_norm: &str,
    q_tokens: &[String],
    query_vec: Option<&[f32]>,
    entry: &FeedbackMemoryEntry,
) -> Option<(f32, MatchMethod)> {
    let entry_phrase_norm = normalize_phrase(&entry.raw_phrase);
    let entry_summary_norm = normalize_phrase(&entry.action_summary);
    if (!entry_phrase_norm.is_empty() && q_norm == entry_phrase_norm)
        || (!entry_summary_norm.is_empty() && q_norm == entry_summary_norm)
    {
        return Some((1.0, MatchMethod::Exact));
    }

    if let (Some(qv), Some(ev)) = (query_vec, entry.query_vec.as_deref()) {
        let sim = cosine(qv, ev);
        if sim >= VECTOR_CONTRADICTION_FLOOR {
            return Some((sim, MatchMethod::SemanticVector));
        }
    }

    if q_tokens.len() >= 2 && entry.normalized_tokens.len() >= 2 {
        let jacc = token_jaccard(q_tokens, &entry.normalized_tokens);
        if jacc >= TOKEN_OVERLAP_FLOOR {
            return Some((jacc, MatchMethod::TokenOverlap));
        }
    }

    None
}

/// Formats a human-readable relative German age label.
pub fn format_relative_age_de(past_epoch: u64, now: u64) -> String {
    let diff = now.saturating_sub(past_epoch);
    if diff < 60 {
        "gerade eben".to_string()
    } else if diff < 120 {
        "vor 1 Minute".to_string()
    } else if diff < 3600 {
        format!("vor {} Minuten", diff / 60)
    } else if diff < 7200 {
        "vor 1 Stunde".to_string()
    } else if diff < 86_400 {
        format!("vor {} Stunden", diff / 3600)
    } else if diff < 172_800 {
        "vor 1 Tag".to_string()
    } else {
        format!("vor {} Tagen", diff / 86_400)
    }
}

/// Formats Balo's honest German feedback notice shown to the user before re-running
/// a previously undone or discarded action.
pub fn format_contradiction_notice(matched: &FeedbackMatch, now: u64) -> String {
    let age = format_relative_age_de(matched.entry.last_reverted_epoch, now);
    let subject = if matched.matched_via == MatchMethod::Exact {
        "Genau diesen Befehl"
    } else {
        "Einen ähnlichen Befehl"
    };
    let label = if !matched.entry.action_summary.trim().is_empty() {
        matched.entry.action_summary.trim()
    } else {
        matched.entry.raw_phrase.trim()
    };
    let repeat_hint = if matched.entry.revert_count > 1 {
        format!("bereits {}-mal ", matched.entry.revert_count)
    } else {
        "schon einmal ".to_string()
    };
    let reason = match matched.entry.kind {
        FeedbackKind::Undone => {
            format!(
                "{}ausgeführt und danach wieder zurückgesetzt (`Strg+Z`)",
                repeat_hint
            )
        }
        FeedbackKind::Discarded => {
            format!("{}in der Vorschau verworfen", repeat_hint)
        }
    };

    format!(
        "💡 **Rückmelde-Gedächtnis:** {} (**»{}«**) hattest du {} {}.\n\
         Möchtest du ihn diesmal wirklich ausführen **[A]** oder abbrechen **[B]**?",
        subject, label, age, reason
    )
}

pub struct FeedbackMemoryStore {
    state_dir: PathBuf,
}

impl FeedbackMemoryStore {
    pub fn new(home_dir: &str) -> Self {
        let state_dir = PathBuf::from(home_dir).join(".local/share/balonix/state");
        let _ = fs::create_dir_all(&state_dir);
        let _ = fs::set_permissions(&state_dir, fs::Permissions::from_mode(0o700));
        Self { state_dir }
    }

    pub fn memory_path(&self) -> PathBuf {
        self.state_dir.join("feedback_memory.json")
    }

    pub fn last_action_path(&self) -> PathBuf {
        self.state_dir.join("last_executed_action.json")
    }

    fn lock_path(&self) -> PathBuf {
        self.state_dir.join("feedback_memory.lock")
    }

    fn last_action_lock_path(&self) -> PathBuf {
        self.state_dir.join("last_executed_action.lock")
    }

    fn load_entries_unlocked(&self) -> Vec<FeedbackMemoryEntry> {
        let p = self.memory_path();
        if fs::symlink_metadata(&p).is_err() {
            return Vec::new();
        }
        let Ok(raw) = state_io::read_no_follow(&p) else {
            return Vec::new();
        };
        match serde_json::from_str::<Vec<FeedbackMemoryEntry>>(&raw) {
            Ok(v) => v,
            Err(_) => {
                // INV-S04: never silently wipe corrupt feedback memory; preserve with timestamp.
                state_io::preserve_corrupt_file(&p);
                Vec::new()
            }
        }
    }

    pub fn load_entries(&self) -> Vec<FeedbackMemoryEntry> {
        self.load_entries_unlocked()
    }

    fn save_entries_unlocked(&self, entries: &[FeedbackMemoryEntry]) -> Result<(), String> {
        let json = serde_json::to_string_pretty(entries)
            .map_err(|e| format!("Feedback-Memory serialisieren fehlgeschlagen: {}", e))?;
        state_io::atomic_write_private(&self.memory_path(), json.as_bytes())
    }

    pub fn load_last_action(&self) -> Option<LastExecutedAction> {
        let p = self.last_action_path();
        if fs::symlink_metadata(&p).is_err() {
            return None;
        }
        let raw = state_io::read_no_follow(&p).ok()?;
        match serde_json::from_str::<LastExecutedAction>(&raw) {
            Ok(v) => Some(v),
            Err(_) => {
                state_io::preserve_corrupt_file(&p);
                None
            }
        }
    }

    pub fn record_last_action(
        &self,
        raw_phrase: &str,
        summary: &str,
        action_id: Option<&str>,
        query_vec: Option<Vec<f32>>,
    ) {
        if !is_safe_to_remember(raw_phrase, summary) {
            return;
        }
        let item = LastExecutedAction {
            raw_phrase: raw_phrase.trim().to_string(),
            summary: summary.trim().to_string(),
            action_id: action_id.map(str::to_string),
            timestamp_epoch: now_epoch(),
            query_vec,
        };
        let p = self.last_action_path();
        let _ = state_io::with_file_lock(&self.last_action_lock_path(), || {
            if let Ok(json) = serde_json::to_string_pretty(&item) {
                if let Err(e) = state_io::atomic_write_private(&p, json.as_bytes()) {
                    eprintln!("[FeedbackMemory] record_last_action fehlgeschlagen: {}", e);
                }
            }
        });
    }

    /// Records a user contradiction (`Undone` or `Discarded`), merging with an existing
    /// equivalent entry so `revert_count` increments cleanly. Returns `None` if saving fails.
    pub fn record_contradiction(
        &self,
        kind: FeedbackKind,
        raw_phrase: &str,
        action_summary: &str,
        action_id: Option<&str>,
        query_vec: Option<Vec<f32>>,
    ) -> Option<FeedbackMemoryEntry> {
        let phrase = raw_phrase.trim();
        let summary = if action_summary.trim().is_empty() {
            phrase
        } else {
            action_summary.trim()
        };
        if !is_safe_to_remember(phrase, summary) {
            return None;
        }

        let now = now_epoch();
        let resolved_vec = query_vec.or_else(|| self.reuse_recent_query_vec(phrase, summary, now));
        let q_norm = normalize_phrase(phrase);
        let tokens = extract_meaningful_tokens(&format!("{} {}", phrase, summary));

        state_io::with_file_lock(&self.lock_path(), || {
            let mut entries = self.load_entries_unlocked();

            if let Some(existing) = entries.iter_mut().find(|e| {
                score_entry_against_query(&q_norm, &tokens, resolved_vec.as_deref(), e).is_some()
            }) {
                existing.kind = kind;
                existing.revert_count = existing.revert_count.saturating_add(1);
                existing.last_reverted_epoch = now;
                existing.suppressed_until_epoch = 0;
                if !phrase.is_empty() {
                    existing.raw_phrase = phrase.to_string();
                }
                if !summary.is_empty() {
                    existing.action_summary = summary.to_string();
                }
                if let Some(aid) = action_id {
                    existing.action_id = Some(aid.to_string());
                }
                if resolved_vec.is_some() {
                    existing.query_vec = resolved_vec;
                }
                existing.normalized_tokens = tokens;
                let updated = existing.clone();
                if let Err(e) = self.save_entries_unlocked(&entries) {
                    eprintln!("[FeedbackMemory] Speichern fehlgeschlagen: {}", e);
                    return None;
                }
                return Some(updated);
            }

            let next_num = entries
                .iter()
                .filter_map(|e| e.id.strip_prefix("fb_")?.parse::<u64>().ok())
                .max()
                .unwrap_or(0)
                .saturating_add(1);

            let entry = FeedbackMemoryEntry {
                id: format!("fb_{}", next_num),
                kind,
                raw_phrase: phrase.to_string(),
                normalized_tokens: tokens,
                action_summary: summary.to_string(),
                action_id: action_id.map(str::to_string),
                revert_count: 1,
                confirmed_override_count: 0,
                suppressed_until_epoch: 0,
                last_reverted_epoch: now,
                query_vec: resolved_vec,
            };
            entries.push(entry.clone());

            if entries.len() > MAX_FEEDBACK_ENTRIES {
                entries.sort_by_key(|e| e.last_reverted_epoch);
                let drain = entries.len() - MAX_FEEDBACK_ENTRIES;
                entries.drain(0..drain);
            }

            if let Err(e) = self.save_entries_unlocked(&entries) {
                eprintln!("[FeedbackMemory] Speichern fehlgeschlagen: {}", e);
                return None;
            }
            Some(entry)
        })
        .ok()
        .flatten()
    }

    fn reuse_recent_query_vec(&self, phrase: &str, summary: &str, now: u64) -> Option<Vec<f32>> {
        let last = self.load_last_action()?;
        if now.saturating_sub(last.timestamp_epoch) > LAST_ACTION_LINK_WINDOW_SECS {
            return None;
        }
        let p_norm = normalize_phrase(phrase);
        let s_norm = normalize_phrase(summary);
        let lp = normalize_phrase(&last.raw_phrase);
        let ls = normalize_phrase(&last.summary);
        if (!p_norm.is_empty() && p_norm == lp) || (!s_norm.is_empty() && s_norm == ls) {
            return last.query_vec;
        }
        None
    }

    /// Correlates an executed `UndoTransaction` with the recent user prompt (and optional
    /// cached embedding vector) and records an `Undone` contradiction.
    pub fn record_undo_from_transaction(
        &self,
        tx: &UndoTransaction,
    ) -> Option<FeedbackMemoryEntry> {
        let now = now_epoch();
        let linked = self.load_last_action().filter(|last| {
            now.saturating_sub(last.timestamp_epoch) <= LAST_ACTION_LINK_WINDOW_SECS && {
                let ls = normalize_phrase(&last.summary);
                let ts = normalize_phrase(&tx.summary);
                ls == ts
                    || (!ls.is_empty() && ts.contains(&ls))
                    || (!ts.is_empty() && ls.contains(&ts))
            }
        });

        let (phrase, action_id, query_vec) = match linked {
            Some(last) => (last.raw_phrase, last.action_id, last.query_vec),
            None => (tx.summary.clone(), None, None),
        };

        self.record_contradiction(
            FeedbackKind::Undone,
            &phrase,
            &tx.summary,
            action_id.as_deref(),
            query_vec,
        )
    }

    /// Fast exact/token check used before learned A/B fast-paths so a recently reverted
    /// command is never auto-executed silently.
    pub fn has_active_exact_contradiction(&self, query: &str) -> bool {
        let entries = self.load_entries();
        match_contradiction(query, None, &entries, now_epoch()).is_some()
    }

    /// Checks whether `query` (optionally with its already-computed embedding vector)
    /// collides with a previously undone/discarded action and returns an honest A/B notice.
    pub fn maybe_build_contradiction_response(
        &self,
        t0: Instant,
        query: &str,
        query_vec: Option<&[f32]>,
        show_telemetry: bool,
        has_undo: bool,
        focused_app_id: Option<String>,
    ) -> Option<HarnessRouteResponse> {
        let entries = self.load_entries();
        if entries.is_empty() {
            return None;
        }
        let now = now_epoch();
        let matched = match_contradiction(query, query_vec, &entries, now)?;
        let notice = format_contradiction_notice(&matched, now);
        let ab_options = vec![
            AbChoiceOption {
                slot: "A".to_string(),
                talent_id: format!("{}{}", CONFIRM_PREFIX, matched.entry.id),
                label: "Trotzdem jetzt ausführen".to_string(),
                execute_query: query.to_string(),
            },
            AbChoiceOption {
                slot: "B".to_string(),
                talent_id: format!("{}{}", CANCEL_PREFIX, matched.entry.id),
                label: "Abbrechen (etwas anderes gemeint)".to_string(),
                execute_query: query.to_string(),
            },
        ];

        Some(finalize_response(
            t0,
            1,
            "Stufe 1: Rückmelde-Gedächtnis (Widerspruch erkannt)",
            show_telemetry,
            "agent_response",
            notice,
            Vec::new(),
            ab_options,
            None,
            None,
            has_undo,
            focused_app_id,
        ))
    }

    /// Records the user's explicit `[A] Trotzdem jetzt ausführen` decision.
    /// Suppresses immediate re-prompting for both the entry and any duplicate match on `exec_query`.
    pub fn confirm_override(&self, entry_id: &str, exec_query: &str) -> bool {
        state_io::with_file_lock(&self.lock_path(), || {
            let mut entries = self.load_entries_unlocked();
            let now = now_epoch();
            let q_norm = normalize_phrase(exec_query);
            let q_tokens = extract_meaningful_tokens(exec_query);
            let mut changed = false;

            for entry in entries.iter_mut() {
                let is_target = entry.id == entry_id;
                let also_matches = !q_norm.is_empty()
                    && is_entry_active(entry, now)
                    && score_entry_against_query(&q_norm, &q_tokens, None, entry).is_some();
                if is_target || also_matches {
                    entry.confirmed_override_count =
                        entry.confirmed_override_count.saturating_add(1);
                    entry.suppressed_until_epoch = now.saturating_add(OVERRIDE_COOLDOWN_SECS);
                    changed = true;
                }
            }

            changed && self.save_entries_unlocked(&entries).is_ok()
        })
        .unwrap_or(false)
    }

    /// Keeps the entry active when the user chooses `[B] Abbrechen`.
    pub fn reinforce_cancel(&self, entry_id: &str) -> bool {
        state_io::with_file_lock(&self.lock_path(), || {
            let mut entries = self.load_entries_unlocked();
            let now = now_epoch();
            let mut changed = false;
            for entry in entries.iter_mut() {
                if entry.id == entry_id {
                    entry.last_reverted_epoch = now;
                    entry.suppressed_until_epoch = 0;
                    changed = true;
                }
            }
            changed && self.save_entries_unlocked(&entries).is_ok()
        })
        .unwrap_or(false)
    }

    pub fn delete_entry(&self, entry_id: &str) -> bool {
        state_io::with_file_lock(&self.lock_path(), || {
            let mut entries = self.load_entries_unlocked();
            let before = entries.len();
            entries.retain(|e| e.id != entry_id);
            let changed = entries.len() != before;
            changed && self.save_entries_unlocked(&entries).is_ok()
        })
        .unwrap_or(false)
    }

    pub fn clear_all(&self) {
        let _ = fs::remove_file(self.memory_path());
        let _ = fs::remove_file(self.last_action_path());
    }

    pub fn load_summaries(&self) -> Vec<FeedbackMemorySummary> {
        let now = now_epoch();
        self.load_entries()
            .into_iter()
            .map(|e| {
                let active = is_entry_active(&e, now);
                FeedbackMemorySummary {
                    id: e.id,
                    kind: e.kind,
                    raw_phrase: e.raw_phrase,
                    action_summary: e.action_summary,
                    action_id: e.action_id,
                    revert_count: e.revert_count,
                    confirmed_override_count: e.confirmed_override_count,
                    last_reverted_epoch: e.last_reverted_epoch,
                    has_vector: e.query_vec.is_some(),
                    active,
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests;
