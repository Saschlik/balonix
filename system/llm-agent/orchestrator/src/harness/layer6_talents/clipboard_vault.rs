//! Zwischenablage-Verlauf & Textbausteine (`clipboard_vault`)
//!
//! - Speichert lokale Clipboard-Verläufe (`clipboard_history.json`, max. 50) und
//!   Textbausteine (`snippets.json`) mit `0o600` Rechten.
//! - Filtert erkannte Secrets/Keys/Tokens (`looks_like_secret`) und verweigert
//!   Captures aus geschützten Privacy-Blockout-Fenstern (`is_sensitive_app_blocked`).

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::schedule::now_epoch_secs;
use super::vision::is_sensitive_app_blocked;
use crate::harness::layer3_perception::FocusedWindowContext;

const MAX_HISTORY_ENTRIES: usize = 50;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClipboardVaultIntent {
    Capture,
    History { filter: Option<String> },
    Copy { selector: String },
    SnippetList,
    SnippetSave { name: String, text: String },
    SnippetDelete { name: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct HistoryEntry {
    text: String,
    captured_epoch: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct HistoryFile {
    #[serde(default)]
    entries: Vec<HistoryEntry>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct SnippetsFile {
    #[serde(default)]
    snippets: BTreeMap<String, String>,
}

/// Erkennt gängige API-Tokens, Private Keys oder Secret-Präfixe, damit diese
/// niemals im Klartext in den Clipboard-Verlauf wandern.
pub fn looks_like_secret(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return false;
    }
    let upper = trimmed.to_uppercase();
    if upper.contains("BEGIN RSA PRIVATE KEY")
        || upper.contains("BEGIN OPENSSH PRIVATE KEY")
        || upper.contains("BEGIN PRIVATE KEY")
        || upper.contains("AGE-SECRET-KEY-")
    {
        return true;
    }
    for prefix in ["ghp_", "github_pat_", "sk-", "AIza", "AKIA", "Bearer "] {
        if trimmed.contains(prefix) {
            return true;
        }
    }
    false
}

fn default_history_path(home_dir: &str) -> PathBuf {
    let base = std::env::var("XDG_DATA_HOME")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(home_dir).join(".local/share"));
    base.join("balonix/state/clipboard_history.json")
}

fn default_snippets_path(home_dir: &str) -> PathBuf {
    let base = std::env::var("XDG_CONFIG_HOME")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(home_dir).join(".config"));
    base.join("balonix/snippets.json")
}

fn write_private_json<T: Serialize>(path: &Path, val: &T) -> Result<(), String> {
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

fn sanitize_snippet_name(raw: &str) -> Result<String, String> {
    let clean: String = raw
        .trim()
        .to_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let trimmed = clean.trim_matches('-').to_string();
    if trimmed.is_empty() || trimmed.len() > 32 {
        return Err("Snippet-Name muss 1–32 Zeichen lang sein.".to_string());
    }
    Ok(trimmed)
}

impl ClipboardVaultIntent {
    /// Parst `[ACTION:vault <capture|history|copy|snippet ...>]`.
    pub fn parse_tool(cmd: &str) -> Option<Result<Self, String>> {
        let trimmed = cmd.trim();
        let lower = trimmed.to_lowercase();
        let rest = if lower == "vault" {
            return Some(Ok(Self::History { filter: None }));
        } else if lower.starts_with("vault ") {
            trimmed.get(6..)?.trim()
        } else {
            return None;
        };

        let mut parts = rest.splitn(2, char::is_whitespace);
        let sub = parts.next()?.trim().to_lowercase();
        let tail = parts.next().unwrap_or("").trim();

        match sub.as_str() {
            "capture" | "save_clip" | "merke" => Some(Ok(Self::Capture)),
            "history" | "verlauf" | "list" => Some(Ok(Self::History {
                filter: (!tail.is_empty()).then(|| tail.to_string()),
            })),
            "copy" | "kopiere" | "paste" => {
                if tail.is_empty() {
                    Some(Err(
                        "Bitte Index (z. B. `1`) oder Snippet-Name angeben.".to_string()
                    ))
                } else {
                    Some(Ok(Self::Copy {
                        selector: tail.to_string(),
                    }))
                }
            }
            "snippet" | "snippets" => {
                if tail.is_empty() {
                    return Some(Ok(Self::SnippetList));
                }
                let mut sp = tail.splitn(2, char::is_whitespace);
                let ssub = sp.next().unwrap_or("").trim().to_lowercase();
                let stail = sp.next().unwrap_or("").trim();
                match ssub.as_str() {
                    "list" | "liste" => Some(Ok(Self::SnippetList)),
                    "save" | "add" | "speichern" => {
                        let Some((name_raw, text_raw)) = stail.split_once('|') else {
                            return Some(Err(
                                "Format: `vault snippet save <name> | <text>`".to_string()
                            ));
                        };
                        match sanitize_snippet_name(name_raw) {
                            Ok(name) if !text_raw.trim().is_empty() => {
                                Some(Ok(Self::SnippetSave {
                                    name,
                                    text: text_raw.trim().to_string(),
                                }))
                            }
                            Ok(_) => Some(Err("Snippet-Text darf nicht leer sein.".to_string())),
                            Err(e) => Some(Err(e)),
                        }
                    }
                    "delete" | "rm" | "remove" | "loeschen" | "löschen" => {
                        match sanitize_snippet_name(stail) {
                            Ok(name) => Some(Ok(Self::SnippetDelete { name })),
                            Err(e) => Some(Err(e)),
                        }
                    }
                    _ => Some(Ok(Self::Copy {
                        selector: tail.to_string(),
                    })),
                }
            }
            _ => Some(Err(format!(
                "Unbekannte Vault-Aktion »{}« (erlaubt: capture, history, copy, snippet).",
                sub
            ))),
        }
    }
}

fn read_wayland_clipboard() -> Result<String, String> {
    let wl_paste = crate::harness::resolve_system_bin("wl-paste");
    let out = Command::new(&wl_paste)
        .args(["--no-newline"])
        .output()
        .map_err(|e| format!("`wl-paste` Fehler: {}", e))?;
    if !out.status.success() {
        return Err("Zwischenablage ist leer oder enthält keinen Text.".to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

fn write_wayland_clipboard(text: &str) -> Result<(), String> {
    let wl_copy = crate::harness::resolve_system_bin("wl-copy");
    let mut child = Command::new(&wl_copy)
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|e| format!("`wl-copy` Fehler: {}", e))?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(text.as_bytes());
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    if !status.success() {
        return Err("`wl-copy` konnte Text nicht kopieren.".to_string());
    }
    Ok(())
}

/// Testbare Ausführung mit injizierten Pfaden & Clipboard-Callbacks.
#[allow(clippy::too_many_arguments)]
pub fn execute_clipboard_vault_with<R, W>(
    home_dir: &str,
    history_path: &Path,
    snippets_path: &Path,
    intent: &ClipboardVaultIntent,
    focused: Option<&FocusedWindowContext>,
    now_epoch: u64,
    read_clip: R,
    write_clip: W,
) -> Result<String, String>
where
    R: FnOnce() -> Result<String, String>,
    W: FnOnce(&str) -> Result<(), String>,
{
    match intent {
        ClipboardVaultIntent::Capture => {
            if let Some(ctx) = focused {
                if ctx.is_privacy_blocked || is_sensitive_app_blocked(home_dir, &ctx.app_id) {
                    return Err(format!(
                        "🛡️ Privacy-Blockout aktiv: Zwischenablage aus »{}« wird nicht gespeichert.",
                        ctx.app_id
                    ));
                }
            }
            let text = read_clip()?;
            let trimmed = text.trim();
            if trimmed.is_empty() {
                return Err("Zwischenablage ist leer.".to_string());
            }
            if looks_like_secret(trimmed) {
                return Err(
                    "🛡️ Secret-Filter: Erkannter Schlüssel/Token wird nicht im Verlauf gespeichert."
                        .to_string(),
                );
            }
            let mut hist: HistoryFile = fs::read_to_string(history_path)
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default();
            hist.entries.retain(|e| e.text != text);
            hist.entries.insert(
                0,
                HistoryEntry {
                    text,
                    captured_epoch: now_epoch,
                },
            );
            hist.entries.truncate(MAX_HISTORY_ENTRIES);
            write_private_json(history_path, &hist)?;
            Ok(format!(
                "✓ 📋 Zwischenablage gesichert ({} Einträge im lokalen Verlauf).",
                hist.entries.len()
            ))
        }
        ClipboardVaultIntent::History { filter } => {
            let hist: HistoryFile = fs::read_to_string(history_path)
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default();
            let f_low = filter.as_deref().map(|s| s.trim().to_lowercase());
            let mut lines = Vec::new();
            for (idx, e) in hist.entries.iter().enumerate() {
                if let Some(ref f) = f_low {
                    if !e.text.to_lowercase().contains(f) {
                        continue;
                    }
                }
                let preview: String = e
                    .text
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
                    .chars()
                    .take(80)
                    .collect();
                lines.push(format!("- **#{}**: `{}`", idx + 1, preview));
                if lines.len() >= 15 {
                    break;
                }
            }
            if lines.is_empty() {
                return Ok("📋 Keine passenden Einträge im lokalen Clipboard-Verlauf.".to_string());
            }
            Ok(format!(
                "📋 **Clipboard-Verlauf (Kopieren mit `vault copy <nr>`):**\n{}",
                lines.join("\n")
            ))
        }
        ClipboardVaultIntent::Copy { selector } => {
            let sel = selector.trim().trim_start_matches('#');
            let snippets: SnippetsFile = fs::read_to_string(snippets_path)
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default();

            if let Some((name, val)) = snippets
                .snippets
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(sel))
            {
                write_clip(val)?;
                return Ok(format!(
                    "✓ 📋 Textbaustein **»{}«** in die Zwischenablage kopiert.",
                    name
                ));
            }

            if let Ok(one_based) = sel.parse::<usize>() {
                let hist: HistoryFile = fs::read_to_string(history_path)
                    .ok()
                    .and_then(|s| serde_json::from_str(&s).ok())
                    .unwrap_or_default();
                if one_based >= 1 {
                    if let Some(entry) = hist.entries.get(one_based - 1) {
                        write_clip(&entry.text)?;
                        return Ok(format!(
                            "✓ 📋 Verlaufs-Eintrag **#{}** in die Zwischenablage kopiert.",
                            one_based
                        ));
                    }
                }
            }
            Err(format!(
                "Weder Snippet noch Verlaufs-Eintrag »{}« gefunden.",
                selector
            ))
        }
        ClipboardVaultIntent::SnippetList => {
            let snippets: SnippetsFile = fs::read_to_string(snippets_path)
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default();
            if snippets.snippets.is_empty() {
                return Ok(
                    "📎 Noch keine Textbausteine gespeichert. Anlegen mit `vault snippet save <name> | <text>`."
                        .to_string(),
                );
            }
            let lines: Vec<String> = snippets
                .snippets
                .iter()
                .map(|(k, v)| {
                    let prev: String = v
                        .split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" ")
                        .chars()
                        .take(60)
                        .collect();
                    format!("- **{}**: `{}`", k, prev)
                })
                .collect();
            Ok(format!(
                "📎 **Gespeicherte Textbausteine:**\n{}",
                lines.join("\n")
            ))
        }
        ClipboardVaultIntent::SnippetSave { name, text } => {
            if looks_like_secret(text) {
                return Err(
                    "🛡️ Secret-Filter: Private Keys/Tokens gehören in Agenix, nicht in Textbausteine."
                        .to_string(),
                );
            }
            let mut snippets: SnippetsFile = fs::read_to_string(snippets_path)
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default();
            snippets.snippets.insert(name.clone(), text.clone());
            write_private_json(snippets_path, &snippets)?;
            Ok(format!(
                "✓ 📎 Textbaustein **»{}«** gespeichert (Kopieren mit `vault copy {}`).",
                name, name
            ))
        }
        ClipboardVaultIntent::SnippetDelete { name } => {
            let mut snippets: SnippetsFile = fs::read_to_string(snippets_path)
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default();
            if snippets.snippets.remove(name).is_none() {
                return Err(format!("Kein Textbaustein namens »{}« gefunden.", name));
            }
            write_private_json(snippets_path, &snippets)?;
            Ok(format!("✓ Textbaustein **»{}«** gelöscht.", name))
        }
    }
}

/// Führt `ClipboardVaultIntent` auf dem Live-System aus.
pub fn execute_clipboard_vault_intent(
    home_dir: &str,
    intent: &ClipboardVaultIntent,
    focused: Option<&FocusedWindowContext>,
) -> Result<String, String> {
    let h_path = default_history_path(home_dir);
    let s_path = default_snippets_path(home_dir);
    execute_clipboard_vault_with(
        home_dir,
        &h_path,
        &s_path,
        intent,
        focused,
        now_epoch_secs(),
        read_wayland_clipboard,
        write_wayland_clipboard,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_filter_blocks_keys_and_tokens() {
        assert!(looks_like_secret(
            "-----BEGIN OPENSSH PRIVATE KEY-----\nabc"
        ));
        assert!(looks_like_secret("AGE-SECRET-KEY-1XYZ..."));
        assert!(looks_like_secret("ghp_1234567890abcdef"));
        assert!(!looks_like_secret(
            "Mit freundlichen Grüßen\nStudio Balonix"
        ));
    }

    #[test]
    fn capture_history_and_snippets_roundtrip() {
        let tmp = std::env::temp_dir().join(format!("balonix-vault-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let h_path = tmp.join("history.json");
        let s_path = tmp.join("snippets.json");
        let home = tmp.to_string_lossy().to_string();

        // Capture normal text
        execute_clipboard_vault_with(
            &home,
            &h_path,
            &s_path,
            &ClipboardVaultIntent::Capture,
            None,
            100,
            || Ok("Hallo Balonix".to_string()),
            |_| Ok(()),
        )
        .unwrap();

        // Blocked when sensitive window is focused
        let blocked_ctx = FocusedWindowContext {
            app_id: "org.keepassxc.KeePassXC".into(),
            title: "Vault".into(),
            pid: Some(1),
            workspace_id: Some(1),
            is_privacy_blocked: true,
        };
        assert!(execute_clipboard_vault_with(
            &home,
            &h_path,
            &s_path,
            &ClipboardVaultIntent::Capture,
            Some(&blocked_ctx),
            101,
            || Ok("passwort123".to_string()),
            |_| Ok(()),
        )
        .is_err());

        // Snippet save -> copy -> delete
        execute_clipboard_vault_with(
            &home,
            &h_path,
            &s_path,
            &ClipboardVaultIntent::SnippetSave {
                name: "sig".into(),
                text: "Viele Grüße!".into(),
            },
            None,
            102,
            || Ok(String::new()),
            |_| Ok(()),
        )
        .unwrap();

        let mut copied = String::new();
        execute_clipboard_vault_with(
            &home,
            &h_path,
            &s_path,
            &ClipboardVaultIntent::Copy {
                selector: "sig".into(),
            },
            None,
            103,
            || Ok(String::new()),
            |val| {
                copied = val.to_string();
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(copied, "Viele Grüße!");

        let _ = fs::remove_dir_all(&tmp);
    }
}
