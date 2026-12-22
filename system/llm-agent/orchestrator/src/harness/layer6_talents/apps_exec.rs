//! Execution Layer for Applications, MPRIS & Media Playback Control (extracted from apps.rs)

use std::collections::HashMap;
use std::fs;
use std::process::{Command, Stdio};

use super::apps::{
    clean_llm_parameter, find_user_processes_by_name, is_protected_app_id, is_protected_comm,
    list_niri_windows, match_app_windows, url_encode, AppIntent, AppVerb, MediaVerb,
};
use super::apps_desktop::{
    entry_matches_window, resolve_desktop_entry_for_launch, resolve_desktop_entry_semantic,
    resolve_open_windows_via_desktop, SemanticDesktopMatch,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KillTarget {
    /// PID trägt ausschließlich dieses eine Niri-Fenster und hat ungeschützten `comm` → `SIGTERM`.
    TerminatePid(u32),
    /// PID wird von >1 Fenster geteilt (XWayland / Multi-Window) oder ist geschützt → `close-window --id`.
    CloseWindow(u64),
}

/// Berechnet anhand aller offenen Niri-Fenster (`all_windows`) und der Treffer (`matches`),
/// welche Ziele per `SIGTERM` vs. sanftem `niri close-window --id` beendet werden dürfen (ADR-0014 R4 / F-115).
pub fn plan_kill_targets<F>(
    all_windows: &[serde_json::Value],
    matches: &[(u64, Option<u32>, String)],
    own_pid: u32,
    mut is_pid_comm_protected: F,
) -> Vec<KillTarget>
where
    F: FnMut(u32) -> bool,
{
    let mut pid_window_counts: HashMap<u32, usize> = HashMap::new();
    for w in all_windows {
        if let Some(pid) = w.get("pid").and_then(|v| v.as_u64()).map(|p| p as u32) {
            *pid_window_counts.entry(pid).or_insert(0) += 1;
        }
    }

    let mut targets = Vec::new();
    let mut seen_pids = Vec::new();
    let mut seen_windows = Vec::new();

    for (win_id, win_pid_opt, _) in matches {
        match *win_pid_opt {
            Some(pid) => {
                if pid == own_pid || pid <= 1 {
                    continue;
                }
                let owner_count = pid_window_counts.get(&pid).copied().unwrap_or(0);
                // F-115 / ADR-0014 R4: Sobald eine PID >1 Niri-Fenster trägt (z. B. XWayland
                // oder Multi-Window-Client) oder geschützt ist, NIEMALS die Gesamt-PID killen!
                if owner_count > 1 || is_pid_comm_protected(pid) {
                    if !seen_windows.contains(win_id) {
                        seen_windows.push(*win_id);
                        targets.push(KillTarget::CloseWindow(*win_id));
                    }
                } else if !seen_pids.contains(&pid) {
                    seen_pids.push(pid);
                    targets.push(KillTarget::TerminatePid(pid));
                }
            }
            None => {
                if !seen_windows.contains(win_id) {
                    seen_windows.push(*win_id);
                    targets.push(KillTarget::CloseWindow(*win_id));
                }
            }
        }
    }

    targets
}

/// Extrahiert `(state, starttime)` (Felder 3 und 22) aus `/proc/<pid>/stat`.
/// Nutzt das letzte `')'`, weil `comm` Leerzeichen oder Klammern enthalten kann.
pub(crate) fn parse_proc_stat_state_and_starttime(stat: &str) -> Option<(char, u64)> {
    let close = stat.rfind(')')?;
    let after = stat.get(close + 1..)?.trim_start();
    let mut fields = after.split_whitespace();
    let state = fields.next()?.chars().next()?;
    // Nach `)` ist Feld 3 (`state`) Index 0 → Feld 22 (`starttime`) ist Index 19.
    let starttime = fields.nth(18)?.parse::<u64>().ok()?;
    Some((state, starttime))
}

/// Liest `(state, starttime)` eines lebenden Prozesses aus `/proc/<pid>/stat`.
pub(crate) fn read_proc_state_and_starttime(pid: u32) -> Option<(char, u64)> {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    parse_proc_stat_state_and_starttime(&stat)
}

/// Liest die Startzeit (`starttime`, jiffies seit Boot) eines Prozesses für PID-Reuse-Schutz.
pub(crate) fn read_proc_starttime(pid: u32) -> Option<u64> {
    read_proc_state_and_starttime(pid)
        .filter(|(state, _)| *state != 'Z')
        .map(|(_, starttime)| starttime)
}

/// Fail-closed `comm`-Prüfung (INV-I04): ein Lesefehler gilt als geschützt.
pub(crate) fn is_pid_comm_protected_fail_closed(pid: u32) -> bool {
    fs::read_to_string(format!("/proc/{pid}/comm"))
        .map(|comm| is_protected_comm(&comm))
        .unwrap_or(true)
}

/// Prüft unmittelbar vor einem Signal, dass dieselbe PID-Instanz noch läuft und ungeschützt ist (INV-I03/I04).
pub(crate) fn verify_pid_before_signal(
    pid: u32,
    expected_starttime: u64,
    actual_starttime: Option<u64>,
    comm_protected: bool,
) -> bool {
    pid > 1 && actual_starttime == Some(expected_starttime) && !comm_protected
}

/// Prüft im fensterlosen `/proc`-Fallback, ob eine PID sicher per `SIGTERM` beendet werden darf.
fn is_fallback_pid_safe(all_windows: &[serde_json::Value], pid: u32, own_pid: u32) -> bool {
    if pid == own_pid || pid <= 1 {
        return false;
    }
    let window_refs: Vec<&str> = all_windows
        .iter()
        .filter(|w| w.get("pid").and_then(|v| v.as_u64()).map(|p| p as u32) == Some(pid))
        .filter_map(|w| w.get("app_id").and_then(|v| v.as_str()))
        .collect();
    if window_refs.len() > 1 || window_refs.iter().any(|id| is_protected_app_id(id)) {
        return false;
    }
    !is_pid_comm_protected_fail_closed(pid)
}

fn close_niri_window(win_id: u64) -> bool {
    Command::new("niri")
        .args(["msg", "action", "close-window", "--id", &win_id.to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Führt einen vorab geparsten [`AppIntent`] aus (ADR-0015 Schritt 5).
pub fn execute_app_intent(intent: &AppIntent) -> Result<String, String> {
    match intent {
        AppIntent::Media(verb) => execute_media_verb(*verb),
        AppIntent::SpotifySearch { query } => execute_spotify_query(query),
        AppIntent::Control { verb, app_name } => execute_app_control_typed(*verb, app_name),
    }
}

/// `[ACTION:app <open|close|kill> <app_name>]` — öffnet, schließt oder beendet eine beliebige Anwendung.
/// Funktioniert für jede App auf jedem Rechner: Zuordnung live über Niri-IPC (`app_id`),
/// Fallback über den exakten Prozessnamen. Keine App-Namen im Code.
pub fn execute_app_control(args: &str) -> Result<String, String> {
    let intent = AppIntent::parse_tool(&format!("app {}", args.trim()))?;
    execute_app_intent(&intent)
}

fn is_executable_command(cmd: &str) -> bool {
    if cmd.is_empty() || cmd.contains(char::is_whitespace) {
        return false;
    }
    let p = std::path::Path::new(cmd);
    if p.is_absolute() {
        return p.is_file();
    }
    std::env::var_os("PATH")
        .map(|paths| {
            std::env::split_paths(&paths).any(|dir| {
                let candidate = dir.join(cmd);
                candidate.is_file()
            })
        })
        .unwrap_or(false)
}

fn execute_app_control_typed(verb: AppVerb, raw_app: &str) -> Result<String, String> {
    let app = clean_llm_parameter(raw_app);
    if app.is_empty() {
        return Err(
            "Bitte gib an, welche Anwendung geöffnet, geschlossen oder beendet werden soll."
                .to_string(),
        );
    }

    let is_destructive = verb.is_destructive();

    // F-108 & F-111: Erste Schranke — der angefragte Name selbst.
    if is_destructive && is_protected_app_id(&app) {
        return Err(format!(
            "Sicherheits-Schranke: »{}« ist eine geschützte System- oder Entwickleranwendung und darf nicht beendet werden.",
            app
        ));
    }

    let windows = list_niri_windows();
    let mut matches = match_app_windows(&windows, &app);
    if matches.is_empty() {
        matches = resolve_open_windows_via_desktop(&windows, &app);
    }

    // F-110: Zweite Schranke — die **wirkliche** `app_id` der getroffenen Fenster.
    if is_destructive {
        if let Some((_, _, matched_app_id)) = matches
            .iter()
            .find(|(_, _, app_id)| is_protected_app_id(app_id))
        {
            return Err(format!(
                "Sicherheits-Schranke: »{}« gehört zur geschützten Anwendung »{}« und darf nicht beendet werden.",
                app, matched_app_id
            ));
        }
    }

    match verb {
        AppVerb::Open => {
            if !matches.is_empty() {
                let (id, _, ref label) = matches[0];
                let _ = Command::new("niri")
                    .args(["msg", "action", "focus-window", "--id", &id.to_string()])
                    .status();
                return Ok(format!("✓ »{}« in den Vordergrund gebracht.", label));
            }
            if let Some(entry) = resolve_desktop_entry_for_launch(&app) {
                if let Some((id, label)) = windows.iter().find_map(|w| {
                    let app_id = w.get("app_id").and_then(|v| v.as_str()).unwrap_or("");
                    if entry_matches_window(&entry, app_id) {
                        let id = w.get("id").and_then(|v| v.as_u64())?;
                        Some((id, app_id.to_string()))
                    } else {
                        None
                    }
                }) {
                    let _ = Command::new("niri")
                        .args(["msg", "action", "focus-window", "--id", &id.to_string()])
                        .status();
                    return Ok(format!("✓ »{}« in den Vordergrund gebracht.", label));
                }
                let mut cmd = Command::new("niri");
                cmd.args(["msg", "action", "spawn", "--"]);
                cmd.args(&entry.exec_args);
                let _ = cmd.status();
                return Ok(format!("🚀 »{}« wird gestartet…", entry.display_name()));
            }
            if is_executable_command(&app) {
                let _ = Command::new("niri")
                    .args(["msg", "action", "spawn", "--", &app])
                    .status();
                return Ok(format!("🚀 »{}« wird gestartet…", app));
            }
            match resolve_desktop_entry_semantic(&app) {
                SemanticDesktopMatch::Exact(entry) => {
                    if let Some((id, label)) = windows.iter().find_map(|w| {
                        let app_id = w.get("app_id").and_then(|v| v.as_str()).unwrap_or("");
                        if entry_matches_window(&entry, app_id) {
                            let id = w.get("id").and_then(|v| v.as_u64())?;
                            Some((id, app_id.to_string()))
                        } else {
                            None
                        }
                    }) {
                        let _ = Command::new("niri")
                            .args(["msg", "action", "focus-window", "--id", &id.to_string()])
                            .status();
                        return Ok(format!("✓ »{}« in den Vordergrund gebracht.", label));
                    }
                    let mut cmd = Command::new("niri");
                    cmd.args(["msg", "action", "spawn", "--"]);
                    cmd.args(&entry.exec_args);
                    let _ = cmd.status();
                    return Ok(format!("🚀 »{}« wird gestartet…", entry.display_name()));
                }
                SemanticDesktopMatch::Ambiguous(a, b) => {
                    return Ok(format!(
                        "Mehrere installierte Anwendungen passen zu »{}«: »{}« oder »{}« — welche soll ich öffnen?",
                        app,
                        a.display_name(),
                        b.display_name()
                    ));
                }
                SemanticDesktopMatch::None => {}
            }
            Err(format!(
                "Keine installierte Anwendung für »{}« gefunden.",
                app
            ))
        }
        AppVerb::Close => {
            if matches.is_empty() {
                return Err(format!("Kein offenes Fenster für »{}« gefunden.", app));
            }
            let closed = matches
                .iter()
                .filter(|(id, _, _)| close_niri_window(*id))
                .count();
            if closed == 0 {
                return Err(format!(
                    "Niri konnte die Fenster von »{}« nicht schließen.",
                    app
                ));
            }
            Ok(format!(
                "✓ {} Fenster von »{}« geschlossen.",
                closed, matches[0].2
            ))
        }
        AppVerb::Kill => {
            let own_pid = std::process::id();
            let label = matches
                .first()
                .map(|m| m.2.clone())
                .unwrap_or_else(|| app.clone());

            let targets = if !matches.is_empty() {
                plan_kill_targets(
                    &windows,
                    &matches,
                    own_pid,
                    is_pid_comm_protected_fail_closed,
                )
            } else {
                find_user_processes_by_name(&app)
                    .into_iter()
                    .filter(|pid| is_fallback_pid_safe(&windows, *pid, own_pid))
                    .map(KillTarget::TerminatePid)
                    .collect()
            };

            if targets.is_empty() {
                return Err(format!("Keine laufende Anwendung »{}« gefunden.", app));
            }

            // PID-Startzeiten zum Planungszeitpunkt einfangen (INV-I03: PID-Reuse-Schutz).
            let planned_starttimes: HashMap<u32, u64> = targets
                .iter()
                .filter_map(|t| match t {
                    KillTarget::TerminatePid(pid) => read_proc_starttime(*pid).map(|st| (*pid, st)),
                    KillTarget::CloseWindow(_) => None,
                })
                .collect();

            let mut results = Vec::new();
            for target in targets {
                match target {
                    KillTarget::CloseWindow(win_id) => {
                        if close_niri_window(win_id) {
                            results.push(format!("Fenster {} sanft geschlossen", win_id));
                        }
                    }
                    KillTarget::TerminatePid(pid) => {
                        let Some(&expected_st) = planned_starttimes.get(&pid) else {
                            continue;
                        };
                        if !verify_pid_before_signal(
                            pid,
                            expected_st,
                            read_proc_starttime(pid),
                            is_pid_comm_protected_fail_closed(pid),
                        ) {
                            continue;
                        }
                        let ok = Command::new("kill")
                            .args(["-TERM", &pid.to_string()])
                            .stdin(Stdio::null())
                            .stdout(Stdio::null())
                            .stderr(Stdio::null())
                            .status()
                            .map(|s| s.success())
                            .unwrap_or(false);
                        if ok {
                            results.push(format!("PID {}", pid));
                        }
                    }
                }
            }

            if results.is_empty() {
                return Err(format!("»{}« konnte nicht beendet werden.", app));
            }
            Ok(format!("🛑 »{}« beendet ({}).", label, results.join(", ")))
        }
    }
}

/// `[ACTION:media <play|pause|toggle|next|prev|stop>]` — universelle MPRIS-Steuerung
/// des aktiven Players (Spotify, YouTube Music, VLC, Browser …) über `playerctl`.
pub fn execute_media_control(args: &str) -> Result<String, String> {
    let verb_raw = args.split_whitespace().next().unwrap_or("");
    let verb = MediaVerb::parse(verb_raw)
        .ok_or_else(|| format!("Unbekannte Medien-Aktion »{}«.", verb_raw.to_lowercase()))?;
    execute_media_verb(verb)
}

fn execute_media_verb(verb: MediaVerb) -> Result<String, String> {
    let (pc_arg, label) = verb.as_playerctl();
    let ok = Command::new("playerctl")
        .arg(pc_arg)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !ok {
        return Err("Kein aktiver Media-Player (MPRIS) gefunden.".to_string());
    }
    let player = Command::new("playerctl")
        .args(["metadata", "--format", "{{playerName}}"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| !s.is_empty());
    Ok(match player {
        Some(p) => format!("{} ({})", label, p),
        None => label.to_string(),
    })
}

/// `[ACTION:spotify <suchbegriff>]` — Spotify-spezifische Musiksuche über das Spotify-URI-Schema.
/// Der Suchbegriff kommt 1:1 aus Gemmas Tool-Call; hier wird nichts erraten oder herausgefiltert.
pub fn execute_spotify_search(search_term: &str) -> Result<String, String> {
    let intent = AppIntent::parse_tool(&format!("spotify {}", search_term.trim()))?;
    execute_app_intent(&intent)
}

fn execute_spotify_query(term: &str) -> Result<String, String> {
    let installed = Command::new("sh")
        .args(["-c", "command -v spotify"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !installed {
        return Err("Spotify ist auf diesem System nicht installiert.".to_string());
    }
    // Läuft Spotify? -> sein MPRIS-Dienst ist auf dem Session-Bus registriert.
    let is_running = Command::new("busctl")
        .args(["--user", "status", "org.mpris.MediaPlayer2.spotify"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);

    let search_uri = format!("spotify:search:{}", url_encode(term));
    if is_running {
        let opened = Command::new("busctl")
            .args([
                "--user",
                "call",
                "org.mpris.MediaPlayer2.spotify",
                "/org/mpris/MediaPlayer2",
                "org.mpris.MediaPlayer2.Player",
                "OpenUri",
                "s",
                &search_uri,
            ])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        focus_app_window("spotify");
        if opened {
            return Ok(format!("🎵 Spotify: Suche nach »{}« geöffnet", term));
        }
    }
    let _ = Command::new("niri")
        .args(["msg", "action", "spawn", "--", "spotify", &search_uri])
        .status();
    Ok(format!(
        "🎵 Spotify gestartet, Suche nach »{}« geladen",
        term
    ))
}

/// Fokussiert das erste offene Fenster einer Anwendung (Zuordnung über `app_id` oder `.desktop`).
pub(crate) fn focus_app_window(app_name: &str) {
    let windows = list_niri_windows();
    let matches = match_app_windows(&windows, app_name);
    let target = matches.first().cloned().or_else(|| {
        resolve_open_windows_via_desktop(&windows, app_name)
            .into_iter()
            .next()
    });
    if let Some((id, _, _)) = target {
        let _ = Command::new("niri")
            .args(["msg", "action", "focus-window", "--id", &id.to_string()])
            .status();
    }
}
