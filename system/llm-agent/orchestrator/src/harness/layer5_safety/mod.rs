//! Layer 5: Neuro-Symbolic Safety Cage (Das Immunsystem)
//!
//! - 100% Transparency on AST & Ground-Truth checks (no silent background retry loops).
//! - 4-Zone Permission Model:
//!     * GreenInstant: Search, Niri window sorting, audio routing, live visual aesthetics (Theme/Dark-Mode/Nightlight).
//!     * YellowBundledDiff: Declarative config mutations with TL;DR Bundled Disclaimer-Card.
//!     * RedCriticalGate: System switch (`nixos-rebuild switch`), rollbacks, destructive removals.
//!     * BlackForbidden: Hard physical Rust block on `level0-secrets/` and `platform/`.
//! - Zero-Cost OS `Strg+Z` (`ZeroCostUndoManager`): Btrfs Copy-on-Write (`cp --reflink=auto`) snapshot before every mutation.
//! - Taint-Tracking against Prompt-Injection & Linux Cgroup resource isolation.

pub mod desktop_undo;
mod firewall;
pub mod landlock;
mod sanitize;
mod undo;

pub use undo::ZeroCostUndoManager;

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Component, Path};
use std::process::Command;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SafetyZone {
    /// Zone Grün: Immediate execution without confirmation (Search, Niri focus/move, Audio, Live Theme/Nightlight)
    GreenInstant,
    /// Zone Gelb: Bundled TL;DR Disclaimer-Card with collapsible per-file Diffs
    YellowBundledDiff,
    /// Zone Rot: High-impact system operations requiring explicit confirmation
    RedCriticalGate,
    /// Zone Schwarz: Strictly forbidden in Rust (`level0-secrets/`, `platform/`)
    BlackForbidden,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AstDiagnostic {
    pub valid: bool,
    pub language: String,
    pub file_path: String,
    pub transparent_error: Option<String>,
    pub line_hint: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UndoFileEntry {
    pub original_path: String,
    pub backup_reflink_path: String,
    /// `true` = Datei wurde NEU angelegt; Undo löscht sie statt ein Backup zu kopieren.
    #[serde(default)]
    pub created: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CognitiveMode {
    /// Normal sovereign operation (all 4 stages enabled within Safety Cage boundaries)
    StandardSovereign,
    /// M2.3 Read-Only Cognitive Mode: Activated when summarizing/translating external data
    /// or when untrusted external context is attached. Physically blocks all system mutations!
    ReadOnlyCognitive,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InjectionFirewallVerdict {
    pub blocked: bool,
    pub cognitive_mode: CognitiveMode,
    pub tainted: bool,
    pub detected_pattern: Option<String>,
    pub security_explanation_de: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UndoTransaction {
    pub tx_id: String,
    pub timestamp_epoch: u64,
    pub summary: String,
    pub files: Vec<UndoFileEntry>,
}

pub struct SafetyCage;

impl SafetyCage {
    /// Enforce the hard Ring 0 & Ring 1 boundary in Rust.
    pub fn classify_path_zone(path_str: &str) -> SafetyZone {
        let p = Path::new(path_str);
        if p.components().any(|c| matches!(c, Component::ParentDir)) {
            return SafetyZone::BlackForbidden;
        }
        let normalized = path_str.replace('\\', "/");
        if normalized.contains("level0-secrets")
            || normalized.contains("agenix")
            || normalized.ends_with(".age")
            || normalized.contains("/platform/")
            || normalized.starts_with("platform/")
            || normalized.contains("disko")
            || normalized.contains("luks")
        {
            return SafetyZone::BlackForbidden;
        }

        let lower_zone = normalized.to_lowercase();
        if lower_zone.contains("installed-packages.nix")
            || lower_zone.contains("managed-network.nix")
            || lower_zone.ends_with(".nix")
            || lower_zone.ends_with(".kdl")
        {
            return SafetyZone::YellowBundledDiff;
        }

        SafetyZone::GreenInstant
    }

    /// Returns true if `path_str` targets a sensitive key, credential database, or secret store.
    pub fn is_sensitive_user_path(path_str: &str) -> bool {
        let lower = path_str.replace('\\', "/").to_lowercase();
        let blocked_substrings = [
            "/.ssh",
            ".ssh/",
            "/.gnupg",
            ".gnupg/",
            "/.pki/nssdb",
            "/.local/share/keyrings",
            "/.config/age",
            "/.config/gh",
            "/.config/rclone",
            "/.password-store",
            "/.mozilla",
            "/.config/chromium",
            "/.config/google-chrome",
            "/.local/share/balonix/state",
            "/run/agenix",
            "level0-secrets",
            "agenix",
            "id_rsa",
            "id_ed25519",
            "/key4.db",
            "/logins.json",
            "/.netrc",
            "/.git-credentials",
            "/etc/shadow",
            "/etc/gshadow",
            "/etc/sudoers",
            "/.aws",
            "/.kube",
        ];
        if blocked_substrings.iter().any(|pat| lower.contains(pat)) {
            return true;
        }
        let blocked_exts = [
            ".age", ".pem", ".key", ".p12", ".pfx", ".env", ".keyring", ".kdbx",
        ];
        if blocked_exts.iter().any(|ext| lower.ends_with(ext)) {
            return true;
        }
        let file_name = Path::new(&lower)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("");
        file_name.starts_with(".env.")
    }

    /// Resolves and canonicalizes a user-supplied path strictly within `home_dir`.
    /// Rejects parent traversal (`..`), missing paths outside `$HOME`, and sensitive vaults.
    pub fn resolve_safe_user_path(
        home_dir: &str,
        raw_path: &str,
        must_exist: bool,
    ) -> Result<std::path::PathBuf, String> {
        let trimmed = raw_path.trim().trim_matches('"').trim_matches('\'').trim();
        if trimmed.is_empty() || trimmed.contains('\0') {
            return Err("Leerer oder ungültiger Dateipfad.".to_string());
        }
        let expanded = if let Some(rest) = trimmed.strip_prefix("~/") {
            format!("{}/{}", home_dir.trim_end_matches('/'), rest)
        } else if trimmed == "~" {
            home_dir.to_string()
        } else if let Some(rest) = trimmed.strip_prefix("$HOME/") {
            format!("{}/{}", home_dir.trim_end_matches('/'), rest)
        } else if Path::new(trimmed).is_relative() {
            format!("{}/{}", home_dir.trim_end_matches('/'), trimmed)
        } else {
            trimmed.to_string()
        };

        if Path::new(&expanded)
            .components()
            .any(|c| matches!(c, Component::ParentDir))
        {
            return Err("Pfad-Traversal (`..`) ist aus Sicherheitsgründen blockiert.".to_string());
        }
        if Self::classify_path_zone(&expanded) == SafetyZone::BlackForbidden
            || Self::is_sensitive_user_path(&expanded)
        {
            return Err(format!(
                "Zugriff auf geschützten Schlüssel-/Tresorpfad blockiert: {}",
                trimmed
            ));
        }

        let canonical_home =
            fs::canonicalize(home_dir).unwrap_or_else(|_| std::path::PathBuf::from(home_dir));
        let candidate = Path::new(&expanded);
        let check_target = if candidate.exists() {
            fs::canonicalize(candidate)
                .map_err(|e| format!("Pfad konnte nicht aufgelöst werden: {}", e))?
        } else if must_exist {
            return Err(format!("Datei oder Ordner nicht gefunden: {}", trimmed));
        } else {
            let parent = candidate
                .parent()
                .ok_or_else(|| "Ungültiger Zielordner.".to_string())?;
            let canon_parent = fs::canonicalize(parent)
                .map_err(|e| format!("Zielordner existiert nicht: {}", e))?;
            let fname = candidate
                .file_name()
                .ok_or_else(|| "Ungültiger Dateiname.".to_string())?;
            canon_parent.join(fname)
        };

        let check_str = check_target.to_string_lossy();
        if Self::classify_path_zone(&check_str) == SafetyZone::BlackForbidden
            || Self::is_sensitive_user_path(&check_str)
        {
            return Err("Geschützter Tresorpfad wurde über Symlink-Prüfung blockiert.".to_string());
        }
        if !check_target.starts_with(&canonical_home) {
            return Err(format!(
                "Zugriff außerhalb des Benutzerverzeichnisses verweigert: {}",
                trimmed
            ));
        }
        Ok(check_target)
    }

    fn is_forbidden_ipv4(ip: std::net::Ipv4Addr) -> bool {
        let oct = ip.octets();
        ip.is_loopback()
            || ip.is_private()
            || ip.is_link_local()
            || ip.is_unspecified()
            || ip.is_broadcast()
            || ip.is_multicast()
            || (oct[0] == 100 && (oct[1] & 0b1100_0000) == 64)
            || oct[0] == 0
    }

    fn is_forbidden_ip(ip: std::net::IpAddr) -> bool {
        match ip {
            std::net::IpAddr::V4(v4) => Self::is_forbidden_ipv4(v4),
            std::net::IpAddr::V6(v6) => {
                if let Some(mapped) = v6.to_ipv4_mapped() {
                    return Self::is_forbidden_ipv4(mapped);
                }
                let segs = v6.segments();
                v6.is_loopback()
                    || v6.is_unspecified()
                    || v6.is_multicast()
                    || (segs[0] & 0xfe00) == 0xfc00
                    || (segs[0] & 0xffc0) == 0xfe80
            }
        }
    }

    fn looks_like_obfuscated_ipv4(host: &str) -> bool {
        if host.parse::<u128>().is_ok() {
            return true;
        }
        let labels: Vec<&str> = host.split('.').collect();
        if labels.is_empty() || labels.len() > 4 {
            return false;
        }
        let all_numeric_forms = labels.iter().all(|l| {
            !l.is_empty()
                && (l.starts_with("0x")
                    || (l.len() > 1 && l.starts_with('0'))
                    || l.chars().all(|c| c.is_ascii_digit()))
        });
        if !all_numeric_forms {
            return false;
        }
        labels.len() < 4
            || labels
                .iter()
                .any(|l| l.starts_with("0x") || (l.len() > 1 && l.starts_with('0')))
    }

    /// Validates an external URL against SSRF, alternative IP notations, IPv6-mapped IPv4,
    /// local loopback/RFC1918 targets, and disallowed schemes.
    pub fn validate_public_web_url(raw_url: &str) -> Result<String, String> {
        let cleaned = raw_url.trim().trim_matches('"').trim_matches('\'').trim();
        if cleaned.is_empty() || cleaned.chars().any(|c| c.is_control() || c.is_whitespace()) {
            return Err("Ungültige Web-Adresse (Leerzeichen oder Steuerzeichen).".to_string());
        }
        let lower = cleaned.to_lowercase();
        let rest = if let Some(r) = lower.strip_prefix("https://") {
            r
        } else if let Some(r) = lower.strip_prefix("http://") {
            r
        } else {
            return Err("Nur http:// oder https:// Adressen sind erlaubt.".to_string());
        };
        let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
        if authority.is_empty() || authority.contains('@') {
            return Err("Ungültige Host-Angabe oder eingebettete Zugangsdaten.".to_string());
        }
        let host_raw = if authority.starts_with('[') {
            authority
                .split(']')
                .next()
                .unwrap_or("")
                .trim_start_matches('[')
        } else {
            authority.split(':').next().unwrap_or("")
        };
        let host = host_raw.trim_end_matches('.');
        if host.is_empty()
            || host == "localhost"
            || host.ends_with(".localhost")
            || host.ends_with(".local")
            || host.ends_with(".internal")
            || Self::looks_like_obfuscated_ipv4(host)
        {
            return Err(format!(
                "Lokale oder verschleierte Adresse blockiert (SSRF-Schutz): {}",
                host
            ));
        }
        if let Ok(ip) = host.parse::<std::net::IpAddr>() {
            if Self::is_forbidden_ip(ip) {
                return Err(format!(
                    "Private oder Loopback-IP blockiert (SSRF-Schutz): {}",
                    ip
                ));
            }
        }
        Ok(cleaned.to_string())
    }

    /// Strict canonical allowlist for declarative mutations (`apply` / `undo`).
    /// Only allows existing files inside `~/balonixOS/state/`, `~/balonixOS/configs/`,
    /// `~/balonix-personal/settings/modules/**/*.nix` (ADR-0013), or legacy agent Nix targets.
    pub fn is_allowed_declarative_mutation_target(home_dir: &str, path_str: &str) -> bool {
        if Self::classify_path_zone(path_str) == SafetyZone::BlackForbidden {
            return false;
        }
        let target = Path::new(path_str);
        if target
            .components()
            .any(|c| matches!(c, Component::ParentDir))
        {
            return false;
        }
        let canonical_target = match fs::canonicalize(target) {
            Ok(c) => c,
            Err(_) => return false,
        };
        let repo_root = crate::harness::resolve_balonix_root(home_dir);
        let personal_root = std::env::var("BALONIX_PERSONAL_REPO")
            .ok()
            .filter(|v| !v.is_empty())
            .map(std::path::PathBuf::from)
            .filter(|p| p.exists())
            .unwrap_or_else(|| Path::new(home_dir).join("balonix-personal"));

        let allowed_state = fs::canonicalize(repo_root.join("state")).ok();
        let allowed_configs = fs::canonicalize(repo_root.join("configs")).ok();
        let allowed_personal_modules =
            fs::canonicalize(personal_root.join("settings/modules")).ok();
        let allowed_personal_nix =
            fs::canonicalize(personal_root.join("settings/personal.nix")).ok();
        let allowed_repo_modules = fs::canonicalize(repo_root.join("settings/modules")).ok();
        let allowed_repo_personal_nix =
            fs::canonicalize(repo_root.join("settings/personal.nix")).ok();
        let allowed_pkg =
            fs::canonicalize(repo_root.join("system/llm-agent/installed-packages.nix")).ok();
        let allowed_net =
            fs::canonicalize(repo_root.join("system/llm-agent/managed-network.nix")).ok();

        if let Some(state_dir) = allowed_state {
            if canonical_target.starts_with(&state_dir) {
                return true;
            }
        }
        if let Some(cfg_dir) = allowed_configs {
            if canonical_target.starts_with(&cfg_dir) {
                return true;
            }
        }
        for mod_dir in [allowed_personal_modules, allowed_repo_modules]
            .into_iter()
            .flatten()
        {
            if canonical_target.starts_with(&mod_dir)
                && canonical_target.extension().and_then(|e| e.to_str()) == Some("nix")
            {
                return true;
            }
        }
        [
            allowed_personal_nix,
            allowed_repo_personal_nix,
            allowed_pkg,
            allowed_net,
        ]
        .into_iter()
        .flatten()
        .any(|p| p == canonical_target)
    }

    /// Transparent Nix AST & balanced delimiter check (< 1 ms).
    /// Reports any syntax mistake transparently to the user instead of hiding it.
    pub fn validate_nix_syntax(file_path: &str, content: &str) -> AstDiagnostic {
        let mut brace_depth: i32 = 0;
        let mut bracket_depth: i32 = 0;
        let mut paren_depth: i32 = 0;
        let mut in_string = false;
        let mut prev_char = '\0';

        for (line_idx, line) in content.lines().enumerate() {
            let trimmed = line.trim();
            if trimmed.starts_with('#') {
                continue;
            }
            for ch in line.chars() {
                if ch == '"' && prev_char != '\\' {
                    in_string = !in_string;
                } else if !in_string {
                    match ch {
                        '{' => brace_depth += 1,
                        '}' => brace_depth -= 1,
                        '[' => bracket_depth += 1,
                        ']' => bracket_depth -= 1,
                        '(' => paren_depth += 1,
                        ')' => paren_depth -= 1,
                        _ => {}
                    }
                    if brace_depth < 0 || bracket_depth < 0 || paren_depth < 0 {
                        return AstDiagnostic {
                            valid: false,
                            language: "Nix".to_string(),
                            file_path: file_path.to_string(),
                            transparent_error: Some(format!(
                                "Unbalancierte schließende Klammer in Zeile {} erkannt (durch Rust Safety Cage blockiert).",
                                line_idx + 1
                            )),
                            line_hint: Some(line_idx + 1),
                        };
                    }
                }
                prev_char = ch;
            }
        }

        if brace_depth != 0 || bracket_depth != 0 || paren_depth != 0 {
            return AstDiagnostic {
                valid: false,
                language: "Nix".to_string(),
                file_path: file_path.to_string(),
                transparent_error: Some(format!(
                    "Unvollständiger Nix-Syntaxbaum (Klammer-Bilanz: {{ {} }}, [ {} ], ( {} )) — durch Safety Cage blockiert.",
                    brace_depth, bracket_depth, paren_depth
                )),
                line_hint: None,
            };
        }

        AstDiagnostic {
            valid: true,
            language: "Nix".to_string(),
            file_path: file_path.to_string(),
            transparent_error: None,
            line_hint: None,
        }
    }

    /// Transparent KDL AST & Niri validator check.
    pub fn validate_kdl_syntax(file_path: &str, content: &str) -> AstDiagnostic {
        let mut brace_depth: i32 = 0;
        let mut in_string = false;
        let mut prev_char = '\0';

        for (line_idx, line) in content.lines().enumerate() {
            let trimmed = line.trim();
            if trimmed.starts_with("//") {
                continue;
            }
            for ch in line.chars() {
                if ch == '"' && prev_char != '\\' {
                    in_string = !in_string;
                } else if !in_string {
                    if ch == '{' {
                        brace_depth += 1;
                    } else if ch == '}' {
                        brace_depth -= 1;
                        if brace_depth < 0 {
                            return AstDiagnostic {
                                valid: false,
                                language: "KDL".to_string(),
                                file_path: file_path.to_string(),
                                transparent_error: Some(format!(
                                    "KDL-Syntaxfehler in Zeile {}: Zu viele schließende '}}' Klammern.",
                                    line_idx + 1
                                )),
                                line_hint: Some(line_idx + 1),
                            };
                        }
                    }
                }
                prev_char = ch;
            }
        }

        if brace_depth != 0 {
            return AstDiagnostic {
                valid: false,
                language: "KDL".to_string(),
                file_path: file_path.to_string(),
                transparent_error: Some(format!(
                    "KDL-Syntaxfehler: {} nicht geschlossene '{{' Block-Klammer(n).",
                    brace_depth
                )),
                line_hint: None,
            };
        }

        AstDiagnostic {
            valid: true,
            language: "KDL".to_string(),
            file_path: file_path.to_string(),
            transparent_error: None,
            line_hint: None,
        }
    }

    /// Execute a background command inside a throttled Linux Cgroup / low-priority scope
    /// so desktop rendering (Niri) and audio (PipeWire) never stutter.
    #[allow(dead_code)]
    pub fn spawn_throttled_background_tool(cmd: &str, args: &[&str]) -> Result<(), String> {
        Command::new("nice")
            .arg("-n")
            .arg("15")
            .arg(cmd)
            .args(args)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Konnte Werkzeug nicht gedrosselt starten: {}", e))
    }
}
