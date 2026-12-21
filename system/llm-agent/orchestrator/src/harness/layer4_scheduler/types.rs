//! Scheduler Types, Traits & DTOs

use crate::harness::layer5_safety::UndoTransaction;
use crate::harness::layer6_talents::BundledTransactionDiff;
use serde::{Deserialize, Serialize};

/// Strukturierter Zustand für die UI-Transaktionskarte (Vorschau, Ausgeführt, Rückgängig).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TransactionCardInfo {
    pub tx_id: String,
    /// `"preview"`, `"executed"` oder `"undone"`.
    pub status: String,
    pub summary: String,
    pub timestamp_epoch: u64,
    pub files_count: usize,
    pub reversible: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undone_at_epoch: Option<u64>,
}

impl TransactionCardInfo {
    pub fn from_executed(tx: &UndoTransaction) -> Self {
        Self {
            tx_id: tx.tx_id.clone(),
            status: "executed".to_string(),
            summary: tx.summary.clone(),
            timestamp_epoch: tx.timestamp_epoch,
            files_count: tx.files.len(),
            reversible: !tx.files.is_empty(),
            undone_at_epoch: None,
        }
    }

    pub fn from_undone(tx: &UndoTransaction, undone_at_epoch: u64) -> Self {
        Self {
            tx_id: tx.tx_id.clone(),
            status: "undone".to_string(),
            summary: tx.summary.clone(),
            timestamp_epoch: tx.timestamp_epoch,
            files_count: tx.files.len(),
            reversible: false,
            undone_at_epoch: Some(undone_at_epoch),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AbChoiceOption {
    pub slot: String, // "A" or "B"
    pub talent_id: String,
    pub label: String,
    pub execute_query: String,
}

/// Abstract `ConceptPlanner` trait for Stage 2 (Grammar-DAG today, drop-in NCM Coarse-to-Fine weights tomorrow).
pub trait ConceptPlanner {
    fn decompose_into_dag(&self, query: &str) -> Vec<String>;
}

pub struct GrammarDagPlanner;

impl ConceptPlanner for GrammarDagPlanner {
    fn decompose_into_dag(&self, query: &str) -> Vec<String> {
        query
            .split([',', ';'])
            .flat_map(|part| part.split(" und "))
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect()
    }
}

/// Strukturierte Quellenangabe für Antworten, die auf fremden Inhalten beruhen
/// (Wikipedia, Web, Dokumente).
///
/// Warum ein eigenes Feld statt einer Textzeile am Ende: Die Attribution stand
/// vorher als letzte Zeile im Fließtext. Sobald die Antwort länger als das
/// Antwortfenster war (`maxContentHeight`), lag sie außerhalb des sichtbaren
/// Bereichs — die Lizenzangabe (CC BY-SA 4.0) war damit nicht mehr erfüllt.
/// Als Feld ist sie unabhängig von der Textlänge, maschinell prüfbar und
/// klickbar darstellbar.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SourceRef {
    /// Anzeigename der Quelle, z. B. `Wikipedia`.
    pub label: String,
    /// Titel des zugrunde liegenden Artikels/Dokuments.
    pub title: String,
    /// Vollständige, klickbare URL.
    pub url: String,
    /// Lizenz der Inhalte, z. B. `CC BY-SA 4.0`.
    pub license: String,
    /// Sprachkürzel der Quelle (`de`, `en`, …), wenn bekannt.
    pub lang: Option<String>,
}

impl SourceRef {
    /// Wikipedia-Quelle mit korrekter CC-BY-SA-Attribution.
    pub fn wikipedia(
        title: impl Into<String>,
        url: impl Into<String>,
        lang: impl Into<String>,
    ) -> Self {
        Self {
            label: "Wikipedia".to_string(),
            title: title.into(),
            url: url.into(),
            license: "CC BY-SA 4.0".to_string(),
            lang: Some(lang.into()),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HarnessRouteResponse {
    pub r#type: String,
    pub active_stage: u8,
    pub stage_name: String,
    pub show_stage_telemetry: bool,
    pub latency_ms: f64,
    pub summary: String,
    pub reply: String,
    pub response: String,
    pub artifacts: Vec<serde_json::Value>,
    pub ab_choices: Vec<AbChoiceOption>,
    pub bundled_transaction: Option<BundledTransactionDiff>,
    pub pain_memory_chip: Option<String>,
    pub can_undo: bool,
    pub focused_app_id: Option<String>,
    /// Quellen, auf denen die Antwort beruht. Leer bei rein lokalen Antworten.
    #[serde(default)]
    pub sources: Vec<SourceRef>,
    /// Optionale Transaktions-Metadaten für die UI-Transaktionskarte (inkl. Undo-Button).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transaction: Option<TransactionCardInfo>,
}
