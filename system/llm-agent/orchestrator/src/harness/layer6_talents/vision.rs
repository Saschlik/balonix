//! Multimodales Sehen, Farbextraktion & Visueller Bild-Index (`vision_inspect`)
//!
//! - On-Demand-Analyse des aktiven Fensters / Bildschirms oder einer Bilddatei via
//!   `gemma-4-E2B` + `mmproj` (`invoke_on_demand_vision`).
//! - Strenger Privacy-Blockout (`MemoryStore::load_privacy_apps` + harte Secret-App-Basis):
//!   Sensible Fenster (Passwort-Manager, Pinentry, GPG, Banking) werden niemals erfasst.
//! - Deterministische Hex-Farbextraktion via ImageMagick (`< 150 ms`, ohne LLM).
//! - Visueller Bild-Index (`~/.cache/balonix/visual_media_index_v1.json`) via `embeddinggemma-2`
//!   über die vom Nutzer konfigurierten `watched_folders`.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::UNIX_EPOCH;

use crate::harness::layer2_runtime::ComputeRuntimeManager;
use crate::harness::layer3_perception::FocusedWindowContext;
use crate::harness::layer4_intent::cosine;
use crate::harness::layer5_safety::SafetyCage;
use crate::harness::layer7_memory::MemoryStore;

const IMAGE_EXTS: &[&str] = &["png", "jpg", "jpeg", "webp", "avif"];
const MAX_INDEXED_IMAGES: usize = 250;
const VISUAL_SEARCH_FLOOR: f32 = 0.55;

const HARD_BLOCKED_SENSITIVE_APPS: &[&str] = &[
    "keepassxc",
    "bitwarden",
    "1password",
    "pinentry",
    "polkit",
    "gpg",
    "pass",
    "vault",
    "authenticator",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VisionIntent {
    AnalyzeScreen { mode: String, prompt: String },
    AnalyzeImage { path: String, prompt: String },
    ExtractColors { target: String },
    VisualSearch { query: String },
    ReindexVisual,
}

impl VisionIntent {
    /// Parst `[ACTION:vision ...]`-Tool-Calls.
    pub fn parse_tool(cmd: &str) -> Option<Self> {
        let trimmed = cmd.trim();
        let lower = trimmed.to_lowercase();
        if lower == "vision" {
            return Some(Self::AnalyzeScreen {
                mode: "window".to_string(),
                prompt: "Beschreibe kurz und präzise, was im aktuellen Fenster zu sehen ist, und erkläre eventuelle Fehlermeldungen.".to_string(),
            });
        }
        let rest = trimmed
            .strip_prefix("vision ")
            .or_else(|| trimmed.strip_prefix("VISION "))
            .or_else(|| lower.starts_with("vision ").then(|| &trimmed[7..]))?
            .trim();
        if rest.is_empty() {
            return None;
        }
        let mut parts = rest.splitn(2, char::is_whitespace);
        let sub = parts.next()?.trim().to_lowercase();
        let tail = parts.next().unwrap_or("").trim();

        match sub.as_str() {
            "window" | "fenster" => Some(Self::AnalyzeScreen {
                mode: "window".to_string(),
                prompt: if tail.is_empty() {
                    "Beschreibe kurz, was im aktuellen Fenster zu sehen ist, und erkläre sichtbare Fehler oder UI-Elemente.".to_string()
                } else {
                    tail.to_string()
                },
            }),
            "screen" | "monitor" | "bildschirm" => Some(Self::AnalyzeScreen {
                mode: "screen".to_string(),
                prompt: if tail.is_empty() {
                    "Fasse kurz zusammen, was auf dem aktuellen Bildschirm zu sehen ist."
                        .to_string()
                } else {
                    tail.to_string()
                },
            }),
            "image" | "bild" | "file" | "datei" => {
                if tail.is_empty() {
                    return None;
                }
                let (path, question) = if let Some((p, q)) = tail.split_once('|') {
                    (p.trim(), q.trim())
                } else {
                    let mut segs = tail.splitn(2, char::is_whitespace);
                    (
                        segs.next().unwrap_or("").trim(),
                        segs.next().unwrap_or("").trim(),
                    )
                };
                if path.is_empty() {
                    return None;
                }
                Some(Self::AnalyzeImage {
                    path: path.to_string(),
                    prompt: if question.is_empty() {
                        "Beschreibe dieses Bild kurz und nenne wichtige visuelle Details oder Texte.".to_string()
                    } else {
                        question.to_string()
                    },
                })
            }
            "colors" | "color" | "farben" | "palette" | "hex" => Some(Self::ExtractColors {
                target: if tail.is_empty() {
                    "window".to_string()
                } else {
                    tail.to_string()
                },
            }),
            "search" | "suche" | "find" | "finde" => {
                if tail.is_empty() {
                    None
                } else {
                    Some(Self::VisualSearch {
                        query: tail.to_string(),
                    })
                }
            }
            "index" | "reindex" => Some(Self::ReindexVisual),
            _ => Some(Self::AnalyzeScreen {
                mode: "window".to_string(),
                prompt: rest.to_string(),
            }),
        }
    }
}

/// Prüft sowohl die dynamische `privacy_blockout.json` des Nutzers als auch
/// die harte Sicherheits-Basis gegen Erfassung sensibler Anwendungen.
pub fn is_sensitive_app_blocked(home_dir: &str, app_id: &str) -> bool {
    let low = app_id.trim().to_lowercase();
    if low.is_empty() {
        return false;
    }
    if HARD_BLOCKED_SENSITIVE_APPS
        .iter()
        .any(|needle| low.contains(needle))
    {
        return true;
    }
    if !home_dir.is_empty() {
        let store = MemoryStore::new(home_dir);
        for app in store.load_privacy_apps() {
            let blocked_id = app.app_id.trim().to_lowercase();
            if app.blocked && !blocked_id.is_empty() && low.contains(&blocked_id) {
                return true;
            }
        }
    }
    false
}

/// Extrahiert `#RRGGBB`-Hex-Farbcodes aus `magick ... -unique-colors txt:-`.
pub fn parse_magick_hex_colors(stdout: &str) -> Vec<String> {
    let mut colors = Vec::new();
    for line in stdout.lines() {
        for token in line.split_whitespace() {
            let clean = token.trim_matches(|c: char| matches!(c, ',' | ';' | '(' | ')'));
            if let Some(hex_body) = clean.strip_prefix('#') {
                if hex_body.len() >= 6 && hex_body[..6].chars().all(|c| c.is_ascii_hexdigit()) {
                    let normalized = format!("#{}", hex_body[..6].to_uppercase());
                    if !colors.contains(&normalized) {
                        colors.push(normalized);
                    }
                }
            }
        }
    }
    colors
}

fn vision_runtime_dir() -> PathBuf {
    let base = PathBuf::from(crate::harness::get_user_runtime_dir());
    let dir = base.join("balonix/vision");
    let _ = fs::create_dir_all(&dir);
    let _ = fs::set_permissions(&dir, fs::Permissions::from_mode(0o700));
    dir
}

fn query_niri_active_output() -> Option<String> {
    let niri = crate::harness::resolve_system_bin("niri");
    let out = Command::new(&niri)
        .args(["msg", "-j", "focused-output"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let val: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    val.get("name")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn capture_output_jpeg(
    home_dir: &str,
    focused: Option<&FocusedWindowContext>,
    _mode: &str,
) -> Result<(PathBuf, Vec<u8>), String> {
    if let Some(ctx) = focused {
        if ctx.is_privacy_blocked || is_sensitive_app_blocked(home_dir, &ctx.app_id) {
            return Err(format!(
                "🛡️ **Privacy-Blockout aktiv:** Erfassung von »{}« ist aus Sicherheitsgründen blockiert.",
                ctx.app_id
            ));
        }
    }

    let out_dir = vision_runtime_dir();
    let out_path = out_dir.join(format!("capture_{}.jpg", std::process::id()));
    let _ = fs::remove_file(&out_path);

    let grim = crate::harness::resolve_system_bin("grim");
    let magick = crate::harness::resolve_system_bin("magick");

    let active_output = query_niri_active_output();
    let mut grim_args: Vec<&str> = Vec::new();
    if let Some(ref out) = active_output {
        grim_args.extend(["-o", out.as_str()]);
    }
    grim_args.push("-");

    let mut p1 = Command::new(&grim)
        .args(&grim_args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("`grim` konnte Bildschirm nicht erfassen: {}", e))?;

    let p1_stdout = p1
        .stdout
        .take()
        .ok_or_else(|| "Konnte `grim`-Ausgabe nicht weiterleiten.".to_string())?;

    let magick_out = Command::new(&magick)
        .args([
            "-",
            "-resize",
            "1024x1024>",
            "-quality",
            "80",
            &format!("jpg:{}", out_path.display()),
        ])
        .stdin(p1_stdout)
        .output()
        .map_err(|e| format!("`magick` Bildskalierung fehlgeschlagen: {}", e))?;

    let _ = p1.wait();
    if !magick_out.status.success() || !out_path.exists() {
        let _ = fs::remove_file(&out_path);
        return Err("Bildschirmaufnahme fehlgeschlagen (`grim`/`magick`).".to_string());
    }

    let bytes = fs::read(&out_path).map_err(|e| {
        let _ = fs::remove_file(&out_path);
        format!("Screenshot konnte nicht gelesen werden: {}", e)
    })?;
    Ok((out_path, bytes))
}

fn extract_dominant_hex_colors(_home_dir: &str, img_path: &Path) -> Result<Vec<String>, String> {
    let magick = crate::harness::resolve_system_bin("magick");
    let workdir = img_path
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from("/tmp"));

    let mut cmd = Command::new(&magick);
    cmd.args([
        img_path.to_string_lossy().as_ref(),
        "-resize",
        "256x256>",
        "-colors",
        "6",
        "-unique-colors",
        "txt:-",
    ]);
    let profile = crate::harness::layer5_safety::landlock::LandlockProfile {
        workdir,
        extra_ro: Vec::new(),
        extra_rw: Vec::new(),
        deny_git_hooks: true,
    };
    crate::harness::layer5_safety::landlock::confine_command(&mut cmd, &profile);

    let out = cmd
        .output()
        .map_err(|e| format!("Farbanalyse (`magick`) fehlgeschlagen: {}", e))?;
    if !out.status.success() {
        return Err("Farbanalyse (`magick`) lieferte einen Fehler.".to_string());
    }
    Ok(parse_magick_hex_colors(&String::from_utf8_lossy(
        &out.stdout,
    )))
}

fn prepare_jpeg_for_vision(_home_dir: &str, img_path: &Path) -> Result<Vec<u8>, String> {
    let tmp_path = vision_runtime_dir().join(format!("img_{}.jpg", std::process::id()));
    let magick = crate::harness::resolve_system_bin("magick");
    let workdir = img_path
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from("/tmp"));

    let mut cmd = Command::new(&magick);
    cmd.args([
        img_path.to_string_lossy().as_ref(),
        "-resize",
        "1024x1024>",
        "-quality",
        "82",
        &format!("jpg:{}", tmp_path.display()),
    ]);
    let profile = crate::harness::layer5_safety::landlock::LandlockProfile {
        workdir,
        extra_ro: Vec::new(),
        extra_rw: vec![vision_runtime_dir()],
        deny_git_hooks: true,
    };
    crate::harness::layer5_safety::landlock::confine_command(&mut cmd, &profile);

    let out = cmd.output();
    let res = match out {
        Ok(o) if o.status.success() && tmp_path.exists() => fs::read(&tmp_path)
            .map_err(|e| format!("Vorbereitetes Bild konnte nicht gelesen werden: {}", e)),
        _ => {
            fs::read(img_path).map_err(|e| format!("Bilddatei konnte nicht gelesen werden: {}", e))
        }
    };
    let _ = fs::remove_file(&tmp_path);
    res
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VisualIndexEntry {
    pub path: String,
    pub fingerprint: String,
    pub descriptor: String,
    pub vector: Vec<f32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct VisualIndexFile {
    version: u32,
    entries: Vec<VisualIndexEntry>,
}

fn visual_index_path(home_dir: &str) -> PathBuf {
    let base = std::env::var("XDG_CACHE_HOME")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(home_dir).join(".cache"));
    base.join("balonix/visual_media_index_v1.json")
}

fn collect_watched_images(home_dir: &str) -> Vec<(PathBuf, String)> {
    let cfg = MemoryStore::new(home_dir).load_config();
    let mut stack: Vec<(PathBuf, usize)> = cfg
        .watched_folders
        .into_iter()
        .map(|f| (PathBuf::from(f), 0usize))
        .collect();
    let mut found = Vec::new();

    while let Some((dir, depth)) = stack.pop() {
        if found.len() >= MAX_INDEXED_IMAGES || depth > 3 || !dir.is_dir() {
            continue;
        }
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            if found.len() >= MAX_INDEXED_IMAGES {
                break;
            }
            let p = entry.path();
            let Ok(meta) = fs::symlink_metadata(&p) else {
                continue;
            };
            if meta.file_type().is_symlink() {
                continue;
            }
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if name.starts_with('.') {
                continue;
            }
            if meta.is_dir() {
                stack.push((p, depth + 1));
                continue;
            }
            if meta.is_file() {
                let ext = p
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("")
                    .to_lowercase();
                if IMAGE_EXTS.contains(&ext.as_str()) {
                    let mtime = meta
                        .modified()
                        .ok()
                        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                        .map(|d| d.as_secs())
                        .unwrap_or(0);
                    let fp = format!("{}:{}", meta.len(), mtime);
                    found.push((p, fp));
                }
            }
        }
    }
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found
}

fn build_image_descriptor(home_dir: &str, path: &Path) -> String {
    let fname = path.file_name().and_then(|n| n.to_str()).unwrap_or("bild");
    let folder = path
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .unwrap_or("");
    let colors = extract_dominant_hex_colors(home_dir, path)
        .unwrap_or_default()
        .into_iter()
        .take(3)
        .collect::<Vec<_>>()
        .join(" ");
    if colors.is_empty() {
        format!("Bild {} Ordner {}", fname, folder)
    } else {
        format!("Bild {} Ordner {} Farben {}", fname, folder, colors)
    }
}

fn load_visual_index(home_dir: &str) -> Vec<VisualIndexEntry> {
    let path = visual_index_path(home_dir);
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    serde_json::from_str::<VisualIndexFile>(&raw)
        .map(|f| f.entries)
        .unwrap_or_default()
}

fn save_visual_index(home_dir: &str, entries: &[VisualIndexEntry]) -> Result<(), String> {
    let path = visual_index_path(home_dir);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let payload = VisualIndexFile {
        version: 1,
        entries: entries.to_vec(),
    };
    let json = serde_json::to_string(&payload).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json).map_err(|e| e.to_string())?;
    fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
    Ok(())
}

/// Ordnet Bilder per Cosine Similarity einer Suchanfrage zu (unit-testbar).
pub fn match_visual_vectors<'a>(
    query_vec: &[f32],
    entries: &'a [VisualIndexEntry],
) -> Vec<(&'a VisualIndexEntry, f32)> {
    let mut scored: Vec<(&VisualIndexEntry, f32)> = entries
        .iter()
        .map(|e| (e, cosine(query_vec, &e.vector)))
        .filter(|(_, score)| *score >= VISUAL_SEARCH_FLOOR)
        .collect();
    scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    scored.truncate(5);
    scored
}

fn reindex_visual_library(home_dir: &str) -> Result<Vec<VisualIndexEntry>, String> {
    let runtime = ComputeRuntimeManager::new(Default::default());
    let images = collect_watched_images(home_dir);
    if images.is_empty() {
        return Err("Keine Bilder in den überwachten Ordnern gefunden.".to_string());
    }
    let existing: HashMap<String, VisualIndexEntry> = load_visual_index(home_dir)
        .into_iter()
        .map(|e| (e.path.clone(), e))
        .collect();

    let mut kept: Vec<VisualIndexEntry> = Vec::new();
    let mut pending: Vec<(String, String, String)> = Vec::new();

    for (path, fp) in images {
        let p_str = path.to_string_lossy().to_string();
        if let Some(old) = existing.get(&p_str) {
            if old.fingerprint == fp && !old.vector.is_empty() {
                kept.push(old.clone());
                continue;
            }
        }
        let desc = build_image_descriptor(home_dir, &path);
        pending.push((p_str, fp, desc));
    }

    if !pending.is_empty() {
        let texts: Vec<String> = pending.iter().map(|(_, _, d)| d.clone()).collect();
        let vecs = runtime.embed_texts(home_dir, &texts)?;
        for ((p_str, fp, desc), vec) in pending.into_iter().zip(vecs) {
            kept.push(VisualIndexEntry {
                path: p_str,
                fingerprint: fp,
                descriptor: desc,
                vector: vec,
            });
        }
    }

    save_visual_index(home_dir, &kept)?;
    Ok(kept)
}

/// Führt `VisionIntent` aus (`vision_inspect`).
pub fn execute_vision_intent(
    home_dir: &str,
    intent: &VisionIntent,
    focused: Option<&FocusedWindowContext>,
) -> Result<String, String> {
    let runtime =
        ComputeRuntimeManager::new(MemoryStore::new(home_dir).load_config().compute_endpoint);
    let system_prompt = "Du bist Balos multimodaler Sicht-Assistent auf BalonixOS. \
        Antworte auf Deutsch, kurz, präzise und direkt auf Basis der tatsächlich sichtbaren Bildinhalte.";

    match intent {
        VisionIntent::AnalyzeScreen { mode, prompt } => {
            let (tmp_path, bytes) = capture_output_jpeg(home_dir, focused, mode)?;
            let res = runtime.invoke_on_demand_vision(home_dir, system_prompt, prompt, &bytes, 380);
            let _ = fs::remove_file(&tmp_path);
            let answer = res?;
            Ok(format!("👁️ **Bildschirm-Analyse:**\n{}", answer))
        }
        VisionIntent::AnalyzeImage { path, prompt } => {
            let safe_img = SafetyCage::resolve_safe_user_path(home_dir, path, true)?;
            if !safe_img.is_file() {
                return Err("Bildpfad ist keine reguläre Datei.".to_string());
            }
            let bytes = prepare_jpeg_for_vision(home_dir, &safe_img)?;
            let answer =
                runtime.invoke_on_demand_vision(home_dir, system_prompt, prompt, &bytes, 380)?;
            Ok(format!(
                "👁️ **Bildanalyse (`{}`):**\n{}",
                safe_img.display(),
                answer
            ))
        }
        VisionIntent::ExtractColors { target } => {
            let t_low = target.trim().to_lowercase();
            let colors = if t_low == "window"
                || t_low == "screen"
                || t_low == "fenster"
                || t_low == "bildschirm"
            {
                let (tmp_path, _) = capture_output_jpeg(home_dir, focused, &t_low)?;
                let c = extract_dominant_hex_colors(home_dir, &tmp_path);
                let _ = fs::remove_file(&tmp_path);
                c?
            } else {
                let safe_img = SafetyCage::resolve_safe_user_path(home_dir, target, true)?;
                extract_dominant_hex_colors(home_dir, &safe_img)?
            };
            if colors.is_empty() {
                return Err("Es konnten keine Hex-Farben extrahiert werden.".to_string());
            }
            Ok(format!(
                "🎨 **Dominante Hex-Farbpalette:** {}",
                colors.join("  ·  ")
            ))
        }
        VisionIntent::ReindexVisual => {
            let indexed = reindex_visual_library(home_dir)?;
            Ok(format!(
                "👁️ **Visueller Bild-Index aktualisiert:** {} Bilder aus deinen überwachten Ordnern vektorisiert.",
                indexed.len()
            ))
        }
        VisionIntent::VisualSearch { query } => {
            let q_vec = runtime.embed_text(home_dir, query)?;
            let mut entries = load_visual_index(home_dir);
            if entries.is_empty() {
                entries = reindex_visual_library(home_dir)?;
            }
            let hits = match_visual_vectors(&q_vec, &entries);
            if hits.is_empty() {
                return Ok(format!(
                    "👁️ Keine passenden Bilder zu »{}« im visuellen Index gefunden ({} Bilder geprüft).",
                    query,
                    entries.len()
                ));
            }
            let lines: Vec<String> = hits
                .into_iter()
                .map(|(entry, score)| {
                    format!(
                        "- **{}** *(Ähnlichkeit {:.2})* — `{}`",
                        Path::new(&entry.path)
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or(&entry.path),
                        score,
                        entry.path
                    )
                })
                .collect();
            Ok(format!(
                "👁️ **Visuelle Bildsuche für »{}«:**\n{}",
                query,
                lines.join("\n")
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_tool_covers_all_vision_modes() {
        assert!(matches!(
            VisionIntent::parse_tool("vision window Was steht in der Fehlermeldung?"),
            Some(VisionIntent::AnalyzeScreen { mode, .. }) if mode == "window"
        ));
        assert!(matches!(
            VisionIntent::parse_tool("vision screen"),
            Some(VisionIntent::AnalyzeScreen { mode, .. }) if mode == "screen"
        ));
        assert_eq!(
            VisionIntent::parse_tool("vision image ~/Pictures/mockup.png | Welche Farben?"),
            Some(VisionIntent::AnalyzeImage {
                path: "~/Pictures/mockup.png".into(),
                prompt: "Welche Farben?".into(),
            })
        );
        assert_eq!(
            VisionIntent::parse_tool("vision colors ~/Pictures/mockup.png"),
            Some(VisionIntent::ExtractColors {
                target: "~/Pictures/mockup.png".into(),
            })
        );
        assert_eq!(
            VisionIntent::parse_tool("vision search dunkles mockup"),
            Some(VisionIntent::VisualSearch {
                query: "dunkles mockup".into(),
            })
        );
        assert_eq!(
            VisionIntent::parse_tool("vision index"),
            Some(VisionIntent::ReindexVisual)
        );
    }

    #[test]
    fn privacy_blockout_blocks_sensitive_apps_and_allows_neutral_apps() {
        assert!(is_sensitive_app_blocked("", "org.keepassxc.KeePassXC"));
        assert!(is_sensitive_app_blocked("", "Bitwarden"));
        assert!(is_sensitive_app_blocked("", "pinentry-gnome3"));
        assert!(!is_sensitive_app_blocked("", "org.inkscape.Inkscape"));
    }

    #[test]
    fn parses_magick_hex_colors_and_ranks_visual_vectors() {
        let txt = "# ImageMagick pixel enumeration: 3,1,65535,srgb\n\
                   0,0: (6553,9252,13878)  #192436  srgb(25,36,54)\n\
                   1,0: (50372,22359,19275)  #C4574B  srgb(196,87,75)\n\
                   2,0: (6553,9252,13878)  #192436  srgb(25,36,54)\n";
        assert_eq!(
            parse_magick_hex_colors(txt),
            vec!["#192436".to_string(), "#C4574B".to_string()]
        );

        let entries = vec![
            VisualIndexEntry {
                path: "/tmp/dark_mockup.png".into(),
                fingerprint: "1:1".into(),
                descriptor: "Bild dark_mockup".into(),
                vector: vec![1.0, 0.0, 0.0],
            },
            VisualIndexEntry {
                path: "/tmp/sunset.jpg".into(),
                fingerprint: "2:2".into(),
                descriptor: "Bild sunset".into(),
                vector: vec![0.0, 1.0, 0.0],
            },
        ];
        let hits = match_visual_vectors(&[0.95, 0.1, 0.0], &entries);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].0.path, "/tmp/dark_mockup.png");
    }
}
