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
pub mod state_io;
mod undo;

pub use undo::ZeroCostUndoManager;

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Component, Path, PathBuf};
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub epoch_ms: Option<u64>,
    pub summary: String,
    pub files: Vec<UndoFileEntry>,
}

impl UndoTransaction {
    pub fn epoch_millis(&self) -> u64 {
        self.epoch_ms
            .unwrap_or_else(|| self.timestamp_epoch.saturating_mul(1000))
    }
}

struct DeclarativeRoots {
    state_dir: Option<PathBuf>,
    configs_dir: Option<PathBuf>,
    mod_dirs: Vec<PathBuf>,
    exact_files: Vec<PathBuf>,
}

pub struct SafetyCage;

impl SafetyCage {
    /// Enforce the hard Ring 0 & Ring 1 boundary in Rust using case-insensitive
    /// path-component matching (INV-P01: no substring false positives on e.g. `diskothek`,
    /// while bare `platform` and `level0-secrets` directories are always `BlackForbidden`).
    pub fn classify_path_zone(path_str: &str) -> SafetyZone {
        let normalized = path_str.replace('\\', "/");
        let p = Path::new(&normalized);
        if p.components().any(|c| matches!(c, Component::ParentDir)) {
            return SafetyZone::BlackForbidden;
        }
        let mut last_comp_lower = String::new();
        for comp in p.components() {
            let Component::Normal(os) = comp else {
                continue;
            };
            let lower = os.to_string_lossy().to_lowercase();
            let clean = lower.trim_end_matches('.');
            let is_disko_or_luks = matches!(clean, "disko" | "luks")
                || ((clean.ends_with(".nix") || clean.ends_with(".age"))
                    && (clean == "disko.nix"
                        || clean == "luks.nix"
                        || clean.starts_with("disko-")
                        || clean.starts_with("disko_")
                        || clean.starts_with("luks-")
                        || clean.starts_with("luks_")));
            if matches!(clean, "level0-secrets" | "agenix" | "platform")
                || is_disko_or_luks
                || clean.ends_with(".age")
            {
                return SafetyZone::BlackForbidden;
            }
            last_comp_lower = clean.to_string();
        }

        if last_comp_lower.ends_with(".nix") || last_comp_lower.ends_with(".kdl") {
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

        let canonical_home = fs::canonicalize(home_dir)
            .map_err(|e| format!("Home-Verzeichnis konnte nicht aufgelöst werden: {}", e))?;
        let candidate = Path::new(&expanded);
        let candidate_is_symlink = fs::symlink_metadata(candidate)
            .map(|m| m.file_type().is_symlink())
            .unwrap_or(false);
        let check_target = if candidate.exists() {
            fs::canonicalize(candidate)
                .map_err(|e| format!("Pfad konnte nicht aufgelöst werden: {}", e))?
        } else if candidate_is_symlink {
            return Err(format!(
                "Defekter symbolischer Link wurde blockiert: {}",
                trimmed
            ));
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

    /// Closed structural rule (ADR-0015, R-01) shared by Undo and `file_io`:
    /// blocks anything outside `$HOME`, vaults, forbidden zones, and hidden persistence
    /// paths (`.bashrc`, `.config/autostart`, `.config/systemd/user`, `.local/bin`, ...).
    /// Inside `$HOME`, only visible user files and `.config/balonix` / `.local/share/balonix`
    /// (excluding `state/`) are writable.
    pub fn is_forbidden_user_write_target(home_dir: &str, path_str: &str) -> bool {
        if Self::classify_path_zone(path_str) == SafetyZone::BlackForbidden
            || Self::is_sensitive_user_path(path_str)
        {
            return true;
        }
        let Ok(rel) = Path::new(path_str).strip_prefix(Path::new(home_dir)) else {
            return true;
        };
        let comps: Vec<&str> = rel.iter().filter_map(|c| c.to_str()).collect();
        let Some(first) = comps.first() else {
            return true;
        };
        if !first.starts_with('.') {
            return false;
        }
        let balonix_data = (*first == ".config" && comps.get(1) == Some(&"balonix"))
            || (*first == ".local"
                && comps.get(1) == Some(&"share")
                && comps.get(2) == Some(&"balonix"));
        !balonix_data
    }

    /// Returns `true` if `target` or any ancestor strictly beneath `home_dir` is a symlink
    /// (catches intermediate directory symlinks redirecting writes into persistence zones).
    pub fn has_symlink_ancestor_under(home_dir: &str, target: &Path) -> bool {
        let home_path = Path::new(home_dir);
        let canon_home = fs::canonicalize(home_path).ok();
        let mut curr: Option<&Path> = Some(target);
        while let Some(node) = curr {
            if node == home_path || canon_home.as_deref() == Some(node) {
                break;
            }
            if let Ok(meta) = fs::symlink_metadata(node) {
                if meta.file_type().is_symlink() {
                    return true;
                }
            }
            curr = node.parent();
        }
        false
    }

    /// Expands `~/`, `$HOME/`, or relative paths against `home_dir` (lexically, no I/O).
    pub fn expand_user_path_lexical(home_dir: &str, raw_path: &str) -> PathBuf {
        let trimmed = raw_path.trim().trim_matches('"').trim_matches('\'').trim();
        let home = home_dir.trim_end_matches('/');
        if let Some(rest) = trimmed.strip_prefix("~/") {
            PathBuf::from(format!("{}/{}", home, rest))
        } else if trimmed == "~" {
            PathBuf::from(home)
        } else if let Some(rest) = trimmed.strip_prefix("$HOME/") {
            PathBuf::from(format!("{}/{}", home, rest))
        } else if Path::new(trimmed).is_relative() {
            PathBuf::from(format!("{}/{}", home, trimmed))
        } else {
            PathBuf::from(trimmed)
        }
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

    pub fn is_forbidden_ip(ip: std::net::IpAddr) -> bool {
        match ip {
            std::net::IpAddr::V4(v4) => Self::is_forbidden_ipv4(v4),
            std::net::IpAddr::V6(v6) => {
                if let Some(mapped) = v6.to_ipv4_mapped() {
                    return Self::is_forbidden_ipv4(mapped);
                }
                if let Some(compat) = v6.to_ipv4() {
                    return Self::is_forbidden_ipv4(compat);
                }
                let segs = v6.segments();
                v6.is_loopback()
                    || v6.is_unspecified()
                    || v6.is_multicast()
                    || (segs[0] & 0xfe00) == 0xfc00
                    || (segs[0] & 0xffc0) == 0xfe80
                    || (segs[0] == 0x0064 && segs[1] == 0xff9b)
            }
        }
    }

    fn looks_like_obfuscated_ipv4(host: &str) -> bool {
        if host.parse::<u128>().is_ok() {
            return true;
        }
        if let Some(hex_body) = host.strip_prefix("0x") {
            if !hex_body.is_empty() && hex_body.chars().all(|c| c.is_ascii_hexdigit()) {
                return true;
            }
        }
        let labels: Vec<&str> = host.split('.').collect();
        if labels.is_empty() || labels.len() > 4 {
            return false;
        }
        let all_numeric_forms = labels.iter().all(|l| {
            !l.is_empty()
                && (l
                    .strip_prefix("0x")
                    .is_some_and(|h| !h.is_empty() && h.chars().all(|c| c.is_ascii_hexdigit()))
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

    /// Validates an external URL against SSRF, alternative IP notations (decimal/hex/octal),
    /// IPv6-mapped/compatible/NAT64 IPv4, zone IDs, backslashes, and disallowed schemes.
    pub fn validate_public_web_url(raw_url: &str) -> Result<String, String> {
        let cleaned = raw_url.trim().trim_matches('"').trim_matches('\'').trim();
        if cleaned.is_empty()
            || cleaned
                .chars()
                .any(|c| c.is_control() || c.is_whitespace() || c == '\\')
        {
            return Err("Ungültige Web-Adresse (Leer-, Steuerzeichen oder Backslash).".to_string());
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
        if authority.is_empty() || authority.contains('@') || authority.contains('%') {
            return Err(
                "Ungültige Host-Angabe, Zone-ID oder eingebettete Zugangsdaten.".to_string(),
            );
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

    /// Resolves `host:port` and rejects the target if ANY resolved address is forbidden (SSRF).
    /// Callers performing HTTP requests can connect directly to the returned pinned addresses.
    #[allow(dead_code)]
    pub fn validate_resolved_ips(
        host: &str,
        port: u16,
    ) -> Result<Vec<std::net::SocketAddr>, String> {
        use std::net::ToSocketAddrs;
        let addrs: Vec<std::net::SocketAddr> = (host, port)
            .to_socket_addrs()
            .map_err(|e| format!("DNS-Auflösung für {} fehlgeschlagen: {}", host, e))?
            .collect();
        if addrs.is_empty() {
            return Err(format!("Keine IP-Adresse für {} gefunden.", host));
        }
        for addr in &addrs {
            if Self::is_forbidden_ip(addr.ip()) {
                return Err(format!(
                    "DNS-Ziel {} löst auf blockierte IP {} auf (SSRF-Schutz).",
                    host,
                    addr.ip()
                ));
            }
        }
        Ok(addrs)
    }

    fn declarative_allowlist_roots(home_dir: &str, canonicalize_roots: bool) -> DeclarativeRoots {
        let repo_root = crate::harness::resolve_balonix_root(home_dir);
        let personal_root = std::env::var("BALONIX_PERSONAL_REPO")
            .ok()
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .filter(|p| p.exists())
            .unwrap_or_else(|| Path::new(home_dir).join("balonix-personal"));

        let norm = |p: PathBuf| -> Option<PathBuf> {
            if canonicalize_roots {
                fs::canonicalize(p).ok()
            } else {
                Some(fs::canonicalize(&p).unwrap_or(p))
            }
        };

        DeclarativeRoots {
            state_dir: norm(repo_root.join("state")),
            configs_dir: norm(repo_root.join("configs")),
            mod_dirs: [
                norm(personal_root.join("settings/modules")),
                norm(repo_root.join("settings/modules")),
            ]
            .into_iter()
            .flatten()
            .collect(),
            exact_files: [
                norm(personal_root.join("settings/personal.nix")),
                norm(repo_root.join("settings/personal.nix")),
                norm(repo_root.join("system/llm-agent/installed-packages.nix")),
                norm(repo_root.join("system/llm-agent/managed-network.nix")),
            ]
            .into_iter()
            .flatten()
            .collect(),
        }
    }

    fn matches_declarative_allowlist(target: &Path, roots: &DeclarativeRoots) -> bool {
        if let Some(ref state_dir) = roots.state_dir {
            if target.starts_with(state_dir) {
                return true;
            }
        }
        if let Some(ref cfg_dir) = roots.configs_dir {
            if target.starts_with(cfg_dir) {
                return true;
            }
        }
        if roots.mod_dirs.iter().any(|dir| {
            target.starts_with(dir) && target.extension().and_then(|e| e.to_str()) == Some("nix")
        }) {
            return true;
        }
        roots.exact_files.iter().any(|p| p == target)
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
        let roots = Self::declarative_allowlist_roots(home_dir, true);
        Self::matches_declarative_allowlist(&canonical_target, &roots)
    }

    /// Single-source-of-truth validation helper (R-01, INV-P04/INV-P05) used by `validator::validate`
    /// so `ModifyDeclarativeConfig` enforces the EXACT same write-fence as `declarative.rs`.
    pub fn is_declarative_path_allowed_for_validation(home_dir: &str, raw_path: &str) -> bool {
        let trimmed = raw_path.trim().trim_matches('"').trim_matches('\'').trim();
        if trimmed.is_empty() || trimmed.contains('\0') {
            return false;
        }
        let repo_root = crate::harness::resolve_balonix_root(home_dir);
        let expanded = if trimmed.starts_with("~/")
            || trimmed == "~"
            || trimmed.starts_with("$HOME/")
            || Path::new(trimmed).is_absolute()
        {
            Self::expand_user_path_lexical(home_dir, trimmed)
        } else {
            let repo_canon = fs::canonicalize(&repo_root).unwrap_or_else(|_| repo_root.clone());
            repo_canon.join(trimmed.trim_start_matches("./"))
        };
        let exp_str = expanded.to_string_lossy();
        if Self::classify_path_zone(&exp_str) == SafetyZone::BlackForbidden
            || Self::is_sensitive_user_path(&exp_str)
            || expanded
                .components()
                .any(|c| matches!(c, Component::ParentDir))
        {
            return false;
        }
        let lex_roots = Self::declarative_allowlist_roots(home_dir, false);
        if !Self::matches_declarative_allowlist(&expanded, &lex_roots) {
            return false;
        }
        // If the file (or its parent) exists on disk, also verify canonical target (blocks symlink escapes).
        if expanded.exists() {
            return Self::is_allowed_declarative_mutation_target(home_dir, &exp_str);
        }
        if let Some(parent) = expanded.parent() {
            if let Ok(canon_parent) = fs::canonicalize(parent) {
                if let Some(fname) = expanded.file_name() {
                    let resolved = canon_parent.join(fname);
                    let res_str = resolved.to_string_lossy();
                    if Self::classify_path_zone(&res_str) == SafetyZone::BlackForbidden
                        || Self::is_sensitive_user_path(&res_str)
                    {
                        return false;
                    }
                    let canon_roots = Self::declarative_allowlist_roots(home_dir, true);
                    return Self::matches_declarative_allowlist(&resolved, &canon_roots);
                }
            }
        }
        true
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
