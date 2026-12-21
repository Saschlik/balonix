use crate::intent::Intent;
use std::fmt;

/// The result of generating a Nix or KDL change from a validated intent.
/// This is what the user sees before confirming.
#[derive(Debug, Clone)]
pub struct NixPatch {
    pub description: String,
    pub file: String,
    pub diff: String,
}

impl fmt::Display for NixPatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "📄 {}\n📁 {}\n{}\n",
            self.description, self.file, self.diff
        )
    }
}

/// Generate a Nix or KDL patch for a validated intent.
pub fn generate(intent: &Intent) -> Result<NixPatch, String> {
    match intent.skill.as_str() {
        "InstallApplications" => generate_install(intent),
        "UninstallApplications" => generate_uninstall(intent),
        "InstallCapability" => generate_capability(intent),
        "ConfigureNiriKdl" => generate_niri_kdl(intent),
        "ConfigureAudio" => generate_audio(intent),
        "SetupStreamingWorkstation" => generate_streaming(intent),
        "SwitchProfile" => generate_profile(intent),
        "ExplainSystem" => generate_explain(intent),
        "RunScript" => generate_script(intent),
        "ConfigureNetworkPort" => generate_network_port(intent),
        "ModifyDeclarativeConfig" => generate_declarative_config(intent),
        _ => Err(format!(
            "Generation not implemented for skill: {}",
            intent.skill
        )),
    }
}

/// Resolve package aliases (e.g. obs -> obs-studio with streaming recommendation).
fn resolve_pkg_name(raw: &str) -> String {
    match raw.to_lowercase().as_str() {
        "obs" => "obs-studio".to_string(),
        "discord" => "vesktop".to_string(),
        "browser" => "zen-browser".to_string(),
        "terminal" => "ghostty".to_string(),
        "neovim" | "nvim" => "neovim".to_string(),
        other => other.to_string(),
    }
}

/// Generate a Nix patch for installing applications.
fn generate_install(intent: &Intent) -> Result<NixPatch, String> {
    let apps = intent
        .params
        .get("apps")
        .and_then(|v| v.as_array())
        .ok_or("Missing or invalid 'apps' parameter")?;

    let app_names: Vec<String> = apps
        .iter()
        .filter_map(|v| v.as_str().map(resolve_pkg_name))
        .collect();

    if app_names.is_empty() {
        return Err("apps list is empty".to_string());
    }

    let scope = intent
        .params
        .get("scope")
        .and_then(|v| v.as_str())
        .unwrap_or("user");

    let file = match scope {
        "user" | "system" => "settings/modules/06-apps/02-packages.nix",
        _ => return Err(format!("Invalid scope: {}", scope)),
    };

    let app_list = app_names
        .iter()
        .map(|a| format!("    {}", a))
        .collect::<Vec<_>>()
        .join("\n");

    let description = format!(
        "Install {} package(s): {}",
        app_names.len(),
        app_names.join(", ")
    );

    let diff = format!(
        "```nix\nenvironment.systemPackages = with pkgs; [\n{}\n];\n```",
        app_list
    );

    Ok(NixPatch {
        description,
        file: file.to_string(),
        diff,
    })
}

/// Generate a Nix patch for uninstalling applications.
fn generate_uninstall(intent: &Intent) -> Result<NixPatch, String> {
    let apps = intent
        .params
        .get("apps")
        .and_then(|v| v.as_array())
        .ok_or("Missing or invalid 'apps' parameter")?;

    let app_names: Vec<String> = apps
        .iter()
        .filter_map(|v| v.as_str().map(resolve_pkg_name))
        .collect();

    if app_names.is_empty() {
        return Err("apps list is empty".to_string());
    }

    let scope = intent
        .params
        .get("scope")
        .and_then(|v| v.as_str())
        .unwrap_or("user");

    let file = match scope {
        "user" | "system" => "settings/modules/06-apps/02-packages.nix",
        other => {
            return Err(format!(
                "Invalid scope: '{}'. Use 'user' or 'system'.",
                other
            ))
        }
    };

    let diff = format!(
        "```nix\nenvironment.systemPackages = with pkgs; [\n{}\n];\n```",
        app_names
            .iter()
            .map(|a| format!("-    {}", a))
            .collect::<Vec<_>>()
            .join("\n")
    );

    Ok(NixPatch {
        description: format!(
            "Uninstall {} package(s): {}",
            app_names.len(),
            app_names.join(", ")
        ),
        file: file.to_string(),
        diff,
    })
}

/// Generate a Nix patch for a high-level Capability Recipe (e.g. streaming-obs).
fn generate_capability(intent: &Intent) -> Result<NixPatch, String> {
    let capability = intent
        .params
        .get("capability")
        .and_then(|v| v.as_str())
        .ok_or("Missing 'capability' parameter")?;

    let encoder = intent
        .params
        .get("encoder")
        .and_then(|v| v.as_str())
        .unwrap_or("nvenc");

    match capability {
        "streaming" | "streaming-obs" => {
            let description = format!(
                "Install complete OBS Streaming Workstation (Wayland plugins, codecs, {} hardware encoder)",
                encoder.to_uppercase()
            );
            let diff = "```nix\n# Capability Recipe: streaming.nix\nbalonix.recipes.streaming.enable = true;\n# Inklusive:\n# - obs-studio (obs-vaapi, obs-vkcapture, obs-pipewire-audio-capture, obs-gstreamer, wlrobs)\n# - ffmpeg-full + GStreamer Plugins (base/good/bad/ugly/libav)\n# - VA-API & Hardware-Grafik-Beschleunigung\n```".to_string();
            Ok(NixPatch {
                description,
                file: "system/llm-agent/recipes/streaming.nix".to_string(),
                diff,
            })
        }
        "design" | "graphic-design" => {
            let description = "Install Graphic Design & Typography Stack (Inkscape, GIMP, Krita, Inter/Noto Fonts, Colord)".to_string();
            let diff = "```nix\n# Capability Recipe: design.nix\nbalonix.recipes.design.enable = true;\n# Inklusive:\n# - Inkscape, GIMP, Krita, ImageMagick, oxipng, libwebp\n# - Inter, JetBrains Mono, Roboto, Material Symbols\n# - Colord Linux Farbmanagement\n```".to_string();
            Ok(NixPatch {
                description,
                file: "system/llm-agent/recipes/design.nix".to_string(),
                diff,
            })
        }
        "audioStudio" | "audio-studio" => {
            let description = "Install Pro Audio Production & Spatial Sound Stack (Ardour, Carla, PipeWire 7.1 HRTF, LSP)".to_string();
            let diff = "```nix\n# Capability Recipe: audio-studio.nix\nbalonix.recipes.audioStudio.enable = true;\n# Inklusive:\n# - Ardour DAW, Carla Plugin Host, EasyEffects DSP Studio\n# - LSP-Plugins, Calf, Dragonfly Reverb, DeepFilterNet KI-Rauschunterdrückung\n# - PipeWire Pro-Audio 48kHz/128 Low-Latency Tuning + Realtime PAM Limits\n```".to_string();
            Ok(NixPatch {
                description,
                file: "system/llm-agent/recipes/audio-studio.nix".to_string(),
                diff,
            })
        }
        "animation3d" | "3d-animation" => {
            let description =
                "Install 3D Animation & VFX Render Stack (Blender, OpenImageDenoise, Vulkan GPU)"
                    .to_string();
            let diff = "```nix\n# Capability Recipe: 3d-animation.nix\nbalonix.recipes.animation3d.enable = true;\n# Inklusive:\n# - Blender 3D Suite, Meshlab, OpenImageDenoise\n# - 32-Bit & Vulkan Hardware Render Acceleration\n```".to_string();
            Ok(NixPatch {
                description,
                file: "system/llm-agent/recipes/3d-animation.nix".to_string(),
                diff,
            })
        }
        "videoProduction" | "video-editing" => {
            let description = "Install Video Editing & Color Grading Stack (Kdenlive, LosslessCut, HandBrake, Full Codecs)".to_string();
            let diff = "```nix\n# Capability Recipe: video-production.nix\nbalonix.recipes.videoProduction.enable = true;\n# Inklusive:\n# - Kdenlive, LosslessCut, HandBrake, MediaInfo\n# - FFmpeg-Full + Frei0r Effekte\n# - Hardware Video-Dekodierung (VA-API / VDPAU)\n```".to_string();
            Ok(NixPatch {
                description,
                file: "system/llm-agent/recipes/video-production.nix".to_string(),
                diff,
            })
        }
        _ => {
            let description = format!("Activate capability stack: {}", capability);
            let diff = format!("```nix\nbalonix.recipes.{}.enable = true;\n```", capability);
            Ok(NixPatch {
                description,
                file: "settings/personal.nix".to_string(),
                diff,
            })
        }
    }
}

/// Generate a KDL patch for Niri window manager configurations.
fn generate_niri_kdl(intent: &Intent) -> Result<NixPatch, String> {
    let target = intent
        .params
        .get("target")
        .and_then(|v| v.as_str())
        .ok_or("Missing 'target' parameter")?;

    let action = intent
        .params
        .get("action")
        .and_then(|v| v.as_str())
        .unwrap_or("add");

    let snippet = intent
        .params
        .get("kdl_snippet")
        .and_then(|v| v.as_str())
        .ok_or("Missing 'kdl_snippet' parameter")?;

    let target_file = format!("configs/niri/source/{}.kdl", target);
    let description = format!("{} Niri {} configuration", action.to_uppercase(), target);
    let diff = format!("```kdl\n// Niri KDL Patch [{}]\n{}\n```", target, snippet);

    Ok(NixPatch {
        description,
        file: target_file,
        diff,
    })
}

/// Generate a Nix patch for audio configuration.
fn generate_audio(intent: &Intent) -> Result<NixPatch, String> {
    let profile = intent
        .params
        .get("profile")
        .and_then(|v| v.as_str())
        .ok_or("Missing 'profile' parameter")?;

    let description = format!("Switch audio profile to: {}", profile);
    let diff = format!(
        "```nix\n# Audio profile: {}\n# (Applied via PipeWire filter-chain & HRTF preset)\n```",
        profile
    );

    Ok(NixPatch {
        description,
        file: "settings/personal.nix".to_string(),
        diff,
    })
}

/// Generate streaming workstation setup.
fn generate_streaming(intent: &Intent) -> Result<NixPatch, String> {
    let encoder = intent
        .params
        .get("encoder")
        .and_then(|v| v.as_str())
        .unwrap_or("nvenc");

    let description = format!(
        "Configure full streaming workstation (encoder: {})",
        encoder
    );
    let diff = "```nix\nbalonix.recipes.streaming.enable = true;\n```".to_string();

    Ok(NixPatch {
        description,
        file: "system/llm-agent/recipes/streaming.nix".to_string(),
        diff,
    })
}

/// Generate a Nix patch for profile switching.
fn generate_profile(intent: &Intent) -> Result<NixPatch, String> {
    let profile = intent
        .params
        .get("profile")
        .and_then(|v| v.as_str())
        .ok_or("Missing 'profile' parameter")?;

    let description = format!("Switch to profile: {}", profile);
    let diff = format!("```nix\nbalonix.profiles.{}.enable = true;\n```", profile);

    Ok(NixPatch {
        description,
        file: "settings/personal.nix".to_string(),
        diff,
    })
}

/// Generate info for ExplainSystem.
fn generate_explain(intent: &Intent) -> Result<NixPatch, String> {
    let topic = intent
        .params
        .get("topic")
        .and_then(|v| v.as_str())
        .ok_or("Missing 'topic' parameter")?;

    Ok(NixPatch {
        description: format!("Information about: {} (read-only)", topic),
        file: "(read-only — no file changes)".to_string(),
        diff: format!(
            "Component '{}' is managed declaratively under system/.",
            topic
        ),
    })
}

/// Generate pre-approved script execution info.
fn generate_script(intent: &Intent) -> Result<NixPatch, String> {
    let name = intent
        .params
        .get("name")
        .and_then(|v| v.as_str())
        .ok_or("Missing 'name' parameter")?;

    Ok(NixPatch {
        description: format!("Execute pre-approved script: {}", name),
        file: format!("scripts/{}.sh", name),
        diff: format!("Run: scripts/{}.sh", name),
    })
}

/// Generate network port firewall patch.
fn generate_network_port(intent: &Intent) -> Result<NixPatch, String> {
    let port = intent
        .params
        .get("port")
        .and_then(|v| v.as_i64())
        .ok_or("Missing or invalid 'port' parameter")?;
    let protocol = intent
        .params
        .get("protocol")
        .and_then(|v| v.as_str())
        .unwrap_or("tcp");
    let action = intent
        .params
        .get("action")
        .and_then(|v| v.as_str())
        .unwrap_or("open");

    let proto_upper = protocol.to_uppercase();
    let action_de = if action == "open" {
        "Öffnen"
    } else {
        "Schließen"
    };
    let desc = format!(
        "⚠️ SICHERHEITS-DISCLAIMER: {} von {}-Port {} (Firewall)",
        action_de, proto_upper, port
    );
    let diff = format!(
        "networking.firewall.allowed{}Ports = [\n{}  {}\n];",
        proto_upper,
        if action == "open" { "+ " } else { "- " },
        port
    );

    Ok(NixPatch {
        description: desc,
        file: "system/llm-agent/managed-network.nix".to_string(),
        diff,
    })
}

/// Generate a patch for modifying any declared NixOS / Niri / Experience configuration file (Level 2/3).
fn generate_declarative_config(intent: &Intent) -> Result<NixPatch, String> {
    let file = intent
        .params
        .get("file")
        .and_then(|v| v.as_str())
        .ok_or("Missing 'file' parameter")?;
    let action = intent
        .params
        .get("action")
        .and_then(|v| v.as_str())
        .unwrap_or("append");
    let snippet = intent
        .params
        .get("snippet")
        .and_then(|v| v.as_str())
        .ok_or("Missing 'snippet' parameter")?;
    let target_text = intent
        .params
        .get("target_text")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let description = intent
        .params
        .get("description")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| {
            format!(
                "⚠️ DEKLARATIVE ÄNDERUNG ({}): {}",
                action.to_uppercase(),
                file
            )
        });

    let ext = if file.ends_with(".nix") {
        "nix"
    } else if file.ends_with(".kdl") {
        "kdl"
    } else if file.ends_with(".qml") {
        "qml"
    } else if file.ends_with(".json") {
        "json"
    } else {
        "text"
    };

    let diff = if action == "replace" && !target_text.is_empty() {
        format!(
            "```{}\n// Datei: {}\n- {}\n+ {}\n```",
            ext,
            file,
            target_text.trim(),
            snippet.trim()
        )
    } else if action == "remove" {
        format!(
            "```{}\n// Datei: {} (Entfernen)\n- {}\n```",
            ext,
            file,
            snippet.trim()
        )
    } else {
        format!(
            "```{}\n# Deklarative Ergänzung in {}\n{}\n```",
            ext,
            file,
            snippet.trim()
        )
    };

    Ok(NixPatch {
        description,
        file: file.to_string(),
        diff,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn test_generate_install() {
        let mut params = HashMap::new();
        params.insert("apps".to_string(), serde_json::json!(["obs", "kdenlive"]));
        let intent = Intent {
            skill: "InstallApplications".to_string(),
            version: "1".to_string(),
            params,
        };
        let patch = generate(&intent).unwrap();
        assert!(patch.description.contains("2 package(s)"));
        assert!(patch.diff.contains("obs-studio"));
        assert!(patch.diff.contains("kdenlive"));
    }

    #[test]
    fn test_generate_capability() {
        let mut params = HashMap::new();
        params.insert("capability".to_string(), serde_json::json!("streaming-obs"));
        let intent = Intent {
            skill: "InstallCapability".to_string(),
            version: "1".to_string(),
            params,
        };
        let patch = generate(&intent).unwrap();
        assert!(patch.description.contains("OBS Streaming Workstation"));
        assert!(patch
            .diff
            .contains("balonix.recipes.streaming.enable = true"));
    }

    #[test]
    fn test_generate_niri_kdl() {
        let mut params = HashMap::new();
        params.insert("target".to_string(), serde_json::json!("keybinds"));
        params.insert("action".to_string(), serde_json::json!("add"));
        params.insert(
            "kdl_snippet".to_string(),
            serde_json::json!("Mod+O { spawn \"obs\"; }"),
        );
        let intent = Intent {
            skill: "ConfigureNiriKdl".to_string(),
            version: "1".to_string(),
            params,
        };
        let patch = generate(&intent).unwrap();
        assert!(patch.file.contains("keybinds.kdl"));
        assert!(patch.diff.contains("Mod+O"));
    }
}
