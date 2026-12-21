//! Projekt-Zeiterfassung & Fokus-Pomodoro (`time_tracker`)
//!
//! Protokolliert Projektzeiten rein lokal (`$XDG_DATA_HOME/balonix/state/time_tracker.json`,
//! `0o600`), koppelt optional mit der Szene `focus` und exportiert saubere CSVs
//! (non-clobbering, ohne Cloud-Dienst).

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use super::media_tools::non_clobbering_output_path;
use super::scenes::{execute_scene_intent, SceneIntent};
use super::schedule::now_epoch_secs;
use crate::harness::layer5_safety::SafetyCage;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TimeTrackerIntent {
    Start {
        project: String,
        target_minutes: Option<u32>,
        enable_focus: bool,
    },
    Stop,
    Status,
    Report {
        project_filter: Option<String>,
    },
    ExportCsv {
        target_path: Option<String>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ActiveTimer {
    project: String,
    started_epoch: u64,
    target_minutes: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CompletedSession {
    project: String,
    started_epoch: u64,
    ended_epoch: u64,
    duration_secs: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct TimeTrackerStore {
    #[serde(default)]
    active: Option<ActiveTimer>,
    #[serde(default)]
    sessions: Vec<CompletedSession>,
}

fn default_store_path(home_dir: &str) -> PathBuf {
    let base = std::env::var("XDG_DATA_HOME")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .filter(|s| {
            let env_home = std::env::var("HOME").unwrap_or_default();
            home_dir.is_empty() || home_dir == env_home || Path::new(s).starts_with(home_dir)
        })
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(home_dir).join(".local/share"));
    base.join("balonix/state/time_tracker.json")
}

fn load_store(path: &Path) -> TimeTrackerStore {
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<TimeTrackerStore>(&s).ok())
        .unwrap_or_default()
}

fn save_store(path: &Path, store: &TimeTrackerStore) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        let _ = fs::set_permissions(parent, fs::Permissions::from_mode(0o700));
    }
    let json = serde_json::to_string_pretty(store).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, format!("{}\n", json)).map_err(|e| e.to_string())?;
    let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600));
    fs::rename(&tmp, path).map_err(|e| e.to_string())?;
    Ok(())
}

fn csv_escape(field: &str) -> String {
    let needs_quotes =
        field.contains(',') || field.contains('"') || field.contains('\n') || field.contains('\r');
    if !needs_quotes {
        field.to_string()
    } else {
        format!("\"{}\"", field.replace('"', "\"\""))
    }
}

fn format_duration_hm(secs: u64) -> String {
    let mins = secs / 60;
    let h = mins / 60;
    let m = mins % 60;
    if h > 0 {
        format!("{} Std {} Min", h, m)
    } else {
        format!("{} Min", mins.max(1))
    }
}

impl TimeTrackerIntent {
    /// Parst `[ACTION:timer <start|stop|status|report|export> ...]`.
    pub fn parse_tool(cmd: &str) -> Option<Result<Self, String>> {
        let trimmed = cmd.trim();
        let lower = trimmed.to_lowercase();
        let rest = if lower == "timer" {
            return Some(Ok(Self::Status));
        } else if lower.starts_with("timer ") {
            trimmed.get(6..)?.trim()
        } else {
            return None;
        };

        let mut parts = rest.splitn(2, char::is_whitespace);
        let sub = parts.next()?.trim().to_lowercase();
        let tail = parts.next().unwrap_or("").trim();

        match sub.as_str() {
            "start" | "begin" | "pomodoro" => {
                if tail.is_empty() {
                    return Some(Err(
                        "Format: `timer start <projektname> [minuten=25] [focus=on|off]`"
                            .to_string(),
                    ));
                }
                let mut target_minutes: Option<u32> = None;
                let mut enable_focus = true;
                let mut proj_toks = Vec::new();
                for tok in tail.split_whitespace() {
                    let low = tok.to_lowercase();
                    if let Some(m) = low
                        .strip_prefix("minuten=")
                        .or_else(|| low.strip_prefix("minutes="))
                        .or_else(|| low.strip_prefix("min="))
                    {
                        if let Ok(val) = m.parse::<u32>() {
                            target_minutes = Some(val.clamp(1, 480));
                        }
                    } else if let Some(f) = low.strip_prefix("focus=") {
                        enable_focus = matches!(f, "on" | "true" | "1" | "ein" | "ja");
                    } else {
                        proj_toks.push(tok);
                    }
                }
                let project = proj_toks.join(" ").trim().to_string();
                if project.is_empty() {
                    return Some(Err("Projektname darf nicht leer sein.".to_string()));
                }
                Some(Ok(Self::Start {
                    project,
                    target_minutes,
                    enable_focus,
                }))
            }
            "stop" | "beenden" | "fertig" => Some(Ok(Self::Stop)),
            "status" | "state" => Some(Ok(Self::Status)),
            "report" | "bericht" | "summary" | "liste" => Some(Ok(Self::Report {
                project_filter: (!tail.is_empty()).then(|| tail.to_string()),
            })),
            "export" | "csv" => Some(Ok(Self::ExportCsv {
                target_path: (!tail.is_empty()).then(|| tail.to_string()),
            })),
            _ => Some(Ok(Self::Start {
                project: rest.to_string(),
                target_minutes: Some(25),
                enable_focus: true,
            })),
        }
    }
}

/// Testbare Ausführungsfunktion mit injiziertem Store-Pfad, Zeitstempel und Focus-Hook.
pub fn execute_time_tracker_with<F>(
    home_dir: &str,
    store_path: &Path,
    intent: &TimeTrackerIntent,
    now_epoch: u64,
    mut on_focus: F,
) -> Result<String, String>
where
    F: FnMut(),
{
    let mut store = load_store(store_path);
    match intent {
        TimeTrackerIntent::Start {
            project,
            target_minutes,
            enable_focus,
        } => {
            let mut prev_note = String::new();
            if let Some(prev) = store.active.take() {
                let dur = now_epoch.saturating_sub(prev.started_epoch);
                store.sessions.push(CompletedSession {
                    project: prev.project.clone(),
                    started_epoch: prev.started_epoch,
                    ended_epoch: now_epoch,
                    duration_secs: dur,
                });
                prev_note = format!(
                    " *(Vorheriger Timer »{}« nach {} abgeschlossen.)*",
                    prev.project,
                    format_duration_hm(dur)
                );
            }
            store.active = Some(ActiveTimer {
                project: project.clone(),
                started_epoch: now_epoch,
                target_minutes: *target_minutes,
            });
            save_store(store_path, &store)?;
            if *enable_focus {
                on_focus();
            }
            let target_str = target_minutes
                .map(|m| format!(" (Ziel: {} Min)", m))
                .unwrap_or_default();
            let focus_str = if *enable_focus {
                " · Fokus-Szene aktiviert"
            } else {
                ""
            };
            Ok(format!(
                "⏱️ **Projekt-Timer gestartet:** »{}«{}{}.{}",
                project, target_str, focus_str, prev_note
            ))
        }
        TimeTrackerIntent::Stop => {
            let Some(active) = store.active.take() else {
                return Ok("⏱️ Derzeit läuft kein Projekt-Timer.".to_string());
            };
            let dur = now_epoch.saturating_sub(active.started_epoch);
            store.sessions.push(CompletedSession {
                project: active.project.clone(),
                started_epoch: active.started_epoch,
                ended_epoch: now_epoch,
                duration_secs: dur,
            });
            save_store(store_path, &store)?;
            Ok(format!(
                "✓ ⏱️ Timer gestoppt: **»{}«** — erfasst: **{}**.",
                active.project,
                format_duration_hm(dur)
            ))
        }
        TimeTrackerIntent::Status => {
            if let Some(active) = &store.active {
                let elapsed = now_epoch.saturating_sub(active.started_epoch);
                let target_info = active
                    .target_minutes
                    .map(|m| format!(" / {} Min Ziel", m))
                    .unwrap_or_default();
                Ok(format!(
                    "⏱️ **Aktiver Timer:** »{}« — läuft seit **{}**{}.",
                    active.project,
                    format_duration_hm(elapsed),
                    target_info
                ))
            } else {
                Ok(format!(
                    "⏱️ Kein aktiver Timer. Bisher erfasste Sitzungen: **{}**.",
                    store.sessions.len()
                ))
            }
        }
        TimeTrackerIntent::Report { project_filter } => {
            let filter_low = project_filter.as_deref().map(|s| s.trim().to_lowercase());
            let mut totals: BTreeMap<String, (u64, usize)> = BTreeMap::new();
            for s in &store.sessions {
                if let Some(ref f) = filter_low {
                    if !s.project.to_lowercase().contains(f) {
                        continue;
                    }
                }
                let entry = totals.entry(s.project.clone()).or_insert((0, 0));
                entry.0 = entry.0.saturating_add(s.duration_secs);
                entry.1 += 1;
            }
            if totals.is_empty() {
                return Ok("📊 Noch keine abgeschlossenen Projektzeiten erfasst.".to_string());
            }
            let lines: Vec<String> = totals
                .into_iter()
                .map(|(proj, (secs, count))| {
                    format!(
                        "- **{}**: **{}** ({} Sitzung{})",
                        proj,
                        format_duration_hm(secs),
                        count,
                        if count == 1 { "" } else { "en" }
                    )
                })
                .collect();
            Ok(format!(
                "📊 **Projekt-Zeiterfassung:**\n{}",
                lines.join("\n")
            ))
        }
        TimeTrackerIntent::ExportCsv { target_path } => {
            if store.sessions.is_empty() {
                return Err(
                    "Keine abgeschlossenen Sitzungen zum Exportieren vorhanden.".to_string()
                );
            }
            let raw_target = target_path
                .as_deref()
                .unwrap_or("~/Documents/balonix_timetracking.csv");
            let resolved = SafetyCage::resolve_safe_user_path(home_dir, raw_target, false)?;
            if let Some(parent) = resolved.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let out_path = non_clobbering_output_path(&resolved, "csv");
            let mut csv = String::from("started_epoch,ended_epoch,project,duration_min\n");
            for s in &store.sessions {
                let mins = (s.duration_secs as f64) / 60.0;
                csv.push_str(&format!(
                    "{},{},{},{:.2}\n",
                    s.started_epoch,
                    s.ended_epoch,
                    csv_escape(&s.project),
                    mins
                ));
            }
            fs::write(&out_path, csv).map_err(|e| e.to_string())?;
            Ok(format!(
                "✓ 📊 **{} Sitzung(en)** als CSV exportiert nach **{}**.",
                store.sessions.len(),
                out_path.display()
            ))
        }
    }
}

/// Führt `TimeTrackerIntent` auf dem Live-System aus.
pub fn execute_time_tracker_intent(
    home_dir: &str,
    intent: &TimeTrackerIntent,
) -> Result<String, String> {
    let store_path = default_store_path(home_dir);
    execute_time_tracker_with(home_dir, &store_path, intent, now_epoch_secs(), || {
        let _ = execute_scene_intent(
            home_dir,
            &SceneIntent::Run {
                name: "focus".to_string(),
            },
        );
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn start_status_stop_report_and_csv_export_work_deterministically() {
        let tmp = std::env::temp_dir().join(format!("balonix-timer-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(tmp.join("Documents")).unwrap();
        let store_path = tmp.join("state/time_tracker.json");
        let home = tmp.to_string_lossy().to_string();

        let mut focus_calls = 0usize;
        let start = TimeTrackerIntent::parse_tool("timer start Logo Redesign minuten=25 focus=on")
            .unwrap()
            .unwrap();
        let start_msg = execute_time_tracker_with(&home, &store_path, &start, 1_000, || {
            focus_calls += 1;
        })
        .unwrap();
        assert!(start_msg.contains("Logo Redesign"));
        assert_eq!(focus_calls, 1);

        let status_msg =
            execute_time_tracker_with(&home, &store_path, &TimeTrackerIntent::Status, 1_900, || {})
                .unwrap();
        assert!(status_msg.contains("15 Min"));

        let stop_msg =
            execute_time_tracker_with(&home, &store_path, &TimeTrackerIntent::Stop, 2_500, || {})
                .unwrap();
        assert!(stop_msg.contains("25 Min"));

        let rep_msg = execute_time_tracker_with(
            &home,
            &store_path,
            &TimeTrackerIntent::Report {
                project_filter: None,
            },
            2_500,
            || {},
        )
        .unwrap();
        assert!(rep_msg.contains("Logo Redesign"));

        let csv_path = tmp.join("Documents/report.csv");
        let exp_msg = execute_time_tracker_with(
            &home,
            &store_path,
            &TimeTrackerIntent::ExportCsv {
                target_path: Some(csv_path.to_string_lossy().to_string()),
            },
            2_500,
            || {},
        )
        .unwrap();
        assert!(exp_msg.contains("1 Sitzung"));
        let csv_raw = fs::read_to_string(&csv_path).unwrap();
        assert!(csv_raw.contains("Logo Redesign,25.00"));

        let _ = fs::remove_dir_all(&tmp);
    }
}
