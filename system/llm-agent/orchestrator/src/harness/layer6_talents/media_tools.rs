//! Kreative Medien- & Screenshot-/Vision-Werkzeuge (`creative_tools`)
//!
//! Bietet sichere Medien-Konvertierung (Bilder via ImageMagick/ffmpeg, Audio/Video via ffmpeg)
//! ohne Überschreiben bestehender Originale sowie Niri-Screenshots.

use crate::harness::layer5_safety::SafetyCage;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

const IMAGE_EXTS: &[&str] = &["png", "jpg", "jpeg", "webp", "avif", "tiff", "bmp"];
const MEDIA_EXTS: &[&str] = &[
    "mp4", "mkv", "webm", "mov", "mp3", "wav", "flac", "ogg", "opus",
];
const MAX_BATCH_FILES: usize = 50;
const MAX_ORGANIZE_FILES: usize = 200;

/// Strukturierte Absicht für kreative Medienwerkzeuge & Sprachausgabe (ADR-0014).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MediaToolsIntent {
    Convert {
        input_path: String,
        target_ext: String,
    },
    BatchConvert {
        dir_path: String,
        target_ext: String,
        max_width: Option<u32>,
        max_mb: Option<u32>,
    },
    OrganizePreview {
        dir_path: String,
    },
    OrganizeApply {
        dir_path: String,
    },
    OrganizeUndo,
    Screenshot(String),
    Speak(String),
    SpeakSelection,
    SpeakStop,
}

impl MediaToolsIntent {
    /// Parst `[ACTION:media convert ...]`, `[ACTION:media batch ...]`, `[ACTION:organize ...]`,
    /// `[ACTION:screenshot ...]` und `[ACTION:speak <text>]`.
    pub fn parse_tool(cmd: &str) -> Option<Self> {
        let trimmed = cmd.trim();
        let lower = trimmed.to_lowercase();

        if lower.starts_with("media convert ") {
            let rest = trimmed.get("media convert ".len()..)?.trim();
            let mut segs = rest.splitn(2, '|');
            let input_path = segs.next()?.trim().to_string();
            let target_ext = segs.next()?.trim().trim_start_matches('.').to_lowercase();
            if input_path.is_empty() || !is_supported_target_ext(&target_ext) {
                return None;
            }
            return Some(Self::Convert {
                input_path,
                target_ext,
            });
        }

        if lower.starts_with("media batch ") {
            let rest = trimmed.get("media batch ".len()..)?.trim();
            let mut segs = rest.splitn(2, '|');
            let dir_path = segs.next()?.trim().to_string();
            let options_raw = segs.next()?.trim();
            if dir_path.is_empty() || options_raw.is_empty() {
                return None;
            }
            let mut tokens = options_raw.split_whitespace();
            let target_ext = tokens.next()?.trim().trim_start_matches('.').to_lowercase();
            if !is_supported_target_ext(&target_ext) {
                return None;
            }
            let mut max_width: Option<u32> = None;
            let mut max_mb: Option<u32> = None;
            for tok in tokens {
                let low_tok = tok.to_lowercase();
                if let Some(val) = low_tok
                    .strip_prefix("max_width=")
                    .or_else(|| low_tok.strip_prefix("width="))
                {
                    if let Ok(px) = val.trim_end_matches("px").parse::<u32>() {
                        max_width = Some(px.clamp(64, 8192));
                    }
                } else if let Some(val) = low_tok
                    .strip_prefix("max_mb=")
                    .or_else(|| low_tok.strip_prefix("mb="))
                {
                    if let Ok(mb) = val.trim_end_matches("mb").parse::<u32>() {
                        max_mb = Some(mb.clamp(1, 2000));
                    }
                }
            }
            return Some(Self::BatchConvert {
                dir_path,
                target_ext,
                max_width,
                max_mb,
            });
        }

        if lower == "organize undo" || lower == "organize rollback" {
            return Some(Self::OrganizeUndo);
        }
        if lower.starts_with("organize preview ") {
            let dir_path = trimmed.get("organize preview ".len()..)?.trim();
            if !dir_path.is_empty() {
                return Some(Self::OrganizePreview {
                    dir_path: dir_path.to_string(),
                });
            }
        }
        if lower.starts_with("organize apply ") {
            let dir_path = trimmed.get("organize apply ".len()..)?.trim();
            if !dir_path.is_empty() {
                return Some(Self::OrganizeApply {
                    dir_path: dir_path.to_string(),
                });
            }
        }
        if lower.starts_with("organize ") {
            let dir_path = trimmed.get("organize ".len()..)?.trim();
            if !dir_path.is_empty() {
                return Some(Self::OrganizePreview {
                    dir_path: dir_path.to_string(),
                });
            }
        }

        if lower == "screenshot" || lower.starts_with("screenshot ") {
            let mode = trimmed
                .split_whitespace()
                .nth(1)
                .unwrap_or("area")
                .to_lowercase();
            let norm = match mode.as_str() {
                "window" | "fenster" => "window",
                "screen" | "monitor" | "fullscreen" => "screen",
                _ => "area",
            };
            return Some(Self::Screenshot(norm.to_string()));
        }

        if lower == "stop speak" || lower == "speak stop" {
            return Some(Self::SpeakStop);
        }

        if lower == "speak selection" || lower == "speak clipboard" {
            return Some(Self::SpeakSelection);
        }

        if lower.starts_with("speak ") {
            let text = trimmed.get("speak ".len()..)?.trim();
            if text.eq_ignore_ascii_case("stop") {
                return Some(Self::SpeakStop);
            }
            if text.eq_ignore_ascii_case("selection") || text.eq_ignore_ascii_case("clipboard") {
                return Some(Self::SpeakSelection);
            }
            if !text.is_empty() {
                return Some(Self::Speak(text.to_string()));
            }
        }

        None
    }
}

/// Prüft, ob das Zielformat in der erlaubten Medien-/Bild-Allowlist liegt.
pub fn is_supported_target_ext(ext: &str) -> bool {
    let low = ext.trim().trim_start_matches('.').to_lowercase();
    IMAGE_EXTS.contains(&low.as_str()) || MEDIA_EXTS.contains(&low.as_str()) || low == "pdf"
}

/// Erzeugt einen eindeutigen Ausgabepfad neben der Eingabedatei, ohne je ein Original zu überschreiben.
pub fn non_clobbering_output_path(input: &Path, target_ext: &str) -> PathBuf {
    let parent = input.parent().unwrap_or_else(|| Path::new("."));
    let stem = input
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "output".to_string());
    let first = parent.join(format!("{}.{}", stem, target_ext));
    if !first.exists() {
        return first;
    }
    let converted = parent.join(format!("{}_converted.{}", stem, target_ext));
    if !converted.exists() {
        return converted;
    }
    for idx in 1..1000 {
        let candidate = parent.join(format!("{}_converted_{}.{}", stem, idx, target_ext));
        if !candidate.exists() {
            return candidate;
        }
    }
    parent.join(format!("{}_converted_out.{}", stem, target_ext))
}

/// Klassifiziert reguläre Dateien generisch anhand ihrer Endung in saubere Ziel-Ordner.
pub fn classify_file_category(path: &Path) -> Option<&'static str> {
    let fname = path.file_name()?.to_str()?;
    if fname.starts_with('.') {
        return None;
    }
    let ext = path.extension()?.to_str()?.to_lowercase();
    match ext.as_str() {
        "png" | "jpg" | "jpeg" | "webp" | "avif" | "gif" | "tiff" | "bmp" | "heic" => {
            Some("Bilder")
        }
        "svg" | "xcf" | "kra" | "blend" | "psd" | "ai" | "eps" | "raw" | "dng" | "cr2" | "nef" => {
            Some("Design")
        }
        "pdf" => Some("PDFs"),
        "txt" | "md" | "doc" | "docx" | "odt" | "rtf" | "csv" | "xlsx" | "ods" | "pptx" | "odp" => {
            Some("Dokumente")
        }
        "mp3" | "wav" | "flac" | "ogg" | "opus" | "m4a" | "aac" => Some("Audio"),
        "mp4" | "mkv" | "webm" | "mov" | "avi" => Some("Video"),
        "zip" | "tar" | "gz" | "xz" | "zst" | "bz2" | "7z" | "rar" => Some("Archive"),
        "rs" | "py" | "ts" | "tsx" | "js" | "nix" | "kdl" | "json" | "toml" | "yaml" | "yml"
        | "sh" | "html" | "css" => Some("Code"),
        _ => None,
    }
}

fn validate_organizable_dir(home_dir: &str, raw_dir: &str) -> Result<PathBuf, String> {
    let safe_dir = SafetyCage::resolve_safe_user_path(home_dir, raw_dir, true)?;
    if !safe_dir.is_dir() {
        return Err("Der angegebene Pfad ist kein Ordner.".to_string());
    }
    let canon_dir = fs::canonicalize(&safe_dir).map_err(|e| e.to_string())?;
    if !home_dir.is_empty() {
        if let Ok(canon_home) = fs::canonicalize(home_dir) {
            if canon_dir == canon_home {
                return Err(
                    "Sicherheits-Schranke: Das Home-Wurzelverzeichnis direkt wird nicht umsortiert — bitte einen Unterordner (z. B. `~/Downloads`) angeben.".to_string(),
                );
            }
            for protected_rel in [".config", ".local", ".ssh", ".gnupg", ".cache"] {
                if let Ok(p) = fs::canonicalize(Path::new(home_dir).join(protected_rel)) {
                    if canon_dir.starts_with(&p) {
                        return Err(format!(
                            "Sicherheits-Schranke: System-/Konfigurationsordner `{}` wird nicht umsortiert.",
                            protected_rel
                        ));
                    }
                }
            }
        }
        let repo_root = crate::harness::resolve_balonix_root(home_dir);
        if let Ok(canon_repo) = fs::canonicalize(&repo_root) {
            if canon_dir.starts_with(&canon_repo) {
                return Err(
                    "Sicherheits-Schranke: Das BalonixOS-Repository wird nicht automatisch umsortiert."
                        .to_string(),
                );
            }
        }
    }
    Ok(canon_dir)
}

/// Erstellt einen deterministischen Move-Plan ohne jemals bestehende Zieldateien zu überschreiben.
pub fn plan_directory_organization(dir: &Path) -> Result<Vec<(PathBuf, PathBuf)>, String> {
    let read_dir = fs::read_dir(dir).map_err(|e| format!("Ordner nicht lesbar: {}", e))?;
    let mut entries: Vec<PathBuf> = Vec::new();
    for item in read_dir.flatten() {
        let path = item.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() || !meta.is_file() {
            continue;
        }
        entries.push(path);
    }
    entries.sort();

    let mut planned = Vec::new();
    let mut reserved_targets: Vec<PathBuf> = Vec::new();

    for src in entries.into_iter().take(MAX_ORGANIZE_FILES) {
        let Some(cat) = classify_file_category(&src) else {
            continue;
        };
        let Some(file_name) = src.file_name() else {
            continue;
        };
        let cat_dir = dir.join(cat);
        let mut dst = cat_dir.join(file_name);
        if dst.exists() || reserved_targets.contains(&dst) {
            let stem = src
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "datei".to_string());
            let ext = src
                .extension()
                .map(|e| format!(".{}", e.to_string_lossy()))
                .unwrap_or_default();
            for idx in 1..1000 {
                let candidate = cat_dir.join(format!("{}_{}{}", stem, idx, ext));
                if !candidate.exists() && !reserved_targets.contains(&candidate) {
                    dst = candidate;
                    break;
                }
            }
        }
        reserved_targets.push(dst.clone());
        planned.push((src, dst));
    }

    Ok(planned)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct OrganizeUndoMove {
    from: String,
    to: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct OrganizeUndoManifest {
    version: u32,
    dir: String,
    moves: Vec<OrganizeUndoMove>,
}

fn organize_undo_path(home_dir: &str) -> PathBuf {
    let base = std::env::var("XDG_DATA_HOME")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(home_dir).join(".local/share"));
    base.join("balonix/state/undo_organize_last.json")
}

fn probe_media_duration_secs(input: &Path) -> u64 {
    let ffprobe = crate::harness::resolve_system_bin("ffprobe");
    let out = Command::new(&ffprobe)
        .args([
            "-v",
            "error",
            "-show_entries",
            "format=duration",
            "-of",
            "default=noprint_wrappers=1:nokey=1",
            input.to_string_lossy().as_ref(),
        ])
        .output();
    if let Ok(o) = out {
        if o.status.success() {
            let s = String::from_utf8_lossy(&o.stdout);
            if let Ok(secs) = s.trim().parse::<f64>() {
                if secs.is_finite() && secs >= 1.0 {
                    return secs.ceil() as u64;
                }
            }
        }
    }
    60
}

fn convert_single_media_file(
    _home_dir: &str,
    safe_in: &Path,
    target_ext: &str,
    max_width: Option<u32>,
    max_mb: Option<u32>,
) -> Result<PathBuf, String> {
    let safe_out = non_clobbering_output_path(safe_in, target_ext);
    let in_ext = safe_in
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    let use_magick = IMAGE_EXTS.contains(&in_ext.as_str())
        && (IMAGE_EXTS.contains(&target_ext) || target_ext == "pdf");

    let media_dir = safe_in
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from("/tmp"));

    let out = if use_magick {
        let magick = crate::harness::resolve_system_bin("magick");
        let tool = if Path::new(&magick).exists() {
            magick
        } else {
            crate::harness::resolve_system_bin("convert")
        };
        let mut cmd = Command::new(&tool);
        cmd.arg(safe_in.to_string_lossy().as_ref());
        if let Some(w) = max_width {
            cmd.args(["-resize", &format!("{}x{}>", w, w)]);
        }
        cmd.arg(safe_out.to_string_lossy().as_ref());
        let profile = crate::harness::layer5_safety::landlock::LandlockProfile {
            workdir: media_dir,
            extra_ro: Vec::new(),
            extra_rw: Vec::new(),
            deny_git_hooks: true,
        };
        crate::harness::layer5_safety::landlock::confine_command(&mut cmd, &profile);
        cmd.output()
            .map_err(|e| format!("Bildkonvertierung fehlgeschlagen: {}", e))?
    } else {
        let ffmpeg = crate::harness::resolve_system_bin("ffmpeg");
        let mut cmd = Command::new(&ffmpeg);
        cmd.args(["-n", "-i", safe_in.to_string_lossy().as_ref()]);
        if let Some(mb) = max_mb {
            let dur_s = probe_media_duration_secs(safe_in).max(1);
            let total_kbps = (u64::from(mb) * 8192) / dur_s;
            let video_kbps = total_kbps.saturating_sub(128).clamp(250, 25_000);
            let buf_kbps = video_kbps * 2;
            cmd.args([
                "-b:v",
                &format!("{}k", video_kbps),
                "-maxrate",
                &format!("{}k", video_kbps),
                "-bufsize",
                &format!("{}k", buf_kbps),
                "-c:a",
                "aac",
                "-b:a",
                "128k",
            ]);
        }
        cmd.arg(safe_out.to_string_lossy().as_ref());
        let profile = crate::harness::layer5_safety::landlock::LandlockProfile {
            workdir: media_dir,
            extra_ro: Vec::new(),
            extra_rw: Vec::new(),
            deny_git_hooks: true,
        };
        crate::harness::layer5_safety::landlock::confine_command(&mut cmd, &profile);
        cmd.output()
            .map_err(|e| format!("Medienkonvertierung (`ffmpeg`) fehlgeschlagen: {}", e))?
    };

    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!(
            "Konvertierung zu `.{}` fehlgeschlagen: {}",
            target_ext,
            err.lines().last().unwrap_or("Unbekannter Fehler")
        ));
    }
    Ok(safe_out)
}

/// Führt `MediaToolsIntent` aus.
pub fn execute_media_tools_intent(
    home_dir: &str,
    intent: &MediaToolsIntent,
) -> Result<String, String> {
    match intent {
        MediaToolsIntent::Convert {
            input_path,
            target_ext,
        } => {
            let safe_in = SafetyCage::resolve_safe_user_path(home_dir, input_path, true)?;
            if !safe_in.is_file() {
                return Err("Eingabepfad ist keine reguläre Datei.".to_string());
            }
            let safe_out = convert_single_media_file(home_dir, &safe_in, target_ext, None, None)?;
            Ok(format!(
                "✓ 🎨 Konvertiert nach **{}** (Original unverändert).",
                safe_out.display()
            ))
        }
        MediaToolsIntent::BatchConvert {
            dir_path,
            target_ext,
            max_width,
            max_mb,
        } => {
            let safe_dir = SafetyCage::resolve_safe_user_path(home_dir, dir_path, true)?;
            if !safe_dir.is_dir() {
                return Err("Batch-Pfad ist kein Ordner.".to_string());
            }
            let target_is_image = IMAGE_EXTS.contains(&target_ext.as_str()) || target_ext == "pdf";
            let mut candidates: Vec<PathBuf> = Vec::new();
            for entry in fs::read_dir(&safe_dir)
                .map_err(|e| e.to_string())?
                .flatten()
            {
                let p = entry.path();
                if !p.is_file() {
                    continue;
                }
                let ext = p
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("")
                    .to_lowercase();
                if ext == *target_ext {
                    continue;
                }
                let matches_group = if target_is_image {
                    IMAGE_EXTS.contains(&ext.as_str())
                } else {
                    MEDIA_EXTS.contains(&ext.as_str())
                };
                if matches_group {
                    candidates.push(p);
                }
            }
            candidates.sort();
            let total_found = candidates.len();
            if total_found == 0 {
                return Err(format!(
                    "Keine passenden Quelldateien für `.{}` in **{}** gefunden.",
                    target_ext,
                    safe_dir.display()
                ));
            }
            let mut converted = 0usize;
            let mut failed = 0usize;
            for src in candidates.into_iter().take(MAX_BATCH_FILES) {
                match convert_single_media_file(home_dir, &src, target_ext, *max_width, *max_mb) {
                    Ok(_) => converted += 1,
                    Err(_) => failed += 1,
                }
            }
            let capped_note = if total_found > MAX_BATCH_FILES {
                format!(" (auf {} pro Lauf begrenzt)", MAX_BATCH_FILES)
            } else {
                String::new()
            };
            Ok(format!(
                "✓ 🎨 **Batch-Export nach `.{}` abgeschlossen{}:** **{}** konvertiert, **{}** fehlgeschlagen (Originale unverändert in `{}`).",
                target_ext,
                capped_note,
                converted,
                failed,
                safe_dir.display()
            ))
        }
        MediaToolsIntent::OrganizePreview { dir_path } => {
            let safe_dir = validate_organizable_dir(home_dir, dir_path)?;
            let plan = plan_directory_organization(&safe_dir)?;
            if plan.is_empty() {
                return Ok(format!(
                    "🧹 **{}** ist bereits sauber — keine unsortierten Dateien gefunden.",
                    safe_dir.display()
                ));
            }
            let mut by_cat: BTreeMap<String, Vec<String>> = BTreeMap::new();
            for (src, dst) in &plan {
                let cat = dst
                    .parent()
                    .and_then(|p| p.file_name())
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| "Sonstiges".to_string());
                let name = src
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                by_cat.entry(cat).or_default().push(name);
            }
            let mut lines = vec![format!(
                "🧹 **Aufräum-Vorschau (Zone Gelb) für `{}` — {} Datei(en):**",
                safe_dir.display(),
                plan.len()
            )];
            for (cat, files) in &by_cat {
                let preview: Vec<&str> = files.iter().take(5).map(String::as_str).collect();
                let extra = if files.len() > 5 {
                    format!(" … (+{} weitere)", files.len() - 5)
                } else {
                    String::new()
                };
                lines.push(format!(
                    "- **{}/** ({}): {}{}",
                    cat,
                    files.len(),
                    preview.join(", "),
                    extra
                ));
            }
            lines.push(format!(
                "\nAusführen mit `organize apply {}` (danach jederzeit rückgängig mit `organize undo`).",
                dir_path
            ));
            Ok(lines.join("\n"))
        }
        MediaToolsIntent::OrganizeApply { dir_path } => {
            let safe_dir = validate_organizable_dir(home_dir, dir_path)?;
            let plan = plan_directory_organization(&safe_dir)?;
            if plan.is_empty() {
                return Ok(format!(
                    "🧹 **{}** enthält keine zu sortierenden Dateien.",
                    safe_dir.display()
                ));
            }
            let mut applied_moves: Vec<OrganizeUndoMove> = Vec::new();
            for (src, dst) in plan {
                if let Some(parent) = dst.parent() {
                    fs::create_dir_all(parent)
                        .map_err(|e| format!("Zielordner konnte nicht erstellt werden: {}", e))?;
                }
                fs::rename(&src, &dst).map_err(|e| {
                    format!("Verschieben fehlgeschlagen ({}): {}", src.display(), e)
                })?;
                applied_moves.push(OrganizeUndoMove {
                    from: src.to_string_lossy().to_string(),
                    to: dst.to_string_lossy().to_string(),
                });
            }
            let manifest_path = organize_undo_path(home_dir);
            if let Some(parent) = manifest_path.parent() {
                let _ = fs::create_dir_all(parent);
                let _ = fs::set_permissions(parent, fs::Permissions::from_mode(0o700));
            }
            let manifest = OrganizeUndoManifest {
                version: 1,
                dir: safe_dir.to_string_lossy().to_string(),
                moves: applied_moves.clone(),
            };
            if let Ok(json) = serde_json::to_string_pretty(&manifest) {
                let tmp = manifest_path.with_extension("json.tmp");
                if fs::write(&tmp, json).is_ok() {
                    let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600));
                    let _ = fs::rename(&tmp, &manifest_path);
                }
            }
            Ok(format!(
                "✓ 🧹 **{} Datei(en)** in `{}` sauber einsortiert (Rückgängig jederzeit mit `organize undo`).",
                applied_moves.len(),
                safe_dir.display()
            ))
        }
        MediaToolsIntent::OrganizeUndo => {
            let manifest_path = organize_undo_path(home_dir);
            let raw = fs::read_to_string(&manifest_path).map_err(|_| {
                "Kein letzter Aufräum-Vorgang zum Rückgängigmachen vorhanden.".to_string()
            })?;
            let manifest: OrganizeUndoManifest =
                serde_json::from_str(&raw).map_err(|e| format!("Undo-Manifest defekt: {}", e))?;
            let mut restored = 0usize;
            for mv in manifest.moves.iter().rev() {
                let src = Path::new(&mv.to);
                let dst = Path::new(&mv.from);
                if src.exists() && !dst.exists() && fs::rename(src, dst).is_ok() {
                    restored += 1;
                }
            }
            let _ = fs::remove_file(&manifest_path);
            Ok(format!(
                "✓ ↩️ **{} Datei(en)** in `{}` wieder an ihren ursprünglichen Platz zurückgelegt.",
                restored, manifest.dir
            ))
        }
        MediaToolsIntent::Screenshot(mode) => {
            let niri = crate::harness::resolve_system_bin("niri");
            let niri_action = match mode.as_str() {
                "window" => "screenshot-window",
                "screen" => "screenshot-screen",
                _ => "screenshot",
            };
            let status = Command::new(&niri)
                .args(["msg", "action", niri_action])
                .status()
                .map_err(|e| format!("`niri` Screenshot fehlgeschlagen: {}", e))?;
            if !status.success() {
                return Err(format!(
                    "Niri Screenshot (`{}`) fehlgeschlagen.",
                    niri_action
                ));
            }
            Ok(format!(
                "✓ 📸 Screenshot-Modus **{}** in Niri ausgelöst.",
                mode
            ))
        }
        MediaToolsIntent::Speak(raw_text) => {
            let opts = super::voice::SpeakOptions {
                allow_download: false,
                ..Default::default()
            };
            super::voice::speak_text(home_dir, raw_text, &opts)
        }
        MediaToolsIntent::SpeakSelection => super::voice::speak_selection(home_dir),
        MediaToolsIntent::SpeakStop => {
            super::voice::stop_speaking()?;
            Ok("✓ ⏹ Sprachausgabe gestoppt.".to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_media_convert_and_screenshot() {
        assert_eq!(
            MediaToolsIntent::parse_tool("media convert ~/Pictures/raw.png | webp"),
            Some(MediaToolsIntent::Convert {
                input_path: "~/Pictures/raw.png".into(),
                target_ext: "webp".into(),
            })
        );
        assert_eq!(
            MediaToolsIntent::parse_tool("media convert foo.png | exe"),
            None
        );
        assert_eq!(
            MediaToolsIntent::parse_tool("screenshot window"),
            Some(MediaToolsIntent::Screenshot("window".into()))
        );
        assert_eq!(
            MediaToolsIntent::parse_tool("speak stop"),
            Some(MediaToolsIntent::SpeakStop)
        );
        assert_eq!(
            MediaToolsIntent::parse_tool("stop speak"),
            Some(MediaToolsIntent::SpeakStop)
        );
        assert_eq!(
            MediaToolsIntent::parse_tool("speak selection"),
            Some(MediaToolsIntent::SpeakSelection)
        );
        assert_eq!(
            MediaToolsIntent::parse_tool("speak Hallo Welt"),
            Some(MediaToolsIntent::Speak("Hallo Welt".into()))
        );
    }

    #[test]
    fn avoids_clobbering_existing_output() {
        let p = Path::new("/tmp/nonexistent_balonix_media_dir/image.png");
        let out = non_clobbering_output_path(p, "webp");
        assert!(out.ends_with("image.webp"));
    }

    #[test]
    fn parses_batch_and_organize_intents() {
        assert_eq!(
            MediaToolsIntent::parse_tool("media batch ~/Pictures/Export | webp max_width=1920"),
            Some(MediaToolsIntent::BatchConvert {
                dir_path: "~/Pictures/Export".into(),
                target_ext: "webp".into(),
                max_width: Some(1920),
                max_mb: None,
            })
        );
        assert_eq!(
            MediaToolsIntent::parse_tool("media batch ~/Videos | mp4 max_mb=10"),
            Some(MediaToolsIntent::BatchConvert {
                dir_path: "~/Videos".into(),
                target_ext: "mp4".into(),
                max_width: None,
                max_mb: Some(10),
            })
        );
        assert_eq!(
            MediaToolsIntent::parse_tool("organize preview ~/Downloads"),
            Some(MediaToolsIntent::OrganizePreview {
                dir_path: "~/Downloads".into()
            })
        );
        assert_eq!(
            MediaToolsIntent::parse_tool("organize apply ~/Downloads"),
            Some(MediaToolsIntent::OrganizeApply {
                dir_path: "~/Downloads".into()
            })
        );
        assert_eq!(
            MediaToolsIntent::parse_tool("organize undo"),
            Some(MediaToolsIntent::OrganizeUndo)
        );
    }

    #[test]
    fn organize_preview_apply_and_undo_roundtrip() {
        let tmp = std::env::temp_dir().join(format!("balonix-org-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let inbox = tmp.join("Inbox");
        fs::create_dir_all(&inbox).unwrap();
        fs::write(inbox.join("foto.png"), b"png").unwrap();
        fs::write(inbox.join("rechnung.pdf"), b"pdf").unwrap();
        fs::write(inbox.join(".hidden"), b"ignore").unwrap();

        let home = tmp.to_string_lossy().to_string();
        let inbox_str = inbox.to_string_lossy().to_string();

        // Preview leaves files untouched
        let preview = execute_media_tools_intent(
            &home,
            &MediaToolsIntent::OrganizePreview {
                dir_path: inbox_str.clone(),
            },
        )
        .unwrap();
        assert!(preview.contains("Bilder/"));
        assert!(preview.contains("PDFs/"));
        assert!(inbox.join("foto.png").exists());

        // Apply moves files cleanly
        let prev_xdg = std::env::var_os("XDG_DATA_HOME");
        std::env::set_var("XDG_DATA_HOME", tmp.join("xdg_data"));
        let applied = execute_media_tools_intent(
            &home,
            &MediaToolsIntent::OrganizeApply {
                dir_path: inbox_str,
            },
        )
        .unwrap();
        assert!(applied.contains("2 Datei(en)"));
        assert!(!inbox.join("foto.png").exists());
        assert!(inbox.join("Bilder/foto.png").exists());
        assert!(inbox.join("PDFs/rechnung.pdf").exists());
        assert!(inbox.join(".hidden").exists());

        // Undo restores original locations
        let undone = execute_media_tools_intent(&home, &MediaToolsIntent::OrganizeUndo).unwrap();
        assert!(undone.contains("2 Datei(en)"));
        assert!(inbox.join("foto.png").exists());
        assert!(inbox.join("rechnung.pdf").exists());

        match prev_xdg {
            Some(v) => std::env::set_var("XDG_DATA_HOME", v),
            None => std::env::remove_var("XDG_DATA_HOME"),
        }
        let _ = fs::remove_dir_all(&tmp);
    }
}
