use super::catalog_index::{try_load_index_from_dir, IndexItemMeta, IndexMetaFile};
use super::*;
use crate::harness::layer4_intent::{contains_negation_polarity, IntentSource, TalentCandidate};
use crate::harness::sha256_hex;
use std::collections::HashMap;
use std::fs;

fn default_flags() -> SemanticRouteFlags {
    SemanticRouteFlags {
        is_readonly_mode: false,
        is_question_or_chat: false,
        is_multi_talent: false,
        is_scheduled_request: false,
        has_negation: false,
        skip_ambiguity_stages: false,
        has_attachment: false,
    }
}

#[test]
fn negation_blocks_stage1_action_and_chitchat() {
    assert!(contains_negation_polarity("mach das nachtlicht nicht an"));
    assert!(contains_negation_polarity("keine musik abspielen"));
    assert!(contains_negation_polarity("do not mute audio"));
    assert!(!contains_negation_polarity("mach das licht etwas kleiner"));

    let sig = IntentSignal {
        kind: IntentKind::Action,
        kind_confidence: 0.95,
        candidates: vec![TalentCandidate {
            talent_id: "studio_media".into(),
            score: 0.91,
        }],
        source: IntentSource::Embedding,
        query_vec: None,
    };
    let mut flags = default_flags();
    flags.has_negation = contains_negation_polarity("mach das nachtlicht nicht an");
    assert_eq!(
        decide_semantic_route("mach das nachtlicht nicht an", Some(&sig), None, flags),
        SemanticDecision::None
    );
}

#[test]
fn vector_tie_triggers_ab_ambiguity_instead_of_guessing() {
    let sig = IntentSignal {
        kind: IntentKind::Action,
        kind_confidence: 0.9,
        candidates: vec![
            TalentCandidate {
                talent_id: "studio_media".into(),
                score: 0.81,
            },
            TalentCandidate {
                talent_id: "spatial_niri".into(),
                score: 0.79,
            },
        ],
        source: IntentSource::Embedding,
        query_vec: None,
    };
    match decide_semantic_route("mach es angenehmer", Some(&sig), None, default_flags()) {
        SemanticDecision::TalentAmbiguous { a_id, b_id, .. } => {
            assert_eq!(a_id, "studio_media");
            assert_eq!(b_id, "spatial_niri");
        }
        other => panic!("expected TalentAmbiguous, got {:?}", other),
    }
}

#[test]
fn low_score_vector_noise_never_triggers_nonsensical_ab_dialog() {
    let sig = IntentSignal {
        kind: IntentKind::Action,
        kind_confidence: 0.82,
        candidates: vec![
            TalentCandidate {
                talent_id: "storage_detective".into(),
                score: 0.73,
            },
            TalentCandidate {
                talent_id: "unit_calc".into(),
                score: 0.72,
            },
        ],
        source: IntentSource::Embedding,
        query_vec: None,
    };
    assert_eq!(
        decide_semantic_route(
            "unbekannter kurzer befehl",
            Some(&sig),
            None,
            default_flags()
        ),
        SemanticDecision::None
    );
}

#[test]
fn clear_action_talent_routes_without_llm() {
    let sig = IntentSignal {
        kind: IntentKind::Action,
        kind_confidence: 0.92,
        candidates: vec![
            TalentCandidate {
                talent_id: "studio_media".into(),
                score: 0.78,
            },
            TalentCandidate {
                talent_id: "spatial_niri".into(),
                score: 0.60,
            },
        ],
        source: IntentSource::Embedding,
        query_vec: None,
    };
    assert_eq!(
        decide_semantic_route("etwas wärmer bitte", Some(&sig), None, default_flags()),
        SemanticDecision::TalentDirect {
            talent_id: "studio_media".into(),
        }
    );
}

#[test]
fn readonly_talent_runs_for_questions_and_readonly_mode() {
    let sig = IntentSignal {
        kind: IntentKind::Question,
        kind_confidence: 0.90,
        candidates: vec![TalentCandidate {
            talent_id: "hardware_telemetry".into(),
            score: 0.75,
        }],
        source: IntentSource::Embedding,
        query_vec: None,
    };
    let mut flags = default_flags();
    flags.is_question_or_chat = true;
    flags.is_readonly_mode = true;
    assert_eq!(
        decide_semantic_route("wie warm ist die gpu?", Some(&sig), None, flags),
        SemanticDecision::TalentDirect {
            talent_id: "hardware_telemetry".into(),
        }
    );
}

#[test]
fn action_talent_blocked_for_questions_and_readonly_mode() {
    let sig = IntentSignal {
        kind: IntentKind::Action,
        kind_confidence: 0.85,
        candidates: vec![TalentCandidate {
            talent_id: "studio_media".into(),
            score: 0.82,
        }],
        source: IntentSource::Embedding,
        query_vec: None,
    };
    let mut q_flags = default_flags();
    q_flags.is_question_or_chat = true;
    assert_eq!(
        decide_semantic_route("wie geht das nachtlicht?", Some(&sig), None, q_flags),
        SemanticDecision::None
    );

    let mut ro_flags = default_flags();
    ro_flags.is_readonly_mode = true;
    assert_eq!(
        decide_semantic_route("nachtlicht an", Some(&sig), None, ro_flags),
        SemanticDecision::None
    );
}

#[test]
fn catalog_vector_matching_selects_safe_winner_and_detects_ties() {
    let mut meta = HashMap::new();
    meta.insert(
        "audio_toggle_mute".into(),
        CatalogEntryMeta {
            zone: "green".into(),
            title_de: "Stummschaltung".into(),
        },
    );
    meta.insert(
        "network_toggle_wifi".into(),
        CatalogEntryMeta {
            zone: "green".into(),
            title_de: "WLAN umschalten".into(),
        },
    );
    meta.insert(
        "niri_anim_toggle".into(),
        CatalogEntryMeta {
            zone: "green".into(),
            title_de: "Animationen umschalten".into(),
        },
    );
    meta.insert(
        "niri_blur_toggle".into(),
        CatalogEntryMeta {
            zone: "green".into(),
            title_de: "Hintergrundunschärfe umschalten".into(),
        },
    );
    meta.insert(
        "input_toggle_handedness".into(),
        CatalogEntryMeta {
            zone: "green".into(),
            title_de: "Linkshänder-Modus".into(),
        },
    );
    meta.insert(
        "input_toggle_warp_mouse".into(),
        CatalogEntryMeta {
            zone: "green".into(),
            title_de: "Zeiger springt zum Fokus".into(),
        },
    );
    let index = CatalogVectorIndex {
        items: vec![
            CatalogItemVector {
                id: "audio_toggle_mute".into(),
                unit_vec: vec![1.0, 0.0, 0.0, 0.0],
            },
            CatalogItemVector {
                id: "network_toggle_wifi".into(),
                unit_vec: vec![0.0, 1.0, 0.0, 0.0],
            },
            CatalogItemVector {
                id: "niri_anim_toggle".into(),
                unit_vec: vec![0.0, 0.0, 1.0, 0.0],
            },
            CatalogItemVector {
                id: "niri_blur_toggle".into(),
                unit_vec: vec![0.0, 0.12, 0.992, 0.0],
            },
            CatalogItemVector {
                id: "input_toggle_handedness".into(),
                unit_vec: vec![0.0, 0.0, 0.0, 1.0],
            },
        ],
        meta,
        mean_vec: None,
    };

    assert_eq!(
        match_catalog_vectors(&[0.98, 0.1, 0.0, 0.0], &index),
        Some(SemanticDecision::CatalogAction {
            action_id: "audio_toggle_mute".into(),
            title: "Stummschaltung".into(),
        })
    );

    match match_catalog_vectors(&[0.0, 0.06, 0.998, 0.0], &index) {
        Some(SemanticDecision::CatalogAmbiguous { a_id, b_id, .. }) => {
            assert!(
                (a_id == "niri_anim_toggle" && b_id == "niri_blur_toggle")
                    || (b_id == "niri_anim_toggle" && a_id == "niri_blur_toggle")
            );
        }
        other => panic!("expected CatalogAmbiguous, got {:?}", other),
    }

    // Even at cosine 1.0, disruptive hardware/input toggles must never auto-fire from vector noise.
    assert_eq!(match_catalog_vectors(&[0.0, 0.0, 0.0, 1.0], &index), None);
}

#[test]
fn try_load_index_from_dir_enforces_catalog_and_bin_sha256() {
    let tmp = std::env::temp_dir().join(format!(
        "balonix-route-semantic-sha-test-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();

    let vec_f32: [f32; 3] = [1.0, 0.0, 0.0];
    let mut raw_bin = Vec::new();
    for f in vec_f32 {
        raw_bin.extend_from_slice(&f.to_le_bytes());
    }
    let bin_sha = sha256_hex(&raw_bin);
    let cat_sha = sha256_hex(b"{\"entries\":[]}");
    let meta = IndexMetaFile {
        version: 2,
        dim: 3,
        count: 1,
        source: "catalog.json".into(),
        catalog_sha256: Some(cat_sha.clone()),
        bin_sha256: Some(bin_sha),
        items: vec![IndexItemMeta {
            id: "theme_toggle".into(),
            text: "Theme wechseln".into(),
        }],
    };

    fs::write(tmp.join("intent-index.f32"), &raw_bin).unwrap();
    fs::write(
        tmp.join("intent-index.json"),
        serde_json::to_string(&meta).unwrap(),
    )
    .unwrap();

    // Matching catalog hash loads cleanly.
    assert!(try_load_index_from_dir(&tmp, Some(&cat_sha), true).is_some());
    // Drifted catalog hash is rejected strictly.
    let wrong_sha = sha256_hex(b"{\"entries\":[{\"id\":\"new\"}]}");
    assert!(try_load_index_from_dir(&tmp, Some(&wrong_sha), true).is_none());

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn vector_os_direct_action_and_tie_detection() {
    let sig = IntentSignal {
        kind: IntentKind::Action,
        kind_confidence: 0.90,
        candidates: vec![TalentCandidate {
            talent_id: "connectivity_power".into(),
            score: 0.72,
        }],
        source: IntentSource::Embedding,
        query_vec: None,
    };
    let scores = &[("pw.mic_mute_toggle", 0.81), ("pw.cycle_sink", 0.62)];
    assert_eq!(
        decide_semantic_route_with_vector_os(
            "mikrofon stummschalten",
            Some(&sig),
            None,
            Some(scores),
            default_flags(),
        ),
        SemanticDecision::VectorOsAction {
            action_id: "pw.mic_mute_toggle".into(),
            title: "Mikrofon stummschalten / aktivieren".into(),
        }
    );

    let tie_scores = &[
        ("niri.move_column_monitor_left", 0.82),
        ("niri.move_column_monitor_right", 0.81),
    ];
    match decide_semantic_route_with_vector_os(
        "fenster auf anderen monitor",
        Some(&sig),
        None,
        Some(tie_scores),
        default_flags(),
    ) {
        SemanticDecision::VectorOsAmbiguous { a_id, b_id, .. } => {
            assert_eq!(a_id, "niri.move_column_monitor_left");
            assert_eq!(b_id, "niri.move_column_monitor_right");
        }
        other => panic!("expected VectorOsAmbiguous, got {:?}", other),
    }
}

#[test]
fn vector_os_readonly_runs_in_question_mode_while_mutating_is_blocked() {
    let sig = IntentSignal {
        kind: IntentKind::Question,
        kind_confidence: 0.88,
        candidates: vec![],
        source: IntentSource::Embedding,
        query_vec: None,
    };
    let mut flags = default_flags();
    flags.is_question_or_chat = true;
    flags.is_readonly_mode = true;

    let ro_scores = &[("pw.active_streams", 0.82), ("pw.mic_mute_toggle", 0.90)];
    assert_eq!(
        decide_semantic_route_with_vector_os(
            "welche apps nutzen mein mikrofon?",
            Some(&sig),
            None,
            Some(ro_scores),
            flags,
        ),
        SemanticDecision::VectorOsAction {
            action_id: "pw.active_streams".into(),
            title: "Aktive PipeWire Audio- & Sensor-Streams".into(),
        }
    );

    let mutating_only = &[("niri.floating_toggle", 0.91)];
    assert_eq!(
        decide_semantic_route_with_vector_os(
            "wie funktioniert floating in niri?",
            Some(&sig),
            None,
            Some(mutating_only),
            flags,
        ),
        SemanticDecision::None
    );
}

#[test]
fn vector_os_numeric_guard_protects_parameterized_queries_but_allows_quantum() {
    let sig = IntentSignal {
        kind: IntentKind::Action,
        kind_confidence: 0.92,
        candidates: vec![],
        source: IntentSource::Embedding,
        query_vec: None,
    };

    // Must NOT hijack explicit numeric volume query with zero-arg mute toggle.
    let mute_scores = &[("pw.sink_mute_toggle", 0.85)];
    assert_eq!(
        decide_semantic_route_with_vector_os(
            "lautstärke auf 40 prozent",
            Some(&sig),
            None,
            Some(mute_scores),
            default_flags(),
        ),
        SemanticDecision::None
    );

    // Explicit PipeWire quantum buffer presets ARE allowed with digits.
    let quantum_scores = &[("pw.quantum_low_latency", 0.84)];
    assert_eq!(
        decide_semantic_route_with_vector_os(
            "pipewire auf 128 samples stellen",
            Some(&sig),
            None,
            Some(quantum_scores),
            default_flags(),
        ),
        SemanticDecision::VectorOsAction {
            action_id: "pw.quantum_low_latency".into(),
            title: "PipeWire Studio-Latenz (128 Samples)".into(),
        }
    );
}

#[test]
fn vector_os_high_confidence_breaks_overlapping_core_talent_tie() {
    let sig = IntentSignal {
        kind: IntentKind::Action,
        kind_confidence: 0.91,
        candidates: vec![
            TalentCandidate {
                talent_id: "studio_media".into(),
                score: 0.71,
            },
            TalentCandidate {
                talent_id: "connectivity_power".into(),
                score: 0.70,
            },
        ],
        source: IntentSource::Embedding,
        query_vec: None,
    };
    let scores = &[("pw.mic_mute_toggle", 0.84), ("pw.cycle_sink", 0.60)];
    assert_eq!(
        decide_semantic_route_with_vector_os(
            "mikrofon stummschalten",
            Some(&sig),
            None,
            Some(scores),
            default_flags(),
        ),
        SemanticDecision::VectorOsAction {
            action_id: "pw.mic_mute_toggle".into(),
            title: "Mikrofon stummschalten / aktivieren".into(),
        }
    );
}

#[test]
fn query_has_numeric_param_detects_ascii_digits() {
    assert!(query_has_numeric_param("lautstärke auf 40 prozent"));
    assert!(query_has_numeric_param("pipewire 128 samples"));
    assert!(!query_has_numeric_param("mikrofon stummschalten"));
}

#[test]
fn stage1_readonly_and_action_talents_are_disjoint() {
    for id in ["hardware_telemetry", "hardware_doctor", "project_graph"] {
        assert!(is_readonly_stage1_talent(id));
        assert!(!is_action_stage1_talent(id));
    }
    for id in [
        "studio_media",
        "spatial_niri",
        "flow_protection",
        "perceptual_search",
    ] {
        assert!(is_action_stage1_talent(id));
        assert!(!is_readonly_stage1_talent(id));
    }
}

#[test]
fn attachment_bypasses_all_stage1_catalog_and_talent_routes() {
    let mut unit_vec = vec![0.0_f32; 4];
    unit_vec[0] = 1.0;
    let cat = CatalogVectorIndex {
        items: vec![CatalogItemVector {
            id: "audio_toggle_mute".into(),
            unit_vec: unit_vec.clone(),
        }],
        meta: HashMap::from([(
            "audio_toggle_mute".into(),
            CatalogEntryMeta {
                zone: "green".into(),
                title_de: "Ausgabe stummschalten".into(),
            },
        )]),
        mean_vec: None,
    };
    let sig = IntentSignal {
        kind: IntentKind::Action,
        kind_confidence: 0.99,
        candidates: vec![TalentCandidate {
            talent_id: "studio_media".into(),
            score: 0.99,
        }],
        source: IntentSource::Embedding,
        query_vec: Some(unit_vec),
    };
    let vec_scores = &[("pw.mic_mute_toggle", 0.99)];
    let mut flags = default_flags();
    flags.has_attachment = true;
    assert_eq!(
        decide_semantic_route_with_vector_os(
            "analysiere ~/Pictures/mockup.png",
            Some(&sig),
            Some(&cat),
            Some(vec_scores),
            flags,
        ),
        SemanticDecision::None
    );
}

#[test]
fn media_attachment_detector_matches_paths_and_uris_only() {
    assert!(query_has_media_attachment(
        "analysiere ~/Pictures/mockup.png"
    ));
    assert!(query_has_media_attachment("/tmp/clip.wav transkribieren"));
    assert!(query_has_media_attachment("data:image/jpeg;base64,abc"));
    assert!(!query_has_media_attachment("such meine png bilder"));
    assert!(!query_has_media_attachment("mach nachtlicht an"));
}

#[test]
fn escalate_intent_kind_is_never_turned_into_action() {
    let mut unit_vec = vec![0.0_f32; 4];
    unit_vec[0] = 1.0;
    let cat = CatalogVectorIndex {
        items: vec![CatalogItemVector {
            id: "theme_toggle".into(),
            unit_vec: unit_vec.clone(),
        }],
        meta: HashMap::from([(
            "theme_toggle".into(),
            CatalogEntryMeta {
                zone: "green".into(),
                title_de: "Theme wechseln".into(),
            },
        )]),
        mean_vec: None,
    };
    let sig = IntentSignal {
        kind: IntentKind::Escalate,
        kind_confidence: 0.99,
        candidates: vec![TalentCandidate {
            talent_id: "studio_media".into(),
            score: 0.99,
        }],
        source: IntentSource::VectorHead,
        query_vec: Some(unit_vec),
    };
    let vec_scores = &[("pw.mic_mute_toggle", 0.99), ("pw.active_streams", 0.99)];
    assert_eq!(
        decide_semantic_route_with_vector_os(
            "unklare anfrage",
            Some(&sig),
            Some(&cat),
            Some(vec_scores),
            default_flags(),
        ),
        SemanticDecision::None
    );
}

#[test]
fn narrow_question_or_chitchat_mood_never_leaks_mutating_actions() {
    let q_sig = IntentSignal {
        kind: IntentKind::Question,
        kind_confidence: 0.64,
        candidates: vec![],
        source: IntentSource::Embedding,
        query_vec: None,
    };
    let c_sig = IntentSignal {
        kind: IntentKind::Chitchat,
        kind_confidence: 0.64,
        candidates: vec![],
        source: IntentSource::Embedding,
        query_vec: None,
    };
    let scores = &[("pw.mic_mute_toggle", 0.90)];
    assert_eq!(
        decide_semantic_route_with_vector_os(
            "status query alpha",
            Some(&q_sig),
            None,
            Some(scores),
            default_flags(),
        ),
        SemanticDecision::None
    );
    assert_eq!(
        decide_semantic_route_with_vector_os(
            "social remark beta",
            Some(&c_sig),
            None,
            Some(scores),
            default_flags(),
        ),
        SemanticDecision::None
    );
}

#[test]
fn conditional_soft_refusal_and_polarity_flip_block_semantic_mutation() {
    let mut unit_vec = vec![0.0_f32; 4];
    unit_vec[0] = 1.0;
    let cat = CatalogVectorIndex {
        items: vec![CatalogItemVector {
            id: "theme_toggle".into(),
            unit_vec: unit_vec.clone(),
        }],
        meta: HashMap::from([(
            "theme_toggle".into(),
            CatalogEntryMeta {
                zone: "green".into(),
                title_de: "Theme wechseln".into(),
            },
        )]),
        mean_vec: None,
    };
    let sig = IntentSignal {
        kind: IntentKind::Action,
        kind_confidence: 0.95,
        candidates: vec![],
        source: IntentSource::Embedding,
        query_vec: Some(unit_vec),
    };
    assert_eq!(
        decide_semantic_route_with_vector_os(
            "leave the theme alone",
            Some(&sig),
            Some(&cat),
            Some(&[("pw.mic_mute_toggle", 0.90)]),
            default_flags(),
        ),
        SemanticDecision::None
    );
    assert_eq!(
        decide_semantic_route_with_vector_os(
            "schalte vollbild ein",
            Some(&sig),
            None,
            Some(&[("niri.fullscreen_off", 0.92)]),
            default_flags(),
        ),
        SemanticDecision::None
    );
}

/// Property-based generalization of the A/B fixes (e8ffc25c): noise below the
/// calibrated floors is never ambiguity, and an ambiguity pair is symmetric.
#[cfg(test)]
mod semantic_properties {
    use super::*;
    use proptest::prelude::*;

    fn signal(a: f32, b: f32, order: bool) -> IntentSignal {
        let (x, y) = if order {
            (("studio_media", a), ("spatial_niri", b))
        } else {
            (("spatial_niri", b), ("studio_media", a))
        };
        IntentSignal {
            kind: IntentKind::Action,
            kind_confidence: 0.9,
            candidates: vec![
                TalentCandidate {
                    talent_id: x.0.into(),
                    score: x.1,
                },
                TalentCandidate {
                    talent_id: y.0.into(),
                    score: y.1,
                },
            ],
            source: IntentSource::Embedding,
            query_vec: None,
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(64))]

        /// Below `TALENT_AMBIGUITY_FLOOR` (or the 0.74 second floor) the system
        /// must never open an A/B dialog – noise is not ambiguity.
        #[test]
        fn prop_below_floor_never_triggers_ab(a in 0.0f32..1.0f32, b in 0.0f32..1.0f32) {
            prop_assume!(a < TALENT_AMBIGUITY_FLOOR || b < 0.74);
            let sig = signal(a, b, true);
            let decision = decide_semantic_route("unbekannter kurzer befehl", Some(&sig), None, default_flags());
            prop_assert!(!matches!(decision, SemanticDecision::TalentAmbiguous { .. }), "a={} b={} -> {:?}", a, b, decision);
        }

        /// Contract: candidates are sorted high-first. For any tied pair above
        /// the floors the A/B dialog names exactly the two candidates, higher
        /// score first.
        #[test]
        fn prop_ambiguity_pair_names_both_sorted_candidates(
            hi in TALENT_AMBIGUITY_FLOOR..=1.0f32,
            lo in 0.74f32..=1.0f32,
        ) {
            prop_assume!(lo <= hi && (hi - lo) < AMBIGUITY_MARGIN);
            let sig = signal(hi, lo, true);
            match decide_semantic_route("mach es angenehmer", Some(&sig), None, default_flags()) {
                SemanticDecision::TalentAmbiguous { a_id, b_id, .. } => {
                    prop_assert_eq!(a_id, "studio_media");
                    prop_assert_eq!(b_id, "spatial_niri");
                }
                other => prop_assert!(false, "expected TalentAmbiguous, got {:?}", other),
            }
        }
    }
}
