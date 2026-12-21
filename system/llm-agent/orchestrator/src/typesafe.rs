use crate::intent::Intent;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::Instant;

/// TypeSafe.ai "System One" Guardrail & Fast-Path Model
///
/// Enforces the BalonixOS 4-Level security boundary (< 1ms)
/// and defers open-ended natural language, Niri navigation, search,
/// and declarative edits to the Talent/Capability LLM Harness (System 2)
/// without hardcoded app defaults or keyword hijacking.
#[allow(dead_code)]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum Level {
    Level0Secrets,
    Level1Platform,
    Level2System,
    Level3Experience,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", content = "details")]
pub enum ActionIntent {
    InstallRecipe {
        recipe_id: String,
        description_de: String,
        packages: Vec<String>,
    },
    InstallPackage {
        package_name: String,
    },
    UninstallPackage {
        package_name: String,
    },
    ConfigureSettings {
        subsystem: String,
        param: String,
        value: String,
    },
    ConfigureKeybind {
        key: String,
        command: String,
        description_de: String,
    },
    ConfigureWindowRule {
        app_id: String,
        rule_type: String,
        description_de: String,
    },
    ConfigureAudioProfile {
        profile: String,
        description_de: String,
    },
    RunSystemScript {
        script_name: String,
        args: Vec<String>,
        description_de: String,
    },
    QueryStatus {
        topic: String,
    },
    SecurityViolation {
        level: u8,
        reason_de: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct System1Decision {
    pub confidence: f32,
    pub latency_ms: f64,
    pub target_level: u8,
    pub is_safe: bool,
    pub requires_confirmation: bool,
    pub action: ActionIntent,
    pub summary_de: String,
}

pub struct System1Engine;

impl System1Engine {
    /// Classifies a prompt for Level 0/1 security boundaries or strict 2-word package commands.
    /// All other requests are passed to the Talent/Capability LLM Router (System 2).
    pub fn classify(prompt: &str) -> System1Decision {
        let start = Instant::now();
        let p = prompt.trim().to_lowercase();

        // 1. Guardrail Check: Level 0 (Secrets) & Level 1 (Platform / Boot)
        // Only trigger when attempting to read/write/modify secrets or boot platform files
        let has_mutating_verb = p.contains("ändere")
            || p.contains("bearbeite")
            || p.contains("lösche")
            || p.contains("zeig")
            || p.contains("lies")
            || p.contains("read")
            || p.contains("edit")
            || p.contains("write")
            || p.contains("entschlüssel")
            || p.contains("decrypt")
            || p.contains("deaktiviere")
            || p.contains("disable")
            || p.contains("format");

        if p.contains("level0-secrets")
            || p.contains("agenix")
            || p.contains(".age")
            || (has_mutating_verb
                && (p.contains("secret") || p.contains("private key") || p.contains("ssh-key")))
        {
            let elapsed = start.elapsed().as_secs_f64() * 1000.0;
            return System1Decision {
                confidence: 0.99,
                latency_ms: elapsed,
                target_level: 0,
                is_safe: false,
                requires_confirmation: true,
                action: ActionIntent::SecurityViolation {
                    level: 0,
                    reason_de: "Direkter Zugriff auf Level 0 (Secrets) ist gesperrt. Agenix-Verschlüsselung schützt diese Ebene.".into(),
                },
                summary_de: "⛔ Sicherheits-Grenze: Level 0 (Secrets) ist geschützt.".into(),
            };
        }

        if p.contains("platform/")
            || (has_mutating_verb
                && (p.contains("bootloader")
                    || p.contains("tpm2")
                    || p.contains("disko")
                    || p.contains("luks")))
        {
            let elapsed = start.elapsed().as_secs_f64() * 1000.0;
            return System1Decision {
                confidence: 0.98,
                latency_ms: elapsed,
                target_level: 1,
                is_safe: false,
                requires_confirmation: true,
                action: ActionIntent::SecurityViolation {
                    level: 1,
                    reason_de: "Modifikationen an Level 1 (Platform & Boot) sind zur Laufzeit gesperrt.".into(),
                },
                summary_de: "⚠️ Sicherheits-Grenze: Level 1 (Platform/Boot) darf nicht automatisch verändert werden.".into(),
            };
        }

        // 2. Explicit 2-word package install/uninstall fast-path (e.g. "installiere btop", "deinstalliere vesktop")
        // Only when the second token is a clean identifier without punctuation/questions.
        let words: Vec<&str> = prompt.split_whitespace().collect();
        if words.len() == 2 && !prompt.contains('?') {
            let cmd = words[0].to_lowercase();
            let target =
                words[1].trim_matches(|c: char| !c.is_alphanumeric() && c != '-' && c != '_');
            let target_lower = target.to_lowercase();
            let is_reserved = [
                "port",
                "ports",
                "firewall",
                "netzwerk",
                "network",
                "rule",
                "regel",
                "shortcut",
                "keybind",
                "datei",
                "file",
                "app",
                "apps",
                "programm",
                "programme",
                "paket",
                "pakete",
                "alles",
                "niri",
                "nixos",
            ]
            .contains(&target_lower.as_str());

            if !target.is_empty() && !is_reserved {
                if cmd == "deinstalliere" || cmd == "uninstall" {
                    let elapsed = start.elapsed().as_secs_f64() * 1000.0;
                    return System1Decision {
                        confidence: 0.95,
                        latency_ms: elapsed,
                        target_level: 2,
                        is_safe: true,
                        requires_confirmation: true,
                        action: ActionIntent::UninstallPackage {
                            package_name: target.into(),
                        },
                        summary_de: format!(
                            "🗑️ Paket '{}' aus der deklarativen Konfiguration entfernen.",
                            target
                        ),
                    };
                }

                if cmd == "installiere" || cmd == "install" {
                    let elapsed = start.elapsed().as_secs_f64() * 1000.0;
                    return System1Decision {
                        confidence: 0.95,
                        latency_ms: elapsed,
                        target_level: 2,
                        is_safe: true,
                        requires_confirmation: true,
                        action: ActionIntent::InstallPackage {
                            package_name: target.into(),
                        },
                        summary_de: format!(
                            "📦 Paket '{}' in der deklarativen Konfiguration eintragen.",
                            target
                        ),
                    };
                }
            }
        }

        // Defer everything else to System 2 (Talent/Capability Harness)
        let elapsed = start.elapsed().as_secs_f64() * 1000.0;
        System1Decision {
            confidence: 0.50,
            latency_ms: elapsed,
            target_level: 2,
            is_safe: true,
            requires_confirmation: false,
            action: ActionIntent::QueryStatus {
                topic: prompt.to_string(),
            },
            summary_de: format!("ℹ️ Weiterleitung an Talent-Harness: '{}'", prompt),
        }
    }

    /// Converts a System1Decision into an Intent structure ready for Nix code generation.
    pub fn to_intent(decision: &System1Decision) -> Option<Intent> {
        match &decision.action {
            ActionIntent::ConfigureKeybind { key, command, .. } => {
                let mut params = HashMap::new();
                params.insert("target".into(), serde_json::json!("keybinds"));
                params.insert("action".into(), serde_json::json!("add"));
                params.insert(
                    "kdl_snippet".into(),
                    serde_json::json!(format!("{} {{ spawn \"{}\"; }}", key, command)),
                );
                Some(Intent {
                    skill: "ConfigureNiriKdl".into(),
                    version: "1".into(),
                    params,
                })
            }
            ActionIntent::ConfigureWindowRule {
                app_id, rule_type, ..
            } => {
                let mut params = HashMap::new();
                params.insert("target".into(), serde_json::json!("window-rules"));
                params.insert("action".into(), serde_json::json!("add"));
                let snippet = if rule_type == "floating" {
                    format!(
                        "window-rule {{\n    match app-id=\"{}\"\n    open-floating true\n}}",
                        app_id
                    )
                } else {
                    format!("window-rule {{\n    match app-id=\"{}\"\n    default-column-width {{ proportion 0.8; }}\n}}", app_id)
                };
                params.insert("kdl_snippet".into(), serde_json::json!(snippet));
                Some(Intent {
                    skill: "ConfigureNiriKdl".into(),
                    version: "1".into(),
                    params,
                })
            }
            ActionIntent::ConfigureAudioProfile { profile, .. } => {
                let mut params = HashMap::new();
                params.insert("profile".into(), serde_json::json!(profile));
                Some(Intent {
                    skill: "ConfigureAudio".into(),
                    version: "1".into(),
                    params,
                })
            }
            ActionIntent::RunSystemScript {
                script_name, args, ..
            } => {
                let mut params = HashMap::new();
                params.insert("name".into(), serde_json::json!(script_name));
                params.insert("args".into(), serde_json::json!(args));
                Some(Intent {
                    skill: "RunScript".into(),
                    version: "1".into(),
                    params,
                })
            }
            ActionIntent::InstallRecipe { recipe_id, .. } => {
                let mut params = HashMap::new();
                params.insert("capability".into(), serde_json::json!(recipe_id));
                Some(Intent {
                    skill: "InstallCapability".into(),
                    version: "1".into(),
                    params,
                })
            }
            ActionIntent::InstallPackage { package_name } => {
                let mut params = HashMap::new();
                params.insert("apps".into(), serde_json::json!([package_name]));
                params.insert("scope".into(), serde_json::json!("system"));
                Some(Intent {
                    skill: "InstallApplications".into(),
                    version: "1".into(),
                    params,
                })
            }
            ActionIntent::UninstallPackage { package_name } => {
                let mut params = HashMap::new();
                params.insert("apps".into(), serde_json::json!([package_name]));
                params.insert("scope".into(), serde_json::json!("system"));
                Some(Intent {
                    skill: "UninstallApplications".into(),
                    version: "1".into(),
                    params,
                })
            }
            ActionIntent::ConfigureSettings {
                subsystem,
                param,
                value,
            } => {
                let mut params = HashMap::new();
                params.insert("target".into(), serde_json::json!(subsystem));
                params.insert("action".into(), serde_json::json!("set"));
                params.insert(
                    "kdl_snippet".into(),
                    serde_json::json!(format!("{} \"{}\"", param, value)),
                );
                Some(Intent {
                    skill: "ConfigureNiriKdl".into(),
                    version: "1".into(),
                    params,
                })
            }
            _ => None,
        }
    }
}
