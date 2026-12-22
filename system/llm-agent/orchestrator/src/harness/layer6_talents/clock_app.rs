//! Balonix Uhr & Timer-Brücke (`clock_app`)
//!
//! Ermöglicht Balo das Starten/Abbrechen von Countdowns, Stellen von Weckern und
//! Öffnen der nativen GTK4/Libadwaita-App `Balonix Uhr` (`org.balonix.Clock`) über
//! den gemeinsamen State in `$XDG_DATA_HOME/balonix/state/clock_state.json`.

use serde_json::{json, Map, Value};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

use super::schedule::now_epoch_secs;

static SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClockAppIntent {
    StartTimer {
        duration_secs: u64,
        label: String,
    },
    CancelTimer {
        target: Option<String>,
    },
    AddAlarm {
        hour: u8,
        minute: u8,
        label: String,
    },
    /// Wecker ausschalten (`remove = false`) oder entfernen (`remove = true`).
    /// `target = None` meint alle, sonst ID, `HH:MM` oder Label-Teil.
    CancelAlarm {
        target: Option<String>,
        remove: bool,
    },
    OpenApp {
        tab: Option<String>,
    },
    Status,
}

fn default_clock_state_path(home_dir: &str) -> PathBuf {
    let base = std::env::var("XDG_DATA_HOME")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .filter(|s| {
            let env_home = std::env::var("HOME").unwrap_or_default();
            home_dir.is_empty() || home_dir == env_home || Path::new(s).starts_with(home_dir)
        })
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(home_dir).join(".local/share"));
    base.join("balonix/state/clock_state.json")
}

fn default_clock_state_json() -> Value {
    json!({
        "version": 1,
        "timers": [],
        "pomodoro": {
            "phase": "work",
            "cycle": 1,
            "work_mins": 25,
            "short_break_mins": 5,
            "long_break_mins": 15,
            "cycles_before_long": 4,
            "running": false,
            "end_epoch": 0,
            "remaining_secs": 1500,
            "focus_dnd": false,
            "ringing": false,
            "fired_epoch": 0
        },
        "alarms": [],
        "stopwatch": {
            "running": false,
            "started_epoch_ms": 0,
            "accumulated_ms": 0,
            "laps": []
        },
        "world_clocks": [
            { "tz": "Europe/Berlin", "city": "Berlin" },
            { "tz": "Europe/Zurich", "city": "Zürich" },
            { "tz": "Europe/London", "city": "London" },
            { "tz": "America/New_York", "city": "New York" },
            { "tz": "Asia/Tokyo", "city": "Tokio" }
        ]
    })
}

fn load_clock_state(path: &Path) -> Value {
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .filter(|v| v.is_object())
        .unwrap_or_else(default_clock_state_json)
}

fn save_clock_state(path: &Path, val: &Value) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        let _ = fs::set_permissions(parent, fs::Permissions::from_mode(0o700));
    }
    let json = serde_json::to_string_pretty(val).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, format!("{}\n", json)).map_err(|e| e.to_string())?;
    let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600));
    fs::rename(&tmp, path).map_err(|e| e.to_string())?;
    Ok(())
}

fn format_hms(secs: u64) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    if h > 0 {
        format!("{}:{:02}:{:02}", h, m, s)
    } else {
        format!("{:02}:{:02}", m, s)
    }
}

const MAX_TIMER_SECS: u64 = 86_400;

fn parse_duration_number(raw: &str) -> Option<f64> {
    let norm = raw.replace(',', ".");
    if norm.is_empty() || !norm.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return None;
    }
    let val = norm.parse::<f64>().ok()?;
    (val.is_finite() && val >= 0.0).then_some(val)
}

pub(crate) fn parse_duration_tokens_checked(raw: &str) -> Option<Result<(u64, String), String>> {
    let tokens: Vec<&str> = raw.split_whitespace().collect();
    if tokens.is_empty() {
        return None;
    }
    let mut total_secs: f64 = 0.0;
    let mut consumed = 0usize;

    let mut i = 0usize;
    while i < tokens.len() {
        let tok = tokens[i].to_lowercase();
        let next_tok = tokens.get(i + 1).map(|s| s.to_lowercase());

        if total_secs > 0.0
            && matches!(tok.as_str(), "und" | "and")
            && next_tok
                .as_deref()
                .is_some_and(|nt| nt.chars().next().is_some_and(|c| c.is_ascii_digit()))
        {
            i += 1;
            continue;
        }

        // Compound form e.g. "10m", "30s", "2h", "1,5h", "15min"
        let split_idx = tok.find(|c: char| !c.is_ascii_digit() && c != ',' && c != '.');
        if let Some(idx) = split_idx {
            if idx > 0 {
                let num = parse_duration_number(&tok[..idx])?;
                let unit = &tok[idx..];
                let mult = match unit {
                    "s" | "sek" | "sec" | "sekunde" | "sekunden" | "seconds" => 1.0,
                    "m" | "min" | "minute" | "minuten" | "minutes" => 60.0,
                    "h" | "std" | "hr" | "stunde" | "stunden" | "hour" | "hours" => 3600.0,
                    _ => break,
                };
                total_secs += num * mult;
                consumed = i + 1;
                i += 1;
                continue;
            }
            break;
        }

        // Integer or decimal ("1,5", "1.5") followed by unit token or alone (= minutes)
        if let Some(num) = parse_duration_number(&tok) {
            if let Some(u) = next_tok.as_deref() {
                let mult_opt = match u.trim_end_matches('.') {
                    "s" | "sek" | "sec" | "sekunde" | "sekunden" | "seconds" => Some(1.0),
                    "m" | "min" | "minute" | "minuten" | "minutes" => Some(60.0),
                    "h" | "std" | "hr" | "stunde" | "stunden" | "hour" | "hours" => Some(3600.0),
                    _ => None,
                };
                if let Some(mult) = mult_opt {
                    total_secs += num * mult;
                    consumed = i + 2;
                    i += 2;
                    continue;
                }
            }
            if total_secs == 0.0 {
                total_secs = num * 60.0;
                consumed = i + 1;
                break;
            }
            break;
        }

        break;
    }

    if consumed == 0 || !total_secs.is_finite() {
        return None;
    }
    let rounded = total_secs.round();
    if rounded < 1.0 {
        return None;
    }
    if rounded > MAX_TIMER_SECS as f64 {
        return Some(Err(
            "Timer-Dauer darf maximal 24 Stunden (86400 Sekunden) betragen.".to_string(),
        ));
    }
    let secs = rounded as u64;
    let label = tokens[consumed..].join(" ").trim().to_string();
    Some(Ok((secs, label)))
}

pub(crate) fn parse_duration_tokens(raw: &str) -> Option<(u64, String)> {
    parse_duration_tokens_checked(raw).and_then(Result::ok)
}

pub(crate) fn parse_hh_mm(tok: &str) -> Option<(u8, u8)> {
    let clean = tok.trim().trim_end_matches(|c: char| !c.is_ascii_digit());
    let (h_str, m_str) = clean.split_once(':')?;
    let h = h_str.parse::<u8>().ok()?;
    let m = m_str.parse::<u8>().ok()?;
    if h < 24 && m < 60 {
        Some((h, m))
    } else {
        None
    }
}

pub(crate) fn sanitize_tab(raw: &str) -> Option<String> {
    match raw.trim().to_lowercase().as_str() {
        "timer" | "countdown" => Some("timer".to_string()),
        "pomodoro" | "fokus" | "focus" => Some("pomodoro".to_string()),
        "alarm" | "wecker" | "alarms" => Some("alarm".to_string()),
        "stopwatch" | "stoppuhr" => Some("stopwatch".to_string()),
        "world" | "weltuhr" | "worldclock" => Some("world".to_string()),
        _ => None,
    }
}

impl ClockAppIntent {
    /// Parst `[ACTION:clock <timer|cancel|alarm|open|status> ...]`.
    pub fn parse_tool(cmd: &str) -> Option<Result<Self, String>> {
        let trimmed = cmd.trim();
        let lower = trimmed.to_lowercase();
        let rest = if lower == "clock" {
            return Some(Ok(Self::Status));
        } else if lower.starts_with("clock ") {
            trimmed.get(6..)?.trim()
        } else {
            return None;
        };

        let mut parts = rest.splitn(2, char::is_whitespace);
        let sub = parts.next()?.trim().to_lowercase();
        let tail = parts.next().unwrap_or("").trim();

        match sub.as_str() {
            "timer" | "countdown" => match parse_duration_tokens_checked(tail) {
                Some(Ok((duration_secs, label))) => Some(Ok(Self::StartTimer {
                    duration_secs,
                    label,
                })),
                Some(Err(err)) => Some(Err(err)),
                None => Some(Err(
                    "Format: `clock timer <dauer z.B. 10m | 45s | 1,5h | 1h 30m> [titel]`"
                        .to_string(),
                )),
            },
            "cancel" | "stop" | "abbrechen" | "delete" => Some(Ok(Self::CancelTimer {
                target: (!tail.is_empty()).then(|| tail.to_string()),
            })),
            "alarm" | "wecker" => {
                let mut a_parts = tail.splitn(2, char::is_whitespace);
                let first = a_parts.next().unwrap_or("").trim().to_lowercase();
                let rest = a_parts.next().unwrap_or("").trim().to_string();
                // "wecker aus", "alarm löschen 07:30", "clock alarm cancel"
                let remove = matches!(
                    first.as_str(),
                    "delete" | "del" | "remove" | "entfernen" | "löschen" | "loeschen" | "clear"
                );
                let cancel = remove
                    || matches!(
                        first.as_str(),
                        "cancel" | "stop" | "off" | "aus" | "disable" | "abbrechen"
                    );
                if cancel {
                    return Some(Ok(Self::CancelAlarm {
                        target: (!rest.is_empty()).then_some(rest),
                        remove,
                    }));
                }
                let Some((hour, minute)) = parse_hh_mm(&first) else {
                    return Some(Err(
                        "Format: `clock alarm <HH:MM> [bezeichnung]` oder `clock wecker aus|löschen [HH:MM|alle]`".to_string()
                    ));
                };
                Some(Ok(Self::AddAlarm {
                    hour,
                    minute,
                    label: rest,
                }))
            }
            "open" | "öffnen" | "app" | "show" => Some(Ok(Self::OpenApp {
                tab: sanitize_tab(tail),
            })),
            "status" | "list" => Some(Ok(Self::Status)),
            _ => match parse_duration_tokens_checked(rest) {
                Some(Ok((duration_secs, label))) => Some(Ok(Self::StartTimer {
                    duration_secs,
                    label,
                })),
                Some(Err(err)) => Some(Err(err)),
                None => Some(Err(
                    "Erlaubt: `clock timer <dauer> [titel]`, `clock cancel [id|all]`, `clock alarm <HH:MM> [titel]`, `clock open [tab]`, `clock status`."
                        .to_string(),
                )),
            },
        }
    }
}

pub fn execute_clock_app_with<F>(
    state_path: &Path,
    intent: &ClockAppIntent,
    now_epoch: u64,
    mut launch_app: F,
) -> Result<String, String>
where
    F: FnMut(&str),
{
    let mut root = load_clock_state(state_path);
    let obj = root
        .as_object_mut()
        .ok_or_else(|| "Ungültiger clock_state.json-Aufbau.".to_string())?;

    match intent {
        ClockAppIntent::StartTimer {
            duration_secs,
            label,
        } => {
            let timers = obj
                .entry("timers")
                .or_insert_with(|| Value::Array(Vec::new()))
                .as_array_mut()
                .ok_or_else(|| "timers-Feld ist kein Array.".to_string())?;
            let id = format!("c{:x}{}", now_epoch, SEQ.fetch_add(1, Ordering::Relaxed));
            let clean_label = if label.is_empty() {
                format!("Timer ({})", format_hms(*duration_secs))
            } else {
                label.clone()
            };
            let mut timer_obj = Map::new();
            timer_obj.insert("id".to_string(), Value::String(id));
            timer_obj.insert("label".to_string(), Value::String(clean_label.clone()));
            timer_obj.insert("duration_secs".to_string(), json!(*duration_secs));
            timer_obj.insert("remaining_secs".to_string(), json!(*duration_secs));
            timer_obj.insert(
                "end_epoch".to_string(),
                json!(now_epoch.saturating_add(*duration_secs)),
            );
            timer_obj.insert("status".to_string(), Value::String("running".to_string()));
            timer_obj.insert("ringing".to_string(), Value::Bool(false));
            timer_obj.insert("fired_epoch".to_string(), json!(0));
            timer_obj.insert("created_epoch".to_string(), json!(now_epoch));
            timers.insert(0, Value::Object(timer_obj));
            save_clock_state(state_path, &root)?;
            Ok(format!(
                "⏱️ **Timer gestartet:** »{}« ({}) — sichtbar in der Timer-Pill & Balonix Uhr.",
                clean_label,
                format_hms(*duration_secs)
            ))
        }
        ClockAppIntent::CancelTimer { target } => {
            let timers = obj
                .entry("timers")
                .or_insert_with(|| Value::Array(Vec::new()))
                .as_array_mut()
                .ok_or_else(|| "timers-Feld ist kein Array.".to_string())?;
            let before = timers.len();
            match target.as_deref() {
                None => {
                    if !timers.is_empty() {
                        timers.remove(0);
                    }
                }
                Some(t) if t.eq_ignore_ascii_case("all") || t.eq_ignore_ascii_case("alle") => {
                    timers.clear();
                }
                Some(t) => {
                    let t_low = t.to_lowercase();
                    timers.retain(|entry| {
                        let id = entry.get("id").and_then(|v| v.as_str()).unwrap_or("");
                        let lbl = entry.get("label").and_then(|v| v.as_str()).unwrap_or("");
                        id != t && !lbl.to_lowercase().contains(&t_low)
                    });
                }
            }
            let removed = before.saturating_sub(timers.len());
            if removed > 0 {
                save_clock_state(state_path, &root)?;
                Ok(format!("✓ {} Timer beendet/entfernt.", removed))
            } else {
                Ok("ℹ️ Kein passender Timer in Balonix Uhr aktiv.".to_string())
            }
        }
        ClockAppIntent::AddAlarm {
            hour,
            minute,
            label,
        } => {
            let alarms = obj
                .entry("alarms")
                .or_insert_with(|| Value::Array(Vec::new()))
                .as_array_mut()
                .ok_or_else(|| "alarms-Feld ist kein Array.".to_string())?;
            let id = format!("a{:x}{}", now_epoch, SEQ.fetch_add(1, Ordering::Relaxed));
            let clean_label = if label.is_empty() {
                "Wecker".to_string()
            } else {
                label.clone()
            };
            alarms.push(json!({
                "id": id,
                "hour": *hour,
                "minute": *minute,
                "label": clean_label,
                "enabled": true,
                "days": [],
                "ringing": false,
                "last_fired_date": "",
                "snooze_until_epoch": 0,
                "fired_epoch": 0
            }));
            save_clock_state(state_path, &root)?;
            Ok(format!(
                "⏰ **Wecker gestellt:** {:02}:{:02} Uhr ({}).",
                hour, minute, clean_label
            ))
        }
        ClockAppIntent::CancelAlarm { target, remove } => {
            let t_low = target
                .as_deref()
                .map(|t| t.trim().to_lowercase())
                .filter(|t| !t.is_empty());
            // `None` trifft beim Ausschalten alle Wecker; beim Löschen nur den ersten
            // (wie bei Timern), damit ein versehentliches "wecker löschen" nicht alles räumt.
            let matches_entry = |a: &Value| -> bool {
                match t_low.as_deref() {
                    None => true,
                    Some("all") | Some("alle") => true,
                    Some(t) => {
                        let id = a
                            .get("id")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_lowercase();
                        let label = a
                            .get("label")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_lowercase();
                        let hhmm = match (
                            a.get("hour").and_then(|v| v.as_u64()),
                            a.get("minute").and_then(|v| v.as_u64()),
                        ) {
                            (Some(h), Some(m)) => format!("{:02}:{:02}", h, m),
                            _ => String::new(),
                        };
                        id == t
                            || label.contains(t)
                            || (!hhmm.is_empty()
                                && (hhmm == t
                                    || hhmm.trim_start_matches('0') == t.trim_start_matches('0')))
                    }
                }
            };

            let (removed, remaining, switched) = {
                let alarms = obj
                    .entry("alarms")
                    .or_insert_with(|| Value::Array(Vec::new()))
                    .as_array_mut()
                    .ok_or_else(|| "alarms-Feld ist kein Array.".to_string())?;
                let before = alarms.len();
                if *remove {
                    match t_low.as_deref() {
                        None => {
                            if !alarms.is_empty() {
                                alarms.remove(0);
                            }
                        }
                        Some("all") | Some("alle") => alarms.clear(),
                        Some(_) => alarms.retain(|a| !matches_entry(a)),
                    }
                    (before - alarms.len(), alarms.len(), 0usize)
                } else {
                    let mut switched = 0usize;
                    for a in alarms.iter_mut() {
                        if !matches_entry(a) {
                            continue;
                        }
                        let was_on = a.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true);
                        if was_on {
                            a["enabled"] = json!(false);
                            switched += 1;
                        }
                    }
                    (0usize, alarms.len(), switched)
                }
            };

            if *remove {
                if removed > 0 {
                    save_clock_state(state_path, &root)?;
                    Ok(format!(
                        "🗑️ {} Wecker gelöscht ({} übrig).",
                        removed, remaining
                    ))
                } else {
                    Ok("ℹ️ Kein passender Wecker gefunden.".to_string())
                }
            } else if switched > 0 {
                save_clock_state(state_path, &root)?;
                Ok(format!(
                    "⏰ {} Wecker ausgeschaltet (bleiben in Balonix Uhr gespeichert, nur deaktiviert).",
                    switched
                ))
            } else {
                Ok("ℹ️ Kein aktiver passender Wecker zum Ausschalten.".to_string())
            }
        }
        ClockAppIntent::OpenApp { tab } => {
            let target_tab = tab.as_deref().unwrap_or("timer");
            launch_app(target_tab);
            Ok(format!(
                "🕒 **Balonix Uhr** geöffnet (Tab: `{}`).",
                target_tab
            ))
        }
        ClockAppIntent::Status => {
            let timers = obj
                .get("timers")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();
            let active_timers: Vec<String> = timers
                .iter()
                .filter_map(|t| {
                    let st = t.get("status").and_then(|v| v.as_str()).unwrap_or("");
                    if st != "running" && st != "paused" {
                        return None;
                    }
                    let lbl = t.get("label").and_then(|v| v.as_str()).unwrap_or("Timer");
                    let rem = if st == "running" {
                        t.get("end_epoch")
                            .and_then(|v| v.as_u64())
                            .unwrap_or(0)
                            .saturating_sub(now_epoch)
                    } else {
                        t.get("remaining_secs")
                            .and_then(|v| v.as_u64())
                            .unwrap_or(0)
                    };
                    Some(format!("- **{}**: {} ({})", lbl, format_hms(rem), st))
                })
                .collect();

            let alarms_count = obj
                .get("alarms")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter(|a| a.get("enabled").and_then(|v| v.as_bool()).unwrap_or(false))
                        .count()
                })
                .unwrap_or(0);

            if active_timers.is_empty() {
                Ok(format!(
                    "🕒 **Balonix Uhr:** Keine laufenden Timer, {} aktive Wecker.",
                    alarms_count
                ))
            } else {
                Ok(format!(
                    "⏱️ **Balonix Uhr ({} aktive Timer, {} Wecker):**\n{}",
                    active_timers.len(),
                    alarms_count,
                    active_timers.join("\n")
                ))
            }
        }
    }
}

pub fn execute_clock_app_intent(home_dir: &str, intent: &ClockAppIntent) -> Result<String, String> {
    let path = default_clock_state_path(home_dir);
    execute_clock_app_with(&path, intent, now_epoch_secs(), |tab| {
        let arg = format!("--tab={}", tab);
        let launched = Command::new("balonix-clock")
            .arg(&arg)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .is_ok();
        if !launched {
            let repo_root = crate::harness::resolve_balonix_root(home_dir);
            let py_entry = repo_root.join("experience/clock/main.py");
            let _ = Command::new("python3")
                .arg(py_entry)
                .arg(&arg)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_durations_alarms_and_open_tabs() {
        assert_eq!(
            ClockAppIntent::parse_tool("clock timer 15m Tee")
                .unwrap()
                .unwrap(),
            ClockAppIntent::StartTimer {
                duration_secs: 900,
                label: "Tee".to_string()
            }
        );
        assert_eq!(
            ClockAppIntent::parse_tool("clock timer 1h 30m")
                .unwrap()
                .unwrap(),
            ClockAppIntent::StartTimer {
                duration_secs: 5400,
                label: String::new()
            }
        );
        assert_eq!(
            ClockAppIntent::parse_tool("clock alarm 07:30 Aufstehen")
                .unwrap()
                .unwrap(),
            ClockAppIntent::AddAlarm {
                hour: 7,
                minute: 30,
                label: "Aufstehen".to_string()
            }
        );
        assert_eq!(
            ClockAppIntent::parse_tool("clock open weltuhr")
                .unwrap()
                .unwrap(),
            ClockAppIntent::OpenApp {
                tab: Some("world".to_string())
            }
        );
    }

    #[test]
    fn creates_lists_and_cancels_timers_preserving_world_clocks() {
        let tmp = std::env::temp_dir().join(format!("balonix-clock-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let path = tmp.join("clock_state.json");

        let start_msg = execute_clock_app_with(
            &path,
            &ClockAppIntent::StartTimer {
                duration_secs: 300,
                label: "Render".to_string(),
            },
            1_000,
            |_| {},
        )
        .expect("start timer");
        assert!(start_msg.contains("Render"));

        let status_msg =
            execute_clock_app_with(&path, &ClockAppIntent::Status, 1_120, |_| {}).expect("status");
        assert!(status_msg.contains("03:00"));

        let state_val = load_clock_state(&path);
        assert!(
            state_val
                .get("world_clocks")
                .and_then(|v| v.as_array())
                .map(|a| !a.is_empty())
                .unwrap_or(false),
            "world_clocks should be preserved"
        );

        let cancel_msg = execute_clock_app_with(
            &path,
            &ClockAppIntent::CancelTimer {
                target: Some("Render".to_string()),
            },
            1_125,
            |_| {},
        )
        .expect("cancel");
        assert!(cancel_msg.contains("1 Timer"));

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn parses_and_cancels_alarms() {
        assert_eq!(
            ClockAppIntent::parse_tool("clock wecker aus")
                .unwrap()
                .unwrap(),
            ClockAppIntent::CancelAlarm {
                target: None,
                remove: false
            }
        );
        assert_eq!(
            ClockAppIntent::parse_tool("clock alarm löschen 07:30")
                .unwrap()
                .unwrap(),
            ClockAppIntent::CancelAlarm {
                target: Some("07:30".to_string()),
                remove: true
            }
        );
        assert_eq!(
            ClockAppIntent::parse_tool("clock alarm 07:30 Aufstehen")
                .unwrap()
                .unwrap(),
            ClockAppIntent::AddAlarm {
                hour: 7,
                minute: 30,
                label: "Aufstehen".to_string()
            }
        );

        let tmp =
            std::env::temp_dir().join(format!("balonix-clock-alarm-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let path = tmp.join("clock_state.json");
        let add = |h: u8, m: u8, label: &str| ClockAppIntent::AddAlarm {
            hour: h,
            minute: m,
            label: label.to_string(),
        };
        execute_clock_app_with(&path, &add(7, 30, "Aufstehen"), 1_000, |_| {}).unwrap();
        execute_clock_app_with(&path, &add(8, 0, "Kaffee"), 1_001, |_| {}).unwrap();

        let msg = execute_clock_app_with(
            &path,
            &ClockAppIntent::CancelAlarm {
                target: Some("07:30".to_string()),
                remove: true,
            },
            1_002,
            |_| {},
        )
        .unwrap();
        assert!(msg.contains("1 Wecker gelöscht"), "{}", msg);
        assert_eq!(
            load_clock_state(&path)["alarms"].as_array().unwrap().len(),
            1
        );

        let msg = execute_clock_app_with(
            &path,
            &ClockAppIntent::CancelAlarm {
                target: None,
                remove: false,
            },
            1_003,
            |_| {},
        )
        .unwrap();
        assert!(msg.contains("1 Wecker ausgeschaltet"), "{}", msg);
        let alarms = load_clock_state(&path)["alarms"]
            .as_array()
            .unwrap()
            .clone();
        assert_eq!(alarms.len(), 1, "ausschalten darf den Wecker nicht löschen");
        assert_eq!(alarms[0]["enabled"], serde_json::json!(false));

        let msg = execute_clock_app_with(
            &path,
            &ClockAppIntent::CancelAlarm {
                target: None,
                remove: true,
            },
            1_004,
            |_| {},
        )
        .unwrap();
        assert!(msg.contains("1 Wecker gelöscht"), "{}", msg);
        assert_eq!(
            load_clock_state(&path)["alarms"].as_array().unwrap().len(),
            0
        );

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn parses_decimal_hours_and_rejects_over_24h_without_clamping() {
        assert_eq!(
            parse_duration_tokens_checked("1,5 stunden Pause"),
            Some(Ok((5400, "Pause".to_string())))
        );
        assert_eq!(
            parse_duration_tokens_checked("1.5h"),
            Some(Ok((5400, String::new())))
        );
        let over = ClockAppIntent::parse_tool("clock timer 25h");
        assert!(
            matches!(over, Some(Err(_))),
            "expected >24h error, got {over:?}"
        );
        assert_eq!(parse_duration_tokens("25h"), None);
    }
}
