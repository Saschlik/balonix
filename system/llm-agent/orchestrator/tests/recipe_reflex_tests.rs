//! End-to-End: Talent-Rezepte (`talents.d`) laufen als deterministische Stufe 2
//! im echten Routing - ohne LLM und ohne Seiteneffekte auf den Live-Desktop.

use balonixos_orchestrator::harness::layer4_scheduler::CognitiveScheduler;
use balonixos_orchestrator::harness::layer6_talents::recipes;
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

fn write_recipe(home: &TempHome, name: &str, json: &str) {
    let dir = home.0.join(".config/balonix/talents.d");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join(name), json).unwrap();
}

#[test]
fn green_recipe_runs_in_stage2_without_llm() {
    if recipes::resolve_program("printf").is_none() {
        return; // Umgebung ohne printf: Test überspringen statt falsch fehlschlagen
    }
    let tmp = TempHome::new("recipe-reflex");
    write_recipe(
        &tmp,
        "test.echo.json",
        r#"{
            "id": "test.echo",
            "title_de": "Test Echo",
            "anchor": "gibt einen Text zurück",
            "zone": "green",
            "program": "printf",
            "args": ["%s", "{value}"],
            "patterns": [{"before": "echo ", "lang": "de"}],
            "timeout_ms": 2000
        }"#,
    );

    let resp = CognitiveScheduler::route_and_execute(&tmp.as_str(), "echo hallo", false);
    assert_eq!(
        resp.active_stage, 2,
        "erwartet Stufe 2, war: {} / {}",
        resp.active_stage, resp.stage_name
    );
    assert!(
        resp.stage_name.contains("Talent-Rezept"),
        "stage_name: {}",
        resp.stage_name
    );
    assert!(resp.reply.contains("hallo"), "reply: {}", resp.reply);
}

#[test]
fn yellow_recipe_needs_two_requests_and_runs_the_second_time() {
    if recipes::resolve_program("printf").is_none() {
        return; // Umgebung ohne printf: Test überspringen statt falsch fehlschlagen
    }
    let tmp = TempHome::new("recipe-yellow");
    write_recipe(
        &tmp,
        "test.yellow.json",
        r#"{
            "id": "test.yellow",
            "title_de": "Test Echo",
            "anchor": "gibt einen Text zurück",
            "zone": "yellow",
            "program": "printf",
            "args": ["%s", "{value}"],
            "patterns": [{"before": "echo ", "lang": "de"}],
            "timeout_ms": 2000
        }"#,
    );

    // Erste Anfrage: nur Bestätigungs-Hinweis, nichts ausgeführt.
    let first = CognitiveScheduler::route_and_execute(&tmp.as_str(), "echo hallo", false);
    assert_eq!(first.active_stage, 2, "stage_name: {}", first.stage_name);
    assert!(first.reply.contains("Test Echo"), "reply: {}", first.reply);

    // Zweite identische Anfrage innerhalb von 60 s: ausgeführt.
    let second = CognitiveScheduler::route_and_execute(&tmp.as_str(), "echo hallo", false);
    assert_eq!(second.active_stage, 2, "stage_name: {}", second.stage_name);
    assert!(second.reply.contains("hallo"), "reply: {}", second.reply);
}
