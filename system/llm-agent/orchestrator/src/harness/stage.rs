//! Live Stage Reporter — makes the harness pipeline observable while it runs.
//!
//! The Omni-Bar starts the orchestrator as a one-shot subprocess and only sees the
//! final JSON. That means the user stares at a generic "analysiert…" animation even
//! when the real work is "model is loading into VRAM". This module closes that gap:
//! every stage transition writes a tiny snapshot to
//! `~/.local/share/balonix/state/harness_stage.json`, which the UI polls while it
//! waits.
//!
//! Design rules:
//! - Best-effort only. A failed write must never break routing.
//! - Atomic-ish (write temp + rename) so the UI never reads half a JSON document.
//! - Neutral module (not a layer) so both `layer2_runtime` and `layer4_scheduler`
//!   can report without creating an upward layer dependency.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StageSnapshot {
    pub stage: u8,
    pub label: String,
    pub ts: u64,
}

pub fn stage_path(home_dir: &str) -> PathBuf {
    std::path::PathBuf::from(home_dir)
        .join(".local/share/balonix/state")
        .join("harness_stage.json")
}

/// Publish the current stage. Never panics, never blocks on failure.
pub fn report(home_dir: &str, stage: u8, label: &str) {
    let path = stage_path(home_dir);
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }

    let snapshot = StageSnapshot {
        stage,
        label: label.to_string(),
        ts: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0),
    };

    let Ok(json) = serde_json::to_string(&snapshot) else {
        return;
    };

    let tmp = path.with_extension("json.tmp");
    if fs::write(&tmp, json).is_ok() {
        let _ = fs::rename(&tmp, &path);
    }
}

/// Remove the snapshot once the response is ready.
pub fn clear(home_dir: &str) {
    let _ = fs::remove_file(stage_path(home_dir));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_writes_a_readable_snapshot() {
        let dir = std::env::temp_dir().join(format!("balonix_stage_{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let home = dir.to_string_lossy().to_string();

        report(&home, 3, "LOADING MODEL INTO VRAM…");

        let raw = fs::read_to_string(stage_path(&home)).expect("snapshot written");
        let parsed: StageSnapshot = serde_json::from_str(&raw).expect("valid json");
        assert_eq!(parsed.stage, 3);
        assert_eq!(parsed.label, "LOADING MODEL INTO VRAM…");
        assert!(parsed.ts > 0);

        clear(&home);
        assert!(!stage_path(&home).exists());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn report_overwrites_previous_stage() {
        let dir = std::env::temp_dir().join(format!("balonix_stage_ow_{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let home = dir.to_string_lossy().to_string();

        report(&home, 1, "ANALYZING INTENT…");
        report(&home, 4, "EXECUTING ACTION…");

        let raw = fs::read_to_string(stage_path(&home)).expect("snapshot written");
        let parsed: StageSnapshot = serde_json::from_str(&raw).expect("valid json");
        assert_eq!(parsed.stage, 4);
        assert_eq!(parsed.label, "EXECUTING ACTION…");

        let _ = fs::remove_dir_all(&dir);
    }
}
