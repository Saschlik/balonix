use super::*;

#[test]
fn stage0_resolves_brightness_and_temperature_read_only_queries() {
    let t0 = Instant::now();
    let b = try_stage0_reflexes(
        t0,
        "/tmp",
        "welche helligkeit haben meine monitore?",
        true,
        false,
        None,
    );
    assert!(b.is_some());
    assert_eq!(
        b.unwrap().stage_name,
        "Stufe 0: Monitor-Helligkeits-Telemetrie"
    );

    // Mutating brightness command must NOT trigger read-only telemetry
    assert!(try_stage0_reflexes(
        t0,
        "/tmp",
        "mach die beiden linken monitore auf 10% helligkeit",
        true,
        false,
        None,
    )
    .is_none());

    let temp = try_stage0_reflexes(t0, "/tmp", "wie ist die temperatur?", true, false, None);
    assert!(temp.is_some());
    assert_eq!(
        temp.unwrap().stage_name,
        "Stufe 0: Hardware- & Sensor-Temperaturen"
    );

    // Weather / nightlight color temperature must NOT hijack into CPU temp
    assert!(try_stage0_reflexes(
        t0,
        "/tmp",
        "wie ist die außentemperatur draußen?",
        true,
        false,
        None
    )
    .is_none());
    assert!(try_stage0_reflexes(
        t0,
        "/tmp",
        "nachtlicht farbtemperatur wärmer",
        true,
        false,
        None
    )
    .is_none());

    let ram = try_stage0_reflexes(t0, "/tmp", "wie voll ist mein ram?", true, false, None);
    assert_eq!(
        ram.as_ref().map(|r| r.stage_name.as_str()),
        Some("Stufe 0: RAM- & CPU-Telemetrie")
    );

    let gpu = try_stage0_reflexes(t0, "/tmp", "wie voll ist mein vram?", true, false, None);
    assert_eq!(
        gpu.as_ref().map(|r| r.stage_name.as_str()),
        Some("Stufe 0: GPU- & VRAM-Telemetrie")
    );

    assert_eq!(
        try_stage0_reflexes(
            t0,
            "/tmp",
            "wie hoch ist die gpu temperatur?",
            true,
            false,
            None
        )
        .map(|r| r.stage_name),
        Some("Stufe 0: Hardware- & Sensor-Temperaturen".to_string())
    );
    assert!(try_stage0_reflexes(t0, "/tmp", "beende firefox ram", true, false, None).is_none());
    assert!(try_stage0_reflexes(
        t0,
        "/tmp",
        "how does virtual memory paging work?",
        true,
        false,
        None,
    )
    .is_none());
    assert!(try_stage0_reflexes(t0, "/tmp", "was ist vram?", true, false, None).is_none());

    let ram_free = try_stage0_reflexes(t0, "/tmp", "wie viel ram ist frei?", true, false, None);
    assert_eq!(
        ram_free.as_ref().map(|r| r.stage_name.as_str()),
        Some("Stufe 0: RAM- & CPU-Telemetrie")
    );

    let gpu_load = try_stage0_reflexes(t0, "/tmp", "gpu auslastung", true, false, None);
    assert_eq!(
        gpu_load.as_ref().map(|r| r.stage_name.as_str()),
        Some("Stufe 0: GPU- & VRAM-Telemetrie")
    );
}

#[test]
fn stage0_answers_time_date_and_uptime_without_hijacking_explanations() {
    let t0 = Instant::now();
    let time = try_stage0_reflexes(t0, "/tmp", "wie spät ist es?", true, false, None);
    assert_eq!(
        time.map(|r| r.stage_name),
        Some("Stufe 0: Uhrzeit & Datum".to_string())
    );
    let date = try_stage0_reflexes(t0, "/tmp", "welcher tag ist heute", true, false, None);
    assert_eq!(
        date.map(|r| r.stage_name),
        Some("Stufe 0: Uhrzeit & Datum".to_string())
    );

    // Erklär-Fragen dürfen NICHT gekapert werden
    for q in [
        "was ist ein datum?",
        "wie funktioniert eine uhr?",
        "warum läuft der timer ab?",
        "wie spät ist es in tokio?",
        "wie spät ist es in berlin?",
    ] {
        assert!(
            try_stage0_reflexes(t0, "/tmp", q, true, false, None).is_none(),
            "unerwartet gekapert: {q}"
        );
    }

    let up = try_stage0_reflexes(
        t0,
        "/tmp",
        "wie lange läuft der rechner schon?",
        true,
        false,
        None,
    );
    assert_eq!(
        up.map(|r| r.stage_name),
        Some("Stufe 0: System-Uptime".to_string())
    );
    assert!(try_stage0_reflexes(
        t0,
        "/tmp",
        "wie lange läuft der timer noch?",
        true,
        false,
        None
    )
    .is_none());

    // Disk-Reflex darf keine Aufräum-/Erklärfragen verschlucken
    assert!(try_stage0_reflexes(
        t0,
        "/tmp",
        "lösche alte dateien, die festplatte ist voll",
        true,
        false,
        None
    )
    .is_none());
    assert!(try_stage0_reflexes(
        t0,
        "/tmp",
        "warum ist meine festplatte voll?",
        true,
        false,
        None
    )
    .is_none());
    assert!(try_stage0_reflexes(
        t0,
        "/tmp",
        "wie viel platz ist frei auf der festplatte",
        true,
        false,
        None
    )
    .is_some());
}

#[test]
fn stage0_blocks_mutating_time_date_monitor_window_mixup_and_dictation() {
    let t0 = Instant::now();
    // Uhrzeit-Reflex must NOT hijack mutating commands or calendar entries.
    for q in [
        "stelle die uhrzeit auf 8:30",
        "setze das datum auf 01.01.2027",
        "trag das datum in den kalender ein",
        "notiere: wie spät ist es?",
        "notiere: monitor aus dem schrank holen",
        "merke: helligkeit auf 10% stellen",
    ] {
        assert!(
            try_stage0_reflexes(t0, "/tmp", q, true, false, None).is_none(),
            "Stage 0 hijacked non-telemetry prompt: {q}"
        );
    }

    // Monitor-Specs reflex must NOT hijack open-windows queries mentioning a monitor.
    let res = try_stage0_reflexes(
        t0,
        "/tmp",
        "welche fenster sind auf monitor 2 offen",
        true,
        false,
        None,
    );
    if let Some(r) = res {
        assert_ne!(
            r.stage_name, "Stufe 0: Niri Display- & Monitor-Telemetrie",
            "open windows query hijacked by monitor specs reflex"
        );
    }
}
