//! Spatial Niri Window & Workspace Choreography (Talent: spatial_niri)

use crate::harness::layer3_perception::FocusedWindowContext;
use crate::harness::project_graph::ProjectGraphEngine;
use std::path::Path;
use std::process::{Command, Stdio};

/// Niri-Reflex: erkennt Fenster-/Spalten-Anweisungen ohne Modell.
///
/// Gehört zum Talent, nicht in den Router (R-01): Die Begriffe beschreiben
/// genau die Fähigkeiten, die `execute_spatial_niri` ausführt. Übergangslösung
/// nach `AGENTS.md` §11.3, bis die semantische Stufe sie ersetzt (ADR-0015).
pub fn is_spatial_reflex(q_lower: &str, is_question: bool) -> bool {
    if is_question {
        return false;
    }
    let frames = ["fenster", "spalte"];
    let actions = [
        "breiter",
        "schmaler",
        "halb",
        "vollbild",
        "workspace",
        "zentrier",
    ];
    frames.iter().any(|w| q_lower.contains(w)) && actions.iter().any(|w| q_lower.contains(w))
}

fn map_structured_window_op(op: &str) -> Option<Vec<&'static str>> {
    match op {
        "move_right" | "move-right" | "move_column_right" | "move-column-right" => {
            Some(vec!["msg", "action", "move-column-right"])
        }
        "move_left" | "move-left" | "move_column_left" | "move-column-left" => {
            Some(vec!["msg", "action", "move-column-left"])
        }
        "move_first" | "move-first" | "move_column_to_first" | "move-column-to-first" => {
            Some(vec!["msg", "action", "move-column-to-first"])
        }
        "move_last" | "move-last" | "move_column_to_last" | "move-column-to-last" => {
            Some(vec!["msg", "action", "move-column-to-last"])
        }
        "focus_right" | "focus-right" | "focus_column_right" | "focus-column-right" => {
            Some(vec!["msg", "action", "focus-column-right"])
        }
        "focus_left" | "focus-left" | "focus_column_left" | "focus-column-left" => {
            Some(vec!["msg", "action", "focus-column-left"])
        }
        "fullscreen" | "fullscreen-window" => Some(vec!["msg", "action", "fullscreen-window"]),
        "maximize" | "maximize-column" => Some(vec!["msg", "action", "maximize-column"]),
        "center" | "center-column" => Some(vec!["msg", "action", "center-column"]),
        "wider" => Some(vec!["msg", "action", "set-column-width", "+15%"]),
        "narrower" => Some(vec!["msg", "action", "set-column-width", "-15%"]),
        "half" => Some(vec!["msg", "action", "set-column-width", "50%"]),
        "workspace_1" | "workspace-1" => {
            Some(vec!["msg", "action", "move-column-to-workspace", "1"])
        }
        "workspace_2" | "workspace-2" => {
            Some(vec!["msg", "action", "move-column-to-workspace", "2"])
        }
        "workspace_3" | "workspace-3" => {
            Some(vec!["msg", "action", "move-column-to-workspace", "3"])
        }
        _ => None,
    }
}

/// Parst `[ACTION:window <op> [app_name]]` oder einen direkten Raum-Befehl.
pub(crate) fn parse_spatial_window_command(
    query: &str,
) -> Option<(Vec<&'static str>, Option<String>)> {
    let trimmed = query.trim();
    let unwrapped = if trimmed
        .get(..8)
        .is_some_and(|p| p.eq_ignore_ascii_case("[action:"))
        && trimmed.ends_with(']')
    {
        trimmed.get(8..trimmed.len() - 1).unwrap_or("").trim()
    } else {
        trimmed
    };
    let after_prefix = if unwrapped
        .get(..6)
        .is_some_and(|p| p.eq_ignore_ascii_case("window"))
    {
        let rest = unwrapped.get(6..).unwrap_or("");
        if rest.is_empty() || rest.starts_with(char::is_whitespace) {
            rest.trim()
        } else {
            unwrapped
        }
    } else {
        unwrapped
    };

    if after_prefix.is_empty() {
        return None;
    }

    let mut parts = after_prefix.splitn(2, char::is_whitespace);
    let op = parts.next().unwrap_or("").trim().to_lowercase();
    let target = parts
        .next()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    if let Some(args) = map_structured_window_op(&op) {
        return Some((args, target));
    }

    let q = after_prefix.to_lowercase();
    let args = if q.contains("vollbild") || q.contains("fullscreen") {
        vec!["msg", "action", "fullscreen-window"]
    } else if q.contains("maximiere") || q.contains("maximize") {
        vec!["msg", "action", "maximize-column"]
    } else if q.contains("zentrier") || q.contains("center") {
        vec!["msg", "action", "center-column"]
    } else if q.contains("breiter") || q.contains("größer") || q.contains("wider") {
        vec!["msg", "action", "set-column-width", "+15%"]
    } else if q.contains("schmaler") || q.contains("kleiner") || q.contains("narrower") {
        vec!["msg", "action", "set-column-width", "-15%"]
    } else if q.contains("halb") || q.contains("50%") {
        vec!["msg", "action", "set-column-width", "50%"]
    } else if q.contains("workspace 2") || q.contains("arbeitsfläche 2") {
        vec!["msg", "action", "move-column-to-workspace", "2"]
    } else if q.contains("workspace 1") || q.contains("arbeitsfläche 1") {
        vec!["msg", "action", "move-column-to-workspace", "1"]
    } else if q.contains("workspace 3") || q.contains("arbeitsfläche 3") {
        vec!["msg", "action", "move-column-to-workspace", "3"]
    } else if q == "rechts" || q == "spalte rechts" || q == "fokus rechts" || q == "nach rechts" {
        vec!["msg", "action", "focus-column-right"]
    } else if q == "links" || q == "spalte links" || q == "fokus links" || q == "nach links" {
        vec!["msg", "action", "focus-column-left"]
    } else {
        return None;
    };

    Some((args, None))
}

fn resolve_target_window(target_query: &str) -> Result<(u64, String), String> {
    let windows = super::apps::list_niri_windows();
    if windows.is_empty() {
        return Err("Keine offenen Fenster im Niri-Compositor gefunden.".to_string());
    }

    let mut matches = super::apps::match_app_windows(&windows, target_query);
    if matches.is_empty() {
        matches = super::apps_desktop::resolve_open_windows_via_desktop(&windows, target_query);
    }
    if let Some((id, _, app_id)) = matches.into_iter().next() {
        let label = if app_id.is_empty() {
            target_query.to_string()
        } else {
            app_id
        };
        return Ok((id, label));
    }

    // Fallback: match against window title when all query tokens appear in the title.
    let q_tokens: Vec<String> = target_query
        .to_lowercase()
        .split(|c: char| c.is_whitespace() || c == '-' || c == '_')
        .filter(|t| !t.is_empty())
        .map(str::to_string)
        .collect();
    if !q_tokens.is_empty() {
        for w in &windows {
            let title = w.get("title").and_then(|v| v.as_str()).unwrap_or("");
            let title_low = title.to_lowercase();
            if q_tokens.iter().all(|t| title_low.contains(t)) {
                if let Some(id) = w.get("id").and_then(|v| v.as_u64()) {
                    let app_id = w.get("app_id").and_then(|v| v.as_str()).unwrap_or("");
                    let label = if !app_id.is_empty() {
                        app_id.to_string()
                    } else {
                        title.to_string()
                    };
                    return Ok((id, label));
                }
            }
        }
    }

    Err(format!(
        "Kein offenes Fenster für »{}« gefunden.",
        target_query
    ))
}

/// Execute `SpatialNiriTalent` immediately (Zone Green) via Niri IPC.
pub fn execute_spatial_niri(
    query: &str,
    focused: Option<&FocusedWindowContext>,
) -> Result<String, String> {
    let (action_args, target_opt) = parse_spatial_window_command(query)
        .ok_or_else(|| "Unbekannte Niri-Raumaktion.".to_string())?;

    let target_label = if let Some(target_query) = target_opt {
        let (win_id, label) = resolve_target_window(&target_query)?;
        let focus_status = Command::new("niri")
            .args(["msg", "action", "focus-window", "--id", &win_id.to_string()])
            .status()
            .map_err(|e| e.to_string())?;
        if !focus_status.success() {
            return Err(format!(
                "Fenster »{}« konnte nicht über Niri IPC fokussiert werden.",
                label
            ));
        }
        label
    } else {
        focused
            .map(|f| {
                if !f.app_id.is_empty() {
                    f.app_id.clone()
                } else {
                    f.title.clone()
                }
            })
            .unwrap_or_else(|| "aktives Fenster".to_string())
    };

    let status = Command::new("niri")
        .args(&action_args)
        .status()
        .map_err(|e| e.to_string())?;

    if status.success() {
        Ok(format!(
            "Niri-Raumaktion auf »{}« sofort ausgeführt.",
            target_label
        ))
    } else {
        Err("Niri IPC konnte die Aktion nicht ausführen.".to_string())
    }
}

/// Dynamically arrange two open Niri windows side-by-side (50% left, 50% right)
/// on the active/primary monitor using native Niri IPC without any hardcoding.
pub fn execute_arrange_windows(left_query: &str, right_query: &str) -> Result<String, String> {
    let left_q = left_query.trim().to_lowercase();
    let right_q = right_query.trim().to_lowercase();

    if left_q.is_empty() || right_q.is_empty() {
        return Err("Bitte gib zwei Fenster oder Anwendungen an (z.B. 'antigravity links und zen browser rechts').".to_string());
    }

    // 1. Fetch live open windows from Niri IPC
    let out_windows = Command::new("niri")
        .args(["msg", "-j", "windows"])
        .output()
        .map_err(|e| format!("Fehler beim Abrufen der Niri-Fenster: {}", e))?;

    if !out_windows.status.success() {
        return Err("Niri-Fenster konnten nicht über IPC abgefragt werden.".to_string());
    }

    let windows: Vec<serde_json::Value> = serde_json::from_slice(&out_windows.stdout)
        .map_err(|e| format!("Fehler beim Parsen der Niri-Fenster-JSON: {}", e))?;

    if windows.is_empty() {
        return Err("Keine offenen Fenster im Niri-Compositor gefunden.".to_string());
    }

    // 2. Fetch live focused output from Niri IPC (kein hartcodierter Port-Fallback)
    let out_focused_output = Command::new("niri")
        .args(["msg", "-j", "focused-output"])
        .output()
        .map_err(|e| format!("Fehler beim Abrufen des aktiven Monitors: {e}"))?;
    if !out_focused_output.status.success() {
        return Err("Aktiver Monitor konnte nicht über Niri IPC ermittelt werden.".to_string());
    }
    let active_output = serde_json::from_slice::<serde_json::Value>(&out_focused_output.stdout)
        .ok()
        .and_then(|val| val.get("name").and_then(|v| v.as_str()).map(str::to_string))
        .ok_or_else(|| "Aktiver Monitorname fehlt in Niri-IPC-Antwort.".to_string())?;

    // Helper to match an app query against open windows (app_id or title)
    let find_window = |query: &str| -> Option<(u64, String, String)> {
        let q_tokens: Vec<&str> = query.split_whitespace().collect();
        let mut best_match: Option<(u64, String, String)> = None;

        for w in &windows {
            let Some(id) = w.get("id").and_then(|v| v.as_u64()) else {
                continue;
            };
            let app_id = w
                .get("app_id")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let title = w
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();

            let app_id_low = app_id.to_lowercase();
            let title_low = title.to_lowercase();

            // Direct exact or substring match
            let matches_all_tokens = q_tokens.iter().all(|t| {
                let token = t.trim();
                if token.is_empty() {
                    return true;
                }
                app_id_low.contains(token) || title_low.contains(token)
            });

            if matches_all_tokens {
                return Some((id, app_id, title));
            }

            // Fallback: match any significant token (> 3 chars)
            let matches_any = q_tokens.iter().any(|t| {
                let token = t.trim();
                token.len() >= 4 && (app_id_low.contains(token) || title_low.contains(token))
            });

            if matches_any && best_match.is_none() {
                best_match = Some((id, app_id, title));
            }
        }

        best_match.or_else(|| {
            super::apps_desktop::resolve_open_windows_via_desktop(&windows, query)
                .into_iter()
                .next()
                .map(|(id, _, app_id)| (id, app_id, String::new()))
        })
    };

    let left_win = find_window(&left_q);
    let right_win = find_window(&right_q);

    let (left_id, left_label) = match left_win {
        Some((id, app, title)) => {
            let lbl = if !app.is_empty() { app } else { title };
            (id, lbl)
        }
        None => {
            return Err(format!(
                "Fenster für linke Seite »{}« nicht unter den geöffneten Fenstern gefunden.",
                left_query
            ));
        }
    };

    let (right_id, right_label) = match right_win {
        Some((id, app, title)) => {
            let lbl = if !app.is_empty() { app } else { title };
            (id, lbl)
        }
        None => {
            return Err(format!(
                "Fenster für rechte Seite »{}« nicht unter den geöffneten Fenstern gefunden.",
                right_query
            ));
        }
    };

    if left_id == right_id {
        return Err("Linkes und rechtes Fenster müssen unterschiedlich sein.".to_string());
    }

    let run_niri = |args: &[&str]| -> Result<(), String> {
        let status = Command::new("niri")
            .args(args)
            .status()
            .map_err(|e| format!("Niri IPC `{}` fehlgeschlagen: {e}", args.join(" ")))?;
        if !status.success() {
            return Err(format!(
                "Niri IPC `{}` meldete Fehler ({status}).",
                args.join(" ")
            ));
        }
        Ok(())
    };

    let left_id_str = left_id.to_string();
    let right_id_str = right_id.to_string();

    // 3. Move both windows to the target active output
    run_niri(&[
        "msg",
        "action",
        "move-window-to-monitor",
        "--id",
        &left_id_str,
        &active_output,
    ])?;
    run_niri(&[
        "msg",
        "action",
        "move-window-to-monitor",
        "--id",
        &right_id_str,
        &active_output,
    ])?;

    // 4. Position Left Window at Column 1 and width 50%
    run_niri(&["msg", "action", "focus-window", "--id", &left_id_str])?;
    run_niri(&["msg", "action", "move-column-to-index", "1"])?;
    run_niri(&["msg", "action", "set-column-width", "50%"])?;

    // 5. Position Right Window at Column 2 and width 50%
    run_niri(&["msg", "action", "focus-window", "--id", &right_id_str])?;
    run_niri(&["msg", "action", "move-column-to-index", "2"])?;
    run_niri(&["msg", "action", "set-column-width", "50%"])?;

    // 6. Return focus to left window
    run_niri(&["msg", "action", "focus-window", "--id", &left_id_str])?;

    Ok(format!(
        "✓ Fenster nebeneinander arrangiert (50/50 auf {}):\n• Links (Spalte 1): **{}**\n• Rechts (Spalte 2): **{}**",
        active_output, left_label, right_label
    ))
}

/// Spawns and arranges multi-artifact spatial columns in Niri (M3.2).
/// Supports 3-column studio layouts (e.g. 30% reference left, 50% editor center, 20% terminal right)
/// and queries the local Project-Graph if a single project target was specified.
pub fn execute_spatial_workspace(home_dir: &str, query: &str) -> Result<String, String> {
    let q = query.trim();
    let q_lower = q.to_lowercase();

    if q_lower.starts_with("project_graph")
        || q_lower.starts_with("flow")
        || q_lower.starts_with("immune")
        || q_lower.starts_with("install")
        || q_lower.starts_with("search")
        || q_lower.starts_with("theme")
        || q_lower.starts_with("volume")
        || q_lower.starts_with("brightness")
        || q_lower.starts_with("nightlight")
        || q_lower.starts_with("spotify")
        || q_lower.starts_with("media")
    {
        return Err("Keine räumliche Layout-Aktion.".to_string());
    }

    let stripped = if let Some(rest) = q_lower.strip_prefix("spatial_workspace ") {
        rest.trim()
    } else if let Some(rest) = q_lower.strip_prefix("[action:spatial_workspace ") {
        rest.trim_end_matches(']').trim()
    } else if q_lower.starts_with("3col")
        || q_lower.starts_with("2col")
        || q_lower.starts_with("studio")
        || q_lower.starts_with("3spalten")
        || q_lower.starts_with("2spalten")
        || q_lower.contains("3 spalten")
        || q_lower.contains("2 spalten")
        || q_lower.starts_with("reading")
        || (q_lower.contains("layout")
            && (q_lower.contains("links")
                || q_lower.contains("mitte")
                || q_lower.contains("rechts")))
        || (q_lower.contains("arbeitsbereich")
            && (q_lower.contains("aufteilen") || q_lower.contains("arrangier")))
        || (q_lower.contains("spalten") && q_lower.contains("arrangier"))
    {
        q
    } else {
        return Err("Keine räumliche Layout-Aktion.".to_string());
    };

    let tokens: Vec<&str> = stripped.split_whitespace().collect();
    if tokens.is_empty() {
        return Err("Keine Parameter für räumliches Layout angegeben.".to_string());
    }

    let mut proportions = vec!["30%", "50%", "20%"];
    let mut artifacts: Vec<String> = Vec::new();

    // 1. Check for positional tokens (e.g. "ref.pdf links, project mitte, ghostty rechts")
    let clean_tokens: Vec<String> = stripped
        .split(|c: char| c == ',' || c == ':' || c == ';' || c.is_whitespace())
        .filter(|s| !s.is_empty())
        .map(|s| s.trim().to_string())
        .collect();

    let mut left_item: Option<String> = None;
    let mut center_item: Option<String> = None;
    let mut right_item: Option<String> = None;

    for i in 0..clean_tokens.len() {
        let tok = clean_tokens[i].to_lowercase();
        if (tok == "links" || tok == "left") && i > 0 {
            left_item = Some(clean_tokens[i - 1].clone());
        } else if (tok == "mitte" || tok == "center") && i > 0 {
            center_item = Some(clean_tokens[i - 1].clone());
        } else if (tok == "rechts" || tok == "right") && i > 0 {
            right_item = Some(clean_tokens[i - 1].clone());
        }
    }

    if left_item.is_some() || center_item.is_some() || right_item.is_some() {
        if let Some(l) = left_item {
            artifacts.push(l);
        }
        if let Some(c) = center_item {
            artifacts.push(c);
        }
        if let Some(r) = right_item {
            artifacts.push(r);
        }
        if artifacts.len() == 2 {
            proportions = vec!["40%", "60%"];
        } else if artifacts.len() == 3 {
            proportions = vec!["30%", "50%", "20%"];
        }
    } else {
        // 2. Structured CLI or tool-call mode
        let mut start_idx = 0;
        if tokens[0] == "3col" || tokens[0] == "studio" || tokens[0] == "3spalten" {
            proportions = vec!["30%", "50%", "20%"];
            start_idx = 1;
        } else if tokens[0] == "2col"
            || tokens[0] == "dual"
            || tokens[0] == "half"
            || tokens[0] == "2spalten"
        {
            proportions = vec!["50%", "50%"];
            start_idx = 1;
        } else if tokens[0] == "reading" {
            proportions = vec!["35%", "65%"];
            start_idx = 1;
        } else if tokens[0].contains('%') {
            let mut pct_tokens = Vec::new();
            while start_idx < tokens.len() && tokens[start_idx].contains('%') {
                pct_tokens.push(tokens[start_idx]);
                start_idx += 1;
            }
            if !pct_tokens.is_empty() {
                proportions = pct_tokens;
            }
        }

        for &t in &tokens[start_idx..] {
            artifacts.push(t.to_string());
        }
    }

    // If only 1 artifact given, check if it's a project in the ProjectGraph
    if artifacts.len() == 1 {
        let target = &artifacts[0];
        if let Some(bundle) = ProjectGraphEngine::get_workspace_bundle(home_dir, target) {
            artifacts.clear();
            if !bundle.layout_recommendation.left.is_empty() {
                artifacts.push(bundle.layout_recommendation.left);
            }
            if !bundle.layout_recommendation.center.is_empty() {
                artifacts.push(bundle.layout_recommendation.center);
            }
            if !bundle.layout_recommendation.right.is_empty() {
                artifacts.push(bundle.layout_recommendation.right);
            }
            if artifacts.len() == 2 {
                proportions = vec!["40%", "60%"];
            } else if artifacts.len() == 3 {
                proportions = vec!["30%", "50%", "20%"];
            }
        }
    }

    if artifacts.is_empty() {
        return Err("Keine Artefakte oder Dokumente für das Layout gefunden.".to_string());
    }

    let mut spawned_labels = Vec::new();
    let mut width_failures = Vec::new();
    for (idx, art) in artifacts.iter().enumerate() {
        let width = proportions.get(idx).unwrap_or(&"50%");
        spawn_single_artifact(art);
        std::thread::sleep(std::time::Duration::from_millis(60));
        let ok = Command::new("niri")
            .args(["msg", "action", "set-column-width", width])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !ok {
            width_failures.push(format!("Spalte {} ({width})", idx + 1));
        }
        spawned_labels.push(format!("Spalte {}: »{}« ({})", idx + 1, art, width));
    }

    let art_refs: Vec<&str> = artifacts.iter().map(|s| s.as_str()).collect();
    let _ = ProjectGraphEngine::record_co_occurrence(home_dir, &art_refs);

    let mut summary = format!(
        "✓ Räumliches Niri-Studio-Layout arrangiert ({} Spalten):\n• {}",
        artifacts.len(),
        spawned_labels.join("\n• ")
    );
    if !width_failures.is_empty() {
        summary.push_str(&format!(
            "\n⚠ Spaltenbreite konnte nicht gesetzt werden für: {}",
            width_failures.join(", ")
        ));
    }
    Ok(summary)
}

pub(crate) fn spawn_single_artifact(art: &str) {
    let p = Path::new(art);
    let ext = p
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();

    if p.is_dir() {
        let dir_arg = format!("--working-directory={}", art);
        let _ = Command::new("niri")
            .args(["msg", "action", "spawn", "--", "ghostty", &dir_arg])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        return;
    }

    let (cmd, args) = match ext.as_str() {
        "pdf" => ("zathura", vec!["--", art]),
        "png" | "jpg" | "jpeg" | "svg" | "webp" => ("xdg-open", vec![art]),
        _ => {
            if p.is_file() {
                ("xdg-open", vec![art])
            } else {
                (art, vec![])
            }
        }
    };

    let mut niri_args = vec!["msg", "action", "spawn", "--", cmd];
    niri_args.extend(args);

    let _ = Command::new("niri")
        .args(&niri_args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

#[cfg(test)]
mod tests {
    use super::parse_spatial_window_command;

    #[test]
    fn parses_structured_window_move_with_and_without_target() {
        let (args, target) = parse_spatial_window_command("window move_right org.example.Settings")
            .expect("should parse move_right with target");
        assert_eq!(args, vec!["msg", "action", "move-column-right"]);
        assert_eq!(target.as_deref(), Some("org.example.Settings"));

        let (args2, target2) = parse_spatial_window_command("[ACTION:window move_left]")
            .expect("should parse bracketed move_left");
        assert_eq!(args2, vec!["msg", "action", "move-column-left"]);
        assert_eq!(target2, None);
    }

    #[test]
    fn preserves_natural_language_spatial_reflex_commands() {
        let (args, target) = parse_spatial_window_command("mach das fenster breiter")
            .expect("should parse natural width command");
        assert_eq!(args, vec!["msg", "action", "set-column-width", "+15%"]);
        assert_eq!(target, None);

        let (args_narrow, _) = parse_spatial_window_command("mach das fenster schmaler")
            .expect("should parse natural narrower command");
        assert_eq!(
            args_narrow,
            vec!["msg", "action", "set-column-width", "-15%"]
        );

        let (args_half, _) = parse_spatial_window_command("mach das fenster halb")
            .expect("should parse natural half command");
        assert_eq!(args_half, vec!["msg", "action", "set-column-width", "50%"]);

        let (args_focus, target_focus) =
            parse_spatial_window_command("nach rechts").expect("should parse focus right");
        assert_eq!(args_focus, vec!["msg", "action", "focus-column-right"]);
        assert_eq!(target_focus, None);
    }

    #[test]
    fn structured_narrower_narrows_and_multibyte_inputs_never_panic() {
        let (args, _) =
            parse_spatial_window_command("window narrower").expect("should parse narrower");
        assert_eq!(args, vec!["msg", "action", "set-column-width", "-15%"]);

        let (half_args, _) =
            parse_spatial_window_command("window half").expect("should parse half");
        assert_eq!(half_args, vec!["msg", "action", "set-column-width", "50%"]);

        // Mehrbuchstabige UTF-8-Zeichen in den ersten 8 Bytes dürfen keine Slice-Panik auslösen.
        for s in ["äöüßäöüß]", "[äöüßäöüß]", "äöüßwindow", "ßßßßßßßß]"]
        {
            let _ = parse_spatial_window_command(s);
        }
    }
}
