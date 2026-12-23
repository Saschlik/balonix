use super::exec::truncate_utf8_with_ellipsis;
use super::*;
use std::collections::BTreeMap;

fn recipe(zone: &str) -> TalentRecipe {
    TalentRecipe {
        id: "test.echo".to_string(),
        title_de: "Test Echo".to_string(),
        titles: BTreeMap::new(),
        anchor: "gibt einen Wert zurück".to_string(),
        zone: zone.to_string(),
        read_only: true,
        allow_question: false,
        program: "printf".to_string(),
        args: vec!["%s".to_string(), "{value}".to_string()],
        patterns: vec![RecipePattern {
            before: "echo ".to_string(),
            after: String::new(),
            lang: None,
        }],
        timeout_ms: 2000,
    }
}

#[test]
fn validates_ids_zones_program_and_duplicates() {
    let mut r = recipe("green");
    assert!(validate_recipe(&r).is_ok());

    r.id = "Test Echo!".to_string();
    assert!(validate_recipe(&r).is_err());

    r.id = "test.echo".to_string();
    r.zone = "lila".to_string();
    assert!(validate_recipe(&r).is_err());

    r.zone = "green".to_string();
    r.program = "sh -c".to_string();
    assert!(validate_recipe(&r).is_err());

    r.program = "{value}".to_string();
    assert!(validate_recipe(&r).is_err());
}

#[test]
fn loads_recipes_from_dir_and_rejects_duplicates() {
    let dir = std::env::temp_dir().join(format!("talents-d-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("a.json"),
        serde_json::to_string(&recipe("green")).unwrap(),
    )
    .unwrap();
    let loaded = load_recipes(&dir).unwrap();
    assert_eq!(loaded.len(), 1);

    fs::write(
        dir.join("b.json"),
        serde_json::to_string(&recipe("green")).unwrap(),
    )
    .unwrap();
    let err = load_recipes(&dir).unwrap_err();
    assert!(err.contains("Doppelte Rezept-ID"), "{err}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn matches_structured_patterns_only() {
    let r = recipe("green");
    let m = match_recipe(std::slice::from_ref(&r), "echo hallo").unwrap();
    assert_eq!(m.value.as_deref(), Some("hallo"));
    assert!(match_recipe(&[r], "ganz anderer satz").is_none());
}

#[test]
fn refuses_non_green_zones_instead_of_running() {
    let err = execute_recipe(&recipe("red"), Some("x")).unwrap_err();
    assert!(err.contains("Bestätigung"), "{err}");
}

#[test]
fn rejects_dangerous_values() {
    let r = recipe("green");
    for bad in ["a; rm -rf /", "a|b", "$(whoami)", "-rf", "a`b`"] {
        let err = execute_recipe(&r, Some(bad)).unwrap_err();
        assert!(
            err.contains("unerlaubte") || err.contains("'-'"),
            "{bad}: {err}"
        );
    }
}

#[test]
fn executes_a_green_recipe() {
    let r = recipe("green");
    if resolve_program("printf").is_none() {
        return; // Umgebung ohne printf: Test überspringen statt falsch fehlschlagen
    }
    let out = execute_recipe(&r, Some("hallo welt")).unwrap();
    assert_eq!(out, "hallo welt");
}

#[test]
fn shipped_recipes_are_valid() {
    // Die echte Talent-Bibliothek im Repo muss jederzeit ladbar und auflösbar sein.
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let recipes = load_recipes(&recipes_dir(&repo)).expect("talents.d enthält ungültige Rezepte");
    assert!(
        recipes.len() >= 6,
        "erwartet mind. 6 Rezepte, gefunden {}",
        recipes.len()
    );
    if std::env::var_os("CI").is_none() {
        for r in &recipes {
            assert!(
                resolve_program(&r.program).is_some(),
                "{}: Programm '{}' nicht auflösbar",
                r.id,
                r.program
            );
        }
    }

    // Mehrsprachigkeit ist Daten, nicht Code: dieselbe Fähigkeit in beliebigen Sprachen.
    let wifi = recipes.iter().find(|r| r.id == "net.wifi_off").unwrap();
    for lang in ["de", "en", "ru", "fr", "es"] {
        assert!(
            wifi.patterns
                .iter()
                .any(|p| p.lang.as_deref() == Some(lang)),
            "net.wifi_off hat kein Muster für {lang}"
        );
    }
    for q in [
        "turn off wifi",
        "wlan aus",
        "выключи wifi",
        "coupe le wifi",
        "apaga el wifi",
    ] {
        assert_eq!(
            match_recipe(&recipes, q).unwrap().recipe_id,
            "net.wifi_off",
            "{q}"
        );
    }
    assert_eq!(
        match_recipe(&recipes, "bildschirm dunkel"),
        None,
        "Dimming phrasing must never match system.lock_screen"
    );
    assert_eq!(
        match_recipe(&recipes, "bitte mikrofon stummschalten"),
        None,
        "Microphone mute must never match speaker audio.mute_toggle"
    );
    for bare in ["leiser", "lauter", "пауза", "speicherplatz"] {
        assert_eq!(
            match_recipe(&recipes, bare),
            None,
            "Bare ambiguous trigger '{bare}' must not match a recipe"
        );
    }
    for (query, expected_id) in [
        ("ton leiser", "audio.volume_down"),
        ("lautstärke lauter", "audio.volume_up"),
        ("поставь музыку на паузу", "media.play_pause"),
        ("freier speicherplatz", "system.disk_free"),
        ("lautsprecher stummschalten", "audio.mute_toggle"),
    ] {
        assert_eq!(
            match_recipe(&recipes, query).map(|m| m.recipe_id),
            Some(expected_id.to_string()),
            "Explicit multi-word phrase '{query}' must match '{expected_id}'"
        );
    }
}

#[test]
fn mutating_shipped_recipes_require_multi_word_triggers() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let recipes = load_recipes(&recipes_dir(&repo)).unwrap();
    for r in &recipes {
        if r.read_only {
            continue;
        }
        for p in &r.patterns {
            if p.after.is_empty() {
                assert!(
                    p.before.split_whitespace().count() >= 2,
                    "{}: mutating pattern '{}' must have >= 2 words",
                    r.id,
                    p.before
                );
            }
        }
    }
}

#[test]
fn shipped_patterns_are_unambiguous() {
    // Die Bibliothek wächst als Daten - gleiche Muster in zwei Rezepten
    // würden still das erste gewinnen lassen. Das ist ein Fehler, kein Zufall.
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let recipes = load_recipes(&recipes_dir(&repo)).unwrap();
    let mut seen: BTreeMap<String, String> = BTreeMap::new();
    for r in &recipes {
        for p in &r.patterns {
            let key = p.before.to_lowercase();
            if let Some(prev) = seen.insert(key.clone(), r.id.clone()) {
                assert_eq!(prev, r.id, "Muster '{key}' doppelt: {prev} vs {}", r.id);
            }
        }
    }
}

fn action_recipe(zone: &str) -> TalentRecipe {
    let mut r = recipe(zone);
    r.args = vec!["next".to_string()];
    r.patterns = vec![RecipePattern {
        before: "wlan aus".to_string(),
        after: String::new(),
        lang: None,
    }];
    r
}

#[test]
fn action_patterns_require_word_boundaries() {
    let r = action_recipe("green");
    assert!(match_recipe(std::slice::from_ref(&r), "wlan aus").is_some());
    assert!(match_recipe(std::slice::from_ref(&r), "schalte wlan aus bitte").is_some());
    // "wlan aus" darf nicht in "wlan ausgang" oder "wlan auslassen" treffen.
    assert!(match_recipe(std::slice::from_ref(&r), "wlan ausgang").is_none());
    assert!(match_recipe(std::slice::from_ref(&r), "wlan auslassen").is_none());
    // Aber eine spätere echte Fundstelle im selben Satz zählt.
    assert!(match_recipe(std::slice::from_ref(&r), "wlan ausgang dann wlan aus").is_some());
}

#[test]
fn user_recipes_override_system_recipes() {
    let base = std::env::temp_dir().join(format!("talents-prio-{}", std::process::id()));
    let sys = base.join("system");
    let user = base.join("user");
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&sys).unwrap();
    fs::create_dir_all(&user).unwrap();
    fs::write(
        sys.join("a.json"),
        serde_json::to_string(&recipe("green")).unwrap(),
    )
    .unwrap();
    let mut custom = recipe("green");
    custom.title_de = "Nutzer-Version".to_string();
    fs::write(user.join("a.json"), serde_json::to_string(&custom).unwrap()).unwrap();

    let loaded = load_recipes_from_dirs(&[user, sys]).unwrap();
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded[0].title_de, "Nutzer-Version");
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn questions_only_reach_question_capable_recipes() {
    let home = std::env::temp_dir().join(format!("talents-q-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    let dir = home.join(".config/balonix/talents.d");
    fs::create_dir_all(&dir).unwrap();
    let mut side_effect = recipe("green");
    side_effect.read_only = false;
    fs::write(
        dir.join("a.json"),
        serde_json::to_string(&side_effect).unwrap(),
    )
    .unwrap();

    let home = home.to_str().unwrap();
    // Frage -> Schreib-Talent schweigt; Auftrag -> Talent läuft.
    assert!(matches!(
        try_execute(home, "echo hallo?", true, true),
        RecipeAttempt::NoMatch
    ));
    assert!(matches!(
        try_execute(home, "echo hallo", false, true),
        RecipeAttempt::Done(_)
    ));

    let mut answering = recipe("green");
    answering.id = "test.echo2".to_string();
    answering.allow_question = true;
    answering.patterns[0].before = "echo2 ".to_string();
    fs::write(
        dir.join("b.json"),
        serde_json::to_string(&answering).unwrap(),
    )
    .unwrap();
    assert!(matches!(
        try_execute(home, "echo2 hallo?", true, true),
        RecipeAttempt::Done(_)
    ));

    // Read-Only-Modus: Lese-Talent antwortet weiter, Schreib-Talent nicht.
    assert!(matches!(
        try_execute(home, "echo hallo", false, false),
        RecipeAttempt::NoMatch
    ));
    assert!(matches!(
        try_execute(home, "echo2 hallo", false, false),
        RecipeAttempt::Done(_)
    ));
    let _ = fs::remove_dir_all(home);
}

#[test]
fn yellow_needs_repetition_and_red_never_runs() {
    let home = std::env::temp_dir().join(format!("talents-y-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    let dir = home.join(".config/balonix/talents.d");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("a.json"),
        serde_json::to_string(&recipe("yellow")).unwrap(),
    )
    .unwrap();
    let mut red = recipe("red");
    red.id = "test.red".to_string();
    red.patterns[0].before = "mach rot ".to_string();
    fs::write(dir.join("b.json"), serde_json::to_string(&red).unwrap()).unwrap();

    let home = home.to_str().unwrap();
    // Erster Auftrag: nur Bestätigungs-Hinweis, keine Ausführung.
    assert!(matches!(
        try_execute(home, "echo hallo", false, true),
        RecipeAttempt::NeedsConfirmation { .. }
    ));
    // Zweiter identischer Auftrag innerhalb von 60 s: ausgeführt.
    assert!(matches!(
        try_execute(home, "echo hallo", false, true),
        RecipeAttempt::Done(Ok(_))
    ));
    // Einmal-Token: der dritte Auftrag braucht wieder Bestätigung.
    assert!(matches!(
        try_execute(home, "echo hallo", false, true),
        RecipeAttempt::NeedsConfirmation { .. }
    ));
    // Abgelaufenes Token zählt nicht.
    let state = Path::new(home).join(".local/share/balonix/state");
    fs::create_dir_all(&state).unwrap();
    fs::write(
        state.join("pending_recipe_confirm.json"),
        r#"{"recipe_id":"test.echo","expires_epoch":1}"#,
    )
    .unwrap();
    assert!(matches!(
        try_execute(home, "echo hallo", false, true),
        RecipeAttempt::NeedsConfirmation { .. }
    ));
    // Rot wird nie ausgeführt - auch nicht mit Token.
    assert!(matches!(
        try_execute(home, "mach rot hallo", false, true),
        RecipeAttempt::NoMatch
    ));
    let _ = fs::remove_dir_all(home);
}

#[test]
fn titles_are_localized_with_german_fallback() {
    let mut r = recipe("green");
    r.titles
        .insert("en".to_string(), "Test Echo (EN)".to_string());
    assert_eq!(r.title("en"), "Test Echo (EN)");
    assert_eq!(r.title("de"), "Test Echo");
    // Unbekannte Sprache -> Deutsch, nie ein leerer Titel.
    assert_eq!(r.title("xx"), "Test Echo");
    assert_eq!(r.title(""), "Test Echo");
}

#[test]
fn questions_never_reach_side_effect_recipes_even_with_allow_question() {
    let home = std::env::temp_dir().join(format!("talents-q2-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    let dir = home.join(".config/balonix/talents.d");
    fs::create_dir_all(&dir).unwrap();
    let mut r = recipe("green");
    r.read_only = false;
    r.allow_question = true;
    fs::write(dir.join("a.json"), serde_json::to_string(&r).unwrap()).unwrap();
    assert!(matches!(
        try_execute(home.to_str().unwrap(), "echo hallo?", true, true),
        RecipeAttempt::NoMatch
    ));
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn catalog_lists_runtime_recipes_with_zones() {
    let home = std::env::temp_dir().join(format!("talents-cat-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    let dir = home.join(".config/balonix/talents.d");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("a.json"),
        serde_json::to_string(&recipe("green")).unwrap(),
    )
    .unwrap();
    let cat = catalog_descriptors(home.to_str().unwrap());
    // Die System-Bibliothek (/etc/balonix) kann weitere Rezepte liefern -
    // geprüft wird deshalb gezielt der eigene Eintrag, nicht die Gesamtzahl.
    let entry = cat
        .iter()
        .find(|d| d.id == "recipe:test.echo")
        .expect("eigenes Rezept fehlt im Katalog");
    assert_eq!(entry.safety_zone, SafetyZone::GreenInstant);
    assert!(entry.tool_signatures.is_empty());
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn drains_large_output_without_false_timeout() {
    if resolve_program("head").is_none() {
        return; // Umgebung ohne head: Test überspringen statt falsch fehlschlagen
    }
    let mut r = recipe("green");
    r.program = "head".to_string();
    r.args = vec![
        "-c".to_string(),
        "200000".to_string(),
        "/dev/zero".to_string(),
    ];
    r.patterns = vec![RecipePattern {
        before: "viel ausgabe".to_string(),
        after: String::new(),
        lang: None,
    }];
    let out = execute_recipe(&r, None).unwrap();
    assert!(out.len() <= MAX_OUTPUT + '…'.len_utf8());
}

#[test]
fn truncates_multibyte_utf8_output_without_panic() {
    let text = "ä".repeat(MAX_OUTPUT);
    let out = truncate_utf8_with_ellipsis(&text, MAX_OUTPUT);
    assert!(out.ends_with('…'));
    assert!(out.len() <= MAX_OUTPUT + '…'.len_utf8());
    let odd = format!("a{}", "ä".repeat(MAX_OUTPUT));
    let out_odd = truncate_utf8_with_ellipsis(&odd, MAX_OUTPUT);
    assert!(out_odd.ends_with('…'));
}

#[test]
fn kills_runaway_recipe_on_timeout() {
    if resolve_program("sleep").is_none() {
        return; // Umgebung ohne sleep: Test überspringen statt falsch fehlschlagen
    }
    let mut r = recipe("green");
    r.program = "sleep".to_string();
    r.args = vec!["5".to_string()];
    r.timeout_ms = 100;
    let err = execute_recipe(&r, None).unwrap_err();
    assert!(err.contains("Zeitlimit"), "{err}");
}
