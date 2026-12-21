//! Stage 0 deterministic reflexes extracted from `route.rs`.

use std::time::{Instant, SystemTime, UNIX_EPOCH};

use super::helpers::finalize_response;
use super::types::{HarnessRouteResponse, TransactionCardInfo};
use crate::harness::feedback_memory::FeedbackMemoryStore;
use crate::harness::layer3_perception::PerceptionEngine;
use crate::harness::layer4_intent::{contains_negation_polarity, looks_like_question};
use crate::harness::layer5_safety::ZeroCostUndoManager;
use crate::harness::layer6_talents::TalentRegistry;

fn explanation_cues() -> &'static Vec<String> {
    static CUES: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    CUES.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Cues {
            conceptual_explanation: Vec<String>,
        }
        serde_json::from_str::<Cues>(include_str!(
            "../../../../../../configs/balo/stage0-cues.json"
        ))
        .expect("stage0-cues.json ist ungültig")
        .conceptual_explanation
    })
}

pub(super) fn is_conceptual_explanation_question(q_lower: &str) -> bool {
    let trimmed = q_lower.trim();
    explanation_cues()
        .iter()
        .any(|p| trimmed.starts_with(p) || trimmed.contains(&format!(" {}", p)))
}

/// Lokale Uhrzeit/Datum ohne Prozess-Start (libc::localtime_r, threadsicher).
fn format_local_now() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let epoch = secs as libc::time_t;
    // SAFETY: `tm` ist ein gültiger, exklusiv eigener Zeiger; `localtime_r` ist threadsicher.
    let (tm, ok) = unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        let ok = libc::localtime_r(&epoch, &mut tm);
        (tm, ok)
    };
    if ok.is_null() {
        return format!("🕒 Aktuelle Unix-Zeit: {}.", secs);
    }
    const DAYS: [&str; 7] = [
        "Sonntag",
        "Montag",
        "Dienstag",
        "Mittwoch",
        "Donnerstag",
        "Freitag",
        "Samstag",
    ];
    const MONTHS: [&str; 12] = [
        "Januar",
        "Februar",
        "März",
        "April",
        "Mai",
        "Juni",
        "Juli",
        "August",
        "September",
        "Oktober",
        "November",
        "Dezember",
    ];
    let wd = DAYS
        .get(tm.tm_wday.rem_euclid(7) as usize)
        .copied()
        .unwrap_or("");
    let mon = MONTHS
        .get(tm.tm_mon.rem_euclid(12) as usize)
        .copied()
        .unwrap_or("");
    format!(
        "🕒 **{}**, {:02}. {} {} um {:02}:{:02} Uhr.",
        wd,
        tm.tm_mday,
        mon,
        tm.tm_year + 1900,
        tm.tm_hour,
        tm.tm_min
    )
}

/// System-Uptime aus /proc/uptime (0 ms, kein Prozess).
fn format_uptime() -> String {
    let raw = std::fs::read_to_string("/proc/uptime").unwrap_or_default();
    let secs = raw
        .split_whitespace()
        .next()
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(0.0) as u64;
    let d = secs / 86_400;
    let h = (secs % 86_400) / 3600;
    let m = (secs % 3600) / 60;
    if d > 0 {
        format!(
            "🖥️ Der Rechner läuft seit {} Tag(en), {} Stunde(n), {} Minute(n).",
            d, h, m
        )
    } else {
        format!(
            "🖥️ Der Rechner läuft seit {} Stunde(n), {} Minute(n).",
            h, m
        )
    }
}

/// Executes Stage 0 instant deterministic reflexes (< 0.2 ms) when applicable.
pub(super) fn try_stage0_reflexes(
    t0: Instant,
    home_dir: &str,
    q_lower: &str,
    show_telemetry: bool,
    has_undo: bool,
    focused_app_id: Option<&str>,
) -> Option<HarnessRouteResponse> {
    let app_id = || focused_app_id.map(str::to_string);

    // Erklär-Fragen nie kapern (Anti-Cheat: keine Wortliste als Ausnahme, sondern
    // die Fragehaltung selbst). Starke Zeit-/Datumssignale bleiben erlaubt.
    let explanation_cue = [
        "wie funktioniert",
        "warum",
        "wieso",
        "weshalb",
        "was bedeutet",
        "was heißt",
        "was ist",
        "was sind",
        "erkläre",
        "erklär mir",
        "explain",
        "how does",
        "how do",
        "why ",
    ]
    .iter()
    .any(|p| q_lower.contains(p));

    // Uhrzeit & Datum Reflex (0 ms, rein lokal, kein Prozess-Start)
    // Weltzeit ("wie spät ist es in tokio") gehört zur Zeitzonen-Stufe, nicht hierher.
    let foreign_time_zone = q_lower
        .split_once(" in ")
        .map(|(_, rest)| {
            let words: Vec<String> = rest
                .split_whitespace()
                .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()).to_string())
                .filter(|w| !w.is_empty())
                .collect();
            (1..=words.len().min(3)).rev().any(|n| {
                crate::harness::layer6_talents::unit_calc::resolve_iana_timezone(
                    &words[..n].join(" "),
                )
                .is_some()
            })
        })
        .unwrap_or(false);
    let is_time_date_query = !explanation_cue
        && !foreign_time_zone
        && !contains_negation_polarity(q_lower)
        && ![
            "zeitzone", "timezone", "tokio", "new york", "london", "zürich",
        ]
        .iter()
        .any(|k| q_lower.contains(k))
        && [
            "wie spät",
            "wieviel uhr",
            "wie viel uhr",
            "uhrzeit",
            "welche zeit ist",
            "datum",
            "welcher tag",
            "welches datum",
            "aktuelle zeit",
            "tag heute",
        ]
        .iter()
        .any(|k| q_lower.contains(k));

    if is_time_date_query {
        let msg = format_local_now();
        return Some(finalize_response(
            t0,
            0,
            "Stufe 0: Uhrzeit & Datum",
            show_telemetry,
            "agent_response",
            msg,
            Vec::new(),
            Vec::new(),
            None,
            None,
            has_undo,
            app_id(),
        ));
    }

    // System-Uptime Reflex (0 ms, liest /proc/uptime)
    let is_uptime_query = !explanation_cue
        && ![
            "timer",
            "countdown",
            "stoppuhr",
            "pomodoro",
            "video",
            "film",
            "musik",
            "song",
            "prozess",
            "download",
        ]
        .iter()
        .any(|k| q_lower.contains(k))
        && [
            "wie lange läuft",
            "seit wann läuft",
            "uptime",
            "laufzeit des rechners",
            "wie lange ist der rechner",
        ]
        .iter()
        .any(|k| q_lower.contains(k));

    if is_uptime_query {
        let msg = format_uptime();
        return Some(finalize_response(
            t0,
            0,
            "Stufe 0: System-Uptime",
            show_telemetry,
            "agent_response",
            msg,
            Vec::new(),
            Vec::new(),
            None,
            None,
            has_undo,
            app_id(),
        ));
    }

    // Monitor & Display Telemetry Reflex (Hz, Resolution, Multi-Display Setup)
    let is_monitor_hardware_query = {
        let has_display_kw = q_lower.contains("monitor")
            || q_lower.contains("bildschirm")
            || q_lower.contains("display")
            || q_lower.contains("screen");
        let has_spec_kw = q_lower.contains("herz")
            || q_lower.contains("hertz")
            || q_lower.contains("hz")
            || q_lower.contains("bildwiederhol")
            || q_lower.contains("auflösung")
            || q_lower.contains("resolution")
            || q_lower.contains("fps")
            || q_lower.contains("angeschlossen")
            || q_lower.contains("setup")
            || q_lower.contains("specs")
            || q_lower.contains("wieviel")
            || q_lower.contains("wie viel")
            || q_lower.contains("wie viele")
            || q_lower.contains("welche");
        let is_brightness_or_theme = q_lower.contains("hell")
            || q_lower.contains("dunkel")
            || q_lower.contains("dimm")
            || q_lower.contains("wärmer")
            || q_lower.contains("kälter")
            || q_lower.contains("nachtlicht")
            || q_lower.contains("blaulicht")
            || q_lower.contains("farb")
            || q_lower.contains("theme")
            || q_lower.contains("hintergrund")
            || q_lower.contains("wallpaper");
        has_display_kw
            && (has_spec_kw || q_lower == "monitore" || q_lower == "bildschirme")
            && !is_brightness_or_theme
    };

    if is_monitor_hardware_query {
        let msg = PerceptionEngine::format_monitor_specs_report();
        return Some(finalize_response(
            t0,
            0,
            "Stufe 0: Niri Display- & Monitor-Telemetrie",
            show_telemetry,
            "agent_response",
            msg,
            Vec::new(),
            Vec::new(),
            None,
            None,
            has_undo,
            app_id(),
        ));
    }

    // Monitor Brightness Status Reflex (< 2 ms, Read-Only via balonix_brightness.json)
    let is_brightness_status_query = {
        let has_brightness_kw = q_lower.contains("helligkeit") || q_lower.contains("brightness");
        let has_digits = q_lower.chars().any(|c| c.is_ascii_digit());
        let has_mutating_cue = [
            "setz", "stell", "mach", "änder", "erhöh", "senk", "dimm", "heller", "dunkler", "auf ",
        ]
        .iter()
        .any(|k| q_lower.contains(k));
        let is_status_query = q_lower.ends_with('?')
            || looks_like_question(q_lower)
            || q_lower.contains("status")
            || q_lower.contains("aktuell")
            || q_lower.trim() == "helligkeit";
        has_brightness_kw
            && !has_digits
            && !has_mutating_cue
            && is_status_query
            && !contains_negation_polarity(q_lower)
    };

    if is_brightness_status_query {
        let msg = PerceptionEngine::format_monitor_brightness_report();
        return Some(finalize_response(
            t0,
            0,
            "Stufe 0: Monitor-Helligkeits-Telemetrie",
            show_telemetry,
            "agent_response",
            msg,
            Vec::new(),
            Vec::new(),
            None,
            None,
            has_undo,
            app_id(),
        ));
    }

    // System Hardware Temperature Reflex (< 2 ms, Read-Only via Linux hwmon/thermal sysfs)
    let is_temperature_query = {
        let has_temp_kw = q_lower.contains("temperatur")
            || q_lower.contains("temps")
            || q_lower.contains("wie heiß")
            || q_lower.contains("wie warm");
        let excluded = [
            "farbtemperatur",
            "nachtlicht",
            "kelvin",
            "wetter",
            "draußen",
            "außen",
            "stell",
            "setz",
            "mach",
            "wärmer",
            "kälter",
        ]
        .iter()
        .any(|k| q_lower.contains(k));
        has_temp_kw && !excluded && !contains_negation_polarity(q_lower)
    };

    if is_temperature_query {
        let msg = PerceptionEngine::format_temperature_sensors_report();
        return Some(finalize_response(
            t0,
            0,
            "Stufe 0: Hardware- & Sensor-Temperaturen",
            show_telemetry,
            "agent_response",
            msg,
            Vec::new(),
            Vec::new(),
            None,
            None,
            has_undo,
            app_id(),
        ));
    }

    // GPU & VRAM Telemetry Reflex (< 2 ms, Read-Only)
    let is_gpu_vram_query = {
        let has_gpu_kw = q_lower.contains("vram")
            || q_lower.contains("grafikkarte")
            || q_lower.contains("gpu auslastung")
            || q_lower.contains("gpu-auslastung")
            || q_lower.contains("gpu status")
            || q_lower.contains("welche gpu")
            || q_lower.trim() == "gpu"
            || q_lower.trim() == "gpu?";
        let has_temp_or_mut = [
            "temperatur",
            "temp",
            "wie heiß",
            "wie warm",
            "install",
            "kill",
            "beende",
            "öffne",
            "start",
            "schließ",
        ]
        .iter()
        .any(|k| q_lower.contains(k));
        has_gpu_kw
            && !has_temp_or_mut
            && !is_conceptual_explanation_question(q_lower)
            && !contains_negation_polarity(q_lower)
    };

    if is_gpu_vram_query {
        let msg = super::dispatch::format_hardware_telemetry_report(home_dir, "gpu");
        return Some(finalize_response(
            t0,
            0,
            "Stufe 0: GPU- & VRAM-Telemetrie",
            show_telemetry,
            "agent_response",
            msg,
            Vec::new(),
            Vec::new(),
            None,
            None,
            has_undo,
            app_id(),
        ));
    }

    // RAM & CPU Telemetry Reflex (< 5 ms, Read-Only)
    let is_ram_cpu_query = {
        let has_ram_word = q_lower
            .split(|c: char| !c.is_alphanumeric())
            .any(|w| w == "ram" || w == "cpu");
        let has_ram_kw = has_ram_word
            || q_lower.contains("arbeitsspeicher")
            || q_lower.contains("memory")
            || q_lower.contains("cpu auslastung")
            || q_lower.contains("cpu-auslastung")
            || q_lower.contains("prozessorauslastung")
            || q_lower.contains("top prozesse");
        let is_read_query = [
            "status",
            "aktuell",
            "auslastung",
            "verbrauch",
            "usage",
            "used",
            "free",
            "belegt",
            "voll",
            "frei",
            "wieviel",
            "wie viel",
            "wie viele",
            "how much",
            "top prozesse",
            "zeig",
            "zeige",
            "show",
        ]
        .iter()
        .any(|k| q_lower.contains(k))
            || matches!(
                q_lower.trim().trim_end_matches('?').trim(),
                "ram" | "cpu" | "arbeitsspeicher" | "memory"
            );
        let excluded = [
            "temperatur",
            "temp",
            "wie heiß",
            "wie warm",
            "vram",
            "install",
            "kill",
            "beende",
            "öffne",
            "start",
            "schließ",
        ]
        .iter()
        .any(|k| q_lower.contains(k));
        has_ram_kw
            && is_read_query
            && !excluded
            && !is_conceptual_explanation_question(q_lower)
            && !contains_negation_polarity(q_lower)
    };

    if is_ram_cpu_query {
        let msg = super::dispatch::format_hardware_telemetry_report(home_dir, "ram");
        return Some(finalize_response(
            t0,
            0,
            "Stufe 0: RAM- & CPU-Telemetrie",
            show_telemetry,
            "agent_response",
            msg,
            Vec::new(),
            Vec::new(),
            None,
            None,
            has_undo,
            app_id(),
        ));
    }

    // Now Playing MPRIS Status Reflex (Read-Only)
    let is_now_playing_query = !contains_negation_polarity(q_lower)
        && [
            "was läuft gerade",
            "welcher song läuft",
            "welches lied läuft",
            "welche musik läuft",
            "aktueller titel",
            "aktueller song",
            "now playing",
        ]
        .iter()
        .any(|k| q_lower.contains(k));

    if is_now_playing_query {
        if let Some(spec) =
            crate::harness::layer6_talents::vector_os::find_spec("media.now_playing")
        {
            if let Ok(msg) =
                crate::harness::layer6_talents::vector_os::execute_vector_os_action(spec, None)
            {
                return Some(finalize_response(
                    t0,
                    0,
                    "Stufe 0: Medien-Status (Now Playing)",
                    show_telemetry,
                    "agent_response",
                    msg,
                    Vec::new(),
                    Vec::new(),
                    None,
                    None,
                    has_undo,
                    app_id(),
                ));
            }
        }
    }

    // Open Wayland Windows List Reflex (Read-Only)
    let is_open_windows_query = !contains_negation_polarity(q_lower)
        && [
            "welche fenster sind offen",
            "offene fenster",
            "alle offenen fenster",
            "open windows",
            "list windows",
        ]
        .iter()
        .any(|k| q_lower.contains(k));

    if is_open_windows_query {
        if let Some(spec) =
            crate::harness::layer6_talents::vector_os::find_spec("wayland.list_windows")
        {
            if let Ok(msg) =
                crate::harness::layer6_talents::vector_os::execute_vector_os_action(spec, None)
            {
                return Some(finalize_response(
                    t0,
                    0,
                    "Stufe 0: Offene Niri-Fenster",
                    show_telemetry,
                    "agent_response",
                    msg,
                    Vec::new(),
                    Vec::new(),
                    None,
                    None,
                    has_undo,
                    app_id(),
                ));
            }
        }
    }

    // Disk Space Reflex (nur reine Lesefragen: keine Lösch-/Aufräumaufträge,
    // keine Erklärfragen wie "warum ist meine festplatte voll?")
    let is_disk_space_query = (q_lower.contains("speicher")
        || q_lower.contains("festplatte")
        || q_lower.contains("disk")
        || q_lower.contains("ssd"))
        && (q_lower.contains("frei")
            || q_lower.contains("belegt")
            || q_lower.contains("platz")
            || q_lower.contains("voll")
            || q_lower.contains("kapazität")
            || q_lower.contains("space"))
        && !contains_negation_polarity(q_lower)
        && !is_conceptual_explanation_question(q_lower)
        && ![
            "lösch",
            "loesch",
            "räum",
            "raeum",
            "entfern",
            "komprimier",
            "bereinig",
            "clean",
            "delete",
        ]
        .iter()
        .any(|k| q_lower.contains(k));

    if is_disk_space_query {
        let msg = PerceptionEngine::format_disk_space_report();
        return Some(finalize_response(
            t0,
            0,
            "Stufe 0: Festplatten- & Speicher-Telemetrie",
            show_telemetry,
            "agent_response",
            msg,
            Vec::new(),
            Vec::new(),
            None,
            None,
            has_undo,
            app_id(),
        ));
    }

    // Flow-Protection Reflex (M3.3)
    if q_lower == "flow status"
        || q_lower == "flow-protection status"
        || q_lower == "render status"
        || q_lower == "flow protection"
        || q_lower.starts_with("flow enable")
        || q_lower.starts_with("flow-protection enable")
        || q_lower.starts_with("flow disable")
        || q_lower.starts_with("flow-protection disable")
        || q_lower == "flow auto"
    {
        if let Ok(msg) = TalentRegistry::execute_flow_protection(home_dir, q_lower) {
            return Some(finalize_response(
                t0,
                0,
                "Stufe 0: Stylus- & Render-Flow-Protection (M3.3)",
                show_telemetry,
                "agent_response",
                msg,
                Vec::new(),
                Vec::new(),
                None,
                None,
                has_undo,
                app_id(),
            ));
        }
    }

    // Project-Graph Reflex (M3.1)
    if q_lower == "project_graph status"
        || q_lower == "projekt graph status"
        || q_lower == "project graph status"
        || q_lower.starts_with("project_graph related ")
        || q_lower.starts_with("project_graph workspace ")
    {
        if let Ok(msg) = TalentRegistry::execute_project_graph(home_dir, q_lower) {
            return Some(finalize_response(
                t0,
                0,
                "Stufe 0: Co-Occurrence Projekt-Graph (M3.1)",
                show_telemetry,
                "agent_response",
                msg,
                Vec::new(),
                Vec::new(),
                None,
                None,
                has_undo,
                app_id(),
            ));
        }
    }

    // Natürliche Undo-Prompts: "mach das rückgängig", "undo bitte", "strg+z" ...
    // Keine Fragen ("wie funktioniert undo?") und keine Verneinungen
    // ("nicht rückgängig machen") kapern.
    let undo_intent = {
        let trimmed = q_lower.trim().trim_end_matches(['!', '.', '?', ' ']);
        let has_undo_cue = trimmed == "undo"
            || trimmed == "rückgängig"
            || trimmed == "strg+z"
            || trimmed == "strg z"
            || trimmed == "ctrl+z"
            || [
                "rückgängig",
                "rueckgaengig",
                "undo",
                "strg+z",
                "strg z",
                "ctrl+z",
                "letzte aktion zurück",
                "letzte aktion zurueck",
                "letzten schritt zurück",
            ]
            .iter()
            .any(|k| trimmed.contains(k));
        has_undo_cue
            && !looks_like_question(q_lower)
            && !explanation_cue
            && !contains_negation_polarity(q_lower)
    };

    if undo_intent {
        let undo_mgr = ZeroCostUndoManager::new(home_dir);
        let desktop = crate::harness::layer5_safety::desktop_undo::DesktopUndoStack::new(home_dir);
        let file_epoch = undo_mgr
            .load_history()
            .last()
            .map(|t| t.timestamp_epoch)
            .unwrap_or(0);
        let desktop_epoch = desktop.peek().map(|e| e.epoch).unwrap_or(0);

        // Zeitlich geordnet: das jeweils neuere Undo gewinnt.
        if desktop_epoch > file_epoch {
            return Some(
                match crate::harness::layer5_safety::desktop_undo::undo_last(home_dir) {
                    Ok(msg) => finalize_response(
                        t0,
                        0,
                        "Stufe 0: Desktop-Zustand rückgängig",
                        show_telemetry,
                        "agent_response",
                        msg,
                        Vec::new(),
                        Vec::new(),
                        None,
                        None,
                        !desktop.is_empty(),
                        app_id(),
                    ),
                    Err(e) => finalize_response(
                        t0,
                        0,
                        "Stufe 0: Desktop-Zustand rückgängig",
                        show_telemetry,
                        "agent_response",
                        e,
                        Vec::new(),
                        Vec::new(),
                        None,
                        None,
                        !desktop.is_empty(),
                        app_id(),
                    ),
                },
            );
        }

        return Some(match undo_mgr.undo_last() {
            Ok(tx) => {
                FeedbackMemoryStore::new(home_dir).record_undo_from_transaction(&tx);
                if tx.files.iter().any(|f| f.original_path.ends_with(".kdl")) {
                    let _ = std::process::Command::new("niri")
                        .args(["msg", "action", "load-config-file"])
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .status();
                }
                let undone_epoch = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(tx.timestamp_epoch);
                let msg = format!(
                    "↺ Rückgängig gemacht: »{}« ({} Datei(en) per Btrfs-Snapshot wiederhergestellt).",
                    tx.summary,
                    tx.files.len()
                );
                let mut resp = finalize_response(
                    t0,
                    0,
                    "Stufe 0: Rust Undo-Reflex",
                    show_telemetry,
                    "agent_response",
                    msg,
                    Vec::new(),
                    Vec::new(),
                    None,
                    None,
                    !undo_mgr.load_history().is_empty(),
                    app_id(),
                );
                resp.transaction = Some(TransactionCardInfo::from_undone(&tx, undone_epoch));
                resp
            }
            Err(e) => finalize_response(
                t0,
                0,
                "Stufe 0: Rust Undo-Reflex",
                show_telemetry,
                "agent_response",
                e,
                Vec::new(),
                Vec::new(),
                None,
                None,
                false,
                app_id(),
            ),
        });
    }

    None
}

#[cfg(test)]
mod stage0_tests;
