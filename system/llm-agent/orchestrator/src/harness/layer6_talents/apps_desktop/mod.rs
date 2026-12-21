//! Universal XDG `.desktop` Application Resolver (Zero Hardcoding)
//!
//! Scans standard XDG application directories (`$XDG_DATA_HOME/applications`,
//! `$XDG_DATA_DIRS/*/applications`, NixOS profile dirs) at runtime and resolves
//! natural-language/localized app references (e.g. German compounds or localized
//! `Name[de]` / `GenericName` / `Keywords`) to real `.desktop` entries and live
//! Niri windows without any hardcoded application names.

use std::collections::{HashMap, HashSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};

use crate::harness::layer2_runtime::ComputeRuntimeManager;
use crate::harness::layer4_intent::cosine;
use crate::harness::sha256_hex;

/// Minimum cosine similarity for semantic `.desktop` app launching.
pub const DESKTOP_SEMANTIC_FLOOR: f32 = 0.62;
/// Minimum lead over #2 installed app to avoid guessing (ADR-0015).
pub const DESKTOP_SEMANTIC_MARGIN: f32 = 0.025;
/// Anti-keyword-stuffing cap on keywords included per `.desktop` entry.
const MAX_KEYWORDS_PER_ENTRY: usize = 16;
/// Anti-keyword-stuffing cap on total semantic descriptor length (chars).
const MAX_SEMANTIC_TEXT_CHARS: usize = 320;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesktopEntry {
    pub desktop_id: String,
    pub startup_wm_class: Option<String>,
    pub exec_args: Vec<String>,
    pub exec_bin: String,
    pub names: Vec<String>,
    pub generic_names: Vec<String>,
    pub keywords: Vec<String>,
    pub comments: Vec<String>,
}

impl DesktopEntry {
    /// Preferred human-readable display name for user messages.
    pub fn display_name(&self) -> &str {
        self.names
            .first()
            .map(String::as_str)
            .unwrap_or(&self.desktop_id)
    }
}

/// Collects standard XDG `.desktop` directories in priority order.
pub fn xdg_application_dirs(home_dir: &str) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let mut seen = HashSet::new();

    let mut push_dir = |p: PathBuf| {
        if seen.insert(p.clone()) {
            dirs.push(p);
        }
    };

    if let Ok(data_home) = env::var("XDG_DATA_HOME") {
        let trimmed = data_home.trim();
        if !trimmed.is_empty() {
            push_dir(PathBuf::from(trimmed).join("applications"));
        }
    }
    if !home_dir.is_empty() {
        push_dir(Path::new(home_dir).join(".local/share/applications"));
        push_dir(Path::new(home_dir).join(".nix-profile/share/applications"));
    }
    if let Ok(user) = env::var("USER") {
        let trimmed = user.trim();
        if !trimmed.is_empty() {
            push_dir(PathBuf::from(format!(
                "/etc/profiles/per-user/{}/share/applications",
                trimmed
            )));
        }
    }
    if let Ok(data_dirs) = env::var("XDG_DATA_DIRS") {
        for base in data_dirs.split(':') {
            let trimmed = base.trim();
            if !trimmed.is_empty() {
                push_dir(PathBuf::from(trimmed).join("applications"));
            }
        }
    }
    for fallback in [
        "/run/current-system/sw/share/applications",
        "/usr/local/share/applications",
        "/usr/share/applications",
    ] {
        push_dir(PathBuf::from(fallback));
    }

    dirs
}

/// Parses an XDG `Exec=` value into command + arguments, stripping field codes (`%u`, `%F`, ...).
pub fn parse_exec_line(raw: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut in_single = false;
    let mut in_double = false;
    let mut escape = false;

    for ch in raw.chars() {
        if escape {
            current.push(ch);
            escape = false;
            continue;
        }
        match ch {
            '\\' if !in_single => escape = true,
            '\'' if !in_double => in_single = !in_single,
            '"' if !in_single => in_double = !in_double,
            c if c.is_whitespace() && !in_single && !in_double => {
                if !current.is_empty() {
                    tokens.push(std::mem::take(&mut current));
                }
            }
            c => current.push(c),
        }
    }
    if !current.is_empty() {
        tokens.push(current);
    }

    tokens
        .into_iter()
        .filter(|tok| {
            !(tok.len() == 2
                && tok.starts_with('%')
                && matches!(
                    tok.chars().nth(1),
                    Some(
                        'f' | 'F' | 'u' | 'U' | 'd' | 'D' | 'n' | 'N' | 'i' | 'c' | 'k' | 'v' | 'm'
                    )
                ))
        })
        .map(|tok| tok.replace("%%", "%"))
        .collect()
}

fn extract_exec_bin(exec_args: &[String]) -> String {
    for tok in exec_args {
        let base = Path::new(tok)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(tok.as_str());
        if base == "env" || (base.contains('=') && !base.starts_with('/')) {
            continue;
        }
        return base.to_string();
    }
    String::new()
}

/// Parses a single `.desktop` file's `[Desktop Entry]` section.
pub fn parse_desktop_entry(desktop_id: &str, content: &str) -> Option<DesktopEntry> {
    let mut in_main_section = false;
    let mut entry_type = String::new();
    let mut no_display = false;
    let mut hidden = false;
    let mut startup_wm_class: Option<String> = None;
    let mut exec_raw = String::new();
    let mut default_name: Option<String> = None;
    let mut names = Vec::new();
    let mut generic_names = Vec::new();
    let mut keywords = Vec::new();
    let mut comments = Vec::new();

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            if trimmed == "[Desktop Entry]" {
                in_main_section = true;
                continue;
            }
            if in_main_section {
                break;
            }
            continue;
        }
        if !in_main_section {
            continue;
        }
        let Some((key_raw, val_raw)) = trimmed.split_once('=') else {
            continue;
        };
        let key = key_raw.trim();
        let val = val_raw.trim();
        if val.is_empty() {
            continue;
        }

        if key == "Type" {
            entry_type = val.to_string();
        } else if key == "NoDisplay" {
            no_display = val.eq_ignore_ascii_case("true");
        } else if key == "Hidden" {
            hidden = val.eq_ignore_ascii_case("true");
        } else if key == "StartupWMClass" {
            startup_wm_class = Some(val.to_string());
        } else if key == "Exec" {
            exec_raw = val.to_string();
        } else if key == "Name" {
            default_name = Some(val.to_string());
        } else if key.starts_with("Name[") && key.ends_with(']') {
            names.push(val.to_string());
        } else if key == "GenericName" || (key.starts_with("GenericName[") && key.ends_with(']')) {
            generic_names.push(val.to_string());
        } else if key == "Keywords" || (key.starts_with("Keywords[") && key.ends_with(']')) {
            for kw in val.split(';') {
                let k = kw.trim();
                if !k.is_empty() {
                    keywords.push(k.to_string());
                }
            }
        } else if key == "Comment" || (key.starts_with("Comment[") && key.ends_with(']')) {
            comments.push(val.to_string());
        }
    }

    if !entry_type.eq_ignore_ascii_case("Application")
        || no_display
        || hidden
        || exec_raw.is_empty()
    {
        return None;
    }

    let exec_args = parse_exec_line(&exec_raw);
    if exec_args.is_empty() {
        return None;
    }
    let exec_bin = extract_exec_bin(&exec_args);

    if let Some(primary) = default_name {
        names.insert(0, primary);
    }

    Some(DesktopEntry {
        desktop_id: desktop_id.to_string(),
        startup_wm_class,
        exec_args,
        exec_bin,
        names,
        generic_names,
        keywords,
        comments,
    })
}

fn collect_desktop_files(dir: &Path, prefix: &str, depth: usize, out: &mut Vec<(String, PathBuf)>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for item in entries.flatten() {
        let path = item.path();
        if path.is_dir() && depth == 0 {
            if let Some(sub) = path.file_name().and_then(|s| s.to_str()) {
                let next_prefix = if prefix.is_empty() {
                    format!("{}-", sub)
                } else {
                    format!("{}{}-", prefix, sub)
                };
                collect_desktop_files(&path, &next_prefix, depth + 1, out);
            }
        } else if path.extension().and_then(|e| e.to_str()) == Some("desktop") {
            if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                out.push((format!("{}{}", prefix, stem), path));
            }
        }
    }
}

/// Loads all visible `Type=Application` XDG desktop entries on this system.
pub fn load_desktop_entries() -> Vec<DesktopEntry> {
    let home = env::var("HOME").unwrap_or_default();
    let mut seen_ids = HashSet::new();
    let mut entries = Vec::new();

    for dir in xdg_application_dirs(&home) {
        if !dir.is_dir() {
            continue;
        }
        let mut files = Vec::new();
        collect_desktop_files(&dir, "", 0, &mut files);
        for (desktop_id, path) in files {
            if !seen_ids.insert(desktop_id.clone()) {
                continue;
            }
            if let Ok(raw) = fs::read_to_string(&path) {
                if let Some(entry) = parse_desktop_entry(&desktop_id, &raw) {
                    entries.push(entry);
                }
            }
        }
    }

    entries
}

/// Checks whether a `.desktop` entry corresponds to a live Niri window's `app_id`.
pub fn entry_matches_window(entry: &DesktopEntry, window_app_id: &str) -> bool {
    let win_low = window_app_id.trim().to_lowercase();
    if win_low.is_empty() {
        return false;
    }

    if let Some(wm_class) = &entry.startup_wm_class {
        let wm_low = wm_class.trim().to_lowercase();
        if !wm_low.is_empty() && win_low == wm_low {
            return true;
        }
    }

    let id_low = entry.desktop_id.to_lowercase();
    if win_low == id_low
        || id_low.starts_with(&format!("{}-", win_low))
        || win_low.starts_with(&format!("{}-", id_low))
    {
        return true;
    }

    let exec_low = entry.exec_bin.to_lowercase();
    if exec_low.len() >= 3 {
        if win_low == exec_low {
            return true;
        }
        if let Some(last_seg) = win_low.rsplit('.').next() {
            if last_seg == exec_low {
                return true;
            }
        }
    }

    false
}

fn fold_ident(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        for lc in ch.to_lowercase() {
            match lc {
                'ä' => out.push_str("ae"),
                'ö' => out.push_str("oe"),
                'ü' => out.push_str("ue"),
                'ß' => out.push_str("ss"),
                c if c.is_alphanumeric() => out.push(c),
                _ => out.push(' '),
            }
        }
    }
    out
}

fn compact_ident(s: &str) -> String {
    fold_ident(s)
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}

fn tokenize_ident(s: &str) -> Vec<String> {
    fold_ident(s)
        .split_whitespace()
        .filter(|t| t.chars().count() >= 2)
        .map(str::to_string)
        .collect()
}

fn common_prefix_chars(a: &str, b: &str) -> usize {
    a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count()
}

fn trigram_dice(a: &str, b: &str) -> f32 {
    let ca: Vec<char> = a.chars().collect();
    let cb: Vec<char> = b.chars().collect();
    if ca.len() < 3 || cb.len() < 3 {
        return 0.0;
    }
    let mut counts: HashMap<[char; 3], usize> = HashMap::new();
    for w in ca.windows(3) {
        *counts.entry([w[0], w[1], w[2]]).or_insert(0) += 1;
    }
    let total_a = ca.len() - 2;
    let total_b = cb.len() - 2;
    let mut overlap = 0usize;
    for w in cb.windows(3) {
        let key = [w[0], w[1], w[2]];
        if let Some(cnt) = counts.get_mut(&key) {
            if *cnt > 0 {
                *cnt -= 1;
                overlap += 1;
            }
        }
    }
    (2.0 * overlap as f32) / (total_a + total_b) as f32
}

fn token_similarity(a: &str, b: &str) -> f32 {
    if a == b {
        return 1.0;
    }
    let len_a = a.chars().count();
    let len_b = b.chars().count();
    let min_len = len_a.min(len_b);
    let max_len = len_a.max(len_b);
    if min_len < 3 {
        return 0.0;
    }
    if min_len >= 4 && (a.contains(b) || b.contains(a)) {
        let ratio = min_len as f32 / max_len as f32;
        return (0.74 + 0.22 * ratio).min(0.95);
    }
    if min_len >= 4 {
        let lcp = common_prefix_chars(a, b);
        let lcp_score = if lcp >= 5 {
            0.88 * (lcp as f32 / min_len as f32)
        } else {
            0.0
        };
        let dice = trigram_dice(a, b);
        let dice_score = if dice >= 0.50 { 0.90 * dice } else { 0.0 };
        return lcp_score.max(dice_score);
    }
    0.0
}

fn score_label_field(query_compact: &str, query_tokens: &[String], label: &str) -> f32 {
    let label_compact = compact_ident(label);
    if label_compact.is_empty() {
        return 0.0;
    }
    if query_compact == label_compact {
        return 1.0;
    }
    let label_tokens = tokenize_ident(label);
    if label_tokens.is_empty() {
        return 0.0;
    }

    let mut weighted_sum = 0.0f32;
    let mut total_weight = 0.0f32;
    let mut matched_tokens = 0usize;

    for qt in query_tokens {
        let w = qt.chars().count().max(1) as f32;
        let best = label_tokens
            .iter()
            .map(|lt| token_similarity(qt, lt))
            .fold(0.0f32, f32::max);
        if best >= 0.55 {
            matched_tokens += 1;
        }
        weighted_sum += w * best;
        total_weight += w;
    }

    let mut score = if total_weight > 0.0 {
        weighted_sum / total_weight
    } else {
        0.0
    };

    if matched_tokens == query_tokens.len() && query_tokens.len() >= 2 {
        score = (score + 0.08).min(0.98);
    }

    if query_compact.chars().count() >= 5 {
        let compact_best = label_tokens
            .iter()
            .map(|lt| token_similarity(query_compact, lt))
            .chain(std::iter::once(token_similarity(
                query_compact,
                &label_compact,
            )))
            .fold(0.0f32, f32::max);
        score = score.max(compact_best * 0.96);
    }

    score
}

/// Scores how well a [`DesktopEntry`] matches a user/LLM app query (0.0 ..= 1.0).
pub fn score_desktop_entry(entry: &DesktopEntry, query: &str) -> f32 {
    let query_compact = compact_ident(query);
    let query_tokens = tokenize_ident(query);
    if query_compact.is_empty() || query_tokens.is_empty() {
        return 0.0;
    }

    let mut best = 0.0f32;
    let mut consider = |field: &str, weight: f32| {
        let s = score_label_field(&query_compact, &query_tokens, field) * weight;
        if s > best {
            best = s;
        }
    };

    consider(&entry.desktop_id, 1.0);
    if let Some(wm) = &entry.startup_wm_class {
        consider(wm, 1.0);
    }
    consider(&entry.exec_bin, 0.98);
    for n in &entry.names {
        consider(n, 1.0);
    }
    for g in &entry.generic_names {
        consider(g, 0.90);
    }
    for kw in &entry.keywords {
        consider(kw, 0.88);
    }
    for c in &entry.comments {
        consider(c, 0.65);
    }

    best
}

const MIN_DESKTOP_MATCH_SCORE: f32 = 0.55;

/// Matches open Niri windows (`(id, pid, app_id)`) via XDG `.desktop` metadata.
pub fn resolve_open_windows_via_desktop_with_entries(
    windows: &[serde_json::Value],
    entries: &[DesktopEntry],
    app_query: &str,
) -> Vec<(u64, Option<u32>, String)> {
    if windows.is_empty() || entries.is_empty() {
        return Vec::new();
    }

    let mut best_entry: Option<(&DesktopEntry, f32)> = None;
    for entry in entries {
        let has_open_win = windows.iter().any(|w| {
            let app_id = w.get("app_id").and_then(|v| v.as_str()).unwrap_or("");
            entry_matches_window(entry, app_id)
        });
        if !has_open_win {
            continue;
        }
        let score = score_desktop_entry(entry, app_query);
        if score >= MIN_DESKTOP_MATCH_SCORE
            && best_entry
                .as_ref()
                .is_none_or(|(_, best_score)| score > *best_score)
        {
            best_entry = Some((entry, score));
        }
    }

    let Some((winner, _)) = best_entry else {
        return Vec::new();
    };

    windows
        .iter()
        .filter_map(|w| {
            let app_id = w.get("app_id").and_then(|v| v.as_str()).unwrap_or("");
            if !entry_matches_window(winner, app_id) {
                return None;
            }
            let id = w.get("id").and_then(|v| v.as_u64())?;
            let pid = w.get("pid").and_then(|v| v.as_u64()).map(|p| p as u32);
            Some((id, pid, app_id.to_string()))
        })
        .collect()
}

/// Convenience wrapper loading XDG entries from disk and matching against open Niri windows.
pub fn resolve_open_windows_via_desktop(
    windows: &[serde_json::Value],
    app_query: &str,
) -> Vec<(u64, Option<u32>, String)> {
    let entries = load_desktop_entries();
    resolve_open_windows_via_desktop_with_entries(windows, &entries, app_query)
}

/// Resolves the best installed `.desktop` entry to launch for a query.
pub fn resolve_desktop_entry_for_launch_with_entries(
    entries: &[DesktopEntry],
    app_query: &str,
) -> Option<DesktopEntry> {
    let mut best: Option<(&DesktopEntry, f32)> = None;
    for entry in entries {
        let score = score_desktop_entry(entry, app_query);
        if score >= MIN_DESKTOP_MATCH_SCORE
            && best
                .as_ref()
                .is_none_or(|(_, best_score)| score > *best_score)
        {
            best = Some((entry, score));
        }
    }
    best.map(|(e, _)| e.clone())
}

pub fn resolve_desktop_entry_for_launch(app_query: &str) -> Option<DesktopEntry> {
    let entries = load_desktop_entries();
    resolve_desktop_entry_for_launch_with_entries(&entries, app_query)
}

mod semantic;
pub use semantic::*;

#[cfg(test)]
mod tests;
