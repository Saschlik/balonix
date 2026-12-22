//! System-Inspektion, Display-Steuerung & Theme-Schema (`system_inspect`)
//!
//! Bietet NixOS-Generations- und Paket-Inspektion (Read-Only) sowie erweiterte
//! Display- (Skalierung, Caffeine) und Matugen-Farbschema-Steuerung über `balo_engine`.

use std::fs;
use std::path::Path;
use std::process::Command;

/// Strukturierte Absicht für System-Inspektion, Display & Theme-Schema (ADR-0014).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SystemInspectIntent {
    Generations,
    Packages(String),
    DisplayScale(String),
    DisplayCaffeine(String),
    ThemeScheme(String),
}

impl SystemInspectIntent {
    /// Parst `[ACTION:system generations|packages ...]`, `[ACTION:display scale|caffeine ...]`, `[ACTION:theme scheme ...]`.
    pub fn parse_tool(cmd: &str) -> Option<Self> {
        let trimmed = cmd.trim();
        let lower = trimmed.to_lowercase();
        let parts: Vec<&str> = trimmed.split_whitespace().collect();

        if lower == "system generations" || lower == "system generationen" {
            return Some(Self::Generations);
        }
        if lower == "system packages" || lower.starts_with("system packages ") {
            let filter = parts.get(2..).map(|s| s.join(" ")).unwrap_or_default();
            return Some(Self::Packages(filter));
        }
        if lower.starts_with("display scale ") {
            let val = parts.get(2).copied().unwrap_or("").trim();
            if !val.is_empty() && val.len() <= 8 {
                return Some(Self::DisplayScale(val.to_string()));
            }
            return None;
        }
        if lower == "display caffeine" || lower.starts_with("display caffeine ") {
            let mode = parts.get(2).copied().unwrap_or("toggle").to_lowercase();
            let norm = match mode.as_str() {
                "on" | "an" | "enable" | "off" | "aus" | "disable" | "toggle" => mode,
                _ => "toggle".to_string(),
            };
            return Some(Self::DisplayCaffeine(norm));
        }
        if lower.starts_with("theme scheme ") {
            let scheme = parts.get(2).copied().unwrap_or("").trim().to_lowercase();
            if !scheme.is_empty()
                && scheme
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            {
                return Some(Self::ThemeScheme(scheme));
            }
            return None;
        }
        None
    }
}

/// Liest vorhandene NixOS-Systemgenerationen deterministisch aus `/nix/var/nix/profiles`.
pub fn read_nixos_generations(limit: usize) -> Result<String, String> {
    let profiles_dir = Path::new("/nix/var/nix/profiles");
    if !profiles_dir.exists() {
        return Err("NixOS-Profilverzeichnis nicht gefunden.".to_string());
    }
    let current_target = fs::read_link(profiles_dir.join("system"))
        .ok()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();

    let mut gens: Vec<(u64, bool, String)> = Vec::new();
    for entry in fs::read_dir(profiles_dir)
        .map_err(|e| e.to_string())?
        .flatten()
    {
        let name = entry.file_name().to_string_lossy().to_string();
        if let Some(num_str) = name
            .strip_prefix("system-")
            .and_then(|s| s.strip_suffix("-link"))
        {
            if let Ok(num) = num_str.parse::<u64>() {
                let is_curr = current_target == name || current_target.ends_with(&name);
                let kernel = fs::read_link(entry.path().join("kernel"))
                    .ok()
                    .and_then(|k| k.parent().map(|p| p.to_string_lossy().to_string()))
                    .and_then(|s| s.split("linux-").nth(1).map(|v| v.to_string()))
                    .unwrap_or_else(|| "unbekannt".to_string());
                gens.push((num, is_curr, kernel));
            }
        }
    }
    gens.sort_by_key(|a| std::cmp::Reverse(a.0));
    if gens.is_empty() {
        return Ok("ℹ️ Keine NixOS-Systemgenerationen gefunden.".to_string());
    }
    let lines: Vec<String> = gens
        .into_iter()
        .take(limit)
        .map(|(num, curr, kernel)| {
            let badge = if curr { " **(aktiv)**" } else { "" };
            format!("• Generation **{}**{} — Kernel `{}`", num, badge, kernel)
        })
        .collect();
    Ok(format!(
        "❄️ **NixOS System-Generationen:**\n{}",
        lines.join("\n")
    ))
}

/// Prüft die Caffeine-PID-Datei mit Prozess-Identität (`INV-I02`), kompatibel mit
/// `<pid> <starttime>` (neu) und reinem `<pid>` (Legacy über `/proc/<pid>/cmdline`).
pub(crate) fn is_idle_inhibit_pid_active_with<FStat, FCmd>(
    raw: &str,
    mut read_stat: FStat,
    mut read_cmdline: FCmd,
) -> bool
where
    FStat: FnMut(u32) -> Option<(char, u64)>,
    FCmd: FnMut(u32) -> Option<Vec<u8>>,
{
    let mut parts = raw.split_whitespace();
    let Some(pid) = parts.next().and_then(|p| p.parse::<u32>().ok()) else {
        return false;
    };
    if pid <= 1 {
        return false;
    }
    let expected_starttime = match parts.next() {
        Some(tok) => match tok.parse::<u64>() {
            Ok(st) => Some(st),
            Err(_) => return false,
        },
        None => None,
    };
    let Some((state, actual_starttime)) = read_stat(pid) else {
        return false;
    };
    if state == 'Z' {
        return false;
    }
    if let Some(exp) = expected_starttime {
        if actual_starttime != exp {
            return false;
        }
    }
    let Some(cmdline) = read_cmdline(pid) else {
        return false;
    };
    let argv0 = cmdline
        .split(|&b| b == 0)
        .next()
        .map(|s| String::from_utf8_lossy(s))
        .unwrap_or_default();
    let base = Path::new(argv0.as_ref())
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_lowercase();
    base == "systemd-inhibit" || base == ".systemd-inhibit-wrapped"
}

fn is_idle_inhibit_active(pid_file: &Path) -> bool {
    let Ok(raw) = fs::read_to_string(pid_file) else {
        return false;
    };
    is_idle_inhibit_pid_active_with(
        &raw,
        super::apps_exec::read_proc_state_and_starttime,
        |pid| fs::read(format!("/proc/{pid}/cmdline")).ok(),
    )
}

/// Führt `SystemInspectIntent` aus.
pub fn execute_system_inspect_intent(
    home_dir: &str,
    intent: &SystemInspectIntent,
) -> Result<String, String> {
    let root = crate::harness::resolve_balonix_root(home_dir);
    let py = crate::harness::resolve_system_bin("python3");
    let py_engine_path = root.join("system/llm-agent");

    match intent {
        SystemInspectIntent::Generations => read_nixos_generations(10),
        SystemInspectIntent::Packages(filter) => {
            let sw_bin = Path::new("/run/current-system/sw/bin");
            if !sw_bin.exists() {
                return Err(
                    "System-Binärverzeichnis `/run/current-system/sw/bin` nicht gefunden."
                        .to_string(),
                );
            }
            let f_low = filter.trim().to_lowercase();
            let mut names: Vec<String> = fs::read_dir(sw_bin)
                .map_err(|e| e.to_string())?
                .flatten()
                .map(|e| e.file_name().to_string_lossy().to_string())
                .filter(|n| f_low.is_empty() || n.to_lowercase().contains(&f_low))
                .collect();
            names.sort();
            let total = names.len();
            let preview: Vec<String> = names.into_iter().take(40).collect();
            Ok(format!(
                "📦 **Installierte System-Programme ({} Treffer{}):**\n{}",
                total,
                if f_low.is_empty() {
                    String::new()
                } else {
                    format!(" für »{}«", filter.trim())
                },
                if preview.is_empty() {
                    "(keine passenden Binaries im Systemprofil)".to_string()
                } else {
                    preview.join(", ")
                }
            ))
        }
        SystemInspectIntent::DisplayScale(factor) => {
            let out = Command::new(&py)
                .args(["-m", "balo_engine.cli", "display", "scale", factor])
                .env("PYTHONPATH", &py_engine_path)
                .env("HOME", home_dir)
                .output()
                .map_err(|e| format!("Display-Skalierung fehlgeschlagen: {}", e))?;
            if !out.status.success() {
                return Err("Monitor-Skalierung konnte nicht gesetzt werden.".to_string());
            }
            Ok(format!(
                "✓ 🖥️ Display-Skalierung auf **{}** angepasst.",
                factor
            ))
        }
        SystemInspectIntent::DisplayCaffeine(mode) => {
            let script = root.join("scripts/niri/niri_idle_toggle.sh");
            // Polarität: "caffeine aus" darf nicht einschalten. Der Python-CLI-Befehl
            // togglet immer, daher prüfen wir zuerst den Ist-Zustand
            // (~/.cache/balonix/idle_inhibit.pid, siehe display.py PID_FILE).
            let pid_file = Path::new(home_dir).join(".cache/balonix/idle_inhibit.pid");
            let is_on = is_idle_inhibit_active(&pid_file);
            let desired = match mode.as_str() {
                "on" | "an" | "enable" => Some(true),
                "off" | "aus" | "disable" => Some(false),
                _ => None,
            };
            if let Some(want) = desired {
                if is_on == want {
                    return Ok(format!(
                        "✓ ☕ Caffeine ist bereits {} - nichts geändert.",
                        if want { "an" } else { "aus" }
                    ));
                }
            }
            if script.exists() {
                let status = Command::new("bash")
                    .arg(&script)
                    .env("HOME", home_dir)
                    .status()
                    .map_err(|e| e.to_string())?;
                if status.success() {
                    let label = match desired {
                        Some(true) => "eingeschaltet",
                        Some(false) => "ausgeschaltet",
                        None => "umgeschaltet",
                    };
                    return Ok(format!("✓ ☕ Caffeine / Idle-Timer {}.", label));
                }
            }
            let out = Command::new(&py)
                .args(["-m", "balo_engine.cli", "display", "caffeine"])
                .env("PYTHONPATH", &py_engine_path)
                .env("HOME", home_dir)
                .output()
                .map_err(|e| format!("Caffeine-Steuerung fehlgeschlagen: {}", e))?;
            if !out.status.success() {
                return Err("Caffeine-Status konnte nicht umgeschaltet werden.".to_string());
            }
            Ok(format!("✓ ☕ Caffeine ({}) ausgeführt.", mode))
        }
        SystemInspectIntent::ThemeScheme(scheme) => {
            let out = Command::new(&py)
                .args(["-m", "balo_engine.cli", "theme", "scheme", scheme])
                .env("PYTHONPATH", &py_engine_path)
                .env("HOME", home_dir)
                .output()
                .map_err(|e| format!("Theme-Schema fehlgeschlagen: {}", e))?;
            if !out.status.success() {
                return Err(format!(
                    "Farbschema `{}` konnte nicht gesetzt werden.",
                    scheme
                ));
            }
            Ok(format!(
                "✓ 🎨 Material-3 Farbschema **{}** aktiviert.",
                scheme
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_system_inspect_intents() {
        assert_eq!(
            SystemInspectIntent::parse_tool("system generations"),
            Some(SystemInspectIntent::Generations)
        );
        assert_eq!(
            SystemInspectIntent::parse_tool("system packages ffmpeg"),
            Some(SystemInspectIntent::Packages("ffmpeg".into()))
        );
        assert_eq!(
            SystemInspectIntent::parse_tool("display scale 1.25"),
            Some(SystemInspectIntent::DisplayScale("1.25".into()))
        );
        assert_eq!(
            SystemInspectIntent::parse_tool("display caffeine toggle"),
            Some(SystemInspectIntent::DisplayCaffeine("toggle".into()))
        );
        assert_eq!(
            SystemInspectIntent::parse_tool("theme scheme scheme-expressive"),
            Some(SystemInspectIntent::ThemeScheme("scheme-expressive".into()))
        );
        assert_eq!(
            SystemInspectIntent::parse_tool("theme scheme bad;rm -rf"),
            None
        );
    }

    #[test]
    fn idle_inhibit_pid_requires_matching_identity() {
        let stat_ok = |pid: u32| (pid == 4242).then_some(('S', 12345));
        let stat_zombie = |pid: u32| (pid == 4242).then_some(('Z', 12345));
        let cmd_inhibit =
            |_: u32| Some(b"/run/current-system/sw/bin/systemd-inhibit\0--what=idle\0".to_vec());
        let cmd_wrapped =
            |_: u32| Some(b"/nix/store/x/bin/.systemd-inhibit-wrapped\0--what=idle\0".to_vec());
        let cmd_sleep = |_: u32| Some(b"/usr/bin/sleep\0infinity\0".to_vec());

        assert!(is_idle_inhibit_pid_active_with(
            "4242 12345\n",
            stat_ok,
            cmd_inhibit
        ));
        assert!(is_idle_inhibit_pid_active_with(
            "4242 12345\n",
            stat_ok,
            cmd_wrapped
        ));
        assert!(!is_idle_inhibit_pid_active_with(
            "4242 99999\n",
            stat_ok,
            cmd_inhibit
        ));
        assert!(!is_idle_inhibit_pid_active_with(
            "4242 12345\n",
            stat_zombie,
            cmd_inhibit
        ));
        assert!(!is_idle_inhibit_pid_active_with(
            "4242 12345\n",
            stat_ok,
            cmd_sleep
        ));
        // Legacy bare PID: akzeptiert nur echten systemd-inhibit-Prozess.
        assert!(is_idle_inhibit_pid_active_with(
            "4242\n",
            stat_ok,
            cmd_inhibit
        ));
        assert!(!is_idle_inhibit_pid_active_with(
            "4242\n", stat_ok, cmd_sleep
        ));
        assert!(!is_idle_inhibit_pid_active_with(
            "4242 notanumber\n",
            stat_ok,
            cmd_inhibit
        ));
    }
}
