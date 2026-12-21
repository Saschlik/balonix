use balonixos_orchestrator::harness::layer8_ipc::HarnessIpcController;
use balonixos_orchestrator::intent::Intent;
use balonixos_orchestrator::nixgen;
use balonixos_orchestrator::typesafe::System1Engine;
use balonixos_orchestrator::validator;
use std::env;
use std::io::{self, Read};

/// BalonixOS Orchestrator & 8-Layer Hybrid Agent Harness in Rust.
///
/// Features:
/// 1. 8-Layer Hybrid Harness CLI & Daemon (`harness <subcommand>` or direct subcommands)
/// 2. Direct TypeSafe.ai "System One" Intent Classification (`--classify <prompt>`)
/// 3. Raw JSON Intent validation & Nix code generation (stdin)
fn main() {
    // Ensure essential NixOS desktop & user profile paths are in PATH
    // even when invoked as a minimal systemd user service.
    ensure_desktop_path();

    let args: Vec<String> = env::args().collect();

    if args.len() >= 2 {
        match args[1].as_str() {
            "engine" | "async-daemon" => {
                let rt = match tokio::runtime::Builder::new_multi_thread()
                    .enable_all()
                    .build()
                {
                    Ok(r) => r,
                    Err(e) => {
                        eprintln!("Failed to initialize Tokio runtime: {}", e);
                        std::process::exit(1);
                    }
                };

                rt.block_on(async {
                    let cfg = balonixos_orchestrator::engine::BaloEngineConfig::default();
                    match balonixos_orchestrator::engine::BaloEngine::new(cfg) {
                        Ok(engine) => {
                            if let Err(e) = engine.run_async().await {
                                eprintln!("Balo-Engine runtime error: {}", e);
                                std::process::exit(1);
                            }
                        }
                        Err(e) => {
                            eprintln!("Failed to initialize Balo-Engine: {}", e);
                            std::process::exit(1);
                        }
                    }
                });
                return;
            }
            "harness" => {
                HarnessIpcController::handle_cli(&args[2..]);
                return;
            }
            "voice" => {
                balonixos_orchestrator::harness::layer6_talents::voice::handle_cli(&args[2..]);
                return;
            }
            "plumber" | "factotum" | "venti" => {
                balonixos_orchestrator::plan9::handle_cli(&args[1..]);
                return;
            }
            "route" | "analyze" | "search" | "live-search" | "apply" | "undo" | "record-ab"
            | "privacy-list" | "privacy-toggle" | "memory-clear" | "ab-delete" | "config-set"
            | "immune-scan" | "immune-status" | "immune-release" | "immune-kill" | "status"
            | "--daemon" | "socket-daemon" => {
                HarnessIpcController::handle_cli(&args[1..]);
                return;
            }
            "--classify" if args.len() >= 3 => {
                let prompt = &args[2..].join(" ");
                let decision = System1Engine::classify(prompt);
                let intent = System1Engine::to_intent(&decision);

                let output = serde_json::json!({
                    "system1_decision": decision,
                    "synthesized_intent": intent,
                });

                println!("{}", serde_json::to_string_pretty(&output).unwrap());
                return;
            }
            _ => {}
        }
    }

    // Mode 2: Standard JSON Intent Pipeline (stdin)
    let mut input = String::new();
    if io::stdin().read_to_string(&mut input).is_err() {
        eprintln!("Error: could not read from stdin");
        std::process::exit(1);
    }

    let input = input.trim();
    if input.is_empty() {
        eprintln!("Error: empty input");
        std::process::exit(1);
    }

    // Step 1: Parse JSON into Intent
    let intent = match Intent::parse(input) {
        Ok(intent) => intent,
        Err(e) => {
            let result = serde_json::json!({
                "valid": false,
                "errors": [format!("Invalid JSON: {}", e)],
                "suggestion": null
            });
            println!("{}", serde_json::to_string_pretty(&result).unwrap());
            std::process::exit(1);
        }
    };

    // Step 2: Validate the intent
    let validation = validator::validate(&intent);

    if !validation.valid {
        let result = serde_json::json!({
            "valid": false,
            "errors": validation.errors,
            "suggestion": validation.suggestion
        });
        println!("{}", serde_json::to_string_pretty(&result).unwrap());
        std::process::exit(1);
    }

    // Step 3: Generate Nix patch
    match nixgen::generate(&intent) {
        Ok(patch) => {
            let result = serde_json::json!({
                "valid": true,
                "patch": {
                    "description": patch.description,
                    "file": patch.file,
                    "diff": patch.diff
                }
            });
            println!("{}", serde_json::to_string_pretty(&result).unwrap());
            eprintln!("✓ Intent validated and Nix patch generated");
        }
        Err(e) => {
            let result = serde_json::json!({
                "valid": true,
                "patch": null,
                "warning": format!("Intent valid but no Nix patch generated: {}", e)
            });
            println!("{}", serde_json::to_string_pretty(&result).unwrap());
            eprintln!("⚠ Intent validated but no Nix patch: {}", e);
        }
    }
}

/// Augments PATH with NixOS system and user profile directories so child processes
/// (e.g. niri, spotify, playerctl) are discoverable even within minimal systemd user slices.
fn ensure_desktop_path() {
    let current_path = env::var("PATH").unwrap_or_default();
    let mut extra_paths = Vec::new();
    if let Ok(user) = env::var("USER") {
        extra_paths.push(format!("/etc/profiles/per-user/{}/bin", user));
    }
    if let Ok(home) = env::var("HOME") {
        extra_paths.push(format!("{}/.nix-profile/bin", home));
        extra_paths.push(format!("{}/.local/bin", home));
    }
    extra_paths.push("/run/current-system/sw/bin".to_string());
    extra_paths.push("/usr/bin".to_string());
    extra_paths.push("/bin".to_string());

    let mut new_parts = Vec::new();
    for p in extra_paths {
        if !current_path.split(':').any(|part| part == p) && std::path::Path::new(&p).exists() {
            new_parts.push(p);
        }
    }
    if !new_parts.is_empty() {
        let joined = format!("{}:{}", new_parts.join(":"), current_path);
        env::set_var("PATH", joined);
    }
}
