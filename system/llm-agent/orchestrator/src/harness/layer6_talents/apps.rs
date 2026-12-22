//! Applications, MPRIS & Media Playback Control (Talent: apps_media)

use crate::i18n::{t, t_args};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::SystemTime;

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

struct ProtectedAppsCache {
    path: PathBuf,
    mtime: Option<SystemTime>,
    len: Option<u64>,
    apps: Arc<[String]>,
}

fn protected_apps_cached() -> Arc<[String]> {
    let target = std::env::var("BALONIX_PROTECTED_APPS_FILE")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(PROTECTED_APPS_NIX_PATH));
    let meta = fs::metadata(&target).ok();
    let mtime = meta.as_ref().and_then(|m| m.modified().ok());
    let len = meta.as_ref().map(|m| m.len());

    static CACHE: OnceLock<Mutex<Option<ProtectedAppsCache>>> = OnceLock::new();
    let slot = CACHE.get_or_init(|| Mutex::new(None));
    if let Ok(guard) = slot.lock() {
        if let Some(c) = guard.as_ref() {
            if c.path == target && c.mtime == mtime && c.len == len {
                return Arc::clone(&c.apps);
            }
        }
    }
    let apps: Arc<[String]> = load_protected_apps_from_path(Some(&target)).into();
    if let Ok(mut guard) = slot.lock() {
        *guard = Some(ProtectedAppsCache {
            path: target,
            mtime,
            len,
            apps: Arc::clone(&apps),
        });
    }
    apps
}

/// Lädt die aktive Schutzliste (`BALONIX_PROTECTED_APPS_FILE` für Tests, sonst [`PROTECTED_APPS_NIX_PATH`]).
/// Ergebnis wird pro Pfad, Änderungszeit und Dateigröße gecacht.
pub fn load_protected_apps() -> Vec<String> {
    protected_apps_cached().to_vec()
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
    let protected = protected_apps_cached();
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
    let protected = protected_apps_cached();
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
#[path = "apps_tests.rs"]
mod tests;
