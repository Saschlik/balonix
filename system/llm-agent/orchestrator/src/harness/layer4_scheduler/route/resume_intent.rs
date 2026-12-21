//! Episodic Continuity & Resume Intent (aus route.rs extrahiert, R-01).

use crate::harness::layer7_memory::MemoryStore;

/// Liefert `(Nachricht, Artefakte)` für Resume-Intents, `None` wenn kein Resume-Intent.
pub(super) fn resume_intent_payload(
    q_lower: &str,
    store: &MemoryStore,
) -> Option<(String, Vec<serde_json::Value>)> {
    // Episodic Continuity & Resume Intent (Stage 1 Reflex: < 1 ms)
    let is_resume_intent = q_lower.contains("weiter wo ich")
        || q_lower.contains("weiter wo wir")
        || q_lower.contains("arbeite weiter")
        || q_lower.contains("weiterarbeiten")
        || q_lower.contains("wo war ich")
        || q_lower.contains("zuletzt geöffnet")
        || q_lower.contains("zuletzt gemacht")
        || q_lower.contains("letztes projekt")
        || q_lower.contains("continue where i")
        || q_lower.contains("continue where we")
        || q_lower.contains("resume work")
        || q_lower.contains("resume project")
        || q_lower.contains("last opened")
        || q_lower.contains("what was i working on")
        || q_lower == "resume"
        || q_lower == "continue";

    if !is_resume_intent {
        return None;
    }
    {
        if let Some((target_path, label)) = store.get_last_resume_target() {
            let fname = std::path::Path::new(&target_path)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(&target_path)
                .to_string();
            let is_dir = std::path::Path::new(&target_path).is_dir();
            let mtype = if is_dir {
                "folder"
            } else if target_path.ends_with(".pdf") {
                "pdf"
            } else {
                "code"
            };
            let open_cmd = if is_dir {
                vec!["xdg-open".to_string(), target_path.clone()]
            } else if mtype == "pdf" {
                vec!["zathura".to_string(), "--".to_string(), target_path.clone()]
            } else {
                vec!["xdg-open".to_string(), target_path.clone()]
            };

            let artifact = serde_json::json!({
                "filename": fname,
                "path": target_path,
                "media_type": mtype,
                "preview_image": "",
                "open_cmd": open_cmd
            });

            let msg = format!(
                "✓ Episodischer Kontext wiederhergestellt: {} (Enter zum Öffnen).",
                label
            );
            Some((msg, vec![artifact]))
        } else {
            Some((
                "Kein vorheriges Projekt oder aktiver Arbeitskontext im Gedächtnis gefunden."
                    .to_string(),
                Vec::new(),
            ))
        }
    }
}
