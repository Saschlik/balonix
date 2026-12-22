use super::*;
use crate::harness::layer4_intent::{IntentSource, TalentCandidate};

#[test]
fn multi_clause_brightness_inherits_domain_for_complement() {
    let plan = plan_decision_pipeline(
        "/nonexistent",
        "mache beide linken monitore auf 10% und beide anderen auf 100% helligkeit",
        None,
    )
    .expect("compound monitor brightness must resolve in Decision-Pipeline");

    assert!(plan.is_multi_clause);
    assert_eq!(plan.steps.len(), 2);
    assert_eq!(
        plan.steps[0],
        DecisionStep::Brightness {
            clause: "mache beide linken monitore auf 10%".to_string()
        }
    );
    assert_eq!(
        plan.steps[1],
        DecisionStep::Brightness {
            clause: "beide anderen auf 100% helligkeit".to_string()
        }
    );
}

#[test]
fn mixed_scene_and_clock_compound_resolves_without_llm() {
    let plan = plan_decision_pipeline(
        "/nonexistent",
        "Fokus-Szene an und stelle einen Timer auf 25 Minuten",
        None,
    )
    .expect("scene + timer compound must resolve cleanly");

    assert!(plan.is_multi_clause);
    assert_eq!(
        plan.steps,
        vec![
            DecisionStep::Scene(SceneIntent::Run {
                name: "focus".to_string()
            }),
            DecisionStep::Clock(ClockAppIntent::StartTimer {
                duration_secs: 1500,
                label: String::new(),
            }),
        ]
    );
}

#[test]
fn single_clock_and_scene_commands_resolve_with_slots() {
    let timer = plan_decision_pipeline("/nonexistent", "Timer auf 10 Minuten Tee", None)
        .expect("timer must parse");
    assert!(!timer.is_multi_clause);
    assert_eq!(
        timer.steps,
        vec![DecisionStep::Clock(ClockAppIntent::StartTimer {
            duration_secs: 600,
            label: "Tee".to_string(),
        })]
    );

    let alarm = plan_decision_pipeline("/nonexistent", "Wecker auf 07:30 Aufstehen", None)
        .expect("alarm must parse");
    assert_eq!(
        alarm.steps,
        vec![DecisionStep::Clock(ClockAppIntent::AddAlarm {
            hour: 7,
            minute: 30,
            label: "Aufstehen".to_string(),
        })]
    );

    let cancel = plan_decision_pipeline("/nonexistent", "Timer abbrechen", None)
        .expect("cancel timer must parse");
    assert_eq!(
        cancel.steps,
        vec![DecisionStep::Clock(ClockAppIntent::CancelTimer {
            target: None
        })]
    );

    let scene = plan_decision_pipeline("/nonexistent", "Design-Szene aktivieren", None)
        .expect("design scene must parse");
    assert_eq!(
        scene.steps,
        vec![DecisionStep::Scene(SceneIntent::Run {
            name: "design".to_string()
        })]
    );
}

#[test]
fn decision_vector_boost_allows_clock_without_cue_word() {
    let sig = IntentSignal {
        kind: IntentKind::Action,
        kind_confidence: 0.85,
        candidates: vec![TalentCandidate {
            talent_id: "balonix_clock".to_string(),
            score: 0.78,
        }],
        source: IntentSource::Embedding,
        query_vec: None,
    };

    let plan = plan_decision_pipeline("/nonexistent", "25 min Kochen", Some(&sig))
        .expect("decision vector should unlock clock slot without explicit word 'timer'");
    assert_eq!(
        plan.steps,
        vec![DecisionStep::Clock(ClockAppIntent::StartTimer {
            duration_secs: 1500,
            label: "Kochen".to_string(),
        })]
    );
}

#[test]
fn all_or_escalate_rejects_partial_open_compound_and_negations() {
    assert_eq!(
        plan_decision_pipeline(
            "/nonexistent",
            "Timer 5 Minuten und erkläre mir wie NixOS funktioniert",
            None
        ),
        None
    );
    assert_eq!(
        plan_decision_pipeline(
            "/nonexistent",
            "mache beide linken monitore nicht auf 10%",
            None
        ),
        None
    );
    assert_eq!(
        plan_decision_pipeline("/nonexistent", "in 15 minuten nachtlicht an", None),
        None
    );
}

#[test]
fn studio_modes_are_not_hijacked_as_scenes_and_duration_is_not_split() {
    assert_eq!(
        plan_decision_pipeline("/nonexistent", "Nachtmodus an", None),
        None
    );
    assert_eq!(
        plan_decision_pipeline("/nonexistent", "Dunkelmodus aktivieren", None),
        None
    );

    assert_eq!(
        plan_decision_pipeline("/nonexistent", "mach nacht modus aus", None),
        None
    );
    assert_eq!(
        plan_decision_pipeline("/nonexistent", "mach nacht licht aus", None),
        None
    );
    assert_eq!(
        plan_decision_pipeline("/nonexistent", "fokus modus aus", None)
            .expect("explicit scene disable resets to normal")
            .steps,
        vec![DecisionStep::Scene(SceneIntent::Run {
            name: "normal".to_string()
        })]
    );

    let dur = plan_decision_pipeline("/nonexistent", "Timer auf 1 Stunde und 30 Minuten", None)
        .expect("compound duration must not split");
    assert!(!dur.is_multi_clause);
    assert_eq!(
        dur.steps,
        vec![DecisionStep::Clock(ClockAppIntent::StartTimer {
            duration_secs: 5400,
            label: String::new(),
        })]
    );
}

#[test]
fn wave2_connectivity_and_mixed_wave1_compound_resolve_cleanly() {
    let net = plan_decision_pipeline("/nonexistent", "WLAN aus und Bluetooth aus", None)
        .expect("compound connectivity must resolve");
    assert!(net.is_multi_clause);
    assert_eq!(
        net.steps,
        vec![
            DecisionStep::Connectivity(ConnectivityIntent::WifiSet(false)),
            DecisionStep::Connectivity(ConnectivityIntent::BluetoothPower(false)),
        ]
    );

    let combo = plan_decision_pipeline(
        "/nonexistent",
        "Fokus-Szene an und Mikro stumm und Timer auf 25 Minuten",
        None,
    )
    .expect("3-way wave1 + wave2 compound must resolve");
    assert_eq!(
        combo.steps,
        vec![
            DecisionStep::Scene(SceneIntent::Run {
                name: "focus".to_string()
            }),
            DecisionStep::Connectivity(ConnectivityIntent::AudioMicSet(true)),
            DecisionStep::Clock(ClockAppIntent::StartTimer {
                duration_secs: 1500,
                label: String::new(),
            }),
        ]
    );

    let out = plan_decision_pipeline("/nonexistent", "Audio Ausgang wechseln", None)
        .expect("audio sink cycle must resolve");
    assert_eq!(
        out.steps,
        vec![DecisionStep::Connectivity(
            ConnectivityIntent::AudioOutputNext
        )]
    );

    // Volume commands must NEVER be hijacked as sink switches.
    assert_eq!(
        plan_decision_pipeline("/nonexistent", "ton leiser machen", None),
        None
    );
}

#[test]
fn wave2_unit_calc_and_time_tracker_and_calendar_slots() {
    let math = plan_decision_pipeline("/nonexistent", "1920 * 1080", None).expect("math");
    assert_eq!(
        math.steps,
        vec![DecisionStep::UnitCalc(UnitCalcIntent::Math {
            expr: "1920 * 1080".to_string()
        })]
    );

    let dpi = plan_decision_pipeline("/nonexistent", "210 mm bei 300 dpi", None).expect("dpi");
    assert_eq!(
        dpi.steps,
        vec![DecisionStep::UnitCalc(UnitCalcIntent::Dpi {
            value: 210.0,
            unit: "mm".to_string(),
            dpi: 300.0,
        })]
    );

    let vat = plan_decision_pipeline("/nonexistent", "100 euro netto 19% mwst", None).expect("vat");
    assert_eq!(
        vat.steps,
        vec![DecisionStep::UnitCalc(UnitCalcIntent::Vat {
            amount: 100.0,
            rate: 19.0,
            from_gross: false,
        })]
    );

    let aspect = plan_decision_pipeline("/nonexistent", "1920x1080 seitenverhältnis", None)
        .expect("aspect ratio");
    assert_eq!(
        aspect.steps,
        vec![DecisionStep::UnitCalc(UnitCalcIntent::Aspect {
            width: 1920,
            height: 1080,
            target_w: None,
            target_h: None,
        })]
    );

    let tt = plan_decision_pipeline("/nonexistent", "Zeiterfassung für Kundenlogo starten", None)
        .expect("time tracker start");
    assert_eq!(
        tt.steps,
        vec![DecisionStep::TimeTracker(TimeTrackerIntent::Start {
            project: "Kundenlogo".to_string(),
            target_minutes: None,
            enable_focus: false,
        })]
    );

    let cal = plan_decision_pipeline("/nonexistent", "Termine heute anzeigen", None)
        .expect("calendar summary");
    assert_eq!(
        cal.steps,
        vec![DecisionStep::CalendarWeb(
            CalendarWebIntent::CalendarSummary(String::new())
        )]
    );
}

#[test]
fn wave2_safety_walls_and_negative_guards_escalate_cleanly() {
    assert_eq!(
        plan_decision_pipeline(
            "/nonexistent",
            "Bluetooth aus und erkläre mir PipeWire",
            None
        ),
        None
    );
    assert_eq!(
        plan_decision_pipeline("/nonexistent", "WLAN nicht ausschalten", None),
        None
    );
    assert_eq!(
        plan_decision_pipeline("/nonexistent", "System herunterfahren", None),
        None
    );
    assert_eq!(
        plan_decision_pipeline("/nonexistent", "2026-12-05", None),
        None
    );
    assert_eq!(
        plan_decision_pipeline("/nonexistent", "neue Notiz Einkauf erstellen", None),
        None
    );
}

#[test]
fn wave2_media_playback_and_display_power_off_compound_and_guards() {
    let plan = plan_decision_pipeline("/nonexistent", "pause und mach die monitore aus", None)
        .expect("media pause + dpms off must resolve as multi-clause plan");
    assert!(plan.is_multi_clause);
    assert_eq!(
        plan.steps,
        vec![
            DecisionStep::MediaPlayback("pause".to_string()),
            DecisionStep::DisplayPowerOff,
        ]
    );

    let dpms = plan_decision_pipeline("/nonexistent", "bildschirme ausschalten", None)
        .expect("single display power-off");
    assert_eq!(dpms.steps, vec![DecisionStep::DisplayPowerOff]);

    let next = plan_decision_pipeline("/nonexistent", "nächster song", None).expect("next song");
    assert_eq!(
        next.steps,
        vec![DecisionStep::MediaPlayback("next".to_string())]
    );

    let play = plan_decision_pipeline("/nonexistent", "musik weiter", None).expect("play music");
    assert_eq!(
        play.steps,
        vec![DecisionStep::MediaPlayback("play".to_string())]
    );

    // Negative guards: brightness %, system shutdown, negations, and timer stop must not hijack.
    assert_eq!(
        plan_decision_pipeline("/nonexistent", "monitore auf 10% helligkeit", None),
        None
    );
    assert_eq!(
        plan_decision_pipeline("/nonexistent", "computer ausschalten", None),
        None
    );
    assert_eq!(
        plan_decision_pipeline("/nonexistent", "pause nicht drücken", None),
        None
    );
    let timer_stop = plan_decision_pipeline("/nonexistent", "timer stoppen", None)
        .expect("timer stop stays CancelTimer");
    assert_eq!(
        timer_stop.steps,
        vec![DecisionStep::Clock(ClockAppIntent::CancelTimer {
            target: None
        })]
    );
}

#[test]
fn wave2_desktop_vector_os_slots_cover_designer_and_niri_shortcuts() {
    assert_eq!(
        plan_decision_pipeline("/nonexistent", "farbpicker", None)
            .expect("color picker")
            .steps,
        vec![DecisionStep::VectorOs("wayland.color_picker")]
    );
    assert_eq!(
        plan_decision_pipeline("/nonexistent", "pipette", None)
            .expect("pipette")
            .steps,
        vec![DecisionStep::VectorOs("wayland.color_picker")]
    );
    assert_eq!(
        plan_decision_pipeline("/nonexistent", "übersicht", None)
            .expect("overview")
            .steps,
        vec![DecisionStep::VectorOs("niri.overview_toggle")]
    );
    assert_eq!(
        plan_decision_pipeline("/nonexistent", "screenshot", None)
            .expect("area screenshot")
            .steps,
        vec![DecisionStep::VectorOs("niri.screenshot_area")]
    );
    assert_eq!(
        plan_decision_pipeline("/nonexistent", "fenster screenshot", None)
            .expect("window screenshot")
            .steps,
        vec![DecisionStep::VectorOs("niri.screenshot_window")]
    );

    let combo = plan_decision_pipeline("/nonexistent", "pause und bildschirm screenshot", None)
        .expect("pause + screen screenshot compound");
    assert!(combo.is_multi_clause);
    assert_eq!(
        combo.steps,
        vec![
            DecisionStep::MediaPlayback("pause".to_string()),
            DecisionStep::VectorOs("niri.screenshot_screen"),
        ]
    );

    assert_eq!(
        plan_decision_pipeline("/nonexistent", "kalender übersicht", None),
        None
    );
    assert_eq!(
        plan_decision_pipeline("/nonexistent", "kein screenshot", None),
        None
    );
}

#[test]
fn cousin_polarity_and_spaced_compound_fixes_resolve_deterministically() {
    assert_eq!(
        plan_decision_pipeline("/nonexistent", "schalt bluetooth aus", None)
            .expect("schalt bluetooth aus")
            .steps,
        vec![DecisionStep::Connectivity(
            ConnectivityIntent::BluetoothPower(false)
        )]
    );
    assert_eq!(
        plan_decision_pipeline("/nonexistent", "schalt wlan aus", None)
            .expect("schalt wlan aus")
            .steps,
        vec![DecisionStep::Connectivity(ConnectivityIntent::WifiSet(
            false
        ))]
    );
    assert_eq!(
        plan_decision_pipeline("/nonexistent", "schalt vpn aus", None)
            .expect("schalt vpn aus")
            .steps,
        vec![DecisionStep::Connectivity(ConnectivityIntent::VpnToggle(
            false
        ))]
    );

    assert_eq!(
        plan_decision_pipeline("/nonexistent", "mikro aus", None)
            .expect("mikro aus")
            .steps,
        vec![DecisionStep::Connectivity(ConnectivityIntent::AudioMicSet(
            true
        ))]
    );
    assert_eq!(
        plan_decision_pipeline("/nonexistent", "mikro an", None)
            .expect("mikro an")
            .steps,
        vec![DecisionStep::Connectivity(ConnectivityIntent::AudioMicSet(
            false
        ))]
    );
    assert_eq!(
        plan_decision_pipeline("/nonexistent", "mikro unmute", None)
            .expect("mikro unmute")
            .steps,
        vec![DecisionStep::Connectivity(ConnectivityIntent::AudioMicSet(
            false
        ))]
    );
    assert_eq!(
        plan_decision_pipeline("/nonexistent", "mikro umschalten", None)
            .expect("mikro toggle")
            .steps,
        vec![DecisionStep::Connectivity(ConnectivityIntent::AudioMicMute)]
    );

    assert_eq!(
        plan_decision_pipeline("/nonexistent", "zeit erfassung stoppen", None)
            .expect("spaced time tracker")
            .steps,
        vec![DecisionStep::TimeTracker(TimeTrackerIntent::Stop)]
    );
    assert_eq!(
        plan_decision_pipeline("/nonexistent", "bildschirm foto", None)
            .expect("spaced screenshot")
            .steps,
        vec![DecisionStep::VectorOs("niri.screenshot_area")]
    );
    assert_eq!(
        plan_decision_pipeline("/nonexistent", "farb picker", None)
            .expect("spaced color picker")
            .steps,
        vec![DecisionStep::VectorOs("wayland.color_picker")]
    );
    assert_eq!(
        plan_decision_pipeline("/nonexistent", "timer aus", None)
            .expect("timer aus cancels")
            .steps,
        vec![DecisionStep::Clock(ClockAppIntent::CancelTimer {
            target: None
        })]
    );
}

#[test]
fn alarm_cancel_never_falls_back_to_all_for_unparsable_targets() {
    use crate::harness::layer6_talents::clock_app::ClockAppIntent;
    // Punkt-Uhrzeit wird als explizites Ziel erkannt.
    assert_eq!(
        super::wave1_slots::parse_clock_clause("wecker 7.30 aus", false),
        Some(ClockAppIntent::CancelAlarm {
            target: Some("07:30".to_string()),
            remove: false
        })
    );
    // Unparsbares Ziel mit Ziffern -> Eskalation statt "alle Wecker deaktivieren".
    assert_eq!(
        super::wave1_slots::parse_clock_clause("wecker 25:00 aus", false),
        None
    );
    // Ohne Ziel bleibt "wecker aus" ein bewusstes Alle-Aus.
    assert_eq!(
        super::wave1_slots::parse_clock_clause("wecker aus", false),
        Some(ClockAppIntent::CancelAlarm {
            target: None,
            remove: false
        })
    );
}

#[test]
fn world_time_clause_routes_to_unit_calc_timezone() {
    use crate::harness::layer6_talents::unit_calc::UnitCalcIntent;
    assert_eq!(
        super::wave2_slots::parse_unit_calc_clause("wie spät ist es in tokio", false),
        Some(UnitCalcIntent::Timezone {
            location: "tokio".to_string()
        })
    );
    assert_eq!(
        super::wave2_slots::parse_unit_calc_clause("uhrzeit in new york bitte", false),
        Some(UnitCalcIntent::Timezone {
            location: "new york".to_string()
        })
    );
    // Kein auflösbarer Ort -> keine Kaperung durch die Zeitzonen-Stufe.
    assert_eq!(
        super::wave2_slots::parse_unit_calc_clause("wie spät ist es", false),
        None
    );
}

#[test]
fn timer_with_duration_and_off_cancels_instead_of_starting_new_timer() {
    use crate::harness::layer6_talents::clock_app::ClockAppIntent;
    assert_eq!(
        plan_decision_pipeline("/nonexistent", "mach den 10 minuten timer aus", None)
            .expect("must cancel timer")
            .steps,
        vec![DecisionStep::Clock(ClockAppIntent::CancelTimer {
            target: None
        })]
    );
    assert_eq!(
        plan_decision_pipeline("/nonexistent", "timer 25 min ausschalten", None)
            .expect("must cancel timer")
            .steps,
        vec![DecisionStep::Clock(ClockAppIntent::CancelTimer {
            target: None
        })]
    );
}

#[test]
fn dictation_prefix_and_prepositional_aus_never_turn_dpms_off() {
    assert_eq!(
        plan_decision_pipeline(
            "/nonexistent",
            "notiere: monitor aus dem schrank holen",
            None
        ),
        None
    );
    assert_eq!(
        plan_decision_pipeline("/nonexistent", "monitor aus dem schrank holen", None),
        None
    );
    assert_eq!(
        plan_decision_pipeline("/nonexistent", "\"monitor aus\"", None),
        None
    );
    // Genuine DPMS off commands continue to work cleanly.
    assert_eq!(
        plan_decision_pipeline("/nonexistent", "monitore aus", None)
            .expect("dpms off")
            .steps,
        vec![DecisionStep::DisplayPowerOff]
    );
}

#[test]
fn split_clauses_is_utf8_safe_and_case_insensitive() {
    let parts = split_clauses("İst Äh UND Öh; Grüße, und Tschüss");
    assert_eq!(parts, vec!["İst Äh", "Öh", "Grüße", "Tschüss"]);
}
