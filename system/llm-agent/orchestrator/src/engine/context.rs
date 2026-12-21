//! Context Window Slices & SecretShield Manager for BalonixOS Balo-Engine.
//!
//! Manages LLM context budget using prioritized, zero-copy `ContextSlice` instances.
//! Enforces Level 0 SecretShield (never reads clipboard from password managers)
//! and provides sliding-window eviction so local models (Gemma 4 E2B) never overflow.

use super::error::EngineError;
use std::borrow::Cow;
use std::collections::HashSet;

pub const SENSITIVE_APP_IDS: &[&str] = &[
    "keepassxc",
    "org.keepassxc.KeePassXC",
    "1password",
    "bitwarden",
    "org.gnome.Seahorse",
    "gcr-prompter",
    "pinentry",
    "pinentry-qt",
    "pinentry-curses",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SliceKind {
    SystemIdentity,   // Pinned system identity & immutable distro invariants
    ToolCatalog,      // Function schemas & talent descriptions
    FocusedWindow,    // Active Niri window (app_id, title, workspace)
    AmbientSelection, // Primary selection / clipboard (SecretShield guarded)
    SystemVitals,     // Live hardware metrics (CPU/RAM/GPU/PipeWire/Displays)
    EpisodicMemory,   // Learned A/B preferences & user history
    ReActHistory,     // Sliding-window Thought -> Action -> Observation steps
    ActiveScratchpad, // Pending declarative patch or diff
}

impl SliceKind {
    pub fn default_priority(&self) -> u8 {
        match self {
            SliceKind::SystemIdentity => 255, // Immutable & pinned
            SliceKind::FocusedWindow => 240,  // Pinned context anchor
            SliceKind::ToolCatalog => 220,    // Pinned execution capabilities
            SliceKind::ActiveScratchpad => 200,
            SliceKind::ReActHistory => 180,     // Sliding window
            SliceKind::SystemVitals => 150,     // Compacted on pressure
            SliceKind::EpisodicMemory => 120,   // Evictable
            SliceKind::AmbientSelection => 100, // Evictable / truncatable
        }
    }
}

/// A zero-copy slice of context with explicit token budgeting and taint metadata.
#[derive(Debug, Clone)]
pub struct ContextSlice<'a> {
    pub kind: SliceKind,
    pub priority: u8,
    pub content: Cow<'a, str>,
    pub max_tokens: usize,
    pub is_tainted: bool,
    pub is_shielded: bool,
}

impl<'a> ContextSlice<'a> {
    pub fn new(kind: SliceKind, content: Cow<'a, str>, max_tokens: usize) -> Self {
        Self {
            kind,
            priority: kind.default_priority(),
            content,
            max_tokens,
            is_tainted: false,
            is_shielded: false,
        }
    }

    pub fn new_shielded(kind: SliceKind, reason: Cow<'a, str>) -> Self {
        Self {
            kind,
            priority: kind.default_priority(),
            content: reason,
            max_tokens: 64,
            is_tainted: false,
            is_shielded: true,
        }
    }

    /// Approximate token count (1 token ~= 4 chars for UTF-8 German/English text).
    #[inline]
    pub fn estimated_tokens(&self) -> usize {
        self.content.len().div_ceil(4)
    }

    /// Enforces hard slice limit by slicing the underlying string cleanly at char boundaries.
    pub fn truncate_to_budget(&mut self) {
        let max_chars = self.max_tokens * 4;
        if self.content.len() > max_chars {
            // Find valid UTF-8 character boundary
            let mut boundary = max_chars;
            while boundary > 0 && !self.content.is_char_boundary(boundary) {
                boundary -= 1;
            }
            let truncated = format!("{}… [truncated]", &self.content[..boundary]);
            self.content = Cow::Owned(truncated);
        }
    }

    /// Enforces sliding-window pruning for temporal sequences (ReAct history):
    /// Discards the OLDEST entries from the beginning (FIFO) while preserving the NEWEST steps.
    pub fn prune_fifo_to_budget(&mut self) {
        let max_chars = self.max_tokens * 4;
        if self.content.len() > max_chars {
            let excess = self.content.len() - max_chars;
            // Seek forward to the next clean step boundary "\nStep " or newline
            let cut_offset = if let Some(step_pos) = self.content[excess..].find("\nStep ") {
                excess + step_pos + 1
            } else if let Some(nl_pos) = self.content[excess..].find('\n') {
                excess + nl_pos + 1
            } else {
                let mut b = excess;
                while b < self.content.len() && !self.content.is_char_boundary(b) {
                    b += 1;
                }
                b
            };

            let pruned = format!(
                "[... ältere ReAct-Schritte verworfen (FIFO-Pruning)]\n{}",
                &self.content[cut_offset..]
            );
            self.content = Cow::Owned(pruned);
        }
    }
}

pub struct ContextBudget {
    pub total_token_budget: usize,
    pub system_budget: usize,
    pub perception_budget: usize,
    pub history_budget: usize,
}

impl Default for ContextBudget {
    fn default() -> Self {
        // Tuned for Gemma 4 E2B (4096 context window)
        Self {
            total_token_budget: 3584, // Headroom for LLM generation (512 tokens)
            system_budget: 1024,
            perception_budget: 768,
            history_budget: 1536,
        }
    }
}

pub struct ContextManager<'a> {
    slices: Vec<ContextSlice<'a>>,
    budget: ContextBudget,
    sensitive_apps: HashSet<&'static str>,
}

impl<'a> ContextManager<'a> {
    pub fn new(budget: ContextBudget) -> Self {
        let mut sensitive_apps = HashSet::new();
        for &app in SENSITIVE_APP_IDS {
            sensitive_apps.insert(app);
        }

        Self {
            slices: Vec::new(),
            budget,
            sensitive_apps,
        }
    }

    /// Checks whether the focused app is a password vault (Level 0 SecretShield).
    pub fn is_sensitive_window(&self, app_id: &str) -> bool {
        let app_lower = app_id.to_lowercase();
        self.sensitive_apps
            .iter()
            .any(|&s| app_lower == s.to_lowercase())
    }

    /// Appends a context slice into the manager.
    pub fn add_slice(&mut self, mut slice: ContextSlice<'a>) {
        if slice.kind == SliceKind::ReActHistory {
            slice.prune_fifo_to_budget();
        } else {
            slice.truncate_to_budget();
        }
        self.slices.push(slice);
    }

    /// Adds ambient selection or clipboard, applying SecretShield protection automatically.
    pub fn add_ambient_selection(&mut self, focused_app_id: &str, raw_selection: Option<&'a str>) {
        if self.is_sensitive_window(focused_app_id) {
            let slice = ContextSlice::new_shielded(
                SliceKind::AmbientSelection,
                Cow::Borrowed("<secret_shield>Gesperrt: Aktives Fenster ist ein Passwortmanager.</secret_shield>"),
            );
            self.slices.push(slice);
            return;
        }

        if let Some(text) = raw_selection {
            let trimmed = text.trim();
            if !trimmed.is_empty() {
                let mut slice = ContextSlice::new(
                    SliceKind::AmbientSelection,
                    Cow::Borrowed(trimmed),
                    self.budget.perception_budget / 2,
                );
                // Mark ambient clipboard data as tainted to activate prompt-injection defenses
                slice.is_tainted = true;
                slice.truncate_to_budget();
                self.slices.push(slice);
            }
        }
    }

    /// Compiles all active context slices into a coherent prompt string,
    /// sorting by priority and dropping/pruning lower-priority slices if total budget is exceeded.
    /// Implements sliding-window pruning for ReAct history to protect the KV-cache.
    pub fn render_prompt(&mut self) -> Result<String, EngineError> {
        // Sort slices by priority descending (highest priority preserved first)
        self.slices
            .sort_by_key(|slice| std::cmp::Reverse(slice.priority));

        let mut accumulated_tokens = 0;
        let mut included_slices = Vec::new();

        for slice in &mut self.slices {
            let est = slice.estimated_tokens();
            if accumulated_tokens + est <= self.budget.total_token_budget || slice.priority >= 240 {
                accumulated_tokens += est;
                included_slices.push(slice.clone());
            } else if slice.kind == SliceKind::ReActHistory {
                // Chip Huyen AI Engineering: Sliding-Window Context Pruning (FIFO)
                // Discard the OLDEST steps from the beginning and preserve the newest observations
                let mut pruned = slice.clone();
                let available_tokens = self
                    .budget
                    .total_token_budget
                    .saturating_sub(accumulated_tokens);
                if available_tokens >= 64 {
                    pruned.max_tokens = available_tokens;
                    pruned.prune_fifo_to_budget();
                    accumulated_tokens += pruned.estimated_tokens();
                    included_slices.push(pruned);
                }
                break;
            }
        }

        // Re-order preserved slices logically: System -> Vitals -> Window -> Memory -> History -> Scratchpad
        let logical_order = [
            SliceKind::SystemIdentity,
            SliceKind::ToolCatalog,
            SliceKind::FocusedWindow,
            SliceKind::SystemVitals,
            SliceKind::AmbientSelection,
            SliceKind::EpisodicMemory,
            SliceKind::ReActHistory,
            SliceKind::ActiveScratchpad,
        ];

        let mut output = String::with_capacity(accumulated_tokens * 4);
        for kind in logical_order {
            for slice in &included_slices {
                if slice.kind == kind {
                    output.push_str(&slice.content);
                    output.push_str("\n\n");
                }
            }
        }

        Ok(output.trim().to_string())
    }

    /// Returns true if any included slice is marked as tainted (e.g. from clipboard or external web content).
    pub fn is_context_tainted(&self) -> bool {
        self.slices.iter().any(|s| s.is_tainted)
    }
}

/// Reciprocal Rank Fusion (RRF) algorithm (Cormack et al., 2009; Chip Huyen 'AI Engineering' Ch. 6).
/// Combines lexical/keyword ranking and dense embedding vector ranking into a single unified score:
/// Score(D) = \sum_{i=1}^n \frac{1}{k + r_i(D)} with standard constant k = 60.
pub fn reciprocal_rank_fusion(
    lexical_ranking: &[(String, usize)],
    vector_ranking: &[(String, usize)],
    k: usize,
) -> Vec<(String, f64)> {
    use std::collections::HashMap;
    let mut scores: HashMap<String, f64> = HashMap::new();
    let k_f64 = k as f64;

    for (item, rank) in lexical_ranking {
        let score = 1.0 / (k_f64 + (*rank as f64));
        *scores.entry(item.clone()).or_insert(0.0) += score;
    }

    for (item, rank) in vector_ranking {
        let score = 1.0 / (k_f64 + (*rank as f64));
        *scores.entry(item.clone()).or_insert(0.0) += score;
    }

    let mut ranked_list: Vec<(String, f64)> = scores.into_iter().collect();
    ranked_list.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    ranked_list
}
