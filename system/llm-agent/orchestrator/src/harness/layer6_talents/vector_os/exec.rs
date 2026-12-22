//! PipeWire, Niri & MPRIS runtime executors for Vector-OS intents.

use super::specs::VectorOsSpec;
use crate::harness::layer3_perception::FocusedWindowContext;
use crate::harness::resolve_system_bin;
use serde_json::Value;
use std::collections::BTreeMap;
use std::process::{Command, Stdio};

fn run_niri_action(args: &[&str], success_msg: &str) -> Result<String, String> {
    let mut cmd_args = Vec::with_capacity(args.len() + 2);
    cmd_args.push("msg");
    cmd_args.push("action");
    cmd_args.extend_from_slice(args);
    let status = Command::new(resolve_system_bin("niri"))
        .args(&cmd_args)
        .status()
        .map_err(|e| format!("Niri IPC nicht erreichbar: {}", e))?;
    if status.success() {
        Ok(format!("✓ {}", success_msg))
    } else {
        Err(format!(
            "Niri IPC Aktion `{}` fehlgeschlagen.",
            args.join(" ")
        ))
    }
}

/// Zustand des fokussierten Niri-Fensters, gelesen aus `niri msg -j focused-window`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NiriWindowState {
    pub is_floating: bool,
    pub fullscreen_mode: Option<String>,
}

impl NiriWindowState {
    pub(crate) fn is_fullscreen(&self) -> bool {
        matches!(self.fullscreen_mode.as_deref(), Some("fullscreen"))
    }
}

/// Reiner JSON-Parser (testbar ohne laufenden Compositor).
/// Leeres Objekt = kein fokussiertes Fenster; ungültiges JSON = None.
pub(crate) fn parse_niri_focused_window(raw: &str) -> Option<NiriWindowState> {
    let v: Value = serde_json::from_str(raw).ok()?;
    let obj = v.as_object()?;
    if obj.is_empty() {
        return None;
    }
    Some(NiriWindowState {
        is_floating: v
            .get("is_floating")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        fullscreen_mode: v
            .get("fullscreen_mode")
            .and_then(Value::as_str)
            .map(str::to_string),
    })
}

fn niri_focused_window_state() -> Option<NiriWindowState> {
    let out = Command::new(resolve_system_bin("niri"))
        .args(["msg", "-j", "focused-window"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    parse_niri_focused_window(&String::from_utf8_lossy(&out.stdout))
}

/// Idempotent: nur umschalten, wenn der gewünschte Zustand nicht schon erreicht ist.
fn set_niri_floating(desired: bool) -> Result<String, String> {
    let state = niri_focused_window_state().ok_or_else(|| {
        "Niri-Zustand nicht lesbar (kein fokussiertes Fenster?) – nichts ausgeführt.".to_string()
    })?;
    if state.is_floating == desired {
        return Ok(format!(
            "✓ Fenster ist bereits {}.",
            if desired {
                "schwebend (Floating)"
            } else {
                "im Tiling"
            }
        ));
    }
    run_niri_action(
        &["toggle-window-floating"],
        if desired {
            "Fenster schwebend gemacht (Floating an)."
        } else {
            "Fenster ins Tiling angedockt (Floating aus)."
        },
    )
}

/// Idempotent für echtes Vollbild (`fullscreen_mode == "fullscreen"`).
fn set_niri_fullscreen(desired: bool) -> Result<String, String> {
    let state = niri_focused_window_state().ok_or_else(|| {
        "Niri-Zustand nicht lesbar (kein fokussiertes Fenster?) – nichts ausgeführt.".to_string()
    })?;
    if state.is_fullscreen() == desired {
        return Ok(format!(
            "✓ Fenster ist bereits {}.",
            if desired {
                "im Vollbild"
            } else {
                "nicht im Vollbild"
            }
        ));
    }
    run_niri_action(
        &["fullscreen-window"],
        if desired {
            "Vollbild eingeschaltet (an)."
        } else {
            "Vollbild verlassen (aus)."
        },
    )
}

fn run_wpctl(args: &[&str]) -> Result<String, String> {
    let out = Command::new(resolve_system_bin("wpctl"))
        .args(args)
        .output()
        .map_err(|e| format!("wpctl konnte nicht gestartet werden: {}", e))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if err.is_empty() {
            format!("wpctl `{}` fehlgeschlagen.", args.join(" "))
        } else {
            err
        });
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PwEndpoint {
    pub id: u64,
    pub description: String,
}

/// Extracts real audio sinks or sources from `pw-dump` JSON without hardcoding device names.
pub(crate) fn parse_pw_dump_endpoints(pw_json: &str, media_class_target: &str) -> Vec<PwEndpoint> {
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(pw_json) else {
        return Vec::new();
    };
    let mut endpoints = Vec::new();
    for obj in items {
        if obj.get("type").and_then(Value::as_str) != Some("PipeWire:Interface:Node") {
            continue;
        }
        let Some(id) = obj.get("id").and_then(Value::as_u64) else {
            continue;
        };
        let props = obj.get("info").and_then(|i| i.get("props"));
        let Some(props) = props else { continue };
        if props.get("media.class").and_then(Value::as_str) != Some(media_class_target) {
            continue;
        }
        let name = props.get("node.name").and_then(Value::as_str).unwrap_or("");
        if name.starts_with("balonix_") || name.contains("Dummy") {
            continue;
        }
        let desc = props
            .get("node.description")
            .or_else(|| props.get("node.nick"))
            .or_else(|| props.get("node.name"))
            .and_then(Value::as_str)
            .unwrap_or("Audiogerät")
            .trim()
            .to_string();
        endpoints.push(PwEndpoint {
            id,
            description: desc,
        });
    }
    endpoints.sort_by_key(|e| e.id);
    endpoints
}

fn parse_wpctl_inspect_id(inspect_out: &str) -> Option<u64> {
    for line in inspect_out.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("id ") {
            let num_str = rest.split(',').next()?.trim();
            if let Ok(id) = num_str.parse::<u64>() {
                return Some(id);
            }
        }
    }
    None
}

/// Wählt das nächste PipeWire-Gerät; bei unbekanntem aktuellem Gerät wird
/// das **erste** Gerät gewählt (statt es durch `unwrap_or(0) + 1` zu überspringen).
pub(crate) fn pick_next_pw_endpoint(
    endpoints: &[PwEndpoint],
    current_id: Option<u64>,
) -> Option<&PwEndpoint> {
    if endpoints.is_empty() {
        return None;
    }
    match current_id.and_then(|cid| endpoints.iter().position(|e| e.id == cid)) {
        Some(idx) => Some(&endpoints[(idx + 1) % endpoints.len()]),
        None => Some(&endpoints[0]),
    }
}

fn cycle_pw_default(
    media_class: &str,
    wpctl_alias: &str,
    kind_label: &str,
) -> Result<String, String> {
    let dump_out = Command::new(resolve_system_bin("pw-dump"))
        .output()
        .map_err(|e| format!("pw-dump nicht erreichbar: {}", e))?;
    if !dump_out.status.success() {
        return Err("PipeWire-Geräteliste konnte nicht gelesen werden.".to_string());
    }
    let pw_json = String::from_utf8_lossy(&dump_out.stdout);
    let endpoints = parse_pw_dump_endpoints(&pw_json, media_class);
    if endpoints.is_empty() {
        return Err(format!(
            "Keine aktiven {} in PipeWire gefunden.",
            kind_label
        ));
    }
    if endpoints.len() == 1 {
        return Ok(format!(
            "ℹ️ Nur ein {} verfügbar: **{}**.",
            kind_label, endpoints[0].description
        ));
    }

    let current_id = run_wpctl(&["inspect", wpctl_alias])
        .ok()
        .and_then(|txt| parse_wpctl_inspect_id(&txt));

    let next = pick_next_pw_endpoint(&endpoints, current_id)
        .ok_or_else(|| format!("Keine aktiven {} in PipeWire gefunden.", kind_label))?;

    run_wpctl(&["set-default", &next.id.to_string()])?;
    Ok(format!(
        "✓ {} gewechselt auf **{}**.",
        kind_label, next.description
    ))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PwActiveStreams {
    pub playback: Vec<String>,
    pub capture_mic: Vec<String>,
    pub capture_video: Vec<String>,
}

/// Parses currently running PipeWire audio/video streams from `pw-dump` JSON.
pub(crate) fn parse_pw_dump_active_streams(pw_json: &str) -> PwActiveStreams {
    let mut out = PwActiveStreams {
        playback: Vec::new(),
        capture_mic: Vec::new(),
        capture_video: Vec::new(),
    };
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(pw_json) else {
        return out;
    };
    for obj in items {
        if obj.get("type").and_then(Value::as_str) != Some("PipeWire:Interface:Node") {
            continue;
        }
        let Some(info) = obj.get("info") else {
            continue;
        };
        if info.get("state").and_then(Value::as_str) != Some("running") {
            continue;
        }
        let Some(props) = info.get("props") else {
            continue;
        };
        let mclass = props
            .get("media.class")
            .and_then(Value::as_str)
            .unwrap_or("");
        let app = props
            .get("application.name")
            .or_else(|| props.get("node.name"))
            .or_else(|| props.get("node.description"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        if app.is_empty() {
            continue;
        }
        let target = match mclass {
            "Stream/Output/Audio" => &mut out.playback,
            "Stream/Input/Audio" => &mut out.capture_mic,
            "Stream/Input/Video" | "Video/Source" => &mut out.capture_video,
            _ => continue,
        };
        if !target.iter().any(|existing| existing == app) {
            target.push(app.to_string());
        }
    }
    out.playback.sort();
    out.capture_mic.sort();
    out.capture_video.sort();
    out
}

fn format_pw_status_report() -> Result<String, String> {
    let sink_vol = run_wpctl(&["get-volume", "@DEFAULT_AUDIO_SINK@"]).unwrap_or_default();
    let src_vol = run_wpctl(&["get-volume", "@DEFAULT_AUDIO_SOURCE@"]).unwrap_or_default();

    let extract_desc = |alias: &str| -> String {
        run_wpctl(&["inspect", alias])
            .ok()
            .and_then(|txt| {
                txt.lines().find_map(|ln| {
                    if ln.contains("node.description") {
                        ln.split('"').nth(1).map(str::to_string)
                    } else {
                        None
                    }
                })
            })
            .unwrap_or_else(|| "Unbekannt".to_string())
    };

    let sink_name = extract_desc("@DEFAULT_AUDIO_SINK@");
    let src_name = extract_desc("@DEFAULT_AUDIO_SOURCE@");

    let meta_out = Command::new(resolve_system_bin("pw-metadata"))
        .args(["-n", "settings"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
        .unwrap_or_default();

    let mut rate = "48000".to_string();
    let mut quantum = "Auto".to_string();
    for line in meta_out.lines() {
        if line.contains("clock.rate") {
            if let Some(val) = line
                .split("value:'")
                .nth(1)
                .and_then(|s| s.split('\'').next())
            {
                if !val.is_empty() && val != "0" {
                    rate = val.to_string();
                }
            }
        } else if line.contains("clock.force-quantum") || line.contains("clock.quantum") {
            if let Some(val) = line
                .split("value:'")
                .nth(1)
                .and_then(|s| s.split('\'').next())
            {
                if !val.is_empty() && val != "0" {
                    quantum = format!("{} Samples", val);
                }
            }
        }
    }

    Ok(format!(
        "🎧 **PipeWire Live-Status**\n• **Ausgang:** {} (`{}`)\n• **Mikrofon:** {} (`{}`)\n• **Takt / Puffer:** {} Hz · {}",
        sink_name,
        if sink_vol.is_empty() { "?" } else { &sink_vol },
        src_name,
        if src_vol.is_empty() { "?" } else { &src_vol },
        rate,
        quantum,
    ))
}

fn format_pw_active_streams_report() -> Result<String, String> {
    let dump_out = Command::new(resolve_system_bin("pw-dump"))
        .output()
        .map_err(|e| format!("pw-dump nicht erreichbar: {}", e))?;
    if !dump_out.status.success() {
        return Err("PipeWire-Streams konnten nicht gelesen werden.".to_string());
    }
    let streams = parse_pw_dump_active_streams(&String::from_utf8_lossy(&dump_out.stdout));
    let mut lines = Vec::new();
    if !streams.playback.is_empty() {
        lines.push(format!("• **Wiedergabe:** {}", streams.playback.join(", ")));
    }
    if !streams.capture_mic.is_empty() {
        lines.push(format!(
            "• **Mikrofon aktiv:** {}",
            streams.capture_mic.join(", ")
        ));
    }
    if !streams.capture_video.is_empty() {
        lines.push(format!(
            "• **Kamera / Screencast:** {}",
            streams.capture_video.join(", ")
        ));
    }
    if lines.is_empty() {
        Ok(
            "🔇 Aktuell sind keine aktiven Audio-, Mikrofon- oder Video-Streams in PipeWire aktiv."
                .to_string(),
        )
    } else {
        Ok(format!(
            "🎛️ **Aktive PipeWire-Streams**\n{}",
            lines.join("\n")
        ))
    }
}

fn set_pw_quantum(quantum: u32, label: &str) -> Result<String, String> {
    let status = Command::new(resolve_system_bin("pw-metadata"))
        .args([
            "-n",
            "settings",
            "0",
            "clock.force-quantum",
            &quantum.to_string(),
        ])
        .status()
        .map_err(|e| format!("pw-metadata nicht erreichbar: {}", e))?;
    if status.success() {
        Ok(format!("✓ PipeWire Puffer auf **{}** gestellt.", label))
    } else {
        Err("PipeWire Quantum konnte nicht geändert werden.".to_string())
    }
}

/// Formats open Niri windows grouped by output from `niri msg -j windows` & `workspaces`.
pub(crate) fn format_niri_windows_summary(windows_json: &str, workspaces_json: &str) -> String {
    let windows: Vec<Value> = serde_json::from_str(windows_json).unwrap_or_default();
    if windows.is_empty() {
        return "🪟 Aktuell sind keine Fenster im Niri-Compositor geöffnet.".to_string();
    }
    let workspaces: Vec<Value> = serde_json::from_str(workspaces_json).unwrap_or_default();
    let mut ws_output: BTreeMap<u64, String> = BTreeMap::new();
    for ws in &workspaces {
        if let (Some(id), Some(out)) = (
            ws.get("id").and_then(Value::as_u64),
            ws.get("output").and_then(Value::as_str),
        ) {
            ws_output.insert(id, out.to_string());
        }
    }

    let mut by_output: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for w in &windows {
        let out = w
            .get("workspace_id")
            .and_then(Value::as_u64)
            .and_then(|wid| ws_output.get(&wid))
            .cloned()
            .unwrap_or_else(|| "Desktop".to_string());
        let app = w.get("app_id").and_then(Value::as_str).unwrap_or("");
        let title = w.get("title").and_then(Value::as_str).unwrap_or("");
        let focused_mark = if w.get("is_focused").and_then(Value::as_bool) == Some(true) {
            " (aktiv)"
        } else {
            ""
        };
        let label = if !app.is_empty() && !title.is_empty() && title != app {
            let short_title: String = title.chars().take(42).collect();
            format!("`{}` — {}{}", app, short_title, focused_mark)
        } else if !app.is_empty() {
            format!("`{}`{}", app, focused_mark)
        } else {
            format!("{}{}", title, focused_mark)
        };
        by_output.entry(out).or_default().push(label);
    }

    let mut sections = Vec::new();
    for (out, wins) in by_output {
        sections.push(format!(
            "• **{} ({}):** {}",
            out,
            wins.len(),
            wins.join(" · ")
        ));
    }
    format!(
        "🪟 **Offene Wayland-Fenster ({})**\n{}",
        windows.len(),
        sections.join("\n")
    )
}

fn execute_list_windows() -> Result<String, String> {
    let niri_bin = resolve_system_bin("niri");
    let wins = Command::new(&niri_bin)
        .args(["msg", "-j", "windows"])
        .output()
        .map_err(|e| format!("niri msg windows fehlgeschlagen: {}", e))?;
    if !wins.status.success() {
        return Err("Niri-Fensterliste konnte nicht über IPC abgefragt werden.".to_string());
    }
    let ws = Command::new(&niri_bin)
        .args(["msg", "-j", "workspaces"])
        .output()
        .ok()
        .filter(|o| o.status.success());
    let wins_str = String::from_utf8_lossy(&wins.stdout);
    let ws_str = ws
        .as_ref()
        .map(|o| String::from_utf8_lossy(&o.stdout))
        .unwrap_or_default();
    Ok(format_niri_windows_summary(&wins_str, &ws_str))
}

fn execute_playerctl(cmd: &str, ok_msg: &str) -> Result<String, String> {
    let status = Command::new(resolve_system_bin("playerctl"))
        .arg(cmd)
        .status()
        .map_err(|e| format!("playerctl nicht erreichbar: {}", e))?;
    if status.success() {
        Ok(format!("✓ {}", ok_msg))
    } else {
        Err("Kein aktiver Medienplayer (MPRIS) gefunden.".to_string())
    }
}

fn execute_now_playing() -> Result<String, String> {
    let out = Command::new(resolve_system_bin("playerctl"))
        .args([
            "metadata",
            "--format",
            "{{status}}|{{playerName}}|{{artist}}|{{title}}",
        ])
        .output()
        .map_err(|e| format!("playerctl nicht erreichbar: {}", e))?;
    if !out.status.success() {
        return Ok("🎵 Aktuell läuft keine Medienwiedergabe.".to_string());
    }
    let raw = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let parts: Vec<&str> = raw.splitn(4, '|').collect();
    if parts.len() < 4 {
        return Ok("🎵 Aktuell läuft keine Medienwiedergabe.".to_string());
    }
    let (status, player, artist, title) = (parts[0], parts[1], parts[2].trim(), parts[3].trim());
    let icon = if status.eq_ignore_ascii_case("playing") {
        "▶"
    } else {
        "⏸"
    };
    if !artist.is_empty() && !title.is_empty() {
        Ok(format!(
            "🎵 {} **{}** — {} (`{}`)",
            icon, title, artist, player
        ))
    } else if !title.is_empty() {
        Ok(format!("🎵 {} **{}** (`{}`)", icon, title, player))
    } else {
        Ok(format!("🎵 {} Medienplayer `{}` aktiv.", icon, player))
    }
}

/// Executes a structured [`VectorOsSpec`] natively in Rust (0 LLM tokens).
pub fn execute_vector_os_action(
    spec: &VectorOsSpec,
    focused: Option<&FocusedWindowContext>,
) -> Result<String, String> {
    let focus_label = focused
        .map(|f| {
            if !f.app_id.is_empty() {
                f.app_id.as_str()
            } else {
                f.title.as_str()
            }
        })
        .unwrap_or("aktives Fenster");

    match spec.id {
        // ── Niri / Wayland ─────────────────────────────────────────────────
        "niri.overview_toggle" => {
            run_niri_action(&["toggle-overview"], "Niri-Übersicht umgeschaltet.")
        }
        "niri.floating_toggle" => {
            // Zustandsbewusst statt blind togglen (Audit-Befund): gewünschten
            // Zustand aus dem aktuellen Fensterzustand ableiten und idempotent setzen.
            let state = niri_focused_window_state().ok_or_else(|| {
                "Niri-Zustand nicht lesbar (kein fokussiertes Fenster?) – nichts ausgeführt."
                    .to_string()
            })?;
            set_niri_floating(!state.is_floating)
        }
        "niri.floating_on" => set_niri_floating(true),
        "niri.floating_off" => set_niri_floating(false),
        "niri.tabbed_toggle" => run_niri_action(
            &["toggle-column-tabbed-display"],
            "Spalten-Ansicht (Tabbed / Normal) umgeschaltet.",
        ),
        "niri.fullscreen_toggle" => {
            // Zustandsbewusst statt blind togglen (Audit-Befund): "vollbild an"
            // darf ein bereits aktives Vollbild nicht wieder ausschalten.
            let state = niri_focused_window_state().ok_or_else(|| {
                "Niri-Zustand nicht lesbar (kein fokussiertes Fenster?) – nichts ausgeführt."
                    .to_string()
            })?;
            set_niri_fullscreen(!state.is_fullscreen())
        }
        "niri.fullscreen_on" => set_niri_fullscreen(true),
        "niri.fullscreen_off" => set_niri_fullscreen(false),
        "niri.windowed_fullscreen_toggle" => run_niri_action(
            &["toggle-windowed-fullscreen"],
            &format!("Fenster-Vollbild für »{}« umgeschaltet.", focus_label),
        ),
        "niri.maximize_column" => run_niri_action(
            &["maximize-column"],
            "Aktuelle Spalte maximiert / zurückgesetzt.",
        ),
        "niri.expand_column_available" => run_niri_action(
            &["expand-column-to-available-width"],
            "Spalte auf verfügbaren Platz ausgedehnt.",
        ),
        "niri.center_column" => run_niri_action(&["center-column"], "Spalte zentriert."),
        "niri.center_visible_columns" => {
            run_niri_action(&["center-visible-columns"], "Sichtbare Spalten zentriert.")
        }
        "niri.switch_preset_width" => run_niri_action(
            &["switch-preset-column-width"],
            "Nächste vordefinierte Spaltenbreite gewählt.",
        ),
        "niri.column_wider" => {
            run_niri_action(&["set-column-width", "+15%"], "Spalte um 15 % verbreitert.")
        }
        "niri.column_narrower" => run_niri_action(
            &["set-column-width", "-15%"],
            "Spalte um 15 % verschmälert.",
        ),
        "niri.column_half" => run_niri_action(
            &["set-column-width", "50%"],
            "Spalte auf 50 % Breite gesetzt.",
        ),
        "niri.consume_window" => run_niri_action(
            &["consume-window-into-column"],
            "Nachbarfenster in die Spalte gestapelt.",
        ),
        "niri.expel_window" => run_niri_action(
            &["expel-window-from-column"],
            "Fenster als eigene Spalte herausgelöst.",
        ),
        "niri.move_column_left" => {
            run_niri_action(&["move-column-left"], "Spalte nach links verschoben.")
        }
        "niri.move_column_right" => {
            run_niri_action(&["move-column-right"], "Spalte nach rechts verschoben.")
        }
        "niri.move_column_first" => run_niri_action(
            &["move-column-to-first"],
            "Spalte ganz nach links verschoben.",
        ),
        "niri.move_column_last" => run_niri_action(
            &["move-column-to-last"],
            "Spalte ganz nach rechts verschoben.",
        ),
        "niri.focus_column_left" => {
            run_niri_action(&["focus-column-left"], "Fokus auf linke Spalte gewechselt.")
        }
        "niri.focus_column_right" => run_niri_action(
            &["focus-column-right"],
            "Fokus auf rechte Spalte gewechselt.",
        ),
        "niri.focus_window_previous" => run_niri_action(
            &["focus-window-previous"],
            "Zum vorherigen Fenster gewechselt.",
        ),
        "niri.workspace_up" => {
            run_niri_action(&["focus-workspace-up"], "Zum Workspace darüber gewechselt.")
        }
        "niri.workspace_down" => run_niri_action(
            &["focus-workspace-down"],
            "Zum Workspace darunter gewechselt.",
        ),
        "niri.workspace_previous" => run_niri_action(
            &["focus-workspace-previous"],
            "Zum vorherigen Workspace zurückgewechselt.",
        ),
        "niri.move_window_workspace_up" => run_niri_action(
            &["move-window-to-workspace-up"],
            "Fenster auf den oberen Workspace verschoben.",
        ),
        "niri.move_window_workspace_down" => run_niri_action(
            &["move-window-to-workspace-down"],
            "Fenster auf den unteren Workspace verschoben.",
        ),
        "niri.move_column_monitor_left" => run_niri_action(
            &["move-column-to-monitor-left"],
            "Spalte auf den linken Monitor verschoben.",
        ),
        "niri.move_column_monitor_right" => run_niri_action(
            &["move-column-to-monitor-right"],
            "Spalte auf den rechten Monitor verschoben.",
        ),
        "niri.move_column_monitor_next" => run_niri_action(
            &["move-column-to-monitor-next"],
            "Spalte auf den nächsten Monitor verschoben.",
        ),
        "niri.power_off_monitors" => run_niri_action(
            &["power-off-monitors"],
            "Monitore per Wayland DPMS ausgeschaltet.",
        ),
        "niri.screenshot_area" => run_niri_action(
            &["screenshot"],
            "Interaktive Niri-Screenshot-Auswahl gestartet.",
        ),
        "niri.screenshot_screen" => {
            run_niri_action(&["screenshot-screen"], "Bildschirm-Screenshot aufgenommen.")
        }
        "niri.screenshot_window" => {
            run_niri_action(&["screenshot-window"], "Fenster-Screenshot aufgenommen.")
        }
        "niri.cast_window" => run_niri_action(
            &["set-dynamic-cast-window"],
            &format!("»{}« als Screencast-Ziel gesetzt.", focus_label),
        ),
        "niri.cast_monitor" => run_niri_action(
            &["set-dynamic-cast-monitor"],
            "Aktuellen Monitor als Screencast-Ziel gesetzt.",
        ),
        "niri.cast_clear" => run_niri_action(
            &["clear-dynamic-cast-target"],
            "Dynamisches Screencast-Ziel geleert.",
        ),
        "niri.reload_config" => run_niri_action(
            &["load-config-file"],
            "Niri-Konfiguration live neu geladen.",
        ),
        "shell.reload" => {
            let home = crate::harness::layer8_ipc::HarnessIpcController::resolve_home_dir();
            let script = crate::harness::resolve_balonix_root(&home)
                .join("scripts/desktop_apps/reload_shell.sh");
            if !script.is_file() {
                return Err(format!(
                    "Shell-Reload-Skript nicht gefunden: {}",
                    script.display()
                ));
            }
            let bash_bin = resolve_system_bin("bash");
            let script_str = script.to_string_lossy().to_string();
            run_niri_action(
                &["spawn", "--", &bash_bin, &script_str],
                "AGS4 / Astal Desktop-Shell & Balo-Dienste werden neu geladen.",
            )
        }
        "niri.hotkey_overlay" => run_niri_action(
            &["show-hotkey-overlay"],
            "Niri Tastenkürzel-Übersicht eingeblendet.",
        ),
        "wayland.color_picker" => {
            Command::new(resolve_system_bin("hyprpicker"))
                .arg("-a")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|e| format!("hyprpicker konnte nicht gestartet werden: {}", e))?;
            Ok("✓ Wayland Farbwähler (Pipette) gestartet — gewählte Farbe landet in der Zwischenablage.".to_string())
        }
        "wayland.list_windows" => execute_list_windows(),

        // ── PipeWire Audio ─────────────────────────────────────────────────
        "pw.mic_mute_toggle" => {
            let _ = crate::harness::layer5_safety::desktop_undo::record_for_user(
                "mic",
                "Mikrofon-Stummschaltung",
            );
            run_wpctl(&["set-mute", "@DEFAULT_AUDIO_SOURCE@", "toggle"])?;
            match run_wpctl(&["get-volume", "@DEFAULT_AUDIO_SOURCE@"]) {
                Ok(st) if st.contains("MUTED") => Ok("🔇 Mikrofon stummgeschaltet.".to_string()),
                Ok(_) => Ok("🎙️ Mikrofon wieder aktiv.".to_string()),
                Err(_) => {
                    Ok("✓ Mikrofon-Stummschaltung umgeschaltet (Status nicht lesbar).".to_string())
                }
            }
        }
        "pw.mic_mute_on" => {
            let _ = crate::harness::layer5_safety::desktop_undo::record_for_user(
                "mic",
                "Mikrofon stummgeschaltet",
            );
            run_wpctl(&["set-mute", "@DEFAULT_AUDIO_SOURCE@", "1"])?;
            Ok("🔇 Mikrofon stummgeschaltet.".to_string())
        }
        "pw.mic_unmute" => {
            run_wpctl(&["set-mute", "@DEFAULT_AUDIO_SOURCE@", "0"])?;
            Ok("🎙️ Mikrofon freigeschaltet.".to_string())
        }
        "pw.sink_mute_toggle" => {
            let _ = crate::harness::layer5_safety::desktop_undo::record_for_user(
                "audio",
                "Audio-Ausgabe stumm/aktiv geschaltet",
            );
            run_wpctl(&["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"])?;
            match run_wpctl(&["get-volume", "@DEFAULT_AUDIO_SINK@"]) {
                Ok(st) if st.contains("MUTED") => {
                    Ok("🔇 Audio-Ausgabe stummgeschaltet.".to_string())
                }
                Ok(_) => Ok("🔊 Audio-Ausgabe wieder aktiv.".to_string()),
                Err(_) => Ok("✓ Audio-Ausgabe umgeschaltet (Status nicht lesbar).".to_string()),
            }
        }
        "pw.cycle_sink" => cycle_pw_default("Audio/Sink", "@DEFAULT_AUDIO_SINK@", "Ausgabegerät"),
        "pw.cycle_source" => cycle_pw_default("Audio/Source", "@DEFAULT_AUDIO_SOURCE@", "Mikrofon"),
        "pw.quantum_low_latency" => set_pw_quantum(128, "Studio Low-Latency (128 Samples)"),
        "pw.quantum_auto" => set_pw_quantum(0, "Standard (Auto)"),
        "pw.quantum_high_buffer" => set_pw_quantum(1024, "Stabil-Puffer (1024 Samples)"),
        "pw.status" => format_pw_status_report(),
        "pw.active_streams" => format_pw_active_streams_report(),

        // ── MPRIS Media ────────────────────────────────────────────────────
        "media.play_pause" => {
            execute_playerctl("play-pause", "Wiedergabe umgeschaltet (Play/Pause).")
        }
        "media.next_track" => execute_playerctl("next", "Zum nächsten Titel gesprungen."),
        "media.prev_track" => {
            execute_playerctl("previous", "Zum vorherigen Titel zurückgesprungen.")
        }
        "media.now_playing" => execute_now_playing(),

        // ── Display & System Telemetry ─────────────────────────────────────
        "display.brightness_status" => Ok(
            crate::harness::layer3_perception::PerceptionEngine::format_monitor_brightness_report(),
        ),
        "system.temperatures" => Ok(
            crate::harness::layer3_perception::PerceptionEngine::format_temperature_sensors_report(
            ),
        ),

        _ => Err(format!("Unbekannte Vektor-OS-Aktion: {}", spec.id)),
    }
}
