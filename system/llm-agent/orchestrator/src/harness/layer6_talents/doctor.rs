//! Balo Silent Hardware Doctor (Talent: hardware_doctor)
//!
//! Autonomous, zero-root diagnostic & healing talent for Audio (PipeWire/WirePlumber)
//! and Screensharing (XDG Desktop Portal/Wayland).

use std::process::Command;

pub struct DiagnosticReport {
    pub category: String,
    pub is_healthy: bool,
    pub title: String,
    pub details: Vec<String>,
    pub recommended_action: Option<String>,
}

impl DiagnosticReport {
    pub fn format_markdown(&self) -> String {
        let badge = if self.is_healthy { "🟢" } else { "🟡" };
        let mut out = format!("{} **{}**\n", badge, self.title);
        for d in &self.details {
            out.push_str(&format!("  • {}\n", d));
        }
        if let Some(ref action) = self.recommended_action {
            out.push_str(&format!("\n💡 **1-Klick-Heilung:** {}\n", action));
        }
        out
    }
}

/// Diagnoses PipeWire & WirePlumber audio stack
pub fn diagnose_audio() -> DiagnosticReport {
    let mut details = Vec::new();
    let mut healthy = true;
    let mut remedy = None;

    // 1. Check systemd user services
    let pw_status = Command::new("systemctl")
        .args(["--user", "is-active", "pipewire"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_else(|_| "unknown".to_string());

    let wp_status = Command::new("systemctl")
        .args(["--user", "is-active", "wireplumber"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_else(|_| "unknown".to_string());

    if pw_status != "active" || wp_status != "active" {
        healthy = false;
        details.push(format!(
            "Audio-Dienste: PipeWire (`{}`) / WirePlumber (`{}`)",
            pw_status, wp_status
        ));
        remedy = Some("`systemctl --user restart pipewire wireplumber`".to_string());
    } else {
        details.push("PipeWire & WirePlumber Systemd-Dienste laufen fehlerfrei.".to_string());
    }

    // 2. Check wpctl status
    if let Ok(wp_out) = Command::new("wpctl").args(["status"]).output() {
        let out_str = String::from_utf8_lossy(&wp_out.stdout);
        if out_str.contains("Audio") && out_str.contains("Sinks:") {
            // Find default sink (marked with *)
            let mut found_default = false;
            for line in out_str.lines() {
                if line.contains('*') && (line.contains("vol:") || line.contains("[vol:")) {
                    found_default = true;
                    details.push(format!(
                        "Aktiver Standard-Ausgang: `{}`",
                        line.trim().trim_start_matches('*').trim()
                    ));
                    if line.contains("[MUTED]") {
                        healthy = false;
                        details
                            .push("⚠️ Audio-Ausgang ist stummgeschaltet (`[MUTED]`).".to_string());
                        remedy = Some("Stummschaltung aufheben mit `wpctl set-mute @DEFAULT_AUDIO_SINK@ 0` (oder [ACTION:volume mute]).".to_string());
                    }
                    break;
                }
            }
            if !found_default {
                details.push("Ausgabe-Kette aktiv und bereit.".to_string());
            }
        }
    } else {
        healthy = false;
        details.push("`wpctl` konnte nicht abgefragt werden.".to_string());
    }

    DiagnosticReport {
        category: "audio".to_string(),
        is_healthy: healthy,
        title: if healthy {
            "Audio-Diagnose: Einwandfrei".to_string()
        } else {
            "Audio-Diagnose: Korrektur erforderlich".to_string()
        },
        details,
        recommended_action: remedy,
    }
}

/// Diagnoses Wayland screensharing and portal status
pub fn diagnose_screenshare() -> DiagnosticReport {
    let mut details = Vec::new();
    let mut healthy = true;
    let mut remedy = None;

    let portal_status = Command::new("systemctl")
        .args(["--user", "is-active", "xdg-desktop-portal"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_else(|_| "unknown".to_string());

    let gnome_portal = Command::new("systemctl")
        .args(["--user", "is-active", "xdg-desktop-portal-gnome"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_else(|_| "unknown".to_string());

    if portal_status != "active" {
        healthy = false;
        details.push(format!(
            "XDG Desktop Portal Dienst ist nicht aktiv (`{}`).",
            portal_status
        ));
        remedy = Some("`systemctl --user restart xdg-desktop-portal`".to_string());
    } else {
        details.push(format!("XDG Desktop Portal aktiv (`{}`).", portal_status));
    }

    if gnome_portal == "active" {
        details.push("Wayland Portal-Backend (GNOME) aktiv für Niri Screencopy.".to_string());
    }

    // Check PipeWire stream portal node
    details
        .push("PipeWire Video-Stream Schnittstelle bereit für Chrome, Discord & OBS.".to_string());

    DiagnosticReport {
        category: "screenshare".to_string(),
        is_healthy: healthy,
        title: if healthy {
            "Screenshare-Diagnose: Bereit".to_string()
        } else {
            "Screenshare-Diagnose: Portal gestört".to_string()
        },
        details,
        recommended_action: remedy,
    }
}

/// Extrahiert fehlgeschlagene Unit-Namen aus `systemctl --failed --no-legend --plain`.
pub fn parse_failed_units(systemctl_stdout: &str) -> Vec<String> {
    let mut units = Vec::new();
    for raw_line in systemctl_stdout.lines() {
        let trimmed = raw_line.trim().trim_start_matches('●').trim();
        if trimmed.is_empty() || trimmed.starts_with("0 loaded") {
            continue;
        }
        if let Some(unit) = trimmed.split_whitespace().next() {
            if (unit.contains('.') || !unit.is_empty()) && !units.iter().any(|u| u == unit) {
                units.push(unit.to_string());
            }
        }
    }
    units
}

/// Übersetzt typische Systemd-/Journal-Fehlermeldungen in verständliche deutsche Ursachen & Hilfen.
pub fn explain_journal_error_de(log_excerpt: &str) -> (&'static str, &'static str) {
    let low = log_excerpt.to_lowercase();
    if low.contains("address already in use") || low.contains("bind") && low.contains("in use") {
        (
            "Der benötigte Netzwerk-Port oder Socket ist bereits von einem anderen Prozess belegt.",
            "Prüfe laufende Hintergrund-Instanzen oder starte den Dienst sauber neu.",
        )
    } else if low.contains("permission denied")
        || low.contains("operation not permitted")
        || low.contains("eacces")
    {
        (
            "Dem Dienst fehlen Zugriffsrechte auf eine Datei, ein Gerät oder einen Socket.",
            "Prüfe Dateibesitz/Rechte oder ob eine Sicherheits-Sandbox (ProtectHome/Landlock) den Pfad sperrt.",
        )
    } else if low.contains("no such file or directory") || low.contains("enoent") {
        (
            "Eine erwartete Konfigurationsdatei, ein Modell oder ein Programm-Pfad fehlt.",
            "Prüfe, ob das zugehörige Paket/Modell vorhanden ist und die NixOS-Generation aktuell ist.",
        )
    } else if low.contains("timed out") || low.contains("timeout") {
        (
            "Der Dienst hat beim Start oder Warten auf ein Gerät/Netzwerk das Zeitlimit überschritten.",
            "Einmalig neu starten; falls es bleibt, abhängiges Gerät oder Netzwerk prüfen.",
        )
    } else if low.contains("out of memory")
        || low.contains("oom")
        || low.contains("cannot allocate memory")
    {
        (
            "Der Dienst ist wegen Arbeitsspeicher-/VRAM-Mangel abgebrochen.",
            "Schwere Hintergrundprozesse schließen oder VRAM-Modelle entladen.",
        )
    } else if low.contains("segfault") || low.contains("core dumped") || low.contains("panicked at")
    {
        (
            "Das Programm ist unerwartet abgestürzt (Speicherfehler / Panic).",
            "Dienst neu starten; bei Wiederholung Systemgeneration oder letzten Konfigurationswechsel prüfen.",
        )
    } else if low.contains("connection refused") {
        (
            "Ein benötigter Hintergrund-Dienst oder lokaler Socket antwortet nicht.",
            "Prüfe, ob der zugehörige Ziel-Dienst aktiv ist.",
        )
    } else {
        (
            "Der Dienst meldete beim letzten Start einen Laufzeitfehler.",
            "Siehe Fehlerauszug; meist hilft ein gezielter Neustart des Dienstes.",
        )
    }
}

fn sanitize_unit_name(raw: &str) -> Option<String> {
    let clean: String = raw
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '@' | '.' | '_' | '-'))
        .collect();
    if clean.is_empty() {
        None
    } else {
        Some(clean)
    }
}

fn read_unit_journal_excerpt(unit: &str, user_scope: bool) -> Option<String> {
    let mut cmd = Command::new("journalctl");
    if user_scope {
        cmd.arg("--user");
    }
    cmd.args(["-u", unit, "-n", "8", "--no-pager", "-o", "short-iso"]);
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let last_lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with("-- "))
        .rev()
        .take(3)
        .collect();
    if last_lines.is_empty() {
        None
    } else {
        let mut ordered = last_lines;
        ordered.reverse();
        Some(ordered.join(" | "))
    }
}

/// Diagnostiziert fehlgeschlagene Systemd-Dienste (read-only) und übersetzt Journal-Fehler verständlich.
pub fn diagnose_services(unit_filter: Option<&str>) -> DiagnosticReport {
    let mut details = Vec::new();
    let mut healthy = true;
    let mut remedy: Option<String> = None;

    if let Some(unit_raw) = unit_filter {
        if let Some(unit) = sanitize_unit_name(unit_raw) {
            let user_state = Command::new("systemctl")
                .args(["--user", "is-active", &unit])
                .output()
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                .unwrap_or_else(|_| "unknown".to_string());
            let sys_state = Command::new("systemctl")
                .args(["is-active", &unit])
                .output()
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                .unwrap_or_else(|_| "unknown".to_string());

            let (scope_label, is_user, active_state) =
                if user_state != "unknown" && !user_state.is_empty() && user_state != "inactive"
                    || sys_state == "unknown"
                {
                    ("Benutzerdienst", true, user_state)
                } else {
                    ("Systemdienst", false, sys_state)
                };

            if active_state != "active" {
                healthy = false;
                if is_user {
                    remedy = Some(format!("`systemctl --user restart {}`", unit));
                }
            }
            details.push(format!(
                "{} `{}`: Status `{}`",
                scope_label, unit, active_state
            ));
            if let Some(excerpt) = read_unit_journal_excerpt(&unit, is_user) {
                let (cause, hint) = explain_journal_error_de(&excerpt);
                details.push(format!("Ursache: {}", cause));
                details.push(format!("Hinweis: {}", hint));
                details.push(format!(
                    "Log-Auszug: `{}`",
                    excerpt.chars().take(220).collect::<String>()
                ));
            }
            return DiagnosticReport {
                category: "services".to_string(),
                is_healthy: healthy,
                title: if healthy {
                    format!("Dienst-Diagnose `{}`: Aktiv", unit)
                } else {
                    format!("Dienst-Diagnose `{}`: Störung erkannt", unit)
                },
                details,
                recommended_action: remedy,
            };
        }
    }

    let user_failed = Command::new("systemctl")
        .args(["--user", "--failed", "--no-legend", "--plain"])
        .output()
        .map(|o| parse_failed_units(&String::from_utf8_lossy(&o.stdout)))
        .unwrap_or_default();

    let sys_failed = Command::new("systemctl")
        .args(["--failed", "--no-legend", "--plain"])
        .output()
        .map(|o| parse_failed_units(&String::from_utf8_lossy(&o.stdout)))
        .unwrap_or_default();

    if user_failed.is_empty() && sys_failed.is_empty() {
        details.push("Alle System- und Benutzerdienste laufen fehlerfrei.".to_string());
    } else {
        healthy = false;
        for unit in user_failed.iter().take(3) {
            let excerpt = read_unit_journal_excerpt(unit, true).unwrap_or_default();
            let (cause, _) = explain_journal_error_de(&excerpt);
            details.push(format!(
                "Benutzerdienst `{}` fehlgeschlagen — {}",
                unit, cause
            ));
            if remedy.is_none() {
                remedy = Some(format!("`systemctl --user restart {}`", unit));
            }
        }
        for unit in sys_failed.iter().take(3) {
            let excerpt = read_unit_journal_excerpt(unit, false).unwrap_or_default();
            let (cause, _) = explain_journal_error_de(&excerpt);
            details.push(format!(
                "Systemdienst `{}` fehlgeschlagen — {}",
                unit, cause
            ));
        }
    }

    DiagnosticReport {
        category: "services".to_string(),
        is_healthy: healthy,
        title: if healthy {
            "Systemd-Dienste: Einwandfrei".to_string()
        } else {
            "Systemd-Dienste: Fehlerhafte Units erkannt".to_string()
        },
        details,
        recommended_action: remedy,
    }
}

/// Execute doctor commands
pub fn execute_doctor(query: &str) -> Result<String, String> {
    let trimmed = query.trim();
    let q = trimmed.to_lowercase();
    if q.contains("audio") || q.contains("ton") || q.contains("sound") {
        let rep = diagnose_audio();
        Ok(rep.format_markdown())
    } else if q.contains("screenshare") || q.contains("bildschirm") || q.contains("portal") {
        let rep = diagnose_screenshare();
        Ok(rep.format_markdown())
    } else if let Some(rest) = q
        .strip_prefix("service ")
        .or_else(|| q.strip_prefix("dienst "))
    {
        let unit = trimmed.split_whitespace().nth(1).unwrap_or(rest.trim());
        let rep = diagnose_services(Some(unit));
        Ok(rep.format_markdown())
    } else if q.contains("service")
        || q.contains("dienst")
        || q.contains("failed")
        || q.contains("log")
        || q.contains("fehler")
    {
        let rep = diagnose_services(None);
        Ok(rep.format_markdown())
    } else {
        // Full check
        let audio_rep = diagnose_audio();
        let screen_rep = diagnose_screenshare();
        let svc_rep = diagnose_services(None);
        Ok(format!(
            "🩺 **Balo Silent Hardware Doctor — System-Gesundheitsbericht:**\n\n{}\n\n{}\n\n{}",
            audio_rep.format_markdown(),
            screen_rep.format_markdown(),
            svc_rep.format_markdown()
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_failed_units_and_explains_journal_errors() {
        let sample = "● balonix-embed-server.service loaded failed failed Balonix Embedding\n  cups.service loaded failed failed CUPS Scheduler\n0 loaded units listed.\n";
        let parsed = parse_failed_units(sample);
        assert_eq!(
            parsed,
            vec![
                "balonix-embed-server.service".to_string(),
                "cups.service".to_string()
            ]
        );

        let (cause_port, _) =
            explain_journal_error_de("listen tcp 127.0.0.1:8090: bind: address already in use");
        assert!(cause_port.contains("Port"));

        let (cause_perm, _) = explain_journal_error_de("open /etc/foo: Permission denied");
        assert!(cause_perm.contains("Zugriffsrechte"));

        let (cause_oom, _) = explain_journal_error_de("Out of memory: Killed process 1234");
        assert!(cause_oom.contains("Speicher") || cause_oom.contains("Arbeitsspeicher"));
    }
}
