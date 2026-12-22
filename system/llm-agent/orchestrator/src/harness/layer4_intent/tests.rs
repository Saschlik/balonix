use super::*;

#[test]
fn cosine_identical_is_one() {
    let v = vec![1.0, 2.0, 3.0];
    assert!((cosine(&v, &v) - 1.0).abs() < 1e-6);
}

#[test]
fn cosine_orthogonal_is_zero() {
    assert!(cosine(&[1.0, 0.0], &[0.0, 1.0]).abs() < 1e-6);
}

#[test]
fn cosine_mismatched_dimensions_is_zero() {
    assert_eq!(cosine(&[1.0, 2.0], &[1.0]), 0.0);
}

#[test]
fn question_detection_is_multilingual() {
    assert!(looks_like_question("wie mache ich den monitor wärmer?"));
    assert!(looks_like_question("how do i make the screen warmer"));
    assert!(looks_like_question("как сделать экран теплее"));
    assert!(!looks_like_question("mach die monitore wärmer"));
    assert!(!looks_like_question("сделай экран теплее"));
}

#[test]
fn lexical_fallback_classifies_action_and_question() {
    let action = SemanticRouter::classify_lexical("mach die monitore wärmer");
    assert_eq!(action.kind, IntentKind::Action);
    assert_eq!(action.source, IntentSource::LexicalFallback);

    let question = SemanticRouter::classify_lexical("wie mache ich den monitor wärmer?");
    assert_eq!(question.kind, IntentKind::Question);
}

#[test]
fn lexical_fallback_never_claims_confidence() {
    let signal = SemanticRouter::classify_lexical("mach die monitore wärmer");
    assert_eq!(signal.kind_confidence, 0.0);
    assert!(!signal.is_semantic());
}

#[test]
fn chitchat_is_recognised() {
    assert_eq!(
        SemanticRouter::classify_lexical("danke").kind,
        IntentKind::Chitchat
    );
    assert_eq!(
        SemanticRouter::classify_lexical("спасибо").kind,
        IntentKind::Chitchat
    );
}

#[test]
fn ambiguity_detection_uses_margin() {
    let signal = IntentSignal {
        kind: IntentKind::Action,
        kind_confidence: 0.9,
        candidates: vec![
            TalentCandidate {
                talent_id: "a".into(),
                score: 0.80,
            },
            TalentCandidate {
                talent_id: "b".into(),
                score: 0.78,
            },
        ],
        source: IntentSource::Embedding,
        query_vec: None,
    };
    assert!(signal.is_ambiguous(AMBIGUITY_MARGIN));
    assert!(!signal.is_ambiguous(0.01));
}

#[test]
fn resolve_best_kind_scores_enforces_question_override_margin() {
    let (k1, c1) = resolve_best_kind_scores(Some(0.60), Some(0.76), Some(0.45)).unwrap();
    assert_eq!(k1, IntentKind::Question);
    assert!((c1 - 0.76).abs() < 1e-6);

    let (k2, c2) = resolve_best_kind_scores(Some(0.75), Some(0.66), Some(0.45)).unwrap();
    assert_eq!(k2, IntentKind::Action);
    assert!((c2 - 0.75).abs() < 1e-6);

    let (k3, c3) = resolve_best_kind_scores(Some(0.71), Some(0.72), Some(0.45)).unwrap();
    assert_eq!(k3, IntentKind::Question);
    assert!(c3 < KIND_OVERRIDE_CONFIDENCE);

    let (k4, c4) = resolve_best_kind_scores(Some(0.74), Some(0.71), Some(0.79)).unwrap();
    assert_eq!(k4, IntentKind::Chitchat);
    assert!(c4 < KIND_OVERRIDE_CONFIDENCE);

    let (k5, c5) = resolve_best_kind_scores(Some(0.72), Some(0.68), Some(0.90)).unwrap();
    assert_eq!(k5, IntentKind::Chitchat);
    assert!((c5 - 0.90).abs() < 1e-6);
}

#[test]
fn negation_detects_lass_sein_but_not_plain_sein() {
    assert!(contains_negation_polarity("lass den secret scan sein"));
    assert!(!contains_negation_polarity(
        "ich will, dass die lautstärke 50 sein soll"
    ));
    assert!(contains_negation_polarity("mach das licht nicht aus"));
}

#[test]
fn negation_ignores_fixed_dnd_mode_names_but_catches_real_negation() {
    assert!(!contains_negation_polarity("mach nicht stören an"));
    assert!(!contains_negation_polarity("mach nicht stören aus"));
    assert!(!contains_negation_polarity("mach do not disturb aus"));
    assert!(contains_negation_polarity("mach nicht stören nicht an"));
    assert!(contains_negation_polarity("nicht stören nicht einschalten"));
    assert!(contains_negation_polarity("kein nicht stören"));
    assert!(contains_negation_polarity("don't enable do not disturb"));
    assert!(contains_negation_polarity("störe mich nicht"));
}

#[test]
fn looks_like_question_detects_closed_polar_aux() {
    assert!(looks_like_question("ist das nachtlicht an"));
    assert!(looks_like_question("läuft der vpn"));
    assert!(looks_like_question("is bluetooth on"));
    assert!(looks_like_question("можно включить"));
    assert!(!looks_like_question("mach das nachtlicht an"));
    assert!(!looks_like_question("bluetooth an"));
    assert!(!looks_like_question("stumm"));
    assert!(!looks_like_question("ist"));
    assert!(looks_like_question("is my microphone muted"));
    assert!(looks_like_question("why did the speaker stop"));
    assert!(looks_like_question("работает ли сервис"));
}

#[test]
fn conditional_subjunctive_and_soft_refusal_grammar_guards_all_three_languages() {
    for q in [
        "wenn später ein anruf kommt, schalte das mikro stumm",
        "falls ich es brauche, dimme den bildschirm",
        "würde ich das profil wechseln",
        "lass den bildschirm in ruhe",
        "lass das modul so wie es ist",
        "if it gets loud maybe mute later",
        "leave the theme alone",
        "keep the window as is",
        "оставь настройку в покое",
        "если станет громко, убавь звук позже",
        "ton aus, aber mikro bleibt offen",
    ] {
        assert!(
            contains_conditional_or_soft_refusal(q),
            "should trigger conditional/soft-refusal guard: {q}"
        );
    }
    for cmd in [
        "mach das nachtlicht an",
        "timer auf 10 minuten",
        "wlan ausschalten",
        "mute microphone",
        "выключи звук",
    ] {
        assert!(
            !contains_conditional_or_soft_refusal(cmd),
            "should allow immediate command: {cmd}"
        );
    }
}
