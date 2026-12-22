//! Layer 3: Continuous Perception & Sensory Stream (Sinnesorgane)
//!
//! - 100% Reactive Standby Axiom: Zero background LLM inference; pure deterministic Rust.
//! - Niri Compositor-Native Focus & Layout inspection + Android-style Privacy Block-Out
//!   (`block-out-from "screen-capture"` window rules rendered black directly by Niri on GPU).
//! - Multi-MIME Clipboard (`text/plain`, `image/png`, `image/svg+xml`, `text/uri-list`) & Primary Selection.
//! - Push-to-Hold Audio state bound to Quickshell privacy indicators + passive PipeWire telemetry.
//! - System-Schmerzgedächtnis (Pain Memory): Deterministic crash/error detection without LLM load.

mod telemetry;

use crate::harness::layer5_safety::{SafetyCage, ZeroCostUndoManager};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Read;
use std::process::{Command, Output, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const PERCEPTION_CMD_TIMEOUT: Duration = Duration::from_millis(800);

/// Führt ein externes Sensor-Kommando mit Zeitlimit und parallelem Pipe-Drain aus,
/// damit hängende Wayland-/Clipboard-/Journal-Prozesse die Wahrnehmung nie blockieren.
pub(super) fn run_output_with_timeout(cmd: &mut Command, timeout: Duration) -> Option<Output> {
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .ok()?;
    let read_pipe = |pipe: Option<Box<dyn Read + Send>>| {
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            if let Some(mut p) = pipe {
                let _ = p.read_to_end(&mut buf);
            }
            buf
        })
    };
    let out_handle = read_pipe(
        child
            .stdout
            .take()
            .map(|p| Box::new(p) as Box<dyn Read + Send>),
    );
    let err_handle = read_pipe(
        child
            .stderr
            .take()
            .map(|p| Box::new(p) as Box<dyn Read + Send>),
    );
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(10));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    };
    Some(Output {
        status,
        stdout: out_handle.join().unwrap_or_default(),
        stderr: err_handle.join().unwrap_or_default(),
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FocusedWindowContext {
    pub app_id: String,
    pub title: String,
    pub pid: Option<u64>,
    pub workspace_id: Option<u64>,
    pub is_privacy_blocked: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClipboardSensoryState {
    pub mime_types: Vec<String>,
    pub has_image: bool,
    pub has_svg: bool,
    pub has_uri_list: bool,
    pub primary_selection_text: Option<String>,
    pub clipboard_text_preview: Option<String>,
    pub redacted_by_privacy_enclave: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PainMemoryEvent {
    pub unit_or_app: String,
    pub summary: String,
    pub timestamp: String,
    pub actionable_prompt: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrivacyBlockOutApp {
    pub app_id: String,
    pub label: String,
    pub category: String,
    pub blocked: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MonitorOutputItem {
    pub name: String,
    pub model: String,
    pub width: u32,
    pub height: u32,
    pub refresh_rate_hz: u32,
    pub scale: f64,
    pub transform: String,
    pub pos_x: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemVitalSensors {
    pub local_datetime: String,
    pub cpu_load: String,
    pub ram_summary: String,
    pub top_cpu_processes: Vec<String>,
    pub gpu_summary: Option<String>,
    pub pipewire_audio: String,
    pub active_media: Option<String>,
    pub display_outputs: String,
    pub disk_space: String,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SensorySnapshot {
    pub focused_window: Option<FocusedWindowContext>,
    pub clipboard: ClipboardSensoryState,
    pub pain_memory_events: Vec<PainMemoryEvent>,
    pub push_to_hold_audio_active: bool,
    pub watched_folders: Vec<String>,
}

pub struct PerceptionEngine;

impl PerceptionEngine {
    /// Default list of sensitive apps starts empty (Zero Hardcoding: user picks real installed apps or open windows).
    pub fn default_privacy_apps() -> Vec<PrivacyBlockOutApp> {
        Vec::new()
    }

    /// Capture current Niri focused window deterministically in < 2ms.
    pub fn probe_focused_window(blocked_app_ids: &[String]) -> Option<FocusedWindowContext> {
        let out = run_output_with_timeout(
            Command::new("niri").args(["msg", "-j", "focused-window"]),
            PERCEPTION_CMD_TIMEOUT,
        )?;
        if !out.status.success() {
            return None;
        }
        let val: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
        if val.is_null() {
            return None;
        }
        let app_id = val
            .get("app_id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let title = val
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let title_low = title.to_lowercase();
        let pid = val.get("pid").and_then(|v| v.as_u64());
        let workspace_id = val.get("workspace_id").and_then(|v| v.as_u64());

        let is_privacy_blocked = blocked_app_ids
            .iter()
            .any(|b| !b.is_empty() && app_id.eq_ignore_ascii_case(b))
            || title_low.contains("private browsing")
            || title_low.contains("inkognito")
            || title_low.contains("online-banking");

        Some(FocusedWindowContext {
            app_id,
            title,
            pid,
            workspace_id,
            is_privacy_blocked,
        })
    }

    /// Inspect Wayland clipboard MIME types & Primary Selection, respecting the Privacy Enclave.
    pub fn probe_clipboard(privacy_blocked: bool) -> ClipboardSensoryState {
        if privacy_blocked {
            return ClipboardSensoryState {
                mime_types: vec![],
                has_image: false,
                has_svg: false,
                has_uri_list: false,
                primary_selection_text: None,
                clipboard_text_preview: None,
                redacted_by_privacy_enclave: true,
            };
        }

        let mime_types: Vec<String> = run_output_with_timeout(
            Command::new("wl-paste").arg("--list-types"),
            PERCEPTION_CMD_TIMEOUT,
        )
        .filter(|o| o.status.success())
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default();

        let has_image = mime_types.iter().any(|m| {
            m.starts_with("image/png") || m.starts_with("image/jpeg") || m.starts_with("image/webp")
        });
        let has_svg = mime_types.iter().any(|m| m.contains("svg"));
        let has_uri_list = mime_types.iter().any(|m| m == "text/uri-list");

        let primary_selection_text = run_output_with_timeout(
            Command::new("wl-paste").args(["-p", "--no-newline"]),
            PERCEPTION_CMD_TIMEOUT,
        )
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| !s.is_empty() && !Self::looks_like_secret(s))
        .map(|s| Self::truncate_str(&s, 280));

        let clipboard_text_preview = if mime_types.iter().any(|m| m.starts_with("text/plain")) {
            run_output_with_timeout(
                Command::new("wl-paste").arg("--no-newline"),
                PERCEPTION_CMD_TIMEOUT,
            )
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .filter(|s| !s.is_empty() && !Self::looks_like_secret(s))
            .map(|s| Self::truncate_str(&s, 280))
        } else {
            None
        };

        ClipboardSensoryState {
            mime_types,
            has_image,
            has_svg,
            has_uri_list,
            primary_selection_text,
            clipboard_text_preview,
            redacted_by_privacy_enclave: false,
        }
    }

    /// Deterministic structural secret check before any model sees clipboard text (INV-D04).
    pub(crate) fn looks_like_secret(text: &str) -> bool {
        let lower = text.to_lowercase();
        if lower.contains("-----begin openssh private key-----")
            || lower.contains("-----begin pgp private key")
            || lower.contains("-----begin private key-----")
            || lower.contains("age-secret-key-")
        {
            return true;
        }
        // Kreditkarten-Struktur (13–19 Ziffern mit optionalen Leerzeichen/Bindestrichen).
        let compact_digits: String = text.chars().filter(|c| !matches!(c, ' ' | '-')).collect();
        if (13..=19).contains(&compact_digits.len())
            && compact_digits.chars().all(|c| c.is_ascii_digit())
        {
            return true;
        }
        // Hohentropie-Einzeltoken (>= 20 Zeichen, ohne Leerzeichen, >= 3 Zeichenklassen).
        let trimmed = text.trim();
        if !trimmed.contains(char::is_whitespace) && trimmed.chars().count() >= 20 {
            let classes = u8::from(trimmed.chars().any(|c| c.is_ascii_lowercase()))
                + u8::from(trimmed.chars().any(|c| c.is_ascii_uppercase()))
                + u8::from(trimmed.chars().any(|c| c.is_ascii_digit()))
                + u8::from(trimmed.chars().any(|c| c.is_ascii_punctuation()));
            if classes >= 3 {
                return true;
            }
        }
        false
    }

    fn truncate_str(s: &str, max_chars: usize) -> String {
        if s.chars().count() <= max_chars {
            s.to_string()
        } else {
            let truncated: String = s.chars().take(max_chars).collect();
            format!("{}…", truncated)
        }
    }

    /// Probe deterministic System Pain Memory (recent crashes/errors in user systemd journal)
    /// without waking any AI model.
    pub fn probe_pain_memory() -> Vec<PainMemoryEvent> {
        let mut events = Vec::new();

        // Check recent crashes/errors in user systemd journal (bounded to last 15 min + 5s TTL cache)
        type PainCacheSlot = Option<(Instant, Vec<PainMemoryEvent>)>;
        static JOURNAL_PAIN_CACHE: OnceLock<Mutex<PainCacheSlot>> = OnceLock::new();
        let cache = JOURNAL_PAIN_CACHE.get_or_init(|| Mutex::new(None));
        if let Ok(guard) = cache.lock() {
            if let Some((ts, cached_events)) = guard.as_ref() {
                if ts.elapsed() < Duration::from_secs(5) {
                    events.extend(cached_events.iter().cloned());
                    return events;
                }
            }
        }

        let mut journal_events = Vec::new();
        let out = run_output_with_timeout(
            Command::new("journalctl").args([
                "--user",
                "-p",
                "err",
                "-n",
                "3",
                "--since=-15min",
                "--quiet",
                "--no-pager",
                "--output=short-iso",
            ]),
            PERCEPTION_CMD_TIMEOUT,
        );

        if let Some(output) = out {
            if output.status.success() {
                let text = String::from_utf8_lossy(&output.stdout);
                for line in text.lines() {
                    let trimmed = line.trim();
                    if trimmed.is_empty() || trimmed.starts_with("--") {
                        continue;
                    }
                    if trimmed.contains("segfault")
                        || trimmed.contains("core dumped")
                        || trimmed.contains("Failed with result")
                        || trimmed.contains("panicked at")
                    {
                        journal_events.push(PainMemoryEvent {
                            unit_or_app: "System-Wächter".to_string(),
                            summary: Self::truncate_str(trimmed, 140),
                            timestamp: "Gerade eben".to_string(),
                            actionable_prompt: format!(
                                "Analysiere diesen Systemfehler: {}",
                                Self::truncate_str(trimmed, 120)
                            ),
                        });
                    }
                }
            }
        }
        if let Ok(mut guard) = cache.lock() {
            *guard = Some((Instant::now(), journal_events.clone()));
        }
        events.extend(journal_events);
        events
    }

    /// Sync the user's Android-style Privacy Block-Out list directly into Niri's KDL configuration
    /// using Niri's native `block-out-from "screen-capture"` compositor rule.
    pub fn sync_niri_privacy_blockout_rules(
        home_dir: &str,
        apps: &[PrivacyBlockOutApp],
    ) -> Result<String, String> {
        let rules_path = crate::harness::resolve_balonix_root(home_dir)
            .join("configs/niri/source/window-rules.kdl");
        if !rules_path.exists() {
            return Err("configs/niri/source/window-rules.kdl nicht gefunden.".to_string());
        }

        let content = fs::read_to_string(&rules_path).map_err(|e| e.to_string())?;
        let begin_marker = "// BEGIN BALONIX PRIVACY BLOCKOUT";
        let end_marker = "// END BALONIX PRIVACY BLOCKOUT";

        let mut block = String::new();
        block.push_str(begin_marker);
        block.push('\n');
        block.push_str("// Deklarativer Compositor-Schutz (GPU-Schwärzung für Screenshots & KI)\n");
        for app in apps
            .iter()
            .filter(|a| a.blocked && !a.app_id.trim().is_empty())
        {
            let safe_id: String = app
                .app_id
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || *c == '.' || *c == '-' || *c == '_')
                .collect();
            if safe_id.is_empty() {
                continue;
            }
            block.push_str(&format!(
                "window-rule {{\n    match app-id=\"{}\"\n    block-out-from \"screen-capture\"\n}}\n",
                safe_id
            ));
        }
        block.push_str(end_marker);

        let updated = if let (Some(start), Some(end)) =
            (content.find(begin_marker), content.find(end_marker))
        {
            if end >= start {
                let after_end = end + end_marker.len();
                format!("{}{}{}", &content[..start], block, &content[after_end..])
            } else {
                format!("{}\n\n{}\n", content.trim_end(), block)
            }
        } else {
            format!("{}\n\n{}\n", content.trim_end(), block)
        };

        if !SafetyCage::is_allowed_declarative_mutation_target(
            home_dir,
            &rules_path.to_string_lossy(),
        ) {
            return Err(
                "Sicherheitsverstoß: window-rules.kdl liegt außerhalb erlaubter Pfade.".to_string(),
            );
        }

        let diag =
            SafetyCage::validate_kdl_syntax("configs/niri/source/window-rules.kdl", &updated);
        if !diag.valid {
            return Err(format!(
                "Sicherheitsverstoß: KDL-Syntaxfehler in generierten Privacy-Regeln: {}",
                diag.transparent_error.unwrap_or_default()
            ));
        }

        let undo_mgr = ZeroCostUndoManager::new(home_dir);
        let _ = undo_mgr.create_snapshot(
            "Niri Privacy Block-Out Regeln aktualisiert",
            std::slice::from_ref(&rules_path),
        );

        fs::write(&rules_path, updated).map_err(|e| e.to_string())?;
        Ok(format!(
            "{} Apps sind nun auf Niri-Compositor-Ebene vor Bildschirmaufnahmen geschützt.",
            apps.iter().filter(|a| a.blocked).count()
        ))
    }

    /// Fast (< 20 ms), deterministic live system vitals sensor stream.
    /// Gathers real-time OS metrics without calling any AI models.
    pub fn probe_system_vitals(home_dir: &str) -> SystemVitalSensors {
        type VitalsCacheSlot = Option<(Instant, String, SystemVitalSensors)>;
        static VITALS_CACHE: OnceLock<Mutex<VitalsCacheSlot>> = OnceLock::new();
        let cache = VITALS_CACHE.get_or_init(|| Mutex::new(None));
        if let Ok(guard) = cache.lock() {
            if let Some((ts, cached_home, cached_vitals)) = guard.as_ref() {
                if cached_home == home_dir && ts.elapsed() < Duration::from_millis(2500) {
                    return cached_vitals.clone();
                }
            }
        }

        // 1. CPU Load Average from /proc/loadavg
        let cpu_load = fs::read_to_string("/proc/loadavg")
            .ok()
            .map(|s| {
                let parts: Vec<&str> = s.split_whitespace().take(3).collect();
                if parts.len() == 3 {
                    format!(
                        "{} (1 Min), {} (5 Min), {} (15 Min)",
                        parts[0], parts[1], parts[2]
                    )
                } else {
                    s.trim().to_string()
                }
            })
            .unwrap_or_else(|| "Unbekannt".to_string());

        // 2. RAM, ZRAM Compressed Memory (macOS-Style) & Swap from /proc/meminfo + /sys/block/zram0
        let ram_summary = fs::read_to_string("/proc/meminfo")
            .ok()
            .map(|s| {
                let mut total_kb = 0u64;
                let mut avail_kb = 0u64;
                let mut cached_kb = 0u64;
                let mut swap_total_kb = 0u64;
                let mut swap_free_kb = 0u64;
                for line in s.lines() {
                    if let Some(rest) = line.strip_prefix("MemTotal:") {
                        total_kb = rest.split_whitespace().next().and_then(|v| v.parse().ok()).unwrap_or(0);
                    } else if let Some(rest) = line.strip_prefix("MemAvailable:") {
                        avail_kb = rest.split_whitespace().next().and_then(|v| v.parse().ok()).unwrap_or(0);
                    } else if let Some(rest) = line.strip_prefix("Cached:") {
                        cached_kb = rest.split_whitespace().next().and_then(|v| v.parse().ok()).unwrap_or(0);
                    } else if let Some(rest) = line.strip_prefix("SwapTotal:") {
                        swap_total_kb = rest.split_whitespace().next().and_then(|v| v.parse().ok()).unwrap_or(0);
                    } else if let Some(rest) = line.strip_prefix("SwapFree:") {
                        swap_free_kb = rest.split_whitespace().next().and_then(|v| v.parse().ok()).unwrap_or(0);
                    }
                }
                if total_kb > 0 {
                    let total_gb = total_kb as f64 / 1024.0 / 1024.0;
                    let avail_gb = avail_kb as f64 / 1024.0 / 1024.0;
                    let used_gb = total_gb - avail_gb;
                    let cached_gb = cached_kb as f64 / 1024.0 / 1024.0;
                    let pct = (used_gb / total_gb) * 100.0;

                    let zram_info = Self::probe_zram_telemetry(swap_total_kb, swap_free_kb);
                    if zram_info.is_empty() {
                        format!(
                            "{:.1} GB / {:.1} GB ({:.1}% belegt, {:.1} GB frei, {:.1} GB Datei-Cache)",
                            used_gb, total_gb, pct, avail_gb, cached_gb
                        )
                    } else {
                        format!(
                            "{:.1} GB / {:.1} GB ({:.1}% belegt, {:.1} GB frei, {:.1} GB Datei-Cache) | {}",
                            used_gb, total_gb, pct, avail_gb, cached_gb, zram_info
                        )
                    }
                } else {
                    "Nicht verfügbar".to_string()
                }
            })
            .unwrap_or_else(|| "Nicht verfügbar".to_string());

        let disk_space = Self::probe_disk_space();

        // Parallelize external telemetry probes via std::thread::scope
        let (
            top_cpu_processes,
            gpu_summary,
            pipewire_audio,
            active_media,
            local_datetime,
            display_outputs,
        ) = std::thread::scope(|s| {
            let t_ps = s.spawn(|| -> Vec<String> {
                Command::new("ps")
                    .args(["-eo", "comm,%cpu", "--sort=-%cpu"])
                    .output()
                    .ok()
                    .and_then(|out| {
                        if out.status.success() {
                            let text = String::from_utf8_lossy(&out.stdout);
                            let procs: Vec<String> = text
                                .lines()
                                .skip(1)
                                .take(3)
                                .filter_map(|l| {
                                    let mut parts = l.split_whitespace();
                                    let comm = parts.next()?;
                                    let cpu = parts.next()?;
                                    Some(format!("{} ({}% CPU)", comm, cpu))
                                })
                                .collect();
                            Some(procs)
                        } else {
                            None
                        }
                    })
                    .unwrap_or_default()
            });

            let t_gpu = s.spawn(Self::probe_gpu_telemetry);

            let t_pw = s.spawn(|| -> String {
                    let latency_file = format!("{}/.config/pipewire/latency.txt", home_dir);
                    let quantum: u32 = fs::read_to_string(&latency_file)
                        .ok()
                        .and_then(|s| s.trim().parse().ok())
                        .unwrap_or(512);

                    let rate: u32 = Command::new("pw-metadata")
                        .args(["-n", "settings", "0", "clock.rate"])
                        .output()
                        .ok()
                        .and_then(|out| {
                            if out.status.success() {
                                let text = String::from_utf8_lossy(&out.stdout);
                                if let Some(idx) = text.find("value:'") {
                                    let rest = &text[idx + 7..];
                                    if let Some(end) = rest.find('\'') {
                                        return rest[..end].parse::<u32>().ok();
                                    }
                                }
                            }
                            None
                        })
                        .unwrap_or(48000);

                    let ms = (quantum as f64 / rate as f64) * 1000.0;

                    let filter_conf_path = format!("{}/.config/pipewire/filter-chain.conf", home_dir);
                    let mut filter_profile = "Direct Stereo (Kein HRTF/Surround-Filter aktiv)".to_string();
                    let mut filter_conf_found = false;

                    if let Ok(content) = fs::read_to_string(&filter_conf_path) {
                        for line in content.lines().take(10) {
                            if line.starts_with("# Profile:") {
                                let prof = line.trim_start_matches("# Profile:").trim();
                                let friendly = match prof {
                                    p if p.contains("sadie_ku100") => "Virtual Surround 7.1 HeSuVi DSP (Profil: SADIE II Neumann KU 100 Kunstkopf, 14-Kanal HRIR Binaural Convolver)",
                                    p if p.contains("sadie_kemar") => "Virtual Surround 7.1 HeSuVi DSP (Profil: SADIE II KEMAR HATS, 14-Kanal HRIR Binaural Convolver)",
                                    p if p.contains("hear") => "Virtual Surround 7.1 HeSuVi DSP (Profil: MIT KEMAR Reference HRTF)",
                                    p if p.contains("oal") => "Virtual Surround 7.1 HeSuVi DSP (Profil: OpenAL Soft HRTF)",
                                    _ => "Virtual Surround 7.1 DSP Filter-Chain",
                                };
                                filter_profile = friendly.to_string();
                                filter_conf_found = true;
                                break;
                            }
                        }
                    }

                    let mut hardware_sinks: Vec<(bool, String)> = Vec::new();
                    let mut filter_active_in_wp = filter_conf_found;

                    if let Ok(out) = Command::new("wpctl").arg("status").output() {
                        if out.status.success() {
                            let text = String::from_utf8_lossy(&out.stdout);
                            let mut in_sinks = false;
                            let mut in_filters = false;

                            for line in text.lines() {
                                let trimmed = line.trim();
                                if trimmed.contains("Sinks:") {
                                    in_sinks = true;
                                    in_filters = false;
                                    continue;
                                } else if trimmed.contains("Sources:")
                                    || trimmed.contains("Streams:")
                                    || trimmed.contains("Settings")
                                    || trimmed.contains("Video")
                                {
                                    in_sinks = false;
                                    in_filters = false;
                                } else if trimmed.contains("Filters:") {
                                    in_sinks = false;
                                    in_filters = true;
                                    continue;
                                }

                                if in_sinks {
                                    let clean = line.replace(['│', '├', '─', '└'], "");
                                    let trimmed_clean = clean.trim();
                                    let is_default = trimmed_clean.starts_with('*');
                                    let stripped = trimmed_clean.trim_start_matches('*').trim();
                                    if let Some(dot_idx) = stripped.find('.') {
                                        let id_str = stripped[..dot_idx].trim();
                                        if !id_str.is_empty() && id_str.chars().all(|c| c.is_ascii_digit()) {
                                            let desc = stripped[dot_idx + 1..].trim().to_string();
                                            if !desc.is_empty() {
                                                hardware_sinks.push((is_default, desc));
                                            }
                                        }
                                    }
                                }

                                if in_filters && trimmed.contains("virtual-surround") {
                                    filter_active_in_wp = true;
                                }
                            }
                        }
                    }

                    let dac_sink = hardware_sinks
                        .iter()
                        .find(|(is_def, _)| *is_def)
                        .map(|(_, desc)| desc.clone())
                        .or_else(|| hardware_sinks.first().map(|(_, desc)| desc.clone()))
                        .unwrap_or_else(|| "Standard Audio-Ausgabegerät".to_string());

                    let active_dsp = if filter_active_in_wp {
                        filter_profile
                    } else {
                        "Direct Stereo (Filter-Chain inaktiv)".to_string()
                    };

                    format!(
                        "Puffer: Quantum {} @ {} Hz ({:.2} ms Latenz) | Aktive Soundchain / Effekte: {} | Ausgabe-Hardware: {}",
                        quantum, rate, ms, active_dsp, dac_sink
                    )
                });

            let t_media = s.spawn(|| -> Option<String> {
                Command::new("playerctl")
                    .args([
                        "metadata",
                        "--format",
                        "{{ artist }} - {{ title }} [{{ status }}]",
                    ])
                    .output()
                    .ok()
                    .and_then(|out| {
                        if out.status.success() {
                            let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
                            if !s.is_empty() {
                                Some(s)
                            } else {
                                None
                            }
                        } else {
                            None
                        }
                    })
            });

            let t_date = s.spawn(|| -> String {
                Command::new("date")
                    .arg("+%Y-%m-%d (%A, %H:%M %Z)")
                    .output()
                    .ok()
                    .filter(|out| out.status.success())
                    .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_string())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| "Unbekannt".to_string())
            });

            let t_disp = s.spawn(Self::probe_display_outputs);

            (
                t_ps.join().unwrap_or_default(),
                t_gpu.join().unwrap_or(None),
                t_pw.join().unwrap_or_default(),
                t_media.join().unwrap_or(None),
                t_date.join().unwrap_or_else(|_| "Unbekannt".to_string()),
                t_disp.join().unwrap_or_default(),
            )
        });

        let vitals = SystemVitalSensors {
            local_datetime,
            cpu_load,
            ram_summary,
            top_cpu_processes,
            gpu_summary,
            pipewire_audio,
            active_media,
            display_outputs,
            disk_space,
        };
        if let Ok(mut guard) = cache.lock() {
            *guard = Some((Instant::now(), home_dir.to_string(), vitals.clone()));
        }
        vitals
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_check_catches_spaced_digits_and_mixed_tokens() {
        assert!(PerceptionEngine::looks_like_secret("4532 1234 5678 9010"));
        assert!(PerceptionEngine::looks_like_secret("AbcDefGhiJklMnoPqrs12"));
        assert!(!PerceptionEngine::looks_like_secret("hello world notes"));
    }

    #[test]
    fn sensor_command_timeout_kills_slow_process() {
        let sleep_bin = crate::harness::resolve_system_bin("sleep");
        if !std::path::Path::new(&sleep_bin).exists() {
            return;
        }
        let start = Instant::now();
        let out = run_output_with_timeout(
            Command::new(&sleep_bin).arg("5"),
            Duration::from_millis(120),
        );
        assert!(out.is_none());
        assert!(start.elapsed() < Duration::from_secs(2));
    }
}
