//! Lokale Zeit-, Uptime- und Erklär-Cue-Helfer (aus `route_stage0.rs` extrahiert, R-01).

pub(super) fn explanation_cues() -> &'static Vec<String> {
    static CUES: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    CUES.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Cues {
            conceptual_explanation: Vec<String>,
        }
        serde_json::from_str::<Cues>(include_str!(
            "../../../../../../../configs/balo/stage0-cues.json"
        ))
        .expect("stage0-cues.json ist ungültig")
        .conceptual_explanation
    })
}

pub(in crate::harness::layer4_scheduler) fn is_conceptual_explanation_question(
    q_lower: &str,
) -> bool {
    let trimmed = q_lower.trim();
    explanation_cues()
        .iter()
        .any(|p| trimmed.starts_with(p) || trimmed.contains(&format!(" {}", p)))
}

/// Lokale Uhrzeit/Datum ohne Prozess-Start (libc::localtime_r, threadsicher).
pub(super) fn format_local_now() -> String {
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
pub(super) fn format_uptime() -> String {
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
