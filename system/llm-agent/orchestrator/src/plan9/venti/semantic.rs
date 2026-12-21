//! Semantic and deterministic offline search across `balo-venti` snapshots.

use super::{VentiSnapshot, VentiStore};
use crate::plan9::cosine_similarity;
use crate::plan9::plumber::TextEmbedder;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VentiSearchHit {
    pub id: String,
    pub epoch: u64,
    pub label: String,
    pub root_path: String,
    pub tree_score: String,
    pub score: f32,
    pub mode: String,
    pub matched_files: Vec<String>,
}

fn tokenize_lower(text: &str) -> BTreeSet<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| t.len() >= 2)
        .map(|s| s.to_string())
        .collect()
}

fn lexical_overlap(query_tokens: &BTreeSet<String>, snap: &VentiSnapshot) -> f32 {
    if query_tokens.is_empty() {
        return 0.0;
    }
    let mut doc = format!("{} {} {}", snap.label, snap.root_path, snap.summary_text);
    for e in snap.entries.iter().take(60) {
        doc.push(' ');
        doc.push_str(&e.rel_path);
    }
    let doc_lower = doc.to_lowercase();
    let doc_tokens = tokenize_lower(&doc_lower);

    let mut hits = 0.0f32;
    for qt in query_tokens {
        if doc_tokens.contains(qt) || doc_lower.contains(qt.as_str()) {
            hits += 1.0;
        }
    }
    hits / (query_tokens.len() as f32)
}

fn matching_files(query_tokens: &BTreeSet<String>, snap: &VentiSnapshot) -> Vec<String> {
    snap.entries
        .iter()
        .filter(|e| {
            let low = e.rel_path.to_lowercase();
            query_tokens.iter().any(|qt| low.contains(qt.as_str()))
        })
        .take(5)
        .map(|e| e.rel_path.clone())
        .collect()
}

/// Searches sealed snapshots via hybrid vector cosine (`0.75`) + lexical overlap (`0.25`),
/// gracefully falling back to 100% deterministic lexical ranking when embeddings are unavailable.
pub fn search_snapshots(
    store: &VentiStore,
    query: &str,
    limit: usize,
    embedder: Option<&dyn TextEmbedder>,
) -> Vec<VentiSearchHit> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }

    let snaps = store.load_all_snapshots();
    if snaps.is_empty() {
        return Vec::new();
    }

    let query_tokens = tokenize_lower(trimmed);
    let query_vec = embedder.and_then(|e| e.embed(trimmed).ok());
    let mut hits = Vec::new();

    for snap in snaps {
        let lex = lexical_overlap(&query_tokens, &snap);
        let (final_score, mode) = match (&query_vec, &snap.embedding) {
            (Some(qv), Some(sv)) if qv.len() == sv.len() && !qv.is_empty() => {
                let cos = cosine_similarity(qv, sv).max(0.0);
                (0.75 * cos + 0.25 * lex, "hybrid_vector")
            }
            _ => (lex, "lexical_fallback"),
        };

        if final_score >= 0.15 {
            hits.push(VentiSearchHit {
                matched_files: matching_files(&query_tokens, &snap),
                id: snap.id,
                epoch: snap.epoch,
                label: snap.label,
                root_path: snap.root_path,
                tree_score: snap.tree_score,
                score: (final_score * 1000.0).round() / 1000.0,
                mode: mode.to_string(),
            });
        }
    }

    hits.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| b.epoch.cmp(&a.epoch))
    });
    hits.truncate(limit.clamp(1, 50));
    hits
}
