//! Temporal Co-Occurrence Project-Graph Engine Client
//!
//! Interacts with ~/.local/share/balonix/project_graph.sqlite via
//! scripts/desktop_apps/balonix_project_graph.py.
//! Provides zero-latency graph queries, co-occurrence tracking, and workspace layout bundling.

use serde::{Deserialize, Serialize};
use std::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphArtifact {
    pub id: u64,
    pub node_type: String, // "project", "file", "app", "tag"
    pub identifier: String,
    pub display_name: String,
    pub relation: String,
    pub weight: f64,
    pub last_seen_at: u64,
    pub last_co_occurred_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LayoutRecommendation {
    pub columns: u32,
    pub proportions: String,
    pub left: String,
    pub center: String,
    pub right: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NodeSummary {
    pub identifier: String,
    pub display_name: String,
    pub node_type: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceBundle {
    pub root: NodeSummary,
    pub related_files: Vec<GraphArtifact>,
    pub related_apps: Vec<GraphArtifact>,
    pub related_projects: Vec<GraphArtifact>,
    pub layout_recommendation: LayoutRecommendation,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecentProjectItem {
    pub identifier: String,
    pub display_name: String,
    pub last_seen_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphStatus {
    pub node_count: u64,
    pub edge_count: u64,
    pub session_count: u64,
    pub recent_projects: Vec<RecentProjectItem>,
}

pub struct ProjectGraphEngine;

impl ProjectGraphEngine {
    /// Records simultaneously active items (e.g. project directory, active file buffer, active tool)
    /// and strengthens their co-occurrence edge in project_graph.sqlite.
    pub fn record_co_occurrence(home_dir: &str, items: &[&str]) -> Result<(), String> {
        let valid_items: Vec<&str> = items
            .iter()
            .copied()
            .filter(|s| !s.trim().is_empty())
            .collect();

        if valid_items.is_empty() {
            return Ok(());
        }

        let repo_root = crate::harness::resolve_balonix_root(home_dir);
        let script = repo_root.join("scripts/desktop_apps/balonix_project_graph.py");
        if !script.exists() {
            return Err("balonix_project_graph.py script not found".to_string());
        }

        let py_bin = crate::harness::resolve_system_bin("python3");
        let mut cmd = Command::new(py_bin);
        cmd.arg(&script)
            .arg("--home")
            .arg(home_dir)
            .arg("record")
            .arg("--items");

        for it in valid_items {
            cmd.arg(it);
        }

        let output = cmd.output().map_err(|e| e.to_string())?;
        if output.status.success() {
            Ok(())
        } else {
            let err_msg = String::from_utf8_lossy(&output.stderr);
            Err(format!("Project-Graph record failed: {}", err_msg))
        }
    }

    /// Queries top co-occurring artifacts (files, apps, sub-projects) related to the given target.
    pub fn query_related(
        home_dir: &str,
        target: &str,
        limit: usize,
        filter_type: Option<&str>,
    ) -> Vec<GraphArtifact> {
        let repo_root = crate::harness::resolve_balonix_root(home_dir);
        let script = repo_root.join("scripts/desktop_apps/balonix_project_graph.py");
        if !script.exists() {
            return Vec::new();
        }

        let py_bin = crate::harness::resolve_system_bin("python3");
        let mut cmd = Command::new(py_bin);
        cmd.arg(&script)
            .arg("--home")
            .arg(home_dir)
            .arg("related")
            .arg(target)
            .arg("--limit")
            .arg(limit.to_string());

        if let Some(ft) = filter_type {
            cmd.arg("--type").arg(ft);
        }

        if let Ok(output) = cmd.output() {
            if output.status.success() {
                if let Ok(artifacts) = serde_json::from_slice::<Vec<GraphArtifact>>(&output.stdout)
                {
                    return artifacts;
                }
            }
        }

        Vec::new()
    }

    /// Retrieves a rich Workspace Bundle with co-occurring reference files, tools, and suggested Niri layout.
    pub fn get_workspace_bundle(home_dir: &str, target: &str) -> Option<WorkspaceBundle> {
        let repo_root = crate::harness::resolve_balonix_root(home_dir);
        let script = repo_root.join("scripts/desktop_apps/balonix_project_graph.py");
        if !script.exists() {
            return None;
        }

        let py_bin = crate::harness::resolve_system_bin("python3");
        let mut cmd = Command::new(py_bin);
        cmd.arg(&script)
            .arg("--home")
            .arg(home_dir)
            .arg("workspace")
            .arg(target);

        if let Ok(output) = cmd.output() {
            if output.status.success() {
                if let Ok(bundle) = serde_json::from_slice::<WorkspaceBundle>(&output.stdout) {
                    return Some(bundle);
                }
            }
        }

        None
    }

    /// Queries status and statistics of the local Project-Graph.
    pub fn get_status(home_dir: &str) -> Result<GraphStatus, String> {
        let repo_root = crate::harness::resolve_balonix_root(home_dir);
        let script = repo_root.join("scripts/desktop_apps/balonix_project_graph.py");
        if !script.exists() {
            return Err("balonix_project_graph.py not found".to_string());
        }

        let py_bin = crate::harness::resolve_system_bin("python3");
        let mut cmd = Command::new(py_bin);
        cmd.arg(&script).arg("--home").arg(home_dir).arg("status");

        let output = cmd.output().map_err(|e| e.to_string())?;
        if output.status.success() {
            serde_json::from_slice::<GraphStatus>(&output.stdout)
                .map_err(|e| format!("Failed to parse graph status: {}", e))
        } else {
            Err(String::from_utf8_lossy(&output.stderr).to_string())
        }
    }
}
