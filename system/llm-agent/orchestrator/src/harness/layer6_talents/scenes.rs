//! Arbeits-Szenen & Modi (`workspace_scenes` Talent)
//!
//! Komponiert vorhandene typisierte Balonix-Talente (`ScheduledTarget`-Allowlist)
//! zu wiederverwendbaren Szenen (z. B. *Design*, *Fokus*, *Feierabend*, *Meeting*,
//! *Normal*) sowie benutzerdefinierten Routinen in `~/.config/balonix/scenes.json`.
//!
//! Sicherheits-Invariante:
//! - Keine beliebigen Shell-Strings; ausschließlich validierte `ScheduledTarget`-Schritte.
//! - `ScheduledTarget::Power` (Shutdown/Reboot/Suspend) ist in Szenen explizit gesperrt.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

use super::apps::MediaVerb;
use super::schedule::{execute_target_live, FlowAction, ScheduledTarget};

const MAX_ACTIONS_PER_SCENE: usize = 12;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SceneSpec {
    pub id: String,
    pub label_de: String,
    pub description_de: String,
    pub actions: Vec<ScheduledTarget>,
    #[serde(default)]
    pub builtin: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CustomSceneRecord {
    id: String,
    label_de: String,
    description_de: String,
    actions: Vec<ScheduledTarget>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct ScenesConfigFile {
    #[serde(default = "default_version")]
    version: u32,
    #[serde(default)]
    scenes: Vec<CustomSceneRecord>,
}

fn default_version() -> u32 {
    1
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SceneIntent {
    List,
    Run {
        name: String,
    },
    Save {
        name: String,
        actions: Vec<ScheduledTarget>,
    },
    Delete {
        name: String,
    },
}

fn sanitize_scene_id(raw: &str) -> Result<String, String> {
    let cleaned: String = raw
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
    let trimmed = cleaned.trim_matches('-').to_string();
    if trimmed.is_empty() || trimmed.len() > 32 {
        return Err(
            "Szenen-Name muss zwischen 1 und 32 Zeichen lang sein (a-z, 0-9, -, _).".to_string(),
        );
    }
    Ok(trimmed)
}

fn scenes_config_path(home_dir: &str) -> PathBuf {
    let base = std::env::var("XDG_CONFIG_HOME")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(home_dir).join(".config"));
    base.join("balonix/scenes.json")
}

/// Eingebaute Standard-Szenen (100 % allgemeingültig, ohne persönliche App-Namen).
pub fn builtin_scenes() -> Vec<(SceneSpec, &'static [&'static str])> {
    vec![
        (
            SceneSpec {
                id: "design".to_string(),
                label_de: "Design".to_string(),
                description_de:
                    "Farbverbindliches Arbeiten: Nachtlicht aus, Helligkeit 80 %, DND ein, Flow-Schutz aktiv."
                        .to_string(),
                actions: vec![
                    ScheduledTarget::NightlightOff,
                    ScheduledTarget::BrightnessPercent {
                        monitor: "all".to_string(),
                        percent: 80,
                    },
                    ScheduledTarget::Dnd { enabled: true },
                    ScheduledTarget::FlowProtection {
                        action: FlowAction::Enable,
                    },
                ],
                builtin: true,
            },
            &["design", "kreativ", "farbe", "farbverbindlich", "creator", "studio"],
        ),
        (
            SceneSpec {
                id: "focus".to_string(),
                label_de: "Fokus".to_string(),
                description_de:
                    "Ungestörtes Arbeiten: DND ein, Flow-Schutz aktiv, laufende Medien pausieren."
                        .to_string(),
                actions: vec![
                    ScheduledTarget::Dnd { enabled: true },
                    ScheduledTarget::FlowProtection {
                        action: FlowAction::Enable,
                    },
                    ScheduledTarget::MediaVerb {
                        verb: MediaVerb::Pause,
                    },
                ],
                builtin: true,
            },
            &["focus", "fokus", "deepwork", "konzentration", "arbeit"],
        ),
        (
            SceneSpec {
                id: "chill".to_string(),
                label_de: "Feierabend".to_string(),
                description_de:
                    "Augenschonender Abendmodus: Nachtlicht 3400 K, Helligkeit 45 %, DND & Flow-Schutz aus."
                        .to_string(),
                actions: vec![
                    ScheduledTarget::NightlightKelvin { kelvin: 3400 },
                    ScheduledTarget::BrightnessPercent {
                        monitor: "all".to_string(),
                        percent: 45,
                    },
                    ScheduledTarget::Dnd { enabled: false },
                    ScheduledTarget::FlowProtection {
                        action: FlowAction::Disable,
                    },
                ],
                builtin: true,
            },
            &["chill", "feierabend", "abend", "entspannen", "relax", "nacht"],
        ),
        (
            SceneSpec {
                id: "meeting".to_string(),
                label_de: "Meeting".to_string(),
                description_de:
                    "Call & Bildschirmfreigabe: Nachtlicht aus, DND ein, Flow-Schutz aktiv."
                        .to_string(),
                actions: vec![
                    ScheduledTarget::NightlightOff,
                    ScheduledTarget::Dnd { enabled: true },
                    ScheduledTarget::FlowProtection {
                        action: FlowAction::Enable,
                    },
                ],
                builtin: true,
            },
            &["meeting", "call", "präsentation", "presentation", "praesentation"],
        ),
        (
            SceneSpec {
                id: "normal".to_string(),
                label_de: "Normal".to_string(),
                description_de: "Zurück in den Alltag: Nachtlicht aus, DND & Flow-Schutz aus."
                    .to_string(),
                actions: vec![
                    ScheduledTarget::NightlightOff,
                    ScheduledTarget::Dnd { enabled: false },
                    ScheduledTarget::FlowProtection {
                        action: FlowAction::Disable,
                    },
                ],
                builtin: true,
            },
            &["normal", "reset", "standard", "alltag", "aus"],
        ),
    ]
}

fn preserve_corrupt_scenes_file(path: &Path) -> Result<PathBuf, String> {
    let ts_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let fname = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("scenes.json");
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let mut backup = parent.join(format!("{fname}.corrupt-{ts_ms}"));
    let mut idx = 1u32;
    while fs::symlink_metadata(&backup).is_ok() {
        backup = parent.join(format!("{fname}.corrupt-{ts_ms}-{idx}"));
        idx += 1;
    }
    fs::rename(path, &backup).map_err(|e| {
        format!(
            "Defekte Szenen-Datei `{}` konnte nicht gesichert werden: {e}",
            path.display()
        )
    })?;
    Ok(backup)
}

/// Lädt eigene Szenen und sichert eine defekte JSON-Datei als `.corrupt-<ts>`,
/// statt sie still als leer zu behandeln und beim nächsten Speichern zu überschreiben.
pub(crate) fn load_custom_scenes_checked(home_dir: &str) -> Result<Vec<SceneSpec>, String> {
    let path = scenes_config_path(home_dir);
    let raw = match fs::read_to_string(&path) {
        Ok(raw) => raw,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("Szenen-Datei nicht lesbar: {e}")),
    };
    if let Ok(cfg) = serde_json::from_str::<ScenesConfigFile>(&raw) {
        return Ok(cfg
            .scenes
            .into_iter()
            .filter(|s| {
                !s.actions
                    .iter()
                    .any(|a| matches!(a, ScheduledTarget::Power { .. }))
            })
            .map(|s| SceneSpec {
                id: s.id,
                label_de: s.label_de,
                description_de: s.description_de,
                actions: s.actions,
                builtin: false,
            })
            .collect());
    }
    match serde_json::from_str::<Vec<CustomSceneRecord>>(&raw) {
        Ok(list) => Ok(list
            .into_iter()
            .filter(|s| {
                !s.actions
                    .iter()
                    .any(|a| matches!(a, ScheduledTarget::Power { .. }))
            })
            .map(|s| SceneSpec {
                id: s.id,
                label_de: s.label_de,
                description_de: s.description_de,
                actions: s.actions,
                builtin: false,
            })
            .collect()),
        Err(parse_err) => {
            let backup = preserve_corrupt_scenes_file(&path)?;
            Err(format!(
                "Defekte Szenen-Datei wurde unter `{}` gesichert (nicht überschrieben): {parse_err}",
                backup.display()
            ))
        }
    }
}

pub(crate) fn load_custom_scenes(home_dir: &str) -> Vec<SceneSpec> {
    load_custom_scenes_checked(home_dir).unwrap_or_default()
}

fn save_custom_scenes(home_dir: &str, custom: &[SceneSpec]) -> Result<(), String> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    use std::sync::atomic::{AtomicU64, Ordering};

    static SCENE_TMP_SEQ: AtomicU64 = AtomicU64::new(1);

    let path = scenes_config_path(home_dir);
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)
        .map_err(|e| format!("Konfigurationsordner konnte nicht angelegt werden: {}", e))?;
    let payload = ScenesConfigFile {
        version: 1,
        scenes: custom
            .iter()
            .map(|s| CustomSceneRecord {
                id: s.id.clone(),
                label_de: s.label_de.clone(),
                description_de: s.description_de.clone(),
                actions: s.actions.clone(),
            })
            .collect(),
    };
    let json = serde_json::to_string_pretty(&payload)
        .map_err(|e| format!("Serialisierungsfehler: {}", e))?;
    let seq = SCENE_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = parent.join(format!(".scenes.{}.{}.tmp", std::process::id(), seq));
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp)
        .map_err(|e| format!("Temporäre Szenen-Datei konnte nicht angelegt werden: {e}"))?;
    if let Err(e) = file
        .write_all(format!("{json}\n").as_bytes())
        .and_then(|_| file.sync_all())
    {
        drop(file);
        let _ = fs::remove_file(&tmp);
        return Err(format!("Szenen-Datei konnte nicht geschrieben werden: {e}"));
    }
    drop(file);
    if let Err(e) = fs::rename(&tmp, &path) {
        let _ = fs::remove_file(&tmp);
        return Err(format!(
            "Szenen-Datei konnte nicht atomar aktiviert werden: {e}"
        ));
    }
    Ok(())
}

impl SceneIntent {
    /// Parst `[ACTION:scene ...]`-Tool-Calls.
    /// Gibt `None` zurück, wenn der Befehl nicht an das Szenen-Talent gerichtet ist.
    pub fn parse_tool(cmd: &str) -> Option<Result<Self, String>> {
        let trimmed = cmd.trim();
        let mut parts = trimmed.splitn(2, char::is_whitespace);
        let head = parts.next()?.trim().to_lowercase();
        if !matches!(head.as_str(), "scene" | "scenes" | "szene" | "szenen") {
            return None;
        }
        let rest = parts.next().unwrap_or("").trim();
        if rest.is_empty() {
            return Some(Ok(Self::List));
        }

        let mut sub_parts = rest.splitn(2, char::is_whitespace);
        let sub = sub_parts.next().unwrap_or("").trim().to_lowercase();
        let tail = sub_parts.next().unwrap_or("").trim();

        match sub.as_str() {
            "list" | "status" | "liste" => Some(Ok(Self::List)),
            "run" | "activate" | "start" | "starte" | "aktiviere" => {
                if tail.is_empty() {
                    Some(Err(
                        "Bitte gib den Namen der Szene an (z. B. `scene run design`).".to_string(),
                    ))
                } else {
                    Some(Ok(Self::Run {
                        name: tail.to_string(),
                    }))
                }
            }
            "save" | "speichern" | "create" | "add" => Some(Self::parse_save(tail)),
            "delete" | "remove" | "rm" | "loeschen" | "löschen" | "entfernen" => {
                if tail.is_empty() {
                    Some(Err(
                        "Bitte gib den Namen der zu löschenden Szene an.".to_string()
                    ))
                } else {
                    Some(Ok(Self::Delete {
                        name: tail.to_string(),
                    }))
                }
            }
            _ => Some(Ok(Self::Run {
                name: rest.to_string(),
            })),
        }
    }

    fn parse_save(tail: &str) -> Result<Self, String> {
        let Some((name_raw, actions_raw)) = tail.split_once('|') else {
            return Err(
                "Format zum Speichern: `scene save <name> | <aktion1>; <aktion2>; ...`".to_string(),
            );
        };
        let name = sanitize_scene_id(name_raw)?;
        let action_tokens: Vec<&str> = actions_raw
            .split(';')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        if action_tokens.is_empty() {
            return Err("Eine Szene benötigt mindestens eine gültige Aktion.".to_string());
        }
        if action_tokens.len() > MAX_ACTIONS_PER_SCENE {
            return Err(format!(
                "Eine Szene darf maximal {} Aktionen enthalten.",
                MAX_ACTIONS_PER_SCENE
            ));
        }

        let mut parsed_actions = Vec::with_capacity(action_tokens.len());
        for token in action_tokens {
            let target = ScheduledTarget::parse(token)?;
            if matches!(target, ScheduledTarget::Power { .. }) {
                return Err(
                    "Sicherheits-Schranke: Herunterfahren/Neustart/Standby (`power`) sind in Szenen gesperrt."
                        .to_string(),
                );
            }
            parsed_actions.push(target);
        }

        Ok(Self::Save {
            name,
            actions: parsed_actions,
        })
    }
}

pub(crate) fn find_scene_checked(home_dir: &str, query: &str) -> Result<Option<SceneSpec>, String> {
    let q_low = query.trim().to_lowercase();
    if q_low.is_empty() {
        return Ok(None);
    }

    let custom = load_custom_scenes_checked(home_dir)?;
    if let Some(found) = custom
        .into_iter()
        .find(|s| s.id.eq_ignore_ascii_case(&q_low) || s.label_de.eq_ignore_ascii_case(&q_low))
    {
        return Ok(Some(found));
    }

    for (spec, aliases) in builtin_scenes() {
        if spec.id.eq_ignore_ascii_case(&q_low)
            || spec.label_de.eq_ignore_ascii_case(&q_low)
            || aliases.iter().any(|alias| *alias == q_low)
        {
            return Ok(Some(spec));
        }
    }
    Ok(None)
}

#[allow(dead_code)]
pub(crate) fn find_scene(home_dir: &str, query: &str) -> Option<SceneSpec> {
    find_scene_checked(home_dir, query).ok().flatten()
}

/// Testbare Ausführung von [`SceneIntent`] mit injiziertem Schritt-Executor.
pub fn execute_scene_intent_with<F>(
    home_dir: &str,
    intent: &SceneIntent,
    mut executor: F,
) -> Result<String, String>
where
    F: FnMut(&ScheduledTarget) -> Result<String, String>,
{
    match intent {
        SceneIntent::List => {
            let builtins: Vec<SceneSpec> = builtin_scenes().into_iter().map(|(s, _)| s).collect();
            let custom = load_custom_scenes_checked(home_dir)?;
            let mut lines = Vec::new();
            lines.push("🎬 **Standard-Szenen:**".to_string());
            for s in builtins {
                let steps: Vec<String> = s.actions.iter().map(|a| a.describe_de()).collect();
                lines.push(format!(
                    "- **{}** (`{}`): {} *({})*",
                    s.label_de,
                    s.id,
                    s.description_de,
                    steps.join(" · ")
                ));
            }
            if !custom.is_empty() {
                lines.push("\n⭐ **Eigene Szenen:**".to_string());
                for s in custom {
                    let steps: Vec<String> = s.actions.iter().map(|a| a.describe_de()).collect();
                    lines.push(format!(
                        "- **{}** (`{}`): {}",
                        s.label_de,
                        s.id,
                        steps.join(" · ")
                    ));
                }
            }
            lines.push(
                "\nAktivieren mit `scene run <name>` oder eigene anlegen mit `scene save <name> | <aktion1>; <aktion2>`."
                    .to_string(),
            );
            Ok(lines.join("\n"))
        }
        SceneIntent::Run { name } => {
            let Some(scene) = find_scene_checked(home_dir, name)? else {
                return Err(format!(
                    "Keine Szene mit dem Namen »{}« gefunden. Verfügbare Standard-Szenen: `design`, `focus`, `chill`, `meeting`, `normal`.",
                    name
                ));
            };
            let mut done = Vec::new();
            let mut warnings = Vec::new();
            let _ = crate::harness::layer5_safety::desktop_undo::record(
                home_dir,
                "scene",
                &format!("Szene »{}«", scene.label_de),
            );
            for action in &scene.actions {
                match executor(action) {
                    Ok(_) => done.push(action.describe_de()),
                    Err(e) => warnings.push(format!("{} ({})", action.describe_de(), e)),
                }
            }
            if done.is_empty() && !warnings.is_empty() {
                return Err(format!(
                    "Szene »{}« konnte nicht aktiviert werden: {}",
                    scene.label_de,
                    warnings.join("; ")
                ));
            }
            let mut msg = format!(
                "🎬 **Szene »{}« aktiviert:** {}",
                scene.label_de,
                done.join(" · ")
            );
            if !warnings.is_empty() {
                msg.push_str(&format!("\n⚠️ Teilweise Hinweise: {}", warnings.join("; ")));
            }
            Ok(msg)
        }
        SceneIntent::Save { name, actions } => {
            if builtin_scenes().iter().any(|(b, _)| b.id == *name) {
                return Err(format!(
                    "»{}« ist eine eingebaute Standard-Szene und kann nicht überschrieben werden.",
                    name
                ));
            }
            let mut custom = load_custom_scenes_checked(home_dir)?;
            let steps_desc: Vec<String> = actions.iter().map(|a| a.describe_de()).collect();
            let record = SceneSpec {
                id: name.clone(),
                label_de: name.clone(),
                description_de: steps_desc.join(" · "),
                actions: actions.clone(),
                builtin: false,
            };
            if let Some(existing) = custom.iter_mut().find(|s| s.id == *name) {
                *existing = record;
            } else {
                custom.push(record);
            }
            save_custom_scenes(home_dir, &custom)?;
            Ok(format!(
                "⭐ **Szene »{}« gespeichert ({} Schritte):** {}\nStarten mit `scene run {}`.",
                name,
                actions.len(),
                steps_desc.join(" · "),
                name
            ))
        }
        SceneIntent::Delete { name } => {
            let clean_id = sanitize_scene_id(name)?;
            if builtin_scenes().iter().any(|(b, _)| b.id == clean_id) {
                return Err(format!(
                    "Standard-Szene »{}« kann nicht gelöscht werden.",
                    clean_id
                ));
            }
            let mut custom = load_custom_scenes_checked(home_dir)?;
            let before = custom.len();
            custom.retain(|s| s.id != clean_id);
            if custom.len() == before {
                return Err(format!(
                    "Keine eigene Szene namens »{}« gefunden.",
                    clean_id
                ));
            }
            save_custom_scenes(home_dir, &custom)?;
            Ok(format!("✓ Eigene Szene »{}« wurde gelöscht.", clean_id))
        }
    }
}

/// Führt einen [`SceneIntent`] direkt auf dem Live-Desktop aus.
pub fn execute_scene_intent(home_dir: &str, intent: &SceneIntent) -> Result<String, String> {
    execute_scene_intent_with(home_dir, intent, |target| {
        execute_target_live(home_dir, target)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    fn test_env_lock() -> &'static Mutex<()> {
        static LOCK: Mutex<()> = Mutex::new(());
        &LOCK
    }

    #[test]
    fn parse_tool_handles_list_run_save_delete_and_blocks_power() {
        assert_eq!(
            SceneIntent::parse_tool("scene").unwrap().unwrap(),
            SceneIntent::List
        );
        assert_eq!(
            SceneIntent::parse_tool("scene list").unwrap().unwrap(),
            SceneIntent::List
        );
        assert_eq!(
            SceneIntent::parse_tool("scene run design")
                .unwrap()
                .unwrap(),
            SceneIntent::Run {
                name: "design".to_string()
            }
        );
        assert_eq!(
            SceneIntent::parse_tool("szene feierabend")
                .unwrap()
                .unwrap(),
            SceneIntent::Run {
                name: "feierabend".to_string()
            }
        );

        let saved =
            SceneIntent::parse_tool("scene save kino | nightlight 3200; brightness 30; dnd on")
                .unwrap()
                .unwrap();
        assert_eq!(
            saved,
            SceneIntent::Save {
                name: "kino".to_string(),
                actions: vec![
                    ScheduledTarget::NightlightKelvin { kelvin: 3200 },
                    ScheduledTarget::BrightnessPercent {
                        monitor: "all".to_string(),
                        percent: 30,
                    },
                    ScheduledTarget::Dnd { enabled: true },
                ],
            }
        );

        let power_blocked =
            SceneIntent::parse_tool("scene save evil | power poweroff; dnd on").unwrap();
        assert!(power_blocked.is_err());

        let shell_blocked =
            SceneIntent::parse_tool("scene save evil | volume 30; rm -rf ~").unwrap();
        assert!(shell_blocked.is_err());

        assert_eq!(
            SceneIntent::parse_tool("scene delete kino")
                .unwrap()
                .unwrap(),
            SceneIntent::Delete {
                name: "kino".to_string()
            }
        );
        assert!(SceneIntent::parse_tool("volume set 50").is_none());
    }

    #[test]
    fn execute_scene_runs_builtin_aliases_and_custom_lifecycle_safely() {
        let _guard = test_env_lock().lock().unwrap();
        let tmp = std::env::temp_dir().join(format!("balonix-scenes-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let prev_xdg = std::env::var_os("XDG_CONFIG_HOME");
        std::env::set_var("XDG_CONFIG_HOME", &tmp);

        let home = tmp.to_string_lossy().to_string();
        let mut executed = Vec::new();
        let res = execute_scene_intent_with(
            &home,
            &SceneIntent::Run {
                name: "feierabend".to_string(),
            },
            |target| {
                executed.push(target.clone());
                Ok(target.describe_de())
            },
        )
        .unwrap();
        assert!(res.contains("Feierabend"));
        assert_eq!(executed.len(), 4);
        assert!(matches!(
            executed[0],
            ScheduledTarget::NightlightKelvin { kelvin: 3400 }
        ));

        // Custom save -> run -> list -> delete
        let save_intent = SceneIntent::parse_tool("scene save kino | nightlight 3200; dnd on")
            .unwrap()
            .unwrap();
        let save_msg =
            execute_scene_intent_with(&home, &save_intent, |_| Ok(String::new())).unwrap();
        assert!(save_msg.contains("kino"));

        let mut custom_ran = Vec::new();
        execute_scene_intent_with(
            &home,
            &SceneIntent::Run {
                name: "kino".to_string(),
            },
            |t| {
                custom_ran.push(t.clone());
                Ok(String::new())
            },
        )
        .unwrap();
        assert_eq!(custom_ran.len(), 2);

        let list_msg =
            execute_scene_intent_with(&home, &SceneIntent::List, |_| Ok(String::new())).unwrap();
        assert!(list_msg.contains("kino"));

        let del_msg = execute_scene_intent_with(
            &home,
            &SceneIntent::Delete {
                name: "kino".to_string(),
            },
            |_| Ok(String::new()),
        )
        .unwrap();
        assert!(del_msg.contains("gelöscht"));

        // Builtin cannot be deleted or overwritten
        assert!(execute_scene_intent_with(
            &home,
            &SceneIntent::Delete {
                name: "design".to_string(),
            },
            |_| Ok(String::new()),
        )
        .is_err());

        match prev_xdg {
            Some(v) => std::env::set_var("XDG_CONFIG_HOME", v),
            None => std::env::remove_var("XDG_CONFIG_HOME"),
        }
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn corrupt_scenes_file_is_preserved_instead_of_wiped() {
        let _guard = test_env_lock().lock().unwrap();
        let tmp =
            std::env::temp_dir().join(format!("balonix-scenes-corrupt-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let cfg_dir = tmp.join("balonix");
        fs::create_dir_all(&cfg_dir).unwrap();
        let scenes_file = cfg_dir.join("scenes.json");
        fs::write(&scenes_file, "{ kaputtes json").unwrap();

        let prev_xdg = std::env::var_os("XDG_CONFIG_HOME");
        std::env::set_var("XDG_CONFIG_HOME", &tmp);

        let home = tmp.to_string_lossy().to_string();
        let save_intent = SceneIntent::parse_tool("scene save neu | dnd on")
            .unwrap()
            .unwrap();
        let err =
            execute_scene_intent_with(&home, &save_intent, |_| Ok(String::new())).unwrap_err();
        assert!(err.contains("corrupt-"), "{err}");
        assert!(!scenes_file.exists());
        let backups: Vec<_> = fs::read_dir(&cfg_dir)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains(".corrupt-"))
            .collect();
        assert_eq!(backups.len(), 1);
        assert_eq!(
            fs::read_to_string(backups[0].path()).unwrap(),
            "{ kaputtes json"
        );

        match prev_xdg {
            Some(v) => std::env::set_var("XDG_CONFIG_HOME", v),
            None => std::env::remove_var("XDG_CONFIG_HOME"),
        }
        let _ = fs::remove_dir_all(&tmp);
    }
}
