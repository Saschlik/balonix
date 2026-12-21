//! Pure temp-home integration tests for ADR-0020 Decision-First Pipeline.
//!
//! Strictly side-effect-free (R-05): uses an isolated temp `$HOME` directory and
//! verifies Stage-1 Decision-Pipeline execution without waking Gemma 4 or touching
//! live desktop processes.

use balonixos_orchestrator::harness::layer4_scheduler::CognitiveScheduler;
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
fn scheduler_executes_timer_in_stage1_without_llm_and_persists_state() {
    let tmp = TempHome::new("decision-timer");
    let home = tmp.as_str();

    let resp = CognitiveScheduler::route_and_execute(
        &home,
        "stelle einen timer auf 10 minuten Tee",
        false,
    );

    assert_eq!(resp.active_stage, 1);
    assert!(
        resp.stage_name.contains("Decision-Pipeline"),
        "expected Decision-Pipeline stage, got: {}",
        resp.stage_name
    );
    assert!(
        resp.reply.contains("10:00") && resp.reply.contains("Tee"),
        "unexpected reply: {}",
        resp.reply
    );

    let state_path = tmp.0.join(".local/share/balonix/state/clock_state.json");
    let raw = fs::read_to_string(&state_path).expect("clock_state.json must exist");
    let val: serde_json::Value = serde_json::from_str(&raw).expect("valid JSON");
    let timers = val["timers"].as_array().expect("timers array");
    assert_eq!(timers.len(), 1);
    assert_eq!(timers[0]["duration_secs"].as_u64(), Some(600));
    assert_eq!(timers[0]["label"].as_str(), Some("Tee"));

    let cancel_resp = CognitiveScheduler::route_and_execute(&home, "timer abbrechen", false);
    assert_eq!(cancel_resp.active_stage, 1);
    assert!(cancel_resp.reply.contains("1 Timer"));
}

#[test]
fn scheduler_executes_wave2_unit_calc_and_time_tracker_in_stage1_isolated_home() {
    let tmp = TempHome::new("decision-wave2");
    let home = tmp.as_str();

    let math_resp = CognitiveScheduler::route_and_execute(&home, "1920 * 1080", false);
    assert_eq!(math_resp.active_stage, 1);
    assert!(math_resp.stage_name.contains("Decision-Pipeline"));
    assert!(
        math_resp.reply.contains("2073600"),
        "expected 2073600, got: {}",
        math_resp.reply
    );

    let dpi_resp = CognitiveScheduler::route_and_execute(&home, "210 mm bei 300 dpi", false);
    assert_eq!(dpi_resp.active_stage, 1);
    assert!(
        dpi_resp.reply.contains("2480 px"),
        "expected 2480 px, got: {}",
        dpi_resp.reply
    );

    let tt_start = CognitiveScheduler::route_and_execute(
        &home,
        "Zeiterfassung für Testprojekt starten",
        false,
    );
    assert_eq!(tt_start.active_stage, 1);
    assert!(
        tt_start.reply.contains("Testprojekt"),
        "unexpected time tracker start reply: {}",
        tt_start.reply
    );

    let tt_path = tmp.0.join(".local/share/balonix/state/time_tracker.json");
    assert!(
        tt_path.exists(),
        "time_tracker.json must be written into isolated temp home"
    );

    let tt_stop = CognitiveScheduler::route_and_execute(&home, "Zeiterfassung stoppen", false);
    assert_eq!(tt_stop.active_stage, 1);
    assert!(
        tt_stop.reply.contains("Testprojekt"),
        "unexpected time tracker stop reply: {}",
        tt_stop.reply
    );
}

#[test]
fn stale_single_talent_ab_preference_does_not_hijack_multi_clause_prompt() {
    let tmp = TempHome::new("decision-ab-compound-guard");
    let home = tmp.as_str();
    let prompt = "1920 * 1080 und 210 mm bei 300 dpi";

    // Seed a single-talent learned A/B preference pointing to DPMS off.
    MemoryStore::new(&home).record_ab_choice(
        prompt,
        "vec_os:niri.power_off_monitors",
        "Monitore ausschalten",
    );

    let resp = CognitiveScheduler::route_and_execute(&home, prompt, false);
    assert_eq!(resp.active_stage, 1);
    assert!(
        resp.stage_name.contains("Decision-Pipeline"),
        "expected Decision-Pipeline instead of stale A/B override, got: {}",
        resp.stage_name
    );
    assert!(
        resp.reply.contains("2073600") && resp.reply.contains("2480 px"),
        "both compound clauses must execute without invoking DPMS off, got: {}",
        resp.reply
    );
}
