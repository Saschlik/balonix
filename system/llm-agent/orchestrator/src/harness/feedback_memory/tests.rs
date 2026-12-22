use super::*;

fn sample_entry(
    id: &str,
    kind: FeedbackKind,
    phrase: &str,
    summary: &str,
    reverted_at: u64,
    vec: Option<Vec<f32>>,
) -> FeedbackMemoryEntry {
    FeedbackMemoryEntry {
        id: id.to_string(),
        kind,
        raw_phrase: phrase.to_string(),
        normalized_tokens: extract_meaningful_tokens(&format!("{} {}", phrase, summary)),
        action_summary: summary.to_string(),
        action_id: None,
        revert_count: 1,
        confirmed_override_count: 0,
        suppressed_until_epoch: 0,
        last_reverted_epoch: reverted_at,
        query_vec: vec,
    }
}

#[test]
fn exact_match_triggers_and_formats_german_undo_notice() {
    let now = 1_700_000_720;
    let entries = vec![sample_entry(
        "fb_1",
        FeedbackKind::Undone,
        "nachtlicht einschalten",
        "Nachtlicht aktivieren",
        now - 720,
        None,
    )];

    let m = match_contradiction("Nachtlicht einschalten!", None, &entries, now)
        .expect("exact normalized phrase must match");
    assert_eq!(m.matched_via, MatchMethod::Exact);
    assert!((m.similarity - 1.0).abs() < 1e-6);

    let notice = format_contradiction_notice(&m, now);
    assert!(notice.contains("Genau diesen Befehl"));
    assert!(notice.contains("Nachtlicht aktivieren"));
    assert!(notice.contains("vor 12 Minuten"));
    assert!(notice.contains("zurückgesetzt"));
    assert!(notice.contains("[A]") && notice.contains("[B]"));
}

#[test]
fn semantic_vector_catches_rephrased_command_without_shared_words() {
    let now = 1_700_000_500;
    let stored_vec = vec![0.8, 0.6, 0.0, 0.0];
    let query_vec = vec![0.78, 0.62, 0.05, 0.0]; // cosine ~ 0.998
    let entries = vec![sample_entry(
        "fb_2",
        FeedbackKind::Undone,
        "monitor wärmer machen",
        "Farbtemperatur senken",
        now - 90,
        Some(stored_vec),
    )];

    let m = match_contradiction(
        "bildschirm gelblicher stellen",
        Some(&query_vec),
        &entries,
        now,
    )
    .expect("rephrased prompt should match via embedding vector");
    assert_eq!(m.matched_via, MatchMethod::SemanticVector);
    assert!(m.similarity >= VECTOR_CONTRADICTION_FLOOR);

    let notice = format_contradiction_notice(&m, now);
    assert!(notice.contains("Einen ähnlichen Befehl"));
    assert!(notice.contains("vor 1 Minute"));
}

#[test]
fn token_overlap_matches_when_embedding_worker_is_offline() {
    let now = 1_700_000_500;
    let entries = vec![sample_entry(
        "fb_3",
        FeedbackKind::Discarded,
        "installiere paket htop",
        "Paket htop installieren",
        now - 30,
        None,
    )];

    let m = match_contradiction("bitte paket htop installieren", None, &entries, now)
        .expect("content tokens should overlap cleanly without embeddings");
    assert_eq!(m.matched_via, MatchMethod::TokenOverlap);

    let notice = format_contradiction_notice(&m, now);
    assert!(notice.contains("gerade eben"));
    assert!(notice.contains("in der Vorschau verworfen"));
}

#[test]
fn expired_or_confirmed_entries_do_not_nag() {
    let now = 1_700_800_000;
    let mut confirmed = sample_entry(
        "fb_1",
        FeedbackKind::Undone,
        "theme wechseln",
        "Hell/Dunkel umschalten",
        now - 100,
        None,
    );
    confirmed.confirmed_override_count = 1;

    let expired = sample_entry(
        "fb_2",
        FeedbackKind::Undone,
        "wlan ausschalten",
        "WLAN umschalten",
        now - FEEDBACK_TTL_SECS - 10,
        None,
    );

    assert!(match_contradiction("theme wechseln", None, &[confirmed], now).is_none());
    assert!(match_contradiction("wlan ausschalten", None, &[expired], now).is_none());
}

#[test]
fn privacy_guard_blocks_ring0_vault_paths() {
    assert!(!is_safe_to_remember(
        "kopiere ~/.ssh/id_ed25519",
        "SSH-Schlüssel"
    ));
    assert!(!is_safe_to_remember(
        "bearbeite level0-secrets/agenix/token.age",
        "Secret"
    ));
    assert!(is_safe_to_remember(
        "nachtlicht aktivieren",
        "Nachtlicht umschalten"
    ));
}

#[test]
fn store_roundtrip_undo_confirm_second_undo_and_clear() {
    let unique = format!(
        "balonix-feedback-test-{}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let tmp_home = std::env::temp_dir().join(unique);
    let home_str = tmp_home.to_string_lossy().to_string();
    let store = FeedbackMemoryStore::new(&home_str);

    // 1. User ran a command whose vector was cached, then hit Undo on the transaction.
    store.record_last_action(
        "paket ripgrep installieren",
        "Paket »ripgrep« deklarativ installieren",
        Some("declarative_os"),
        Some(vec![1.0, 0.0, 0.0]),
    );
    let tx = UndoTransaction {
        tx_id: "tx_1".to_string(),
        timestamp_epoch: now_epoch(),
        epoch_ms: None,
        summary: "Paket »ripgrep« deklarativ installieren".to_string(),
        files: Vec::new(),
    };
    let recorded = store
        .record_undo_from_transaction(&tx)
        .expect("undo must create feedback entry");
    assert_eq!(recorded.revert_count, 1);
    assert_eq!(recorded.raw_phrase, "paket ripgrep installieren");
    assert!(recorded.query_vec.is_some());

    // 2. Re-issuing a semantically close query triggers the contradiction A/B response.
    let resp = store
        .maybe_build_contradiction_response(
            Instant::now(),
            "ripgrep aufs system packen",
            Some(&[0.98, 0.19, 0.0]),
            false,
            false,
            None,
        )
        .expect("contradiction response must fire");
    assert_eq!(resp.ab_choices.len(), 2);
    assert!(resp.ab_choices[0].talent_id.starts_with(CONFIRM_PREFIX));
    assert!(resp.ab_choices[1].talent_id.starts_with(CANCEL_PREFIX));

    // 3. Clicking [A] confirms override and calms down the warning.
    assert!(store.confirm_override(&recorded.id, "paket ripgrep installieren"));
    assert!(store
        .maybe_build_contradiction_response(
            Instant::now(),
            "paket ripgrep installieren",
            None,
            false,
            false,
            None,
        )
        .is_none());

    // 4. Undoing a second time increments revert_count to 2 and re-activates the notice.
    let second = store
        .record_undo_from_transaction(&tx)
        .expect("second undo must update existing entry");
    assert_eq!(second.id, recorded.id);
    assert_eq!(second.revert_count, 2);
    let resp2 = store
        .maybe_build_contradiction_response(
            Instant::now(),
            "paket ripgrep installieren",
            None,
            false,
            false,
            None,
        )
        .expect("second undo must re-enable notice");
    assert!(resp2.reply.contains("bereits 2-mal"));

    // 5. Clear removes everything cleanly.
    store.clear_all();
    assert!(store.load_entries().is_empty());
    let _ = fs::remove_dir_all(&tmp_home);
}
