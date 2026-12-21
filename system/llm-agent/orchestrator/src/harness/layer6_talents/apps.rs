//! Applications, MPRIS & Media Playback Control (Talent: apps_media)

use crate::i18n::{t, t_args};
use std::fs;
use std::path::Path;
use std::process::Command;

pub use super::apps_exec::{
    execute_app_control, execute_app_intent, execute_media_control, execute_spotify_search,
    plan_kill_targets, KillTarget,
};

pub(crate) fn url_encode(input: &str) -> String {
    let mut encoded = String::new();
    for b in input.bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                encoded.push(b as char);
            }
            b' ' => encoded.push_str("%20"),
            _ => {
                encoded.push_str(&format!("%{:02X}", b));
            }
        }
    }
    encoded
}

/// Liest alle offenen Niri-Fenster live über IPC (`niri msg -j windows`).
pub(crate) fn list_niri_windows() -> Vec<serde_json::Value> {
    Command::new("niri")
        .args(["msg", "-j", "windows"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| serde_json::from_slice::<Vec<serde_json::Value>>(&o.stdout).ok())
        .unwrap_or_default()
}

/// Ordnet einen App-Namen (aus Gemmas Tool-Call) den offenen Niri-Fenstern zu.
/// Abgeglichen wird ausschließlich die `app_id` (alle Wörter des Namens müssen enthalten sein),
/// niemals der Fenstertitel — sonst würde z.B. ein Browser-Tab mit passendem Titel
/// fälschlich den ganzen Browser treffen. Rein lesend, ohne Seiteneffekte.
/// Rückgabe: (window_id, pid, app_id)
pub fn match_app_windows(
    windows: &[serde_json::Value],
    app_name: &str,
) -> Vec<(u64, Option<u32>, String)> {
    let needle = app_name.trim().to_lowercase();
    let tokens: Vec<&str> = needle
        .split(|c: char| c.is_whitespace() || c == '-' || c == '_' || c == '.')
        .filter(|t| !t.is_empty())
        .collect();
    if tokens.is_empty() {
        return Vec::new();
    }
    windows
        .iter()
        .filter_map(|w| {
            let app_id = w.get("app_id").and_then(|v| v.as_str()).unwrap_or("");
            let app_id_low = app_id.to_lowercase();
            if app_id_low.is_empty() || !tokens.iter().all(|t| app_id_low.contains(t)) {
                return None;
            }
            let id = w.get("id").and_then(|v| v.as_u64())?;
            let pid = w.get("pid").and_then(|v| v.as_u64()).map(|p| p as u32);
            Some((id, pid, app_id.to_string()))
        })
        .collect()
}

/// Deklarative NixOS-Konfiguration geschützter Anwendungen (ADR-0014, Option `balonix.agent.protectedApps`).
pub const PROTECTED_APPS_NIX_PATH: &str = "/etc/balonixos/protected-apps.json";

/// Eingebaute Notfall-Schutzliste (wird nur genutzt, falls die Nix-Konfigurationsdatei fehlt oder ungültig ist).
/// Verglichen wird gegen die Niri-`app_id` **und** gegen `/proc/<pid>/comm`.
pub const PROTECTED_APPS: &[&str] = &[
    "systemd",
    "niri",
    "dbus-daemon",
    "dbus-broker",
    "pipewire",
    "pipewire-pulse",
    "wireplumber",
    "xwayland-satellite",
    "xwayland",
    "balonixos-orche",
    "balo-immune",
    "login",
    "agetty",
    "sshd",
    "balo",
    "herdr",
    "ghostty",
    "agy",
    "hermes",
    "wlsunset",
];

fn parse_protected_apps_json(raw: &str) -> Option<Vec<String>> {
    let val: serde_json::Value = serde_json::from_str(raw).ok()?;
    let arr = val
        .as_array()
        .or_else(|| val.get("protectedApps").and_then(|v| v.as_array()))
        .or_else(|| val.get("apps").and_then(|v| v.as_array()))?;
    let parsed: Vec<String> = arr
        .iter()
        .filter_map(|v| v.as_str())
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    if parsed.is_empty() {
        None
    } else {
        Some(parsed)
    }
}

/// Lädt die Schutzliste aus einer Konfigurationsdatei (Vorrang) oder fällt fail-safe
/// auf die eingebaute Notfall-Liste [`PROTECTED_APPS`] zurück.
pub fn load_protected_apps_from_path(path: Option<&Path>) -> Vec<String> {
    if let Some(p) = path {
        if let Ok(raw) = fs::read_to_string(p) {
            if let Some(list) = parse_protected_apps_json(&raw) {
                return list;
            }
        }
    }
    PROTECTED_APPS.iter().map(|s| s.to_string()).collect()
}

/// Lädt die aktive Schutzliste (`BALONIX_PROTECTED_APPS_FILE` für Tests, sonst [`PROTECTED_APPS_NIX_PATH`]).
pub fn load_protected_apps() -> Vec<String> {
    if let Ok(override_path) = std::env::var("BALONIX_PROTECTED_APPS_FILE") {
        let trimmed = override_path.trim();
        if !trimmed.is_empty() {
            return load_protected_apps_from_path(Some(Path::new(trimmed)));
        }
    }
    load_protected_apps_from_path(Some(Path::new(PROTECTED_APPS_NIX_PATH)))
}

/// Kürzere Namen taugen nicht als Präfix-Treffer: ein einbuchstabiger `comm`
/// würde sonst *jede* geschützte Anwendung treffen (`"s"` → `systemd`). Das wäre
/// zwar fail-safe, aber eine Lüge im Code — die Prüfung würde behaupten, sie
/// habe `"s"` erkannt.
const MIN_PREFIX_MATCH: usize = 6;

/// Normalisiert einen Prozessnamen, damit Nix-Wrapper und die Linux-Kürzung nicht
/// stören: führender Punkt weg (`Nix`-Wrapper), `-wrapped`/`-wrappe`/`-wrapper`
/// weg, alles klein. Der Kernel schneidet `comm` bei 15 Zeichen ab, deshalb ist
/// ein Präfix-Vergleich nötig (`.xwayland-satel`, `.balonixos-orch`).
fn normalize_comm(comm: &str) -> String {
    let clean = comm.trim().trim_start_matches('.').to_lowercase();
    clean
        .strip_suffix("-wrapped")
        .or_else(|| clean.strip_suffix("-wrappe"))
        .or_else(|| clean.strip_suffix("-wrapper"))
        .unwrap_or(&clean)
        .to_string()
}

pub fn is_protected_comm_in<S: AsRef<str>>(comm: &str, protected: &[S]) -> bool {
    let cand = normalize_comm(comm);
    if cand.is_empty() {
        return false;
    }
    protected.iter().any(|entry| {
        let p = entry.as_ref();
        cand == p
            || (cand.len() >= MIN_PREFIX_MATCH && p.starts_with(&cand))
            || (p.len() >= MIN_PREFIX_MATCH && cand.starts_with(p))
    })
}

/// **Eine** Regel, drei Fälle: exakter Treffer · `comm` ist ein gekürztes Präfix
/// des geschützten Namens (`.xwayland-satel`) · `comm` beginnt mit dem Namen,
/// was den vom Kernel abgeschnittenen Wrapper-Suffix auffängt (`ghostty-wrapp`).
/// Die letzten beiden nur ab [`MIN_PREFIX_MATCH`] Zeichen.
pub fn is_protected_comm(comm: &str) -> bool {
    let protected = load_protected_apps();
    is_protected_comm_in(comm, &protected)
}

/// Zerlegt eine `app_id` (`com.mitchellh.ghostty`) in vergleichbare Segmente.
/// Getrennt wird an allem, was kein Buchstabe und keine Ziffer ist — damit sind
/// `.`, `-`, `_`, `/` und Unicode-Satzzeichen („ghostty“) automatisch abgedeckt.
fn app_id_segments(app_id: &str) -> Vec<&str> {
    app_id
        .split(|c: char| !c.is_alphanumeric())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect()
}

pub fn is_protected_app_id_in<S: AsRef<str>>(app_id: &str, protected: &[S]) -> bool {
    let clean = app_id.trim().to_lowercase();
    if clean.is_empty() {
        return false;
    }
    is_protected_comm_in(&clean, protected)
        || app_id_segments(&clean)
            .iter()
            .any(|seg| is_protected_comm_in(seg, protected))
}

/// Gehört diese `app_id` bzw. dieser Prozessname zu einer geschützten Anwendung?
/// **Die einzige Stelle**, die diese Frage beantwortet: Erstprüfung, Fensterprüfung
/// und `/proc`-Scan rufen alle hier auf. Vorher stand dieselbe Logik dreimal im Code.
pub fn is_protected_app_id(app_id: &str) -> bool {
    let protected = load_protected_apps();
    is_protected_app_id_in(app_id, &protected)
}

/// Prozesse des aktuellen Benutzers, deren Prozessname exakt dem App-Namen entspricht
/// (Fallback für Apps ohne sichtbares Fenster). Systemkritische Komponenten sind ausgenommen.
pub(crate) fn find_user_processes_by_name(app_name: &str) -> Vec<u32> {
    use std::os::unix::fs::MetadataExt;
    let needle = app_name.trim().to_lowercase();
    if needle.is_empty()
        || needle.contains(char::is_whitespace)
        || is_protected_app_id(&needle)
        || is_protected_comm(&needle)
    {
        return Vec::new();
    }
    let own_pid = std::process::id();
    let own_uid = match fs::metadata("/proc/self") {
        Ok(m) => m.uid(),
        Err(_) => return Vec::new(),
    };
    let mut pids = Vec::new();
    if let Ok(entries) = fs::read_dir("/proc") {
        for entry in entries.flatten() {
            let Some(pid) = entry
                .file_name()
                .to_str()
                .and_then(|s| s.parse::<u32>().ok())
            else {
                continue;
            };
            if pid == own_pid || pid <= 1 {
                continue;
            }
            if entry.metadata().map(|m| m.uid() != own_uid).unwrap_or(true) {
                continue;
            }
            let comm = fs::read_to_string(entry.path().join("comm"))
                .map(|s| s.trim().to_lowercase())
                .unwrap_or_default();
            if !comm.is_empty()
                && (comm == needle || comm.trim_start_matches('.').starts_with(&needle))
                && !is_protected_comm(&comm)
            {
                pids.push(pid);
            }
        }
    }
    pids
}

/// Bereinigt Parameter, die vom Sprachmodell manchmal mit Bezeichnern oder Anführungszeichen
/// übergeben werden (z.B. `suchbegriff="öffne spotify"` oder `app_name="spotify"`).
pub fn clean_llm_parameter(raw: &str) -> String {
    let mut s = raw.trim();
    for prefix in &[
        "suchbegriff=",
        "query=",
        "term=",
        "search=",
        "app_name=",
        "app=",
        "name=",
        "target=",
    ] {
        if let Some(rest) = s.strip_prefix(prefix) {
            s = rest.trim();
            break;
        }
    }
    // F-111 & F-112: Trim unicode/ASCII punctuation and quotes without trimming leading '/' in paths
    s.trim_matches(|c: char| {
        c == '"'
            || c == '\''
            || c == '»'
            || c == '«'
            || c == '`'
            || c == '<'
            || c == '>'
            || c == '.'
            || c == '!'
            || c == '?'
            || c == ','
            || c == '…'
            || c == '„'
            || c == '“'
            || c == '—'
            || c == '–'
            || c == ';'
            || c == ':'
    })
    .trim()
    .to_string()
}

/// Die drei App-Verben. **Die Wortlisten stehen genau einmal hier** — sowohl die
/// Sicherheits-Klassifikation (`is_destructive`) als auch die Ausführung lesen aus
/// dieser Tabelle (ADR-0014 Schritt 3: Tippfehler-Shims `opne`/`oeffne` entfernt;
/// Tippfehler gehören in die semantische Stufe, nicht in eine Wortliste).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum AppVerb {
    Open,
    Close,
    Kill,
}

/// App-Verben als Daten (`configs/balo/app-verbs.json`), nicht als Wortliste im Code.
#[derive(serde::Deserialize)]
struct AppVerbWords {
    open: Vec<String>,
    close: Vec<String>,
    kill: Vec<String>,
}

fn app_verbs() -> &'static AppVerbWords {
    static WORDS: std::sync::OnceLock<AppVerbWords> = std::sync::OnceLock::new();
    WORDS.get_or_init(|| {
        serde_json::from_str(include_str!(
            "../../../../../../configs/balo/app-verbs.json"
        ))
        .expect("app-verbs.json ist ungültig")
    })
}

impl AppVerb {
    /// `None` heißt: unbekanntes Verb → darf **nichts** auslösen.
    pub fn parse(verb: &str) -> Option<Self> {
        let v = verb.trim().to_lowercase();
        let words = app_verbs();
        if words.open.contains(&v) {
            Some(Self::Open)
        } else if words.close.contains(&v) {
            Some(Self::Close)
        } else if words.kill.contains(&v) {
            Some(Self::Kill)
        } else {
            None
        }
    }

    /// Schließen und Beenden sind destruktiv, Öffnen ist es nie.
    pub fn is_destructive(self) -> bool {
        !matches!(self, Self::Open)
    }
}

/// Strukturierte MPRIS-Medienverben (ADR-0015 Schritt 5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum MediaVerb {
    Play,
    Pause,
    Toggle,
    Next,
    Prev,
    Stop,
}

impl MediaVerb {
    pub fn parse(verb: &str) -> Option<Self> {
        match verb.trim().to_lowercase().as_str() {
            "play" => Some(Self::Play),
            "pause" => Some(Self::Pause),
            "toggle" | "play-pause" | "playpause" => Some(Self::Toggle),
            "next" | "skip" => Some(Self::Next),
            "prev" | "previous" | "back" => Some(Self::Prev),
            "stop" => Some(Self::Stop),
            _ => None,
        }
    }

    pub fn as_playerctl(self) -> (&'static str, String) {
        match self {
            Self::Play => ("play", t("media.play.started")),
            Self::Pause => ("pause", t("media.play.paused")),
            Self::Toggle => ("play-pause", t("media.play.toggled")),
            Self::Next => ("next", t("media.next")),
            Self::Prev => ("previous", t("media.prev")),
            Self::Stop => ("stop", t("media.stopped")),
        }
    }
}

/// Typisierter Intent-Vertrag für App- & Medien-Talente (ADR-0015 Schritt 5):
/// Der Dispatcher zerlegt `[ACTION:app|media|spotify ...]` hierin; das Talent arbeitet
/// ausschließlich auf typisierten Varianten.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppIntent {
    Control { verb: AppVerb, app_name: String },
    Media(MediaVerb),
    SpotifySearch { query: String },
}

impl AppIntent {
    /// Übersetzt eine Talent-Registry-ID in die kanonische Werkzeugform.
    ///
    /// Das Sprachmodell sieht im Katalog die Talent-IDs (`apps_media`) und
    /// nennt sie manchmal statt des Werkzeugnamens. Beides ist dieselbe
    /// geschlossene Menge: `apps_media open firefox` → `app open firefox`,
    /// `apps_media pause` → `media pause`. Welches Werkzeug gemeint ist,
    /// entscheidet die Grammatik (Medien-Verb?), nicht eine Wortliste.
    /// `None`, wenn das Kommando bereits kanonisch ist.
    pub fn canonicalize_tool_name(cmd: &str) -> Option<String> {
        let (head, rest) = cmd.trim().split_once(char::is_whitespace)?;
        let rest = rest.trim();
        if rest.is_empty() {
            return None;
        }
        match head.to_lowercase().as_str() {
            "apps_media" => {
                let verb = rest.split_whitespace().next().unwrap_or("");
                let tool = if MediaVerb::parse(verb).is_some() {
                    "media"
                } else {
                    "app"
                };
                Some(format!("{} {}", tool, rest))
            }
            _ => None,
        }
    }

    /// Parst das Innere eines `[ACTION:...]`-Tags (`"app open firefox"`, `"media pause"`, `"spotify jazz"`).
    pub fn parse_tool(cmd: &str) -> Result<Self, String> {
        let trimmed = cmd.trim();
        let low = trimmed.to_lowercase();
        if low.starts_with("app ") {
            let args = &trimmed[4..];
            let mut words = args.split_whitespace();
            // Wiederholungen geschlossener Wörter sind Grammatik-Artefakte des
            // Modells, keine App-Namen: »app app open hermes« und »app open open
            // hermes« meinen beide »app open hermes«. Entfernt werden nur das
            // Werkzeugwort selbst und direkt folgende Wiederholungen des Verbs.
            let mut verb_raw = words.next().unwrap_or("");
            while verb_raw.eq_ignore_ascii_case("app") {
                verb_raw = words.next().unwrap_or("");
            }
            let rest: Vec<&str> = words.collect();
            let verb = AppVerb::parse(verb_raw).ok_or_else(|| {
                t_args(
                    "app.control.unknown_verb",
                    &[("verb", &verb_raw.to_lowercase())],
                )
            })?;
            let name_tokens: Vec<&str> = rest
                .iter()
                .skip_while(|w| AppVerb::parse(w) == Some(verb))
                .copied()
                .collect();
            let app_name = clean_llm_parameter(&name_tokens.join(" "));
            if app_name.is_empty() {
                return Err(t("app.control.needs_target"));
            }
            Ok(Self::Control { verb, app_name })
        } else if let Some(rest) = low.strip_prefix("media ") {
            let v_raw = rest.split_whitespace().next().unwrap_or("");
            let verb = MediaVerb::parse(v_raw)
                .ok_or_else(|| format!("Unbekannte Medien-Aktion »{}«.", v_raw))?;
            Ok(Self::Media(verb))
        } else if low == "spotify" || low.starts_with("spotify ") {
            let rest = trimmed["spotify".len()..].trim();
            let clean = clean_llm_parameter(rest);
            let mut term = clean.as_str();
            if let Some(r) = term.strip_prefix("search ") {
                term = r.trim();
            } else if let Some(r) = term.strip_prefix("play ") {
                term = r.trim();
            }
            let term_low = term.to_lowercase();
            if term_low.is_empty()
                || term_low == "spotify"
                || term_low == "öffne spotify"
                || term_low == "open spotify"
                || term_low == "starte spotify"
            {
                Ok(Self::Control {
                    verb: AppVerb::Open,
                    app_name: "spotify".to_string(),
                })
            } else {
                Ok(Self::SpotifySearch {
                    query: term.to_string(),
                })
            }
        } else {
            Err(format!("Unbekannter App-/Medien-Befehl: »{}«.", trimmed))
        }
    }
}

/// Konkrete Ausführungsentscheidung für `AppVerb::Kill` (seiteneffektfrei planbar für Tests).
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_f108_protected_apps_guard_against_punctuation_and_filler_words() {
        let bypass_attempts = [
            "kill Ghostty.",
            "close ghostty bitte",
            "beende den ghostty",
            "kill ghostty fenster",
            "schließe herdr",
            "schließ balo",
            "schliess balo.",
            "beend agy",
            "stopp hermes",
            "kill niri!",
            "beende \"systemd\"",
            "terminate `pipewire`",
        ];

        for cmd in bypass_attempts {
            let res = execute_app_control(cmd);
            assert!(
                res.is_err(),
                "Command '{}' must be rejected by Sicherheits-Schranke, but returned: {:?}",
                cmd,
                res
            );
            let err = res.unwrap_err();
            assert!(
                err.contains("Sicherheits-Schranke"),
                "Error for '{}' must be Sicherheits-Schranke, got: {}",
                cmd,
                err
            );
        }
    }

    #[test]
    fn test_f109_imperative_verbs_recognized() {
        let verbs = [
            "schließ",
            "schliess",
            "schließe",
            "beend",
            "beende",
            "stopp",
            "stoppe",
        ];
        for verb in verbs {
            let cmd = format!("{} non_existent_dummy_app_xyz", verb);
            let res = execute_app_control(&cmd);
            assert!(res.is_err());
            let err = res.unwrap_err();
            assert!(
                !err.contains("Unbekannte App-Aktion"),
                "Verb '{}' must be recognized as close/kill, got: {}",
                verb,
                err
            );
        }
    }

    #[test]
    fn test_f110_app_id_and_token_matching_blocks_reverse_domain_fragments() {
        let windows = vec![serde_json::json!({
            "id": 42,
            "pid": 999999,
            "app_id": "com.mitchellh.ghostty",
            "title": "Ghostty Terminal"
        })];

        let matches = match_app_windows(&windows, "mitchellh");
        assert!(
            !matches.is_empty(),
            "match_app_windows matches app_id fragment"
        );

        // Genau die Funktion, die auch der Produktionspfad benutzt — kein Nachbau.
        for (_, _, ref matched_app_id) in &matches {
            assert!(
                is_protected_app_id(matched_app_id),
                "Matched app_id '{}' must be identified as protected",
                matched_app_id
            );
        }
    }

    #[test]
    fn test_f111_non_ascii_punctuation_and_paths_handled() {
        let attempts = [
            "kill Ghostty…",
            "close „ghostty“",
            "beende ghostty—",
            "kill /usr/bin/ghostty",
        ];
        for cmd in attempts {
            let res = execute_app_control(cmd);
            assert!(
                res.is_err(),
                "Command '{}' must be rejected, got: {:?}",
                cmd,
                res
            );
            let err = res.unwrap_err();
            assert!(
                err.contains("Sicherheits-Schranke"),
                "Command '{}' must hit Sicherheits-Schranke, got: {}",
                cmd,
                err
            );
        }
    }

    #[test]
    fn test_f113_typo_in_open_verb_is_not_destructive() {
        // ADR-0014 Schritt 3 + R-12: Unbekannte/verschriebene Verben („opne“) liefern `None`
        // (keine blinde Klassifikation als destruktiv), kanonische Open-Verben `!is_destructive`.
        assert_eq!(AppVerb::parse("opne"), None);
        assert_eq!(AppVerb::parse("oeffne"), None);
        assert_eq!(AppVerb::parse("öffne"), Some(AppVerb::Open));
        assert!(!AppVerb::parse("öffne").unwrap().is_destructive());
        assert!(AppVerb::parse("schließ").unwrap().is_destructive());
        assert!(AppVerb::parse("beend").unwrap().is_destructive());
        assert_eq!(
            AppVerb::parse("quatsch"),
            None,
            "unknown verbs must not classify"
        );
    }

    #[test]
    fn test_f115_plan_kill_targets_enforces_unique_pid_ownership() {
        // Zwei verschiedene X11-Apps teilen sich dieselbe XWayland-PID 2084 → niemals killen!
        let windows = vec![
            serde_json::json!({"id": 10, "pid": 2084, "app_id": "Spotify"}),
            serde_json::json!({"id": 11, "pid": 2084, "app_id": "Gimp"}),
            serde_json::json!({"id": 20, "pid": 7777, "app_id": "vlc"}),
            serde_json::json!({"id": 30, "pid": 8888, "app_id": "firefox"}),
            serde_json::json!({"id": 31, "pid": 8888, "app_id": "firefox"}),
        ];

        // Fall 1: Shared PID über zwei verschiedene Apps (selbst wenn comm-Check false liefert)
        let matches_shared = match_app_windows(&windows, "spotify");
        let plan_shared = plan_kill_targets(&windows, &matches_shared, 99999, |_| false);
        assert_eq!(plan_shared, vec![KillTarget::CloseWindow(10)]);

        // Fall 2: Multi-Window native Wayland-App auf gleicher PID 8888
        let matches_multi = match_app_windows(&windows, "firefox");
        let plan_multi = plan_kill_targets(&windows, &matches_multi, 99999, |_| false);
        assert_eq!(
            plan_multi,
            vec![KillTarget::CloseWindow(30), KillTarget::CloseWindow(31)]
        );

        // Fall 3: Eindeutige ungeschützte PID 7777 (genau 1 Fenster)
        let matches_single = match_app_windows(&windows, "vlc");
        let plan_single = plan_kill_targets(&windows, &matches_single, 99999, |_| false);
        assert_eq!(plan_single, vec![KillTarget::TerminatePid(7777)]);

        // Fall 4: Eindeutiges Fenster, aber geschützter /proc/<pid>/comm
        let plan_prot = plan_kill_targets(&windows, &matches_single, 99999, |pid| pid == 7777);
        assert_eq!(plan_prot, vec![KillTarget::CloseWindow(20)]);
    }

    #[test]
    fn test_adr0014_nix_protected_apps_override_and_fallback() {
        let base = std::env::temp_dir().join(format!("balonix_prot_apps_{}", std::process::id()));
        let _ = fs::create_dir_all(&base);

        // 1. Fehlende Datei → Notfall-Fallback greift sicher
        let missing = base.join("does_not_exist.json");
        let fallback = load_protected_apps_from_path(Some(&missing));
        assert!(is_protected_app_id_in("com.mitchellh.ghostty", &fallback));

        // 2. Vorhandene Nix-Konfig ersetzt die eingebaute Liste
        let override_file = base.join("protected-apps.json");
        fs::write(
            &override_file,
            r#"{"version":1,"protectedApps":["custom-studio","systemd"]}"#,
        )
        .unwrap();
        let loaded = load_protected_apps_from_path(Some(&override_file));
        assert!(is_protected_app_id_in("org.example.custom-studio", &loaded));
        assert!(is_protected_app_id_in("systemd", &loaded));
        assert!(!is_protected_app_id_in("vlc", &loaded));

        // 3. Ungültiges oder leeres JSON → fail-safe Fallback greift
        fs::write(&override_file, r#"{"protectedApps": []}"#).unwrap();
        let empty_fallback = load_protected_apps_from_path(Some(&override_file));
        assert!(is_protected_app_id_in("ghostty", &empty_fallback));

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn test_grammar_repetitions_of_tool_and_verb_are_collapsed() {
        // Live beobachtet (Englisch): Das Modell wiederholt Werkzeug- und Verbwort.
        for (raw, expected_verb, expected_name) in [
            ("app app open hermes", AppVerb::Open, "hermes"),
            ("app open open hermes", AppVerb::Open, "hermes"),
            ("app open hermes", AppVerb::Open, "hermes"),
            ("app app close firefox", AppVerb::Close, "firefox"),
        ] {
            assert_eq!(
                AppIntent::parse_tool(raw).unwrap(),
                AppIntent::Control {
                    verb: expected_verb,
                    app_name: expected_name.to_string()
                },
                "raw: {raw}"
            );
        }
        // Ein App-Name, der wie ein anderes Verb aussieht, bleibt erhalten.
        assert_eq!(
            AppIntent::parse_tool("app open stop").unwrap(),
            AppIntent::Control {
                verb: AppVerb::Open,
                app_name: "stop".to_string()
            }
        );
    }

    #[test]
    fn test_talent_id_is_canonicalized_to_tool_grammar() {
        // Das Modell darf das Talent (`apps_media`) als Werkzeug nennen: Die ID
        // wird deterministisch auf die Werkzeuggrammatik abgebildet.
        assert_eq!(
            AppIntent::canonicalize_tool_name("apps_media open hermes").as_deref(),
            Some("app open hermes")
        );
        assert_eq!(
            AppIntent::canonicalize_tool_name("apps_media pause").as_deref(),
            Some("media pause")
        );
        assert_eq!(
            AppIntent::canonicalize_tool_name("apps_media next").as_deref(),
            Some("media next")
        );
        // Bereits kanonische oder fremde Werkzeuge bleiben unberührt.
        assert_eq!(AppIntent::canonicalize_tool_name("app open hermes"), None);
        assert_eq!(AppIntent::canonicalize_tool_name("volume up"), None);
        assert_eq!(AppIntent::canonicalize_tool_name("apps_media"), None);
    }

    #[test]
    fn test_adr0015_app_intent_parses_structured_variants() {
        assert_eq!(
            AppIntent::parse_tool("app open firefox").unwrap(),
            AppIntent::Control {
                verb: AppVerb::Open,
                app_name: "firefox".to_string()
            }
        );
        assert_eq!(
            AppIntent::parse_tool("media toggle").unwrap(),
            AppIntent::Media(MediaVerb::Toggle)
        );
        assert_eq!(
            AppIntent::parse_tool("spotify search daft punk").unwrap(),
            AppIntent::SpotifySearch {
                query: "daft punk".to_string()
            }
        );
        assert_eq!(
            AppIntent::parse_tool("spotify öffne spotify").unwrap(),
            AppIntent::Control {
                verb: AppVerb::Open,
                app_name: "spotify".to_string()
            }
        );
    }

    /// Die eine Regel in `is_protected_comm` darf nicht über Kurz-Präfixe „treffen".
    /// Vorher war `"s"` → `systemd` geschützt, weil zwei `len() >= 7`-Guards durch
    /// ungeschützte Duplikate derselben Prüfung wirkungslos waren.
    #[test]
    fn test_protected_comm_single_letter_prefix_is_not_a_match() {
        for c in ["s", "b", "n", "p", "g", "sys", "pip", "gho"] {
            assert!(
                !is_protected_comm(c),
                "'{}' ist zu kurz für einen Präfix-Treffer und darf nicht als geschützt gelten",
                c
            );
        }
        // Echte Treffer bleiben erhalten: exakt, gekürzt, Wrapper, Suffix.
        for c in [
            "systemd",
            ".ghostty-wrappe",
            ".niri-wrapped",
            ".xwayland-satel",
            ".balonixos-orch",
            "ghostty-wrapp", // Kernel hat "-wrapped" abgeschnitten
            "pipewire-pulse",
        ] {
            assert!(is_protected_comm(c), "'{}' muss geschützt sein", c);
        }
        // Fremde Apps bleiben frei.
        for c in ["spotify", ".spotify-wrappe", "firefox", "discord", "code"] {
            assert!(!is_protected_comm(c), "'{}' darf nicht geschützt sein", c);
        }
    }

    /// `is_protected_app_id` muss `app_id`, Prozessname und Pfad gleich behandeln —
    /// es ist die einzige Stelle, die diese Frage beantwortet.
    #[test]
    fn test_is_protected_app_id_covers_id_comm_and_path() {
        for s in [
            "com.mitchellh.ghostty",
            "org.gnome.Nautilus.Balo",
            "/usr/bin/ghostty",
            "„ghostty“",
            "herdr",
        ] {
            assert!(is_protected_app_id(s), "'{}' muss als geschützt gelten", s);
        }
        for s in ["spotify", "com.spotify.Client", "/usr/bin/firefox", ""] {
            assert!(!is_protected_app_id(s), "'{}' darf nicht geschützt sein", s);
        }
    }

    #[test]
    fn test_non_protected_app_not_blocked_by_guard() {
        let res = execute_app_control("close completely_fake_random_app_9999");
        assert!(res.is_err());
        let err = res.unwrap_err();
        // Must fail because window is not found, NOT because it's in PROTECTED_APPS
        assert!(
            err.contains("Kein offenes Fenster für"),
            "Unexpected error: {}",
            err
        );
        assert!(
            !err.contains("Sicherheits-Schranke"),
            "Non-protected app was falsely blocked!"
        );
    }

    #[test]
    fn test_f115_and_f116_is_protected_comm() {
        // Linux 15-char truncation & Nix wrappers
        assert!(
            is_protected_comm(".xwayland-satel"),
            "xwayland-satellite truncation must match"
        );
        assert!(
            is_protected_comm(".ghostty-wrappe"),
            "ghostty wrapper must match"
        );
        assert!(
            is_protected_comm(".niri-wrapped"),
            "niri wrapper must match"
        );
        assert!(
            is_protected_comm(".balonixos-orch"),
            "balonixos-orchestrator truncation must match"
        );
        assert!(is_protected_comm("systemd"));
        assert!(is_protected_comm("pipewire"));
        assert!(is_protected_comm("wireplumber"));
        assert!(is_protected_comm("wlsunset"));
        assert!(is_protected_comm("herdr"));

        // Regular non-protected apps must NOT match
        assert!(!is_protected_comm("spotify"));
        assert!(!is_protected_comm(".spotify-wrappe"));
        assert!(!is_protected_comm("firefox"));
        assert!(!is_protected_comm("discord"));
    }
}
