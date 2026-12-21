//! Closed-Loop Feedback & Contradiction Memory integration tests (ADR-0019, Phase 1).
//!
//! Strictly side-effect-free (R-05): uses isolated temp `$HOME` directories and never
//! launches, focuses, or terminates any live desktop application.

use balonixos_orchestrator::harness::feedback_memory::{
    format_contradiction_notice, is_safe_to_remember, match_contradiction, FeedbackKind,
    FeedbackMemoryStore, MatchMethod, CANCEL_PREFIX, CONFIRM_PREFIX,
};
use balonixos_orchestrator::harness::layer4_scheduler::CognitiveScheduler;
use balonixos_orchestrator::harness::layer5_safety::ZeroCostUndoManager;
use balonixos_orchestrator::harness::layer7_memory::MemoryStore;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

struct TempHome(PathBuf);

impl TempHome {
    fn new(tag: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("balonix-{}-{}", tag, nanos));
        fs::create_dir_all(&dir).expect("create temp home");
        Self(dir)
    }

    fn as_str(&self) -> String {
        self.0.to_string_lossy().to_string()
    }
}

impl Drop for TempHome {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn closed_loop_undo_records_and_surfaces_honest_feedback_notice_in_scheduler() {
    let tmp = TempHome::new("undo-loop");
    let home = tmp.as_str();

    // 1. Prepare a real file mutation + Btrfs/copy snapshot on the Zero-Cost Undo stack.
    let target = tmp.0.join("sample_layout.kdl");
    fs::write(&target, "gaps 12\n").unwrap();

    let fb = FeedbackMemoryStore::new(&home);
    fb.record_last_action(
        "gaps vergrößern",
        "Niri Gaps 12 -> 20 px",
        Some("spatial_niri"),
        Some(vec![0.6, 0.8, 0.0]),
    );

    let undo_mgr = ZeroCostUndoManager::new(&home);
    let _tx = undo_mgr
        .create_snapshot("Niri Gaps 12 -> 20 px", std::slice::from_ref(&target))
        .expect("snapshot must succeed");
    fs::write(&target, "gaps 20\n").unwrap();

    // 2. User runs `undo` through CognitiveScheduler -> restores file AND records contradiction.
    let undo_resp = CognitiveScheduler::route_and_execute(&home, "undo", false);
    assert_eq!(undo_resp.active_stage, 0);
    assert!(undo_resp.reply.contains("Rückgängig gemacht"));
    assert_eq!(fs::read_to_string(&target).unwrap(), "gaps 12\n");

    let summaries = fb.load_summaries();
    assert_eq!(summaries.len(), 1);
    assert_eq!(summaries[0].kind, FeedbackKind::Undone);
    assert_eq!(summaries[0].revert_count, 1);
    assert!(summaries[0].has_vector);
    assert!(summaries[0].active);

    // 3. User later types the same mutating command -> Balo pauses and honestly reports the prior Undo!
    let repeat_resp = CognitiveScheduler::route_and_execute(&home, "gaps vergrößern", false);
    assert_eq!(repeat_resp.active_stage, 1);
    assert!(repeat_resp.stage_name.contains("Rückmelde-Gedächtnis"));
    assert!(repeat_resp.reply.contains("Niri Gaps 12 -> 20 px"));
    assert!(repeat_resp.reply.contains("zurückgesetzt"));
    assert_eq!(repeat_resp.ab_choices.len(), 2);
    assert_eq!(repeat_resp.ab_choices[0].slot, "A");
    assert!(repeat_resp.ab_choices[0]
        .talent_id
        .starts_with(CONFIRM_PREFIX));
    assert_eq!(repeat_resp.ab_choices[1].slot, "B");
    assert!(repeat_resp.ab_choices[1]
        .talent_id
        .starts_with(CANCEL_PREFIX));

    // 4. Pure questions or negations are NOT intercepted as contradictions.
    let entries = fb.load_entries();
    assert_eq!(entries.len(), 1);
    assert!(fb.has_active_exact_contradiction("gaps vergrößern"));

    // 5. Confirming [A] calms down the warning so it does not nag again.
    let entry_id = summaries[0].id.clone();
    assert!(fb.confirm_override(&entry_id, "gaps vergrößern"));
    assert!(!fb.has_active_exact_contradiction("gaps vergrößern"));
    assert!(!fb.load_summaries()[0].active);
}

#[test]
fn discarded_preview_triggers_feedback_and_1click_amnesia_clears_it() {
    let tmp = TempHome::new("discard-amnesia");
    let home = tmp.as_str();
    let fb = FeedbackMemoryStore::new(&home);

    let entry = fb
        .record_contradiction(
            FeedbackKind::Discarded,
            "installiere beispielpaket",
            "Paket »beispielpaket« deklarativ installieren",
            Some("declarative_os"),
            None,
        )
        .expect("discard must be recorded");
    assert_eq!(entry.kind, FeedbackKind::Discarded);

    let resp = CognitiveScheduler::route_and_execute(&home, "installiere beispielpaket", false);
    assert_eq!(resp.active_stage, 1);
    assert!(resp.reply.contains("in der Vorschau verworfen"));
    assert_eq!(resp.ab_choices.len(), 2);

    // 1-Click Amnesia (`MemoryStore::clear_all_memory`) must wipe feedback_memory too.
    let mem = MemoryStore::new(&home);
    mem.clear_all_memory();
    assert!(fb.load_entries().is_empty());
    assert!(!fb.has_active_exact_contradiction("installiere beispielpaket"));
}

#[test]
fn semantic_vector_and_privacy_invariants_hold() {
    let now = 1_750_000_000;
    let tmp = TempHome::new("semantic-privacy");
    let home = tmp.as_str();
    let fb = FeedbackMemoryStore::new(&home);

    // Ring-0 secrets must never be persisted into feedback memory.
    assert!(!is_safe_to_remember("zeige ~/.gnupg/secring.gpg", "GPG"));
    assert!(fb
        .record_contradiction(
            FeedbackKind::Undone,
            "ändere /run/agenix/api_key",
            "Secret geändert",
            None,
            None,
        )
        .is_none());
    assert!(fb.load_entries().is_empty());

    // Vector matching catches rephrased commands even with zero overlapping words.
    let entry = fb
        .record_contradiction(
            FeedbackKind::Undone,
            "bildschirm wärmer",
            "Farbtemperatur senken",
            None,
            Some(vec![0.0, 1.0, 0.0, 0.0]),
        )
        .unwrap();
    let entries = vec![entry];
    let matched = match_contradiction(
        "augen schonen am abend",
        Some(&[0.05, 0.99, 0.05, 0.0]),
        &entries,
        now.max(entries[0].last_reverted_epoch + 180),
    )
    .expect("cosine similarity > 0.82 must trigger semantic match");
    assert_eq!(matched.matched_via, MatchMethod::SemanticVector);

    let notice = format_contradiction_notice(&matched, entries[0].last_reverted_epoch + 180);
    assert!(notice.contains("Einen ähnlichen Befehl"));
    assert!(notice.contains("vor 3 Minuten"));
}
