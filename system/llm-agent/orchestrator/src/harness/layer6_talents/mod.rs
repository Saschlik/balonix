//! Layer 6: OS Tool-Execution & IPC (Die „Begabungen / Talente“ in Rust)
//!
//! - Developer-owned `trait Talent` compiled in Rust (no self-mutating AI spaghetti scripts).
//! - Atomic Multi-File Bundled Transactions (`BundledTransactionDiff`): Combines multiple
//!   declarative changes into ONE unified TL;DR Disclaimer-Card with collapsed diffs by default.
//! - Focus-Aware Execution: Automatically receives the active Niri `FocusedWindowContext`.
//! - Live Progress tied natively to the spinning Balonix logo on `Mod + Space`.

pub mod apps;
pub mod apps_desktop;
pub mod apps_exec;
pub mod btrfs_timetravel;
pub mod calendar_web;
pub mod clipboard_vault;
pub mod clock_app;
pub mod connectivity;
pub mod creative_bridges;
pub mod declarative;
pub mod design_inspector;
pub mod doctor;
pub mod documents;
pub mod media_tools;
pub mod pdf_studio;
pub mod recipes;
pub mod scenes;
pub mod schedule;
pub mod search;
pub mod spatial;
pub mod storage_detective;
pub mod studio;
pub mod system_inspect;
pub mod time_tracker;
pub mod unit_calc;
pub mod vector_os;
pub mod vision;
pub mod voice;
pub mod wiki;

use crate::harness::layer5_safety::{AstDiagnostic, SafetyZone};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileMutationSpec {
    pub file_path: String,
    pub description: String,
    pub diff_preview: String,
    pub new_content: String,
    pub ast_check: AstDiagnostic,
    /// Standard: true (TL;DR principle — diffs are collapsed by default in the UI)
    pub collapsed_by_default: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BundledTransactionDiff {
    pub transaction_title: String,
    pub tldr_summary: String,
    pub safety_zone: SafetyZone,
    pub disclaimer_text: String,
    pub valid: bool,
    pub mutations: Vec<FileMutationSpec>,
    pub combined_diff: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TalentDescriptor {
    pub id: String,
    pub name_de: String,
    pub description: String,
    pub tool_signatures: Vec<String>,
    pub safety_zone: SafetyZone,
    pub semantic_keywords: Vec<String>,
}

/// Core Rust Trait for all BalonixOS Talents (Begabungen).
#[allow(dead_code)]
pub trait Talent {
    fn descriptor(&self) -> TalentDescriptor;
}

pub struct TalentRegistry;

mod registry;

#[cfg(test)]
mod tests;
