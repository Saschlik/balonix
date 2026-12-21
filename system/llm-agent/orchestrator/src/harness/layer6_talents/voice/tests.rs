use super::*;

#[test]
fn redacts_secrets_before_speaking() {
    let input = "Hier ist mein Key sk-1234567890abcdef123456 und passwort=Geheim123!\n-----BEGIN OPENSSH PRIVATE KEY-----\nAAAAABBBBB\n-----END OPENSSH PRIVATE KEY-----\nHallo Welt!";
    let redacted = redact_secrets_for_speech(input);
    assert!(!redacted.contains("sk-1234567890"));
    assert!(!redacted.contains("Geheim123!"));
    assert!(!redacted.contains("AAAAABBBBB"));
    assert!(redacted.contains("[Geheimnis ausgeblendet]"));
    assert!(redacted.contains("[Privater Schlüssel ausgeblendet]"));
    assert!(redacted.contains("Hallo Welt!"));
}

#[test]
fn cleans_markdown_and_splits_sentences() {
    let md = "# Übersicht\nSiehe [Balonix Doku](https://balonix.org) mit **Fettdruck**.\n```rust\nlet x = 1;\n```\nFertig!";
    let clean = clean_markdown_for_speech(md);
    assert!(clean.contains("Übersicht."));
    assert!(clean.contains("Siehe Balonix Doku mit Fettdruck."));
    assert!(clean.contains("Code-Block ausgelassen."));
    assert!(!clean.contains("let x = 1"));
    assert!(!clean.contains("https://balonix.org"));

    let chunks = split_sentences("Erster kurzer Satz für die Ausgabe. Zweiter langer Satz der ebenfalls sauber getrennt wird!", 60);
    assert_eq!(chunks.len(), 2);
}

#[test]
fn runtime_dir_never_uses_dev_shm() {
    let dir = ensure_voice_runtime_dir().expect("runtime dir");
    let s = dir.to_string_lossy();
    assert!(!s.starts_with("/dev/shm"));
    assert!(s.ends_with("/balonix/voice"));
}

#[test]
fn voice_catalog_resolves_known_and_rejects_traversal() {
    assert!(resolve_piper_voice_spec("de_DE-thorsten-medium").is_some());
    assert!(resolve_piper_voice_spec("../../etc/passwd").is_none());
    assert_eq!(resolve_whisper_model_spec("small").0, "ggml-small.bin");
    assert_eq!(resolve_whisper_model_spec("../../evil").0, "ggml-base.bin");
}

#[test]
fn piper_length_scale_clamping_and_sample_rate_parsing() {
    assert!((speed_to_length_scale(1.0) - 1.0).abs() < 0.001);
    assert!(speed_to_length_scale(2.0) < 0.7);
    assert!(speed_to_length_scale(f32::NAN) == 1.0);
    assert_eq!(
        parse_piper_sample_rate(r#"{"audio": {"sample_rate": 16000}}"#),
        16000
    );
    assert_eq!(
        parse_piper_sample_rate("invalid"),
        DEFAULT_PIPER_SAMPLE_RATE
    );
}
