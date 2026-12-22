use super::*;

#[test]
fn test_f108_protected_apps_guard_against_punctuation_and_filler_words() {
    let bypass_attempts = [
        "kill Ghostty.",
        "close ghostty bitte",
        "beende den ghostty",
        "kill ghostty fenster",
        "schließe herdr",
        "schließ balo",
        "schliess balo.",
        "beend agy",
        "stopp hermes",
        "kill niri!",
        "beende \"systemd\"",
        "terminate `pipewire`",
    ];

    for cmd in bypass_attempts {
        let res = execute_app_control(cmd);
        assert!(
            res.is_err(),
            "Command '{}' must be rejected by Sicherheits-Schranke, but returned: {:?}",
            cmd,
            res
        );
        let err = res.unwrap_err();
        assert!(
            err.contains("Sicherheits-Schranke"),
            "Error for '{}' must be Sicherheits-Schranke, got: {}",
            cmd,
            err
        );
    }
}

#[test]
fn test_f109_imperative_verbs_recognized() {
    let verbs = [
        "schließ",
        "schliess",
        "schließe",
        "beend",
        "beende",
        "stopp",
        "stoppe",
    ];
    for verb in verbs {
        let cmd = format!("{} non_existent_dummy_app_xyz", verb);
        let res = execute_app_control(&cmd);
        assert!(res.is_err());
        let err = res.unwrap_err();
        assert!(
            !err.contains("Unbekannte App-Aktion"),
            "Verb '{}' must be recognized as close/kill, got: {}",
            verb,
            err
        );
    }
}

#[test]
fn test_f110_app_id_and_token_matching_blocks_reverse_domain_fragments() {
    let windows = vec![serde_json::json!({
        "id": 42,
        "pid": 999999,
        "app_id": "com.mitchellh.ghostty",
        "title": "Ghostty Terminal"
    })];

    let matches = match_app_windows(&windows, "mitchellh");
    assert!(
        !matches.is_empty(),
        "match_app_windows matches app_id fragment"
    );

    // Genau die Funktion, die auch der Produktionspfad benutzt — kein Nachbau.
    for (_, _, ref matched_app_id) in &matches {
        assert!(
            is_protected_app_id(matched_app_id),
            "Matched app_id '{}' must be identified as protected",
            matched_app_id
        );
    }
}

#[test]
fn test_f111_non_ascii_punctuation_and_paths_handled() {
    let attempts = [
        "kill Ghostty…",
        "close „ghostty“",
        "beende ghostty—",
        "kill /usr/bin/ghostty",
    ];
    for cmd in attempts {
        let res = execute_app_control(cmd);
        assert!(
            res.is_err(),
            "Command '{}' must be rejected, got: {:?}",
            cmd,
            res
        );
        let err = res.unwrap_err();
        assert!(
            err.contains("Sicherheits-Schranke"),
            "Command '{}' must hit Sicherheits-Schranke, got: {}",
            cmd,
            err
        );
    }
}

#[test]
fn test_f113_typo_in_open_verb_is_not_destructive() {
    // ADR-0014 Schritt 3 + R-12: Unbekannte/verschriebene Verben („opne“) liefern `None`
    // (keine blinde Klassifikation als destruktiv), kanonische Open-Verben `!is_destructive`.
    assert_eq!(AppVerb::parse("opne"), None);
    assert_eq!(AppVerb::parse("oeffne"), None);
    assert_eq!(AppVerb::parse("öffne"), Some(AppVerb::Open));
    assert!(!AppVerb::parse("öffne").unwrap().is_destructive());
    assert!(AppVerb::parse("schließ").unwrap().is_destructive());
    assert!(AppVerb::parse("beend").unwrap().is_destructive());
    assert_eq!(
        AppVerb::parse("quatsch"),
        None,
        "unknown verbs must not classify"
    );
}

#[test]
fn test_f115_plan_kill_targets_enforces_unique_pid_ownership() {
    // Zwei verschiedene X11-Apps teilen sich dieselbe XWayland-PID 2084 → niemals killen!
    let windows = vec![
        serde_json::json!({"id": 10, "pid": 2084, "app_id": "Spotify"}),
        serde_json::json!({"id": 11, "pid": 2084, "app_id": "Gimp"}),
        serde_json::json!({"id": 20, "pid": 7777, "app_id": "vlc"}),
        serde_json::json!({"id": 30, "pid": 8888, "app_id": "firefox"}),
        serde_json::json!({"id": 31, "pid": 8888, "app_id": "firefox"}),
    ];

    // Fall 1: Shared PID über zwei verschiedene Apps (selbst wenn comm-Check false liefert)
    let matches_shared = match_app_windows(&windows, "spotify");
    let plan_shared = plan_kill_targets(&windows, &matches_shared, 99999, |_| false);
    assert_eq!(plan_shared, vec![KillTarget::CloseWindow(10)]);

    // Fall 2: Multi-Window native Wayland-App auf gleicher PID 8888
    let matches_multi = match_app_windows(&windows, "firefox");
    let plan_multi = plan_kill_targets(&windows, &matches_multi, 99999, |_| false);
    assert_eq!(
        plan_multi,
        vec![KillTarget::CloseWindow(30), KillTarget::CloseWindow(31)]
    );

    // Fall 3: Eindeutige ungeschützte PID 7777 (genau 1 Fenster)
    let matches_single = match_app_windows(&windows, "vlc");
    let plan_single = plan_kill_targets(&windows, &matches_single, 99999, |_| false);
    assert_eq!(plan_single, vec![KillTarget::TerminatePid(7777)]);

    // Fall 4: Eindeutiges Fenster, aber geschützter /proc/<pid>/comm
    let plan_prot = plan_kill_targets(&windows, &matches_single, 99999, |pid| pid == 7777);
    assert_eq!(plan_prot, vec![KillTarget::CloseWindow(20)]);
}

#[test]
fn test_adr0014_nix_protected_apps_override_and_fallback() {
    let base = std::env::temp_dir().join(format!("balonix_prot_apps_{}", std::process::id()));
    let _ = fs::create_dir_all(&base);

    // 1. Fehlende Datei → Notfall-Fallback greift sicher
    let missing = base.join("does_not_exist.json");
    let fallback = load_protected_apps_from_path(Some(&missing));
    assert!(is_protected_app_id_in("com.mitchellh.ghostty", &fallback));

    // 2. Vorhandene Nix-Konfig ersetzt die eingebaute Liste
    let override_file = base.join("protected-apps.json");
    fs::write(
        &override_file,
        r#"{"version":1,"protectedApps":["custom-studio","systemd"]}"#,
    )
    .unwrap();
    let loaded = load_protected_apps_from_path(Some(&override_file));
    assert!(is_protected_app_id_in("org.example.custom-studio", &loaded));
    assert!(is_protected_app_id_in("systemd", &loaded));
    assert!(!is_protected_app_id_in("vlc", &loaded));

    // 3. Ungültiges oder leeres JSON → fail-safe Fallback greift
    fs::write(&override_file, r#"{"protectedApps": []}"#).unwrap();
    let empty_fallback = load_protected_apps_from_path(Some(&override_file));
    assert!(is_protected_app_id_in("ghostty", &empty_fallback));

    let _ = fs::remove_dir_all(&base);
}

#[test]
fn test_grammar_repetitions_of_tool_and_verb_are_collapsed() {
    // Live beobachtet (Englisch): Das Modell wiederholt Werkzeug- und Verbwort.
    for (raw, expected_verb, expected_name) in [
        ("app app open hermes", AppVerb::Open, "hermes"),
        ("app open open hermes", AppVerb::Open, "hermes"),
        ("app open hermes", AppVerb::Open, "hermes"),
        ("app app close firefox", AppVerb::Close, "firefox"),
    ] {
        assert_eq!(
            AppIntent::parse_tool(raw).unwrap(),
            AppIntent::Control {
                verb: expected_verb,
                app_name: expected_name.to_string()
            },
            "raw: {raw}"
        );
    }
    // Ein App-Name, der wie ein anderes Verb aussieht, bleibt erhalten.
    assert_eq!(
        AppIntent::parse_tool("app open stop").unwrap(),
        AppIntent::Control {
            verb: AppVerb::Open,
            app_name: "stop".to_string()
        }
    );
}

#[test]
fn test_talent_id_is_canonicalized_to_tool_grammar() {
    // Das Modell darf das Talent (`apps_media`) als Werkzeug nennen: Die ID
    // wird deterministisch auf die Werkzeuggrammatik abgebildet.
    assert_eq!(
        AppIntent::canonicalize_tool_name("apps_media open hermes").as_deref(),
        Some("app open hermes")
    );
    assert_eq!(
        AppIntent::canonicalize_tool_name("apps_media pause").as_deref(),
        Some("media pause")
    );
    assert_eq!(
        AppIntent::canonicalize_tool_name("apps_media next").as_deref(),
        Some("media next")
    );
    // Bereits kanonische oder fremde Werkzeuge bleiben unberührt.
    assert_eq!(AppIntent::canonicalize_tool_name("app open hermes"), None);
    assert_eq!(AppIntent::canonicalize_tool_name("volume up"), None);
    assert_eq!(AppIntent::canonicalize_tool_name("apps_media"), None);
}

#[test]
fn test_adr0015_app_intent_parses_structured_variants() {
    assert_eq!(
        AppIntent::parse_tool("app open firefox").unwrap(),
        AppIntent::Control {
            verb: AppVerb::Open,
            app_name: "firefox".to_string()
        }
    );
    assert_eq!(
        AppIntent::parse_tool("media toggle").unwrap(),
        AppIntent::Media(MediaVerb::Toggle)
    );
    assert_eq!(
        AppIntent::parse_tool("spotify search daft punk").unwrap(),
        AppIntent::SpotifySearch {
            query: "daft punk".to_string()
        }
    );
    assert_eq!(
        AppIntent::parse_tool("spotify öffne spotify").unwrap(),
        AppIntent::Control {
            verb: AppVerb::Open,
            app_name: "spotify".to_string()
        }
    );
}

/// Die eine Regel in `is_protected_comm` darf nicht über Kurz-Präfixe „treffen".
/// Vorher war `"s"` → `systemd` geschützt, weil zwei `len() >= 7`-Guards durch
/// ungeschützte Duplikate derselben Prüfung wirkungslos waren.
#[test]
fn test_protected_comm_single_letter_prefix_is_not_a_match() {
    for c in ["s", "b", "n", "p", "g", "sys", "pip", "gho"] {
        assert!(
            !is_protected_comm(c),
            "'{}' ist zu kurz für einen Präfix-Treffer und darf nicht als geschützt gelten",
            c
        );
    }
    // Echte Treffer bleiben erhalten: exakt, gekürzt, Wrapper, Suffix.
    for c in [
        "systemd",
        ".ghostty-wrappe",
        ".niri-wrapped",
        ".xwayland-satel",
        ".balonixos-orch",
        "ghostty-wrapp", // Kernel hat "-wrapped" abgeschnitten
        "pipewire-pulse",
    ] {
        assert!(is_protected_comm(c), "'{}' muss geschützt sein", c);
    }
    // Fremde Apps bleiben frei.
    for c in ["spotify", ".spotify-wrappe", "firefox", "discord", "code"] {
        assert!(!is_protected_comm(c), "'{}' darf nicht geschützt sein", c);
    }
}

/// `is_protected_app_id` muss `app_id`, Prozessname und Pfad gleich behandeln —
/// es ist die einzige Stelle, die diese Frage beantwortet.
#[test]
fn test_is_protected_app_id_covers_id_comm_and_path() {
    for s in [
        "com.mitchellh.ghostty",
        "org.gnome.Nautilus.Balo",
        "/usr/bin/ghostty",
        "„ghostty“",
        "herdr",
    ] {
        assert!(is_protected_app_id(s), "'{}' muss als geschützt gelten", s);
    }
    for s in ["spotify", "com.spotify.Client", "/usr/bin/firefox", ""] {
        assert!(!is_protected_app_id(s), "'{}' darf nicht geschützt sein", s);
    }
}

#[test]
fn test_non_protected_app_not_blocked_by_guard() {
    let res = execute_app_control("close completely_fake_random_app_9999");
    assert!(res.is_err());
    let err = res.unwrap_err();
    // Must fail because window is not found, NOT because it's in PROTECTED_APPS
    assert!(
        err.contains("Kein offenes Fenster für"),
        "Unexpected error: {}",
        err
    );
    assert!(
        !err.contains("Sicherheits-Schranke"),
        "Non-protected app was falsely blocked!"
    );
}

#[test]
fn test_f115_and_f116_is_protected_comm() {
    // Linux 15-char truncation & Nix wrappers
    assert!(
        is_protected_comm(".xwayland-satel"),
        "xwayland-satellite truncation must match"
    );
    assert!(
        is_protected_comm(".ghostty-wrappe"),
        "ghostty wrapper must match"
    );
    assert!(
        is_protected_comm(".niri-wrapped"),
        "niri wrapper must match"
    );
    assert!(
        is_protected_comm(".balonixos-orch"),
        "balonixos-orchestrator truncation must match"
    );
    assert!(is_protected_comm("systemd"));
    assert!(is_protected_comm("pipewire"));
    assert!(is_protected_comm("wireplumber"));
    assert!(is_protected_comm("wlsunset"));
    assert!(is_protected_comm("herdr"));

    // Regular non-protected apps must NOT match
    assert!(!is_protected_comm("spotify"));
    assert!(!is_protected_comm(".spotify-wrappe"));
    assert!(!is_protected_comm("firefox"));
    assert!(!is_protected_comm("discord"));
}

#[test]
fn test_inv_i03_and_i04_proc_starttime_and_fail_closed_signal_guard() {
    use super::super::apps_exec::{parse_proc_stat_state_and_starttime, verify_pid_before_signal};

    // comm mit Leerzeichen und Klammern darf Feld-Indizes nicht verschieben.
    let stat =
        "4242 (my app (v2)) S 1 4242 4242 0 -1 4194304 100 0 0 0 1 2 0 0 20 0 4 0 987654 12345 100";
    assert_eq!(
        parse_proc_stat_state_and_starttime(stat),
        Some(('S', 987654))
    );
    assert_eq!(parse_proc_stat_state_and_starttime("kaputt"), None);

    // Exakte Identität & ungeschützt -> erlaubt; PID-Reuse oder geschützter/unlesbarer comm -> blockiert.
    assert!(verify_pid_before_signal(4242, 987654, Some(987654), false));
    assert!(!verify_pid_before_signal(4242, 987654, Some(999999), false));
    assert!(!verify_pid_before_signal(4242, 987654, None, false));
    assert!(!verify_pid_before_signal(4242, 987654, Some(987654), true));
    assert!(!verify_pid_before_signal(1, 987654, Some(987654), false));
}

#[test]
fn test_protected_apps_cache_refreshes_when_file_changes() {
    let dir = std::env::temp_dir().join(format!("balonix_prot_cache_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let cfg = dir.join("protected-apps.json");
    let prev = std::env::var_os("BALONIX_PROTECTED_APPS_FILE");
    std::env::set_var("BALONIX_PROTECTED_APPS_FILE", &cfg);

    fs::write(&cfg, r#"{"protectedApps":["alpha-tool"]}"#).unwrap();
    assert!(is_protected_app_id("alpha-tool"));
    assert!(!is_protected_app_id("beta-tool-long"));

    // Andere Dateilänge invalidiert den mtime+len-Cache sofort deterministisch.
    fs::write(&cfg, r#"{"protectedApps":["beta-tool-long","alpha-tool"]}"#).unwrap();
    assert!(is_protected_app_id("beta-tool-long"));

    match prev {
        Some(v) => std::env::set_var("BALONIX_PROTECTED_APPS_FILE", v),
        None => std::env::remove_var("BALONIX_PROTECTED_APPS_FILE"),
    }
    let _ = fs::remove_dir_all(&dir);
}
