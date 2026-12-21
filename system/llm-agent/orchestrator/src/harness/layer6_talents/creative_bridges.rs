//! Kreativ-App-Brücken für Blender & OBS Studio (`creative_bridges`)
//!
//! - Strikte typisierte Aktionen statt freiem Python-/Shell-Code:
//!   - Blender: Status, fest definierte `bpy`-Snippets (`add_mesh`, `studio_lighting`)
//!     über den Blender-IPC-Socket oder Headless-`.blend`-Render (Landlock-gesandboxt).
//!   - OBS Studio: Live-Status (`/proc` + obs-websocket Port `4455`) und sicheres
//!     Starten/Schließen über `apps::execute_app_intent` (ADR-0014).

use std::fs;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use super::apps::{execute_app_intent, AppIntent, AppVerb};
use crate::harness::layer5_safety::landlock::{confine_command, LandlockProfile};
use crate::harness::layer5_safety::SafetyCage;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CreativeBridgeIntent {
    BlenderStatus,
    BlenderAddMesh { mesh: String },
    BlenderStudioLighting,
    BlenderRender { blend_path: String, frame: u32 },
    ObsStatus,
    ObsControl { start: bool },
}

fn blender_socket_candidates() -> Vec<PathBuf> {
    let runtime = PathBuf::from(crate::harness::get_user_runtime_dir());
    vec![
        runtime.join("balonix/blender.sock"),
        PathBuf::from("/tmp/balonix_blender.sock"),
    ]
}

fn is_process_running(comm_needle: &str) -> bool {
    let Ok(rd) = fs::read_dir("/proc") else {
        return false;
    };
    for entry in rd.flatten() {
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if !name_str.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        if let Ok(comm) = fs::read_to_string(entry.path().join("comm")) {
            if comm.trim().eq_ignore_ascii_case(comm_needle) {
                return true;
            }
        }
    }
    false
}

fn send_blender_ipc(code: &str) -> Result<String, String> {
    let Some(sock_path) = blender_socket_candidates().into_iter().find(|p| p.exists()) else {
        return Err(
            "Kein aktiver Blender-IPC-Socket gefunden (Blender-Add-on/Socket nicht gestartet)."
                .to_string(),
        );
    };
    let mut stream = UnixStream::connect(&sock_path)
        .map_err(|e| format!("Blender-Socket-Verbindung fehlgeschlagen: {}", e))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(4)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));

    let payload = serde_json::json!({ "type": "exec", "code": code }).to_string();
    stream
        .write_all(format!("{}\n", payload).as_bytes())
        .map_err(|e| format!("Senden an Blender fehlgeschlagen: {}", e))?;
    let mut resp = String::new();
    let _ = stream.read_to_string(&mut resp);
    Ok(resp.trim().to_string())
}

impl CreativeBridgeIntent {
    /// Parst `[ACTION:blender ...]` und `[ACTION:obs ...]`.
    pub fn parse_tool(cmd: &str) -> Option<Result<Self, String>> {
        let trimmed = cmd.trim();
        let lower = trimmed.to_lowercase();

        if lower == "blender" {
            return Some(Ok(Self::BlenderStatus));
        }
        if lower.starts_with("blender ") {
            let rest = trimmed.get(8..)?.trim();
            let mut parts = rest.splitn(2, char::is_whitespace);
            let sub = parts.next()?.trim().to_lowercase();
            let tail = parts.next().unwrap_or("").trim();

            return match sub.as_str() {
                "status" => Some(Ok(Self::BlenderStatus)),
                "add_mesh" | "mesh" => {
                    let m = tail.to_lowercase();
                    if matches!(m.as_str(), "cube" | "cylinder" | "monkey" | "uv_sphere") {
                        Some(Ok(Self::BlenderAddMesh { mesh: m }))
                    } else {
                        Some(Err(
                            "Erlaubte Meshes: `cube`, `cylinder`, `monkey`, `uv_sphere`."
                                .to_string(),
                        ))
                    }
                }
                "studio_lighting" | "lighting" | "licht" => Some(Ok(Self::BlenderStudioLighting)),
                "render" => {
                    let mut frame = 1u32;
                    let mut path_toks = Vec::new();
                    for tok in tail.split_whitespace() {
                        if let Some(f) = tok.to_lowercase().strip_prefix("frame=") {
                            if let Ok(n) = f.parse::<u32>() {
                                frame = n.max(1);
                            }
                        } else {
                            path_toks.push(tok);
                        }
                    }
                    let blend_path = path_toks.join(" ");
                    if blend_path.is_empty() || !blend_path.to_lowercase().ends_with(".blend") {
                        return Some(Err(
                            "Format: `blender render <datei.blend> [frame=1]`".to_string(),
                        ));
                    }
                    Some(Ok(Self::BlenderRender { blend_path, frame }))
                }
                _ => Some(Err(format!(
                    "Unbekannte Blender-Aktion »{}« (erlaubt: status, add_mesh, studio_lighting, render).",
                    sub
                ))),
            };
        }

        if lower == "obs" {
            return Some(Ok(Self::ObsStatus));
        }
        if lower.starts_with("obs ") {
            let sub = trimmed.get(4..)?.trim().to_lowercase();
            return match sub.as_str() {
                "status" | "info" => Some(Ok(Self::ObsStatus)),
                "start" | "open" | "oeffnen" | "öffnen" => {
                    Some(Ok(Self::ObsControl { start: true }))
                }
                "stop" | "close" | "schliessen" | "schließen" => {
                    Some(Ok(Self::ObsControl { start: false }))
                }
                _ => Some(Err(
                    "Unbekannte OBS-Aktion (erlaubt: status, start, stop).".to_string()
                )),
            };
        }

        None
    }
}

/// Führt `CreativeBridgeIntent` aus.
pub fn execute_creative_bridge_intent(
    home_dir: &str,
    intent: &CreativeBridgeIntent,
) -> Result<String, String> {
    match intent {
        CreativeBridgeIntent::BlenderStatus => {
            let blender_bin = crate::harness::resolve_system_bin("blender");
            let installed = Path::new(&blender_bin).exists();
            let running = is_process_running("blender");
            let sock_ready = blender_socket_candidates().iter().any(|p| p.exists());
            Ok(format!(
                "🧊 **Blender-Brücke Status:**\n- Binary installiert: {}\n- Laufende Instanz: {}\n- IPC-Socket aktiv: {}",
                if installed { "ja" } else { "nein" },
                if running { "aktiv" } else { "aus" },
                if sock_ready { "verbunden" } else { "offline" }
            ))
        }
        CreativeBridgeIntent::BlenderAddMesh { mesh } => {
            let op = match mesh.as_str() {
                "cube" => "bpy.ops.mesh.primitive_cube_add(location=(0.0, 0.0, 0.0))",
                "cylinder" => "bpy.ops.mesh.primitive_cylinder_add(location=(0.0, 0.0, 0.0))",
                "monkey" => "bpy.ops.mesh.primitive_monkey_add(location=(0.0, 0.0, 0.0))",
                "uv_sphere" => "bpy.ops.mesh.primitive_uv_sphere_add(location=(0.0, 0.0, 0.0))",
                _ => return Err("Unbekannter Mesh-Typ.".to_string()),
            };
            let code = format!("import bpy; {}", op);
            let out = send_blender_ipc(&code)?;
            Ok(format!(
                "✓ 🧊 Mesh **{}** in Blender hinzugefügt{}",
                mesh,
                if out.is_empty() {
                    ".".to_string()
                } else {
                    format!(" ({}).", out)
                }
            ))
        }
        CreativeBridgeIntent::BlenderStudioLighting => {
            let code = "import bpy\n\
                bpy.ops.object.light_add(type='AREA', location=(4, -4, 5))\n\
                bpy.context.active_object.data.energy = 800\n\
                bpy.ops.object.light_add(type='AREA', location=(-4, -2, 3))\n\
                bpy.context.active_object.data.energy = 300\n\
                bpy.ops.object.light_add(type='SPOT', location=(0, 4, 4))\n\
                bpy.context.active_object.data.energy = 500\n";
            let _ = send_blender_ipc(code)?;
            Ok("✓ 💡 3-Punkt-Studio-Beleuchtung in Blender eingerichtet.".to_string())
        }
        CreativeBridgeIntent::BlenderRender { blend_path, frame } => {
            let safe_blend = SafetyCage::resolve_safe_user_path(home_dir, blend_path, true)?;
            if !safe_blend.is_file() {
                return Err("`.blend`-Datei nicht gefunden.".to_string());
            }
            let blender_bin = crate::harness::resolve_system_bin("blender");
            if !Path::new(&blender_bin).exists() {
                return Err("Blender ist auf diesem System nicht installiert.".to_string());
            }
            let workdir = safe_blend
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| PathBuf::from(home_dir));
            let mut cmd = Command::new(&blender_bin);
            cmd.args([
                "--background",
                safe_blend.to_string_lossy().as_ref(),
                "-f",
                &frame.to_string(),
            ]);
            let profile = LandlockProfile {
                workdir,
                extra_ro: Vec::new(),
                extra_rw: Vec::new(),
                deny_git_hooks: true,
            };
            confine_command(&mut cmd, &profile);
            let out = cmd
                .output()
                .map_err(|e| format!("Headless Blender-Render fehlgeschlagen: {}", e))?;
            if !out.status.success() {
                return Err("Blender-Render meldete einen Fehler.".to_string());
            }
            Ok(format!(
                "✓ 🎬 Frame **{}** von `{}` im Hintergrund gerendert.",
                frame,
                safe_blend.display()
            ))
        }
        CreativeBridgeIntent::ObsStatus => {
            let obs_bin = crate::harness::resolve_system_bin("obs");
            let installed = Path::new(&obs_bin).exists();
            let running = is_process_running("obs");
            let addr: SocketAddr = "127.0.0.1:4455".parse().unwrap();
            let ws_open = TcpStream::connect_timeout(&addr, Duration::from_millis(120)).is_ok();
            Ok(format!(
                "🎥 **OBS Studio Status:**\n- Binary installiert: {}\n- Laufende Instanz: {}\n- WebSocket (Port 4455): {}",
                if installed { "ja" } else { "nein" },
                if running { "aktiv" } else { "aus" },
                if ws_open { "erreichbar" } else { "geschlossen" }
            ))
        }
        CreativeBridgeIntent::ObsControl { start } => {
            let verb = if *start {
                AppVerb::Open
            } else {
                AppVerb::Close
            };
            execute_app_intent(&AppIntent::Control {
                verb,
                app_name: "obs".to_string(),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_blender_and_obs_safely() {
        assert_eq!(
            CreativeBridgeIntent::parse_tool("blender status")
                .unwrap()
                .unwrap(),
            CreativeBridgeIntent::BlenderStatus
        );
        assert_eq!(
            CreativeBridgeIntent::parse_tool("blender add_mesh monkey")
                .unwrap()
                .unwrap(),
            CreativeBridgeIntent::BlenderAddMesh {
                mesh: "monkey".into()
            }
        );
        assert!(
            CreativeBridgeIntent::parse_tool("blender add_mesh arbitrary_code")
                .unwrap()
                .is_err()
        );
        assert_eq!(
            CreativeBridgeIntent::parse_tool("blender render ~/Projects/scene.blend frame=12")
                .unwrap()
                .unwrap(),
            CreativeBridgeIntent::BlenderRender {
                blend_path: "~/Projects/scene.blend".into(),
                frame: 12,
            }
        );
        assert!(
            CreativeBridgeIntent::parse_tool("blender render ~/Projects/evil.py")
                .unwrap()
                .is_err()
        );
        assert_eq!(
            CreativeBridgeIntent::parse_tool("obs status")
                .unwrap()
                .unwrap(),
            CreativeBridgeIntent::ObsStatus
        );
        assert_eq!(
            CreativeBridgeIntent::parse_tool("obs start")
                .unwrap()
                .unwrap(),
            CreativeBridgeIntent::ObsControl { start: true }
        );
    }
}
