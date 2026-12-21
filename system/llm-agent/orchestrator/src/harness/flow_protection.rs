//! Stylus- & Render-Flow-Protection Client
//!
//! Detects active creative rendering (Blender, DaVinci Resolve, Kdenlive, ffmpeg, OBS, DAWs)
//! and shields the desktop workflow by:
//! - Activating Quickshell DND to suppress intrusive notification popups
//! - Yielding background indexing loads (balo-indexer SIGSTOP) so CPU/GPU has 0% contention.

use serde::{Deserialize, Serialize};
use std::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActiveWorkload {
    pub name: String,
    pub label: String,
    pub pids: Vec<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FlowProtectionStatus {
    pub shield_active: bool,
    pub is_rendering: bool,
    pub active_workloads: Vec<ActiveWorkload>,
    pub indexer_paused: bool,
    pub dnd_active: bool,
    pub details: serde_json::Value,
}

pub struct FlowProtectionEngine;

impl FlowProtectionEngine {
    pub fn get_status(home_dir: &str) -> Result<FlowProtectionStatus, String> {
        let repo_root = crate::harness::resolve_balonix_root(home_dir);
        let script = repo_root.join("scripts/desktop_apps/balonix_flow_protection.py");
        if !script.exists() {
            return Err("balonix_flow_protection.py not found".to_string());
        }

        let py_bin = crate::harness::resolve_system_bin("python3");
        let output = Command::new(py_bin)
            .arg(&script)
            .arg("status")
            .output()
            .map_err(|e| e.to_string())?;

        if output.status.success() {
            serde_json::from_slice::<FlowProtectionStatus>(&output.stdout)
                .map_err(|e| format!("Failed to parse flow status: {}", e))
        } else {
            Err(String::from_utf8_lossy(&output.stderr).to_string())
        }
    }

    pub fn set_protection(
        home_dir: &str,
        enable: bool,
        reason: Option<&str>,
    ) -> Result<serde_json::Value, String> {
        let repo_root = crate::harness::resolve_balonix_root(home_dir);
        let script = repo_root.join("scripts/desktop_apps/balonix_flow_protection.py");
        if !script.exists() {
            return Err("balonix_flow_protection.py not found".to_string());
        }

        let action = if enable { "enable" } else { "disable" };
        let py_bin = crate::harness::resolve_system_bin("python3");
        let mut cmd = Command::new(py_bin);
        cmd.arg(&script).arg(action);
        if let Some(r) = reason {
            cmd.arg(r);
        }

        let output = cmd.output().map_err(|e| e.to_string())?;
        if output.status.success() {
            serde_json::from_slice::<serde_json::Value>(&output.stdout)
                .map_err(|e| format!("Failed to parse response: {}", e))
        } else {
            Err(String::from_utf8_lossy(&output.stderr).to_string())
        }
    }

    pub fn auto_shield(home_dir: &str) -> Result<FlowProtectionStatus, String> {
        let repo_root = crate::harness::resolve_balonix_root(home_dir);
        let script = repo_root.join("scripts/desktop_apps/balonix_flow_protection.py");
        if !script.exists() {
            return Err("balonix_flow_protection.py not found".to_string());
        }

        let py_bin = crate::harness::resolve_system_bin("python3");
        let output = Command::new(py_bin)
            .arg(&script)
            .arg("auto")
            .output()
            .map_err(|e| e.to_string())?;

        if output.status.success() {
            serde_json::from_slice::<FlowProtectionStatus>(&output.stdout)
                .map_err(|e| format!("Failed to parse auto status: {}", e))
        } else {
            Err(String::from_utf8_lossy(&output.stderr).to_string())
        }
    }
}
