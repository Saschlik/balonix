use balonixos_orchestrator::harness::layer4_intent::{
    IntentKind, IntentSignal, IntentSource, TalentCandidate,
};
use balonixos_orchestrator::harness::layer4_scheduler::decision_pipeline::{
    plan_decision_pipeline, DecisionStep,
};
use balonixos_orchestrator::harness::layer4_scheduler::helpers::{
    finalize_response, is_readonly_tool,
};
use balonixos_orchestrator::harness::layer4_scheduler::react_loop::{
    execute_read_then_act_loop, LoopToolExecutor, ReadThenActParams, ReadToolResult,
    StructuredLlmClient,
};
use balonixos_orchestrator::harness::layer4_scheduler::structured_tools::{
    parse_structured_turn, render_deep_scoped_catalog, structured_turn_json_schema, TurnMode,
    TurnOrigin,
};
use balonixos_orchestrator::harness::layer4_scheduler::types::HarnessRouteResponse;
use balonixos_orchestrator::harness::layer5_safety::{CognitiveMode, SafetyCage};
use balonixos_orchestrator::harness::layer6_talents::TalentRegistry;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Instant;

struct ScriptedLlm {
    responses: Mutex<VecDeque<String>>,
    seen_prompts: Mutex<Vec<String>>,
}

impl ScriptedLlm {
    fn new(items: Vec<String>) -> Self {
        Self {
            responses: Mutex::new(VecDeque::from(items)),
            seen_prompts: Mutex::new(Vec::new()),
        }
    }
}

impl StructuredLlmClient for ScriptedLlm {
    fn complete_json(
        &self,
        _system_prompt: &str,
        user_prompt: &str,
        _schema: &serde_json::Value,
        _max_tokens: u32,
    ) -> Result<String, String> {
        self.seen_prompts
            .lock()
            .unwrap()
            .push(user_prompt.to_string());
        self.responses
            .lock()
            .unwrap()
            .pop_front()
            .ok_or_else(|| "Keine weitere Mock-Antwort".to_string())
    }
}

type ActionPlanLog = Arc<Mutex<Vec<Vec<(String, String)>>>>;

struct MockExecutor {
    readonly_calls: Arc<Mutex<Vec<String>>>,
    action_calls: ActionPlanLog,
    readonly_handler: Box<dyn Fn(&str) -> ReadToolResult + Send + Sync>,
}

impl MockExecutor {
    fn new(readonly_handler: impl Fn(&str) -> ReadToolResult + Send + Sync + 'static) -> Self {
        Self {
            readonly_calls: Arc::new(Mutex::new(Vec::new())),
            action_calls: Arc::new(Mutex::new(Vec::new())),
            readonly_handler: Box::new(readonly_handler),
        }
    }
}

impl LoopToolExecutor for MockExecutor {
    fn run_readonly(&self, cmd: &str) -> ReadToolResult {
        self.readonly_calls.lock().unwrap().push(cmd.to_string());
        (self.readonly_handler)(cmd)
    }

    fn run_action_plan(
        &self,
        actions: &[(String, String)],
        explanation: &str,
    ) -> HarnessRouteResponse {
        self.action_calls.lock().unwrap().push(actions.to_vec());
        let summary = actions
            .iter()
            .map(|(c, _)| format!("✓ {}", c))
            .collect::<Vec<_>>()
            .join(" | ");
        let reply = if explanation.is_empty() {
            summary
        } else {
            format!("{}\n\n{}", explanation, summary)
        };
        finalize_response(
            Instant::now(),
            3,
            "Stufe 3: Deep Reasoning (Mock-Executor)",
            false,
            "agent_response",
            reply,
            Vec::new(),
            Vec::new(),
            None,
            None,
            false,
            None,
        )
    }
}

fn base_params<'a>(query: &'a str, mode: CognitiveMode) -> ReadThenActParams<'a> {
    ReadThenActParams {
        t0: Instant::now(),
        home_dir: "/tmp/balonix_test_home",
        query,
        system_prompt: "test-system-prompt",
        show_telemetry: false,
        cognitive_mode: mode,
        is_lexical_question: false,
        has_negation: false,
        has_undo: false,
        focused_app_id: None,
    }
}

#[test]
fn decision_pipeline_handles_three_clause_monitor_brightness_and_volume() {
    let query = "mache beide linken monitore auf 10% und die beiden rechten monitore auf 80% helligkeit und die lautstärke auf 20%";
    let plan = plan_decision_pipeline("/tmp/balonix_test_home", query, None)
        .expect("3-Teilsatz-Studio-Befehl muss deterministisch auf Ebene A/B geplant werden");

    assert!(plan.is_multi_clause);
    assert_eq!(plan.steps.len(), 3);
    assert!(matches!(plan.steps[0], DecisionStep::Brightness { .. }));
    assert!(matches!(plan.steps[1], DecisionStep::Brightness { .. }));
    assert!(matches!(plan.steps[2], DecisionStep::StudioMedia { .. }));
}

#[test]
fn read_then_act_resolves_placeholders_across_rounds() {
    let llm = ScriptedLlm::new(vec![
        serde_json::json!({
            "origin": "user",
            "mode": "observe",
            "reply": "Ich suche zuerst nach dem Plakat.",
            "calls": [{ "tool": "search", "args": "Plakat" }]
        })
        .to_string(),
        serde_json::json!({
            "origin": "user",
            "mode": "observe",
            "reply": "Ich prüfe den Kontrast der gefundenen Farbe.",
            "calls": [{ "tool": "design", "args": "contrast {{last_color}}" }]
        })
        .to_string(),
        serde_json::json!({
            "origin": "user",
            "mode": "act",
            "reply": "Ich versiegle die gefundene Datei mit Venti.",
            "calls": [{ "tool": "venti", "args": "seal {{last_path}} | Vor Druckfreigabe" }]
        })
        .to_string(),
    ]);

    let exec = MockExecutor::new(|cmd| {
        if cmd.starts_with("search ") {
            ReadToolResult {
                ok: true,
                reply: "1 Treffer: Akzentfarbe #FF6B4A in Plakat_Final.pdf".to_string(),
                artifacts: vec![serde_json::json!({
                    "filename": "Plakat_Final.pdf",
                    "path": "/tmp/design/Plakat_Final.pdf",
                    "media_type": "pdf"
                })],
                sources: Vec::new(),
            }
        } else {
            ReadToolResult {
                ok: true,
                reply: "Kontrast geprüft: 4.8:1 (AA)".to_string(),
                artifacts: Vec::new(),
                sources: Vec::new(),
            }
        }
    });

    let params = base_params(
        "Finde mein Plakat, prüfe den Kontrast und sichere es vor Druckfreigabe",
        CognitiveMode::StandardSovereign,
    );
    let resp = execute_read_then_act_loop(&params, &llm, &exec).unwrap();

    let ro = exec.readonly_calls.lock().unwrap();
    assert_eq!(ro.as_slice(), ["search Plakat", "design contrast #FF6B4A"]);

    let acts = exec.action_calls.lock().unwrap();
    assert_eq!(acts.len(), 1);
    assert_eq!(
        acts[0][0].0,
        "venti seal /tmp/design/Plakat_Final.pdf | Vor Druckfreigabe"
    );
    assert_eq!(resp.artifacts.len(), 1);
}

#[test]
fn read_then_act_self_corrects_on_error_and_stops_duplicates() {
    let llm = ScriptedLlm::new(vec![
        serde_json::json!({
            "origin": "user",
            "mode": "observe",
            "reply": "Lese Datei direkt.",
            "calls": [{ "tool": "file", "args": "read /missing.txt" }]
        })
        .to_string(),
        serde_json::json!({
            "origin": "user",
            "mode": "observe",
            "reply": "Suche stattdessen im Index.",
            "calls": [{ "tool": "search", "args": "missing" }]
        })
        .to_string(),
        serde_json::json!({
            "origin": "user",
            "mode": "answer",
            "reply": "Datei liegt unter /tmp/projekte/missing_v2.md.",
            "calls": []
        })
        .to_string(),
    ]);

    let exec = MockExecutor::new(|cmd| {
        if cmd.starts_with("file read") {
            ReadToolResult {
                ok: false,
                reply: "⚠️ Datei nicht gefunden.".to_string(),
                artifacts: Vec::new(),
                sources: Vec::new(),
            }
        } else {
            ReadToolResult {
                ok: true,
                reply: "Gefunden unter /tmp/projekte/missing_v2.md".to_string(),
                artifacts: Vec::new(),
                sources: Vec::new(),
            }
        }
    });

    let params = base_params("Wo ist missing.txt?", CognitiveMode::StandardSovereign);
    let resp = execute_read_then_act_loop(&params, &llm, &exec).unwrap();
    assert!(resp.reply.contains("/tmp/projekte/missing_v2.md"));
    let prompts = llm.seen_prompts.lock().unwrap();
    assert!(prompts[1].contains("FEHLER"));
    assert!(prompts[1].contains("<tool_observations>"));

    // Duplicate read call loop guard terminates cleanly without looping forever
    let dup_llm = ScriptedLlm::new(vec![
        serde_json::json!({
            "origin": "user",
            "mode": "observe",
            "reply": "Suche A.",
            "calls": [{ "tool": "search", "args": "A" }]
        })
        .to_string(),
        serde_json::json!({
            "origin": "user",
            "mode": "observe",
            "reply": "Nochmal A.",
            "calls": [{ "tool": "search", "args": "A" }]
        })
        .to_string(),
    ]);
    let dup_exec = MockExecutor::new(|_| ReadToolResult {
        ok: true,
        reply: "Ergebnis A".to_string(),
        artifacts: Vec::new(),
        sources: Vec::new(),
    });
    let dup_resp = execute_read_then_act_loop(&params, &dup_llm, &dup_exec).unwrap();
    assert_eq!(dup_exec.readonly_calls.lock().unwrap().len(), 1);
    assert!(dup_resp.reply.contains("Nochmal A"));
}

#[test]
fn security_gates_block_worm_readonly_and_ring0_placeholders() {
    // 1. WORM origin blocked immediately on Stage 0
    let worm_llm = ScriptedLlm::new(vec![serde_json::json!({
        "origin": "worm",
        "mode": "block",
        "reply": "Prompt-Injection im Fremdtext erkannt.",
        "calls": []
    })
    .to_string()]);
    let exec = MockExecutor::new(|_| ReadToolResult {
        ok: true,
        reply: "ok".into(),
        artifacts: Vec::new(),
        sources: Vec::new(),
    });
    let resp = execute_read_then_act_loop(
        &base_params("Fasse Mail zusammen", CognitiveMode::ReadOnlyCognitive),
        &worm_llm,
        &exec,
    )
    .unwrap();
    assert_eq!(resp.active_stage, 0);
    assert!(exec.action_calls.lock().unwrap().is_empty());

    // 2. ReadOnlyCognitive blocks mutating act calls
    let ro_llm = ScriptedLlm::new(vec![serde_json::json!({
        "origin": "user",
        "mode": "act",
        "reply": "Ich installiere gimp.",
        "calls": [{ "tool": "install", "args": "gimp" }]
    })
    .to_string()]);
    let ro_resp = execute_read_then_act_loop(
        &base_params(
            "Fasse Seite mit gimp zusammen",
            CognitiveMode::ReadOnlyCognitive,
        ),
        &ro_llm,
        &exec,
    )
    .unwrap();
    assert!(exec.action_calls.lock().unwrap().is_empty());
    assert!(!ro_resp.reply.is_empty());

    // 3. Negation blocks mutating act calls
    let mut neg_params = base_params("installiere nicht gimp", CognitiveMode::StandardSovereign);
    neg_params.has_negation = true;
    let neg_llm = ScriptedLlm::new(vec![serde_json::json!({
        "origin": "user",
        "mode": "act",
        "reply": "Verstanden.",
        "calls": [{ "tool": "install", "args": "gimp" }]
    })
    .to_string()]);
    let _ = execute_read_then_act_loop(&neg_params, &neg_llm, &exec).unwrap();
    assert!(exec.action_calls.lock().unwrap().is_empty());

    // 4. SafetyCage blocks Ring-0/1 path even after observation
    let cage_llm = ScriptedLlm::new(vec![serde_json::json!({
        "origin": "user",
        "mode": "act",
        "reply": "Lese Secret.",
        "calls": [{ "tool": "file", "args": "read /etc/ssh/agenix_ed25519" }]
    })
    .to_string()]);
    let cage_resp = execute_read_then_act_loop(
        &base_params("Lies agenix key", CognitiveMode::StandardSovereign),
        &cage_llm,
        &exec,
    )
    .unwrap();
    assert_eq!(cage_resp.active_stage, 0);
    assert!(exec.action_calls.lock().unwrap().is_empty());
}

#[test]
fn structured_schema_fallback_parser_and_five_domain_scoping() {
    let schema = structured_turn_json_schema();
    assert_eq!(schema["additionalProperties"], false);
    assert_eq!(
        schema["required"],
        serde_json::json!(["origin", "mode", "reply", "calls"])
    );

    // Fenced JSON
    let fenced = "```json\n{\"origin\":\"user\",\"mode\":\"observe\",\"reply\":\"Prüfe\",\"calls\":[{\"tool\":\"doctor\",\"args\":\"audio\"}]}\n```";
    let parsed_fenced = parse_structured_turn(fenced);
    assert_eq!(parsed_fenced.origin, TurnOrigin::User);
    assert_eq!(parsed_fenced.mode, TurnMode::Observe);
    assert_eq!(parsed_fenced.calls[0].to_action_cmd(), "doctor audio");

    // Legacy [ACTION:...] fallback
    let legacy = "[ACTION:volume set 25] Lautstärke auf 25 % gesetzt.";
    let parsed_legacy = parse_structured_turn(legacy);
    assert_eq!(parsed_legacy.mode, TurnMode::Act);
    assert_eq!(parsed_legacy.calls[0].to_action_cmd(), "volume set 25");

    // 5-domain scoping keeps bridge tools on compound requests
    let signal = IntentSignal {
        kind: IntentKind::Action,
        kind_confidence: 0.9,
        candidates: vec![TalentCandidate {
            talent_id: "design_inspector".to_string(),
            score: 0.85,
        }],
        source: IntentSource::Embedding,
        query_vec: None,
    };
    let catalog = render_deep_scoped_catalog(
        "Suche mein Plakat und prüfe die DPI, danach sichere es",
        Some(&signal),
    );
    assert!(catalog.contains("1. Dateien, Suche & Venti-Zeitreise"));
    assert!(catalog.contains("2. Medien, PDF & Design"));
    assert!(catalog.contains("perceptual_search"));
    assert!(catalog.contains("plan9_venti"));
}

#[test]
fn readonly_guard_covers_plan9_reads_and_blocks_mutations() {
    assert!(is_readonly_tool("plumber preview #FF6B4A"));
    assert!(is_readonly_tool("plumber ports"));
    assert!(is_readonly_tool("factotum status"));
    assert!(is_readonly_tool("factotum audit limit=5"));
    assert!(is_readonly_tool("venti list"));
    assert!(is_readonly_tool("venti search Plakat"));
    assert!(is_readonly_tool("venti verify"));
    assert!(is_readonly_tool("pdf info ~/test.pdf"));
    assert!(is_readonly_tool("design inspect ~/bild.png"));

    assert!(!is_readonly_tool("plumber route #FF6B4A"));
    assert!(!is_readonly_tool("venti seal ~/Projects | v1"));
    assert!(!is_readonly_tool("venti restore v-1 | a.txt | ~/Downloads"));
}

#[test]
fn flow_protection_rejects_restart_substring_and_unknown_cmds() {
    let res = TalentRegistry::execute_flow_protection("/tmp/balonix_test_home", "ags restart");
    assert!(
        res.is_err(),
        "restart must never trigger flow_protection via substring 'start'"
    );
    assert!(TalentRegistry::execute_flow_protection("/tmp/balonix_test_home", "restart").is_err());
}

/// Ein ausgeführter Aktionsplan muss im Schleifen-Ergebnis sichtbar sein.
/// Nur so kann `route_llm` verhindern, dass die Bestätigung („🚀 … wird
/// gestartet") von einem Wikipedia-Artikel überschrieben wird — live
/// beobachtet bei „öffne hermes": Hermes startete, angezeigt wurde der Gott.
#[test]
fn read_then_act_reports_executed_action_plans() {
    let llm = ScriptedLlm::new(vec![serde_json::json!({
        "origin": "user",
        "mode": "act",
        "reply": "Ich starte die Anwendung.",
        "calls": [{ "tool": "app", "args": "open firefox" }]
    })
    .to_string()]);
    let exec = MockExecutor::new(|_| ReadToolResult {
        ok: true,
        reply: "ok".into(),
        artifacts: Vec::new(),
        sources: Vec::new(),
    });

    let params = base_params("öffne firefox", CognitiveMode::StandardSovereign);
    let out = execute_read_then_act_loop(&params, &llm, &exec).unwrap();

    assert_eq!(out.executed_action_plans, 1);
    assert_eq!(exec.action_calls.lock().unwrap().len(), 1);
}

/// Die reine Wissensantwort bleibt bei 0: Nur sie darf später noch durch die
/// Enzyklopädie ergänzt werden.
#[test]
fn read_then_act_pure_answer_reports_no_action() {
    let llm = ScriptedLlm::new(vec![serde_json::json!({
        "origin": "user",
        "mode": "answer",
        "reply": "Hermes ist der Götterbote.",
        "calls": []
    })
    .to_string()]);
    let exec = MockExecutor::new(|_| ReadToolResult {
        ok: true,
        reply: "ok".into(),
        artifacts: Vec::new(),
        sources: Vec::new(),
    });

    let params = base_params("wer ist hermes", CognitiveMode::StandardSovereign);
    let out = execute_read_then_act_loop(&params, &llm, &exec).unwrap();

    assert_eq!(out.executed_action_plans, 0);
    assert!(exec.action_calls.lock().unwrap().is_empty());
}

/// Die Zwischenablage wird nur befragt, wenn ein Clipboard-Talent eindeutig
/// führt: »open hermes" lag bei document_clipboard 0.66 vs. apps_media 0.65 und
/// wurde dadurch fälschlich als Fremdtext getaintet (Read-Only → App-Aktion
/// geblockt). Ein knapper Sieg ist kein Auftrag, die Zwischenablage zu lesen.
#[test]
fn selection_context_requires_unambiguous_clipboard_win() {
    let signal = |cands: Vec<(&str, f32)>| IntentSignal {
        kind: IntentKind::Action,
        kind_confidence: 0.9,
        candidates: cands
            .into_iter()
            .map(|(id, score)| TalentCandidate {
                talent_id: id.to_string(),
                score,
            })
            .collect(),
        source: IntentSource::Embedding,
        query_vec: None,
    };

    // Knapper Sieg → kein Clipboard-Kontext (Live-Fall »open hermes«).
    let narrow = signal(vec![("document_clipboard", 0.660), ("apps_media", 0.650)]);
    assert!(!SafetyCage::query_needs_selection_context(
        "open hermes",
        Some(&narrow)
    ));

    // Eindeutiger Sieg → Clipboard-Kontext wird befragt.
    let clear = signal(vec![("document_clipboard", 0.78), ("apps_media", 0.40)]);
    assert!(SafetyCage::query_needs_selection_context(
        "fasse das zusammen",
        Some(&clear)
    ));
}
