//! `balo-plumber` — 3-stufiger Semantischer Universal-Router (Plan 9 × BalonixOS).
//!
//! Stufe 0: Zero-Leak-Firewall (Secrets, `BlackForbidden`, gefährliche URIs)
//! Stufe 1: Deterministische Struktur-Erkennung (Farben HEX/RGB/HSL/OKLCH, URLs, `mailto:`, `path:line[:col]`, Dateitypen)
//! Stufe 2: Semantisches Vektor-Routing via `embeddinggemma-2` (ohne Wortlisten, mit Ambiguitäts-Verweigerung)
//! Stufe 3: Deklarative Nutzer-Ports (`~/.config/balonix/plumber.json`, ohne Shell-Ausführung)

pub mod color;
pub mod daemon;

pub use color::{parse_color, ColorAnalysis};

use crate::harness::layer2_runtime::{ComputeEndpoint, ComputeRuntimeManager};
use crate::harness::layer5_safety::{SafetyCage, SafetyZone};
use crate::harness::layer6_talents::clipboard_vault::looks_like_secret;
use crate::harness::resolve_system_bin;
use crate::plan9::cosine_similarity;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};

pub const MAX_PLUMB_BYTES: usize = 64 * 1024;
const SEMANTIC_MIN_SCORE: f32 = 0.52;
const SEMANTIC_MIN_MARGIN: f32 = 0.04;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlumbMessage {
    #[serde(default)]
    pub src: String,
    #[serde(default)]
    pub dst: Option<String>,
    #[serde(default)]
    pub wdir: Option<String>,
    #[serde(default)]
    pub kind: Option<String>,
    pub data: String,
    #[serde(default)]
    pub dry_run: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlumbPort {
    pub id: String,
    pub label_de: String,
    pub description: String,
    pub kind_hint: String,
    #[serde(default)]
    pub command: Option<Vec<String>>,
    #[serde(default = "default_true")]
    pub builtin: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SemanticCandidate {
    pub port_id: String,
    pub label_de: String,
    pub score: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum PlumbVerdict {
    Routed {
        tier: u8,
        port_id: String,
        label_de: String,
        target: String,
        preview_de: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        color: Option<ColorAnalysis>,
        #[serde(skip_serializing_if = "Option::is_none")]
        line: Option<usize>,
        #[serde(skip_serializing_if = "Option::is_none")]
        column: Option<usize>,
        #[serde(skip_serializing_if = "Option::is_none")]
        score: Option<f32>,
    },
    BlockedSecret {
        reason: String,
    },
    BlockedForbiddenPath {
        reason: String,
    },
    Ambiguous {
        candidates: Vec<SemanticCandidate>,
        reason: String,
    },
    NoMatch {
        reason: String,
    },
    Error {
        reason: String,
    },
}

pub trait TextEmbedder {
    fn embed(&self, text: &str) -> Result<Vec<f32>, String>;
}

pub struct LiveRuntimeEmbedder {
    pub home_dir: String,
}

impl TextEmbedder for LiveRuntimeEmbedder {
    fn embed(&self, text: &str) -> Result<Vec<f32>, String> {
        ComputeRuntimeManager::new(ComputeEndpoint::default()).embed_text(&self.home_dir, text)
    }
}

/// Built-in deterministic and semantic ports.
pub fn builtin_ports() -> Vec<PlumbPort> {
    vec![
        PlumbPort {
            id: "design_color".into(),
            label_de: "Design-Farbinspektor & WCAG-Kontrast".into(),
            description: "Farbwerte HEX, RGB, HSL, OKLCH mit WCAG-2.1-Kontrastanalyse".into(),
            kind_hint: "color".into(),
            command: None,
            builtin: true,
        },
        PlumbPort {
            id: "web_open".into(),
            label_de: "Web-Link im Standardbrowser".into(),
            description: "HTTP/HTTPS Web-URL sicher im Browser öffnen".into(),
            kind_hint: "url".into(),
            command: None,
            builtin: true,
        },
        PlumbPort {
            id: "comms".into(),
            label_de: "E-Mail / Kommunikation".into(),
            description: "E-Mail-Adresse oder mailto-Link öffnen".into(),
            kind_hint: "email".into(),
            command: None,
            builtin: true,
        },
        PlumbPort {
            id: "image_view".into(),
            label_de: "Bildbetrachter / Grafik".into(),
            description: "Lokale Raster- oder Vektorgrafik (PNG, JPG, WebP, SVG) anzeigen".into(),
            kind_hint: "file".into(),
            command: None,
            builtin: true,
        },
        PlumbPort {
            id: "pdf_view".into(),
            label_de: "PDF-Dokumentbetrachter".into(),
            description: "Lokales PDF-Dokument in Zathura oder Standardbetrachter öffnen".into(),
            kind_hint: "file".into(),
            command: None,
            builtin: true,
        },
        PlumbPort {
            id: "media_play".into(),
            label_de: "Audio- & Video-Wiedergabe".into(),
            description: "Audio- oder Videodatei mit mpv abspielen".into(),
            kind_hint: "file".into(),
            command: None,
            builtin: true,
        },
        PlumbPort {
            id: "design_open".into(),
            label_de: "Kreativprojekt öffnen".into(),
            description: "Design-, 3D- oder Projektdatei (.blend, .kra, .xcf, .afdesign) öffnen".into(),
            kind_hint: "file".into(),
            command: None,
            builtin: true,
        },
        PlumbPort {
            id: "editor_open".into(),
            label_de: "Code- & Texteditor (mit Zeilenangabe)".into(),
            description: "Quelltext, Konfigurations- oder Textdatei optional mit Zeile und Spalte öffnen".into(),
            kind_hint: "file".into(),
            command: None,
            builtin: true,
        },
        PlumbPort {
            id: "calendar_note".into(),
            label_de: "Kalender & Notizen".into(),
            description: "Termin, Erinnerung, Besprechung, Deadline oder Projekt-Notiz vormerken".into(),
            kind_hint: "semantic".into(),
            command: None,
            builtin: true,
        },
        PlumbPort {
            id: "unit_calc".into(),
            label_de: "Design- & Einheiten-Rechner".into(),
            description: "Pixel, Millimeter, DPI, Seitenverhältnis, Bitrate oder Mehrwertsteuer berechnen".into(),
            kind_hint: "semantic".into(),
            command: None,
            builtin: true,
        },
        PlumbPort {
            id: "perceptual_search".into(),
            label_de: "Perzeptuelle Datei- & Mediensuche".into(),
            description: "Nach lokalen Dateien, Bildern, Dokumenten, PDFs oder Projekten auf dem Rechner suchen".into(),
            kind_hint: "semantic".into(),
            command: None,
            builtin: true,
        },
        PlumbPort {
            id: "wiki_knowledge".into(),
            label_de: "Wikipedia-Wissen & Fakten".into(),
            description: "Biografien, Begriffe, historische Ereignisse oder Enzyklopädie-Fakten nachschlagen".into(),
            kind_hint: "semantic".into(),
            command: None,
            builtin: true,
        },
        PlumbPort {
            id: "clipboard_snippet".into(),
            label_de: "Textbaustein / Clipboard-Vault".into(),
            description: "Wiederkehrende Textbausteine, Vorlagen oder Zwischenablage-Verlauf verwalten".into(),
            kind_hint: "semantic".into(),
            command: None,
            builtin: true,
        },
    ]
}

#[derive(Debug, Default, Deserialize)]
struct UserPlumberConfig {
    #[serde(default)]
    ports: Vec<UserPortDef>,
}

#[derive(Debug, Deserialize)]
struct UserPortDef {
    id: String,
    label_de: String,
    description: String,
    #[serde(default)]
    kind_hint: String,
    command: Vec<String>,
}

fn validate_port_command(cmd: &[String]) -> bool {
    if cmd.is_empty() {
        return false;
    }
    let exe = cmd[0].trim();
    if exe.is_empty()
        || matches!(
            exe,
            "sh" | "bash" | "zsh" | "fish" | "/bin/sh" | "/bin/bash"
        )
    {
        return false;
    }
    !cmd.iter().any(|arg| {
        arg.contains('\n')
            || arg.contains('\r')
            || arg.contains('\0')
            || arg.contains("&&")
            || arg.contains("||")
            || arg.contains(';')
    })
}

/// Loads user-defined declarative ports from `~/.config/balonix/plumber.json`.
pub fn load_all_ports(home_dir: &str) -> Vec<PlumbPort> {
    let mut ports = builtin_ports();
    let cfg_path = Path::new(home_dir).join(".config/balonix/plumber.json");
    if let Ok(raw) = fs::read_to_string(&cfg_path) {
        if let Ok(parsed) = serde_json::from_str::<UserPlumberConfig>(&raw) {
            for p in parsed.ports {
                if !p.id.trim().is_empty() && validate_port_command(&p.command) {
                    ports.push(PlumbPort {
                        id: p.id.trim().to_string(),
                        label_de: p.label_de,
                        description: p.description,
                        kind_hint: if p.kind_hint.is_empty() {
                            "custom".to_string()
                        } else {
                            p.kind_hint
                        },
                        command: Some(p.command),
                        builtin: false,
                    });
                }
            }
        }
    }
    ports
}

/// Routes a `PlumbMessage` through Zero-Leak firewall -> Tier 1 structural -> Tier 2 semantic.
pub fn route_message(
    home_dir: &str,
    msg: &PlumbMessage,
    embedder: Option<&dyn TextEmbedder>,
) -> PlumbVerdict {
    if msg.data.len() > MAX_PLUMB_BYTES {
        return PlumbVerdict::Error {
            reason: format!(
                "Eingabe überschreitet {} Bytes (Maximalgröße für Plumber).",
                MAX_PLUMB_BYTES
            ),
        };
    }

    let trimmed = msg.data.trim();
    if trimmed.is_empty() {
        return PlumbVerdict::NoMatch {
            reason: "Leere Eingabe kann nicht geroutet werden.".to_string(),
        };
    }

    // Tier 0: Zero-Leak & Path Safety Firewall
    if looks_like_secret(trimmed) {
        return PlumbVerdict::BlockedSecret {
            reason:
                "Zero-Leak-Schutz: Inhalt sieht wie ein API-Key, Token oder privater Schlüssel aus."
                    .to_string(),
        };
    }
    let lower = trimmed.to_lowercase();
    if lower.starts_with("javascript:")
        || lower.starts_with("data:")
        || lower.starts_with("vbscript:")
    {
        return PlumbVerdict::BlockedForbiddenPath {
            reason: "Unsicheres URI-Schema (`javascript:` / `data:`) blockiert.".to_string(),
        };
    }
    if SafetyCage::classify_path_zone(trimmed) == SafetyZone::BlackForbidden
        || SafetyCage::is_sensitive_user_path(trimmed)
    {
        return PlumbVerdict::BlockedForbiddenPath {
            reason: "Sicherheits-Grenze: Geschützter Secret- oder Plattform-Pfad blockiert."
                .to_string(),
        };
    }

    let all_ports = load_all_ports(home_dir);

    // Explicit `dst` port
    if let Some(dst) = msg.dst.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        if let Some(port) = all_ports.iter().find(|p| p.id == dst) {
            return PlumbVerdict::Routed {
                tier: if port.builtin { 1 } else { 3 },
                port_id: port.id.clone(),
                label_de: port.label_de.clone(),
                target: trimmed.to_string(),
                preview_de: format!("Explizit an Port »{}« geleitet.", port.label_de),
                color: if port.id == "design_color" {
                    parse_color(trimmed)
                } else {
                    None
                },
                line: None,
                column: None,
                score: None,
            };
        }
        return PlumbVerdict::NoMatch {
            reason: format!("Unbekannter Ziel-Port »{}«.", dst),
        };
    }

    // Tier 1a: Design color
    if let Some(color) = parse_color(trimmed) {
        let wcag_hint = if color.contrast_on_dark >= 4.5 {
            "WCAG AA auf Dunkel ✓"
        } else if color.contrast_on_light >= 4.5 {
            "WCAG AA auf Hell ✓"
        } else {
            "Niedriger Textkontrast"
        };
        return PlumbVerdict::Routed {
            tier: 1,
            port_id: "design_color".into(),
            label_de: "Design-Farbinspektor & WCAG-Kontrast".into(),
            target: color.hex.clone(),
            preview_de: format!(
                "{} · {} · Empfohlene Textfarbe {} ({})",
                color.hex, color.hsl, color.best_contrast_hex, wcag_hint
            ),
            color: Some(color),
            line: None,
            column: None,
            score: None,
        };
    }

    // Tier 1b: HTTP/HTTPS URL
    if is_safe_http_url(trimmed) {
        return PlumbVerdict::Routed {
            tier: 1,
            port_id: "web_open".into(),
            label_de: "Web-Link im Standardbrowser".into(),
            target: trimmed.to_string(),
            preview_de: format!("Öffnet URL im Standardbrowser: {}", trimmed),
            color: None,
            line: None,
            column: None,
            score: None,
        };
    }

    // Tier 1c: mailto / email
    if let Some(email_target) = parse_email_target(trimmed) {
        return PlumbVerdict::Routed {
            tier: 1,
            port_id: "comms".into(),
            label_de: "E-Mail / Kommunikation".into(),
            target: email_target.clone(),
            preview_de: format!("Kommunikations-Link: {}", email_target),
            color: None,
            line: None,
            column: None,
            score: None,
        };
    }

    // Tier 1d: Local file path (optional :line[:col])
    if let Some(verdict) = try_route_local_file(home_dir, msg.wdir.as_deref(), trimmed) {
        return verdict;
    }

    // Tier 2: Semantic vector routing via embeddinggemma-2 (built-in semantic + user custom ports)
    if let Some(emb) = embedder {
        let semantic_ports: Vec<&PlumbPort> = all_ports
            .iter()
            .filter(|p| p.kind_hint == "semantic" || !p.builtin)
            .collect();
        if let Some(verdict) = try_route_semantic(trimmed, &semantic_ports, emb) {
            return verdict;
        }
    }

    PlumbVerdict::NoMatch {
        reason: "Kein eindeutiger deterministischer oder semantischer Port gefunden.".to_string(),
    }
}

fn try_route_semantic(
    input: &str,
    ports: &[&PlumbPort],
    embedder: &dyn TextEmbedder,
) -> Option<PlumbVerdict> {
    let query_vec = embedder.embed(input).ok()?;
    let mut scored: Vec<SemanticCandidate> = Vec::new();
    for port in ports {
        let port_text = format!("{}: {}", port.label_de, port.description);
        if let Ok(port_vec) = embedder.embed(&port_text) {
            let score = cosine_similarity(&query_vec, &port_vec);
            scored.push(SemanticCandidate {
                port_id: port.id.clone(),
                label_de: port.label_de.clone(),
                score,
            });
        }
    }
    scored.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let best = scored.first()?;
    let second_score = scored.get(1).map(|c| c.score).unwrap_or(0.0);
    if best.score >= SEMANTIC_MIN_SCORE && (best.score - second_score) >= SEMANTIC_MIN_MARGIN {
        let tier = ports
            .iter()
            .find(|p| p.id == best.port_id && !p.builtin)
            .map(|_| 3)
            .unwrap_or(2);
        return Some(PlumbVerdict::Routed {
            tier,
            port_id: best.port_id.clone(),
            label_de: best.label_de.clone(),
            target: input.to_string(),
            preview_de: format!(
                "Semantisch an »{}« geleitet (Ähnlichkeit {:.2}).",
                best.label_de, best.score
            ),
            color: None,
            line: None,
            column: None,
            score: Some(best.score),
        });
    }

    if best.score >= 0.35 {
        scored.truncate(3);
        return Some(PlumbVerdict::Ambiguous {
            candidates: scored,
            reason: "Mehrdeutige Eingabe — bitte Ziel-Port bestätigen statt zu raten.".to_string(),
        });
    }
    None
}

fn is_safe_http_url(s: &str) -> bool {
    let lower = s.to_lowercase();
    (lower.starts_with("https://") || lower.starts_with("http://"))
        && !s.contains(char::is_whitespace)
        && s.len() > 10
}

fn parse_email_target(s: &str) -> Option<String> {
    if let Some(addr) = s.strip_prefix("mailto:") {
        let clean = addr.trim();
        if clean.contains('@') && clean.contains('.') && !clean.contains(char::is_whitespace) {
            return Some(format!("mailto:{}", clean));
        }
        return None;
    }
    if !s.contains(char::is_whitespace) && !s.contains('/') {
        let mut parts = s.split('@');
        if let (Some(local), Some(domain), None) = (parts.next(), parts.next(), parts.next()) {
            if !local.is_empty() && domain.contains('.') && !domain.starts_with('.') {
                return Some(format!("mailto:{}", s));
            }
        }
    }
    None
}

fn split_path_line_col(raw: &str) -> (&str, Option<usize>, Option<usize>) {
    let parts: Vec<&str> = raw.rsplitn(3, ':').collect();
    if parts.len() == 3 {
        if let (Ok(col), Ok(line)) = (parts[0].parse::<usize>(), parts[1].parse::<usize>()) {
            return (parts[2], Some(line), Some(col));
        }
    }
    if parts.len() >= 2 {
        if let Ok(line) = parts[0].parse::<usize>() {
            let prefix_len = raw.len() - parts[0].len() - 1;
            return (&raw[..prefix_len], Some(line), None);
        }
    }
    (raw, None, None)
}

fn try_route_local_file(home_dir: &str, wdir: Option<&str>, raw: &str) -> Option<PlumbVerdict> {
    let (path_part, line, column) = split_path_line_col(raw);
    let looks_like_path = path_part.starts_with('/')
        || path_part.starts_with("~/")
        || path_part.starts_with("./")
        || path_part.contains('/');
    if !looks_like_path {
        return None;
    }

    let expanded = if let Some(rest) = path_part.strip_prefix("~/") {
        Path::new(home_dir).join(rest)
    } else if Path::new(path_part).is_relative() {
        let base = wdir
            .filter(|w| !w.trim().is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(home_dir));
        base.join(path_part)
    } else {
        PathBuf::from(path_part)
    };

    if expanded
        .components()
        .any(|c| matches!(c, Component::ParentDir))
    {
        return Some(PlumbVerdict::BlockedForbiddenPath {
            reason: "Pfad-Traversal (`..`) ist in Plumber-Dateipfaden blockiert.".to_string(),
        });
    }

    let expanded_str = expanded.to_string_lossy().to_string();
    if SafetyCage::classify_path_zone(&expanded_str) == SafetyZone::BlackForbidden
        || SafetyCage::is_sensitive_user_path(&expanded_str)
    {
        return Some(PlumbVerdict::BlockedForbiddenPath {
            reason: "Sicherheits-Grenze: Geschützter Pfad ist für Plumber gesperrt.".to_string(),
        });
    }

    // INV-P10: Canonicalize BEFORE checking existence/zones so symlinks into `~/.ssh`
    // or `platform/` are caught and blocked even when routed through `~/Pictures/link/...`.
    if fs::symlink_metadata(&expanded).is_ok() && !expanded.exists() {
        return Some(PlumbVerdict::BlockedForbiddenPath {
            reason: "Defekter symbolischer Link ist für Plumber gesperrt.".to_string(),
        });
    }
    if !expanded.exists() {
        return None;
    }
    let canonical = match fs::canonicalize(&expanded) {
        Ok(c) => c,
        Err(_) => {
            return Some(PlumbVerdict::BlockedForbiddenPath {
                reason: "Pfad konnte nicht sicher aufgelöst werden.".to_string(),
            });
        }
    };
    let canonical_str = canonical.to_string_lossy().to_string();
    if SafetyCage::classify_path_zone(&canonical_str) == SafetyZone::BlackForbidden
        || SafetyCage::is_sensitive_user_path(&canonical_str)
    {
        return Some(PlumbVerdict::BlockedForbiddenPath {
            reason: "Sicherheits-Grenze: Symlink verweist auf einen geschützten Pfad.".to_string(),
        });
    }

    let ext = canonical
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_lowercase())
        .unwrap_or_default();

    let (port_id, label_de) = match ext.as_str() {
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "svg" | "bmp" | "avif" => {
            ("image_view", "Bildbetrachter / Grafik")
        }
        "pdf" => ("pdf_view", "PDF-Dokumentbetrachter"),
        "mp3" | "wav" | "flac" | "ogg" | "opus" | "mp4" | "mkv" | "webm" | "mov" => {
            ("media_play", "Audio- & Video-Wiedergabe")
        }
        "blend" | "kra" | "xcf" | "afdesign" | "afphoto" | "afpub" => {
            ("design_open", "Kreativprojekt öffnen")
        }
        _ => ("editor_open", "Code- & Texteditor (mit Zeilenangabe)"),
    };

    let loc_suffix = match (line, column) {
        (Some(l), Some(c)) => format!(" (Zeile {}, Spalte {})", l, c),
        (Some(l), None) => format!(" (Zeile {})", l),
        _ => String::new(),
    };

    Some(PlumbVerdict::Routed {
        tier: 1,
        port_id: port_id.into(),
        label_de: label_de.into(),
        target: expanded_str.clone(),
        preview_de: format!("Datei → {} ({}){}", label_de, expanded_str, loc_suffix),
        color: None,
        line,
        column,
        score: None,
    })
}

fn verify_plumber_open_target(target: &str) -> Result<PathBuf, String> {
    let p = Path::new(target);
    if target.starts_with('-') || p.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err("Ungültiges Plumber-Dateiziel.".to_string());
    }
    let canon = fs::canonicalize(p)
        .map_err(|e| format!("Plumber-Dateiziel konnte nicht aufgelöst werden: {}", e))?;
    let canon_str = canon.to_string_lossy();
    if SafetyCage::classify_path_zone(&canon_str) == SafetyZone::BlackForbidden
        || SafetyCage::is_sensitive_user_path(&canon_str)
    {
        return Err("Sicherheits-Grenze: Geschützter Zielpfad wurde blockiert.".to_string());
    }
    Ok(canon)
}

/// Executes a routed verdict safely (`dry_run = true` performs zero side effects).
pub fn execute_verdict(
    home_dir: &str,
    verdict: &PlumbVerdict,
    dry_run: bool,
) -> Result<String, String> {
    let (port_id, target, preview_de) = match verdict {
        PlumbVerdict::Routed {
            port_id,
            target,
            preview_de,
            ..
        } => (port_id.as_str(), target.as_str(), preview_de.as_str()),
        PlumbVerdict::BlockedSecret { reason }
        | PlumbVerdict::BlockedForbiddenPath { reason }
        | PlumbVerdict::NoMatch { reason }
        | PlumbVerdict::Error { reason } => return Err(reason.clone()),
        PlumbVerdict::Ambiguous { reason, candidates } => {
            let names: Vec<String> = candidates
                .iter()
                .map(|c| format!("{} ({:.2})", c.label_de, c.score))
                .collect();
            return Err(format!("{} Kandidaten: {}", reason, names.join(", ")));
        }
    };

    if dry_run {
        return Ok(format!("Dry-Run: {}", preview_de));
    }

    if let Some(custom) = load_all_ports(home_dir)
        .into_iter()
        .find(|p| p.id == port_id && !p.builtin)
    {
        if let Some(cmd) = custom.command {
            if validate_port_command(&cmd) {
                let args: Vec<String> = cmd[1..]
                    .iter()
                    .map(|a| a.replace("{data}", target))
                    .collect();
                Command::new(&cmd[0])
                    .args(&args)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .map_err(|e| format!("Custom-Port {} fehlgeschlagen: {}", port_id, e))?;
                return Ok(format!("✓ {}", preview_de));
            }
        }
    }

    match port_id {
        "design_color" => {
            let wl_copy = resolve_system_bin("wl-copy");
            if let Ok(mut child) = Command::new(wl_copy)
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
            {
                if let Some(mut stdin) = child.stdin.take() {
                    use std::io::Write;
                    let _ = stdin.write_all(target.as_bytes());
                }
            }
            Ok(format!("✓ {} (HEX in Zwischenablage kopiert)", preview_de))
        }
        "web_open" => {
            let safe_url = SafetyCage::validate_public_web_url(target)
                .map_err(|e| format!("Sicherheits-Blockade (SSRF): {}", e))?;
            let opener = resolve_system_bin("xdg-open");
            Command::new(opener)
                .arg(safe_url)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|e| format!("xdg-open fehlgeschlagen: {}", e))?;
            Ok(format!("✓ {}", preview_de))
        }
        "comms" => {
            if !target.starts_with("mailto:") {
                return Err("Ungültiges Kommunikationsziel (nur mailto: erlaubt).".to_string());
            }
            let opener = resolve_system_bin("xdg-open");
            Command::new(opener)
                .arg(target)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|e| format!("xdg-open fehlgeschlagen: {}", e))?;
            Ok(format!("✓ {}", preview_de))
        }
        "image_view" | "design_open" | "editor_open" => {
            let canon = verify_plumber_open_target(target)?;
            let opener = resolve_system_bin("xdg-open");
            Command::new(opener)
                .arg(canon)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|e| format!("xdg-open fehlgeschlagen: {}", e))?;
            Ok(format!("✓ {}", preview_de))
        }
        "pdf_view" => {
            let canon = verify_plumber_open_target(target)?;
            let viewer = resolve_system_bin("zathura");
            let bin = if Path::new(&viewer).exists() {
                viewer
            } else {
                resolve_system_bin("xdg-open")
            };
            Command::new(bin)
                .args(["--", &canon.to_string_lossy()])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|e| format!("PDF-Start fehlgeschlagen: {}", e))?;
            Ok(format!("✓ {}", preview_de))
        }
        "media_play" => {
            let canon = verify_plumber_open_target(target)?;
            let mpv = resolve_system_bin("mpv");
            Command::new(mpv)
                .args(["--", &canon.to_string_lossy()])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|e| format!("mpv-Start fehlgeschlagen: {}", e))?;
            Ok(format!("✓ {}", preview_de))
        }
        _ => Ok(format!("✓ {}", preview_de)),
    }
}
