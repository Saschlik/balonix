//! Pure, side-effect-free tests for ADR-0019 Phase 2 (Post-Action-Verify).

use balonixos_orchestrator::harness::layer6_talents::connectivity::AudioSinkEntry;
use balonixos_orchestrator::harness::post_verify::{
    evaluate_brightness_set, evaluate_mute_toggle, evaluate_nightlight, evaluate_sink_switch,
    evaluate_volume_delta, evaluate_volume_set, format_verified_action, parse_brightness_state,
    parse_wpctl_volume, VerifyStatus,
};

#[test]
fn parses_wpctl_volume_outputs_cleanly() {
    assert_eq!(parse_wpctl_volume("Volume: 0.65\n"), Some((65, false)));
    assert_eq!(
        parse_wpctl_volume("Volume: 0.40 [MUTED]\n"),
        Some((40, true))
    );
    assert_eq!(parse_wpctl_volume("Volume: 0.00"), Some((0, false)));
    assert_eq!(parse_wpctl_volume("Volume: 1.20"), Some((120, false)));
    assert_eq!(parse_wpctl_volume(""), None);
    assert_eq!(parse_wpctl_volume("garbage"), None);
}

#[test]
fn evaluates_volume_set_within_tolerance_and_catches_mismatch() {
    let ok = evaluate_volume_set(50, Some((51, false)));
    assert_eq!(ok.status, VerifyStatus::Verified);

    let muted_ok = evaluate_volume_set(50, Some((50, true)));
    assert_eq!(muted_ok.status, VerifyStatus::Verified);
    assert!(muted_ok.note_de.contains("stummgeschaltet"));

    let bad = evaluate_volume_set(80, Some((35, false)));
    assert_eq!(bad.status, VerifyStatus::Mismatch);
    assert!(bad.note_de.contains("80 %"));
    assert!(bad.note_de.contains("35 %"));

    let unavail = evaluate_volume_set(50, None);
    assert_eq!(unavail.status, VerifyStatus::Unavailable);
}

#[test]
fn evaluates_volume_delta_and_clamps() {
    assert_eq!(
        evaluate_volume_delta(Some((40, false)), 1, Some((50, false))).status,
        VerifyStatus::Verified
    );
    assert_eq!(
        evaluate_volume_delta(Some((100, false)), 1, Some((100, false))).status,
        VerifyStatus::Verified
    );
    assert_eq!(
        evaluate_volume_delta(Some((40, false)), -1, Some((30, false))).status,
        VerifyStatus::Verified
    );
    assert_eq!(
        evaluate_volume_delta(Some((0, false)), -1, Some((0, false))).status,
        VerifyStatus::Verified
    );
    let stuck = evaluate_volume_delta(Some((40, false)), 1, Some((40, false)));
    assert_eq!(stuck.status, VerifyStatus::Mismatch);
    assert!(stuck.note_de.contains("40 %"));
}

#[test]
fn evaluates_mute_toggle_flip_and_stuck_state() {
    // Texte kommen aus dem i18n-Katalog der laufenden Locale - Tests bauen die
    // Erwartung über dieselbe Funktion statt über deutsche Literale.
    use balonixos_orchestrator::i18n::t_args;
    let muted = t_args("verify.mute.state_muted", &[("pct", "55")]);
    let audible = t_args("verify.mute.state_audible", &[("pct", "55")]);

    let flipped = evaluate_mute_toggle(Some((55, false)), Some((55, true)));
    assert_eq!(flipped.status, VerifyStatus::Verified);
    assert_eq!(
        flipped.note_de,
        t_args("verify.mute.now", &[("state", &muted)])
    );

    let unmuted = evaluate_mute_toggle(Some((55, true)), Some((55, false)));
    assert_eq!(unmuted.status, VerifyStatus::Verified);
    assert_eq!(
        unmuted.note_de,
        t_args("verify.mute.now", &[("state", &audible)])
    );

    let stuck = evaluate_mute_toggle(Some((55, false)), Some((55, false)));
    assert_eq!(stuck.status, VerifyStatus::Mismatch);
    assert_eq!(
        stuck.note_de,
        t_args("verify.mute.unchanged", &[("state", &audible)])
    );
}

#[test]
fn evaluates_sink_switch_default_flag() {
    let sinks = vec![
        AudioSinkEntry {
            id: 42,
            name: "Speakers".to_string(),
            is_default: false,
        },
        AudioSinkEntry {
            id: 57,
            name: "USB Headphones".to_string(),
            is_default: true,
        },
    ];

    assert_eq!(
        evaluate_sink_switch(57, "USB Headphones", Some(&sinks)).status,
        VerifyStatus::Verified
    );

    let mismatch = evaluate_sink_switch(42, "Speakers", Some(&sinks));
    assert_eq!(mismatch.status, VerifyStatus::Mismatch);
    assert!(mismatch.note_de.contains("USB Headphones"));
}

#[test]
fn evaluates_nightlight_process_state() {
    assert_eq!(
        evaluate_nightlight(true, Some(true)).status,
        VerifyStatus::Verified
    );
    assert_eq!(
        evaluate_nightlight(false, Some(false)).status,
        VerifyStatus::Verified
    );
    let failed_start = evaluate_nightlight(true, Some(false));
    assert_eq!(failed_start.status, VerifyStatus::Mismatch);
    assert!(failed_start.note_de.contains("wlsunset"));
}

#[test]
fn parses_and_evaluates_brightness_daemon_json() {
    let sample = r#"{
        "DP-1": {"display_id": 1, "name": "Dell", "target": 70, "supported": true},
        "HDMI-A-1": {"display_id": 2, "name": "LG", "target": 70, "supported": true}
    }"#;
    let parsed =
        parse_brightness_state(sample, &["all".to_string()]).expect("valid brightness json");
    assert_eq!(
        parsed,
        vec![("DP-1".to_string(), 70), ("HDMI-A-1".to_string(), 70)]
    );
    assert_eq!(
        evaluate_brightness_set(70, Some(parsed)).status,
        VerifyStatus::Verified
    );

    let single = parse_brightness_state(sample, &["DP-1".to_string()]).expect("DP-1 only");
    assert_eq!(single, vec![("DP-1".to_string(), 70)]);
    let mismatch = evaluate_brightness_set(30, Some(single));
    assert_eq!(mismatch.status, VerifyStatus::Mismatch);
    assert!(mismatch.note_de.contains("DP-1=70 %"));
}

#[test]
fn format_verified_action_downgrades_checkmark_on_mismatch() {
    let mismatch = evaluate_volume_set(80, Some((20, false)));
    let out = format_verified_action("✓ Lautstärke auf 80 % gesetzt", &mismatch);
    assert!(out.starts_with("⚠ Lautstärke auf 80 % gesetzt"));
    // Sprachneutral: eingerückte Detailzeile statt deutscher Wortlaut.
    assert!(out.contains("↳"));

    let ok = evaluate_volume_set(80, Some((80, false)));
    assert_eq!(
        format_verified_action("✓ Lautstärke auf 80 % gesetzt", &ok),
        "✓ Lautstärke auf 80 % gesetzt"
    );

    let unavail = evaluate_volume_set(80, None);
    assert_eq!(
        format_verified_action("✓ Lautstärke auf 80 % gesetzt", &unavail),
        "✓ Lautstärke auf 80 % gesetzt"
    );
}
