//! Balo Voice — Lokale Spracheingabe (STT via Whisper C++) & Sprachausgabe (TTS via Piper).
//!
//! Leitprinzipien:
//! - 100 % lokal, EU-/FOSS-konform (`whisper.cpp` MIT, `piper-tts` MIT, Thorsten-Voice CC0/MIT).
//! - Kein Dauer-Lauschen: Mikrofon öffnet sich nur bei bewusstem Aufruf über `pw-record`.
//! - Kein `/dev/shm`-Leak: Audio & PID-Dateien liegen strikt im privaten `$XDG_RUNTIME_DIR/balonix/voice/` (`0o700`).
//! - 0 MB VRAM im Standby: Piper läuft rein auf der CPU (< 150 ms); `whisper-cli` nutzt Finish-to-Standby.
//! - SecretShield: Schlüssel, Tokens und Passwörter werden vor dem Vorlesen automatisch geschwärzt.

use crate::harness::{get_user_runtime_dir, resolve_balonix_root, resolve_system_bin};
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const MAX_SPEECH_CHARS: usize = 4000;
const MAX_CHUNK_CHARS: usize = 220;
const DEFAULT_PIPER_SAMPLE_RATE: u32 = 22050;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SttConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_stt_model")]
    pub model: String,
    #[serde(default = "default_lang")]
    pub language: String,
    #[serde(default = "default_true")]
    pub vulkan: bool,
    #[serde(default = "default_true")]
    pub auto_pause_media: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TtsConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_tts_voice")]
    pub voice: String,
    #[serde(default = "default_tts_speed")]
    pub speed: f32,
    #[serde(default = "default_true")]
    pub auto_speak_on_voice: bool,
    #[serde(default)]
    pub auto_pause_media: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct PersonaVoiceEnvelope {
    #[serde(default)]
    stt: SttConfig,
    #[serde(default)]
    tts: TtsConfig,
}

#[derive(Debug, Clone)]
pub struct VoiceConfig {
    pub stt: SttConfig,
    pub tts: TtsConfig,
}

#[derive(Debug, Clone)]
pub struct SpeakOptions {
    pub if_auto: bool,
    pub allow_download: bool,
    pub voice_override: Option<String>,
    pub speed_override: Option<f32>,
}

impl Default for SpeakOptions {
    fn default() -> Self {
        Self {
            if_auto: false,
            allow_download: true,
            voice_override: None,
            speed_override: None,
        }
    }
}

fn default_true() -> bool {
    true
}

fn default_stt_model() -> String {
    "small".to_string()
}

fn default_lang() -> String {
    "auto".to_string()
}

fn default_tts_voice() -> String {
    "de_DE-thorsten-medium".to_string()
}

fn default_tts_speed() -> f32 {
    1.0
}

impl Default for SttConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            model: default_stt_model(),
            language: default_lang(),
            vulkan: true,
            auto_pause_media: true,
        }
    }
}

impl Default for TtsConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            voice: default_tts_voice(),
            speed: default_tts_speed(),
            auto_speak_on_voice: true,
            auto_pause_media: false,
        }
    }
}

impl VoiceConfig {
    /// Lädt STT-/TTS-Einstellungen universell aus `~/.config/balonix/ai_persona.json`
    /// mit Fallback auf `<repo>/settings/ai_persona.json`.
    pub fn load(home_dir: &str) -> Self {
        let user_cfg = Path::new(home_dir).join(".config/balonix/ai_persona.json");
        let fallback_cfg = resolve_balonix_root(home_dir).join("settings/ai_persona.json");
        for path in [user_cfg, fallback_cfg] {
            if let Ok(raw) = fs::read_to_string(&path) {
                if let Ok(parsed) = serde_json::from_str::<PersonaVoiceEnvelope>(&raw) {
                    return Self {
                        stt: parsed.stt,
                        tts: parsed.tts,
                    };
                }
            }
        }
        Self {
            stt: SttConfig::default(),
            tts: TtsConfig::default(),
        }
    }
}

/// Löst ein System-Binary über NixOS-Standardpfade oder `PATH` sicher auf.
pub fn find_executable(candidates: &[&str]) -> Option<String> {
    for &name in candidates {
        let resolved = resolve_system_bin(name);
        if Path::new(&resolved).is_file() {
            return Some(resolved);
        }
        if let Some(path_var) = std::env::var_os("PATH") {
            for dir in std::env::split_paths(&path_var) {
                let p = dir.join(name);
                if p.is_file() {
                    return Some(p.to_string_lossy().to_string());
                }
            }
        }
    }
    None
}

/// Erstellt und prüft das private Runtime-Verzeichnis `$XDG_RUNTIME_DIR/balonix/voice` (`0o700`).
/// Schreibt niemals in das geteilte `/dev/shm`.
pub fn ensure_voice_runtime_dir() -> Result<PathBuf, String> {
    let base = PathBuf::from(get_user_runtime_dir());
    let balonix_dir = base.join("balonix");
    let voice_dir = balonix_dir.join("voice");

    ensure_private_dir(&balonix_dir)?;
    ensure_private_dir(&voice_dir)?;
    Ok(voice_dir)
}

fn ensure_private_dir(dir: &Path) -> Result<(), String> {
    if let Ok(meta) = fs::symlink_metadata(dir) {
        if meta.file_type().is_symlink() {
            return Err(format!(
                "Sicherheitsverstoß: Runtime-Pfad ist ein Symlink: {}",
                dir.display()
            ));
        }
    }
    fs::create_dir_all(dir).map_err(|e| {
        format!(
            "Runtime-Verzeichnis `{}` nicht erstellbar: {}",
            dir.display(),
            e
        )
    })?;
    let meta = fs::symlink_metadata(dir)
        .map_err(|e| format!("Metadaten für `{}` nicht lesbar: {}", dir.display(), e))?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err(format!(
            "Sicherheitsverstoß: `{}` ist kein reguläres Verzeichnis.",
            dir.display()
        ));
    }
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700))
        .map_err(|e| format!("Rechte für `{}` nicht setzbar: {}", dir.display(), e))?;
    Ok(())
}

fn write_private_file(path: &Path, content: &str) -> Result<(), String> {
    if let Ok(meta) = fs::symlink_metadata(path) {
        if meta.file_type().is_symlink() {
            return Err(format!("Symlink verweigert: {}", path.display()));
        }
    }
    let mut f = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(path)
        .map_err(|e| format!("Datei `{}` nicht schreibbar: {}", path.display(), e))?;
    f.write_all(content.as_bytes())
        .map_err(|e| format!("Schreibfehler `{}`: {}", path.display(), e))
}

fn models_base_dir(home_dir: &str) -> PathBuf {
    Path::new(home_dir).join(".local/share/balonix/models")
}

fn piper_models_dir(home_dir: &str) -> PathBuf {
    models_base_dir(home_dir).join("voice")
}

/// Löst bekannte Whisper-GGML-Dateinamen & Download-URLs sicher auf.
pub fn resolve_whisper_model_spec(model_name: &str) -> (&'static str, &'static str) {
    match model_name.trim().to_lowercase().as_str() {
        "tiny" => (
            "ggml-tiny.bin",
            "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-tiny.bin",
        ),
        "tiny.en" => (
            "ggml-tiny.en.bin",
            "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-tiny.en.bin",
        ),
        "base" => (
            "ggml-base.bin",
            "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.bin",
        ),
        "small" => (
            "ggml-small.bin",
            "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small.bin",
        ),
        "large-v3-turbo-q5_0" | "large-v3-turbo" => (
            "ggml-large-v3-turbo-q5_0.bin",
            "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo-q5_0.bin",
        ),
        _ => (
            "ggml-base.bin",
            "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.bin",
        ),
    }
}

/// Löst eine bekannte FOSS-Piper-Stimme auf (verhindert Path-Traversal).
pub fn resolve_piper_voice_spec(voice_id: &str) -> Option<(&'static str, &'static str)> {
    match voice_id.trim() {
        "de_DE-thorsten-medium" => Some((
            "de_DE-thorsten-medium",
            "de/de_DE/thorsten/medium/de_DE-thorsten-medium",
        )),
        "de_DE-thorsten-high" => Some((
            "de_DE-thorsten-high",
            "de/de_DE/thorsten/high/de_DE-thorsten-high",
        )),
        "de_DE-eva_k-x_low" => Some((
            "de_DE-eva_k-x_low",
            "de/de_DE/eva_k/x_low/de_DE-eva_k-x_low",
        )),
        "en_US-amy-medium" => Some(("en_US-amy-medium", "en/en_US/amy/medium/en_US-amy-medium")),
        _ => None,
    }
}

fn atomic_curl_download(url: &str, dest: &Path, min_bytes: u64) -> Result<(), String> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Modell-Verzeichnis nicht erstellbar: {}", e))?;
    }
    let curl = find_executable(&["curl"]).ok_or_else(|| "`curl` nicht gefunden.".to_string())?;
    let part = dest.with_extension("part");
    let _ = fs::remove_file(&part);

    let status = Command::new(&curl)
        .args([
            "-fL",
            "--connect-timeout",
            "15",
            "--max-time",
            "300",
            "-o",
            &part.to_string_lossy(),
            url,
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| format!("Download-Start fehlgeschlagen: {}", e))?;

    if !status.success() {
        let _ = fs::remove_file(&part);
        return Err(format!("Download fehlgeschlagen ({})", url));
    }

    let size = fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
    if size < min_bytes {
        let _ = fs::remove_file(&part);
        return Err(format!(
            "Heruntergeladene Datei zu klein ({} Bytes < {} Bytes)",
            size, min_bytes
        ));
    }

    fs::rename(&part, dest).map_err(|e| format!("Modell-Umbenennung fehlgeschlagen: {}", e))
}

/// Lädt bei Bedarf das gewünschte Whisper-Modell oder fällt auf vorhandenes `ggml-base.bin` zurück.
pub fn ensure_whisper_model(
    home_dir: &str,
    model_name: &str,
    allow_download: bool,
) -> Result<PathBuf, String> {
    let dir = models_base_dir(home_dir);
    let _ = fs::create_dir_all(&dir);
    let (filename, url) = resolve_whisper_model_spec(model_name);
    let target = dir.join(filename);
    if fs::metadata(&target)
        .map(|m| m.len() > 1_000_000)
        .unwrap_or(false)
    {
        return Ok(target);
    }
    if allow_download {
        notify("Balo STT", &format!("Lade {} herunter…", filename), 10000);
        if atomic_curl_download(url, &target, 1_000_000).is_ok() {
            return Ok(target);
        }
    }
    let base_fallback = dir.join("ggml-base.bin");
    if fs::metadata(&base_fallback)
        .map(|m| m.len() > 1_000_000)
        .unwrap_or(false)
    {
        return Ok(base_fallback);
    }
    Err(format!(
        "Whisper-Modell `{}` nicht unter `{}` vorhanden.",
        filename,
        dir.display()
    ))
}

/// Lädt bei Bedarf die gewünschte Piper-Stimme (`onnx` + `onnx.json`) herunter.
pub fn ensure_piper_voice(
    home_dir: &str,
    voice_id: &str,
    allow_download: bool,
) -> Result<(PathBuf, PathBuf), String> {
    let dir = piper_models_dir(home_dir);
    let _ = fs::create_dir_all(&dir);

    let (canonical_id, rel_prefix) = resolve_piper_voice_spec(voice_id).unwrap_or((
        "de_DE-thorsten-medium",
        "de/de_DE/thorsten/medium/de_DE-thorsten-medium",
    ));

    let onnx = dir.join(format!("{}.onnx", canonical_id));
    let json = dir.join(format!("{}.onnx.json", canonical_id));

    let have_onnx = fs::metadata(&onnx)
        .map(|m| m.len() > 500_000)
        .unwrap_or(false);
    let have_json = fs::metadata(&json).map(|m| m.len() > 200).unwrap_or(false);
    if have_onnx && have_json {
        return Ok((onnx, json));
    }

    if !allow_download {
        return Err(format!(
            "Piper-Stimme `{}` nicht lokal vorhanden.",
            canonical_id
        ));
    }

    let base_url = "https://huggingface.co/rhasspy/piper-voices/resolve/main";
    let onnx_url = format!("{}/{}.onnx", base_url, rel_prefix);
    let json_url = format!("{}/{}.onnx.json", base_url, rel_prefix);

    notify(
        "Balo TTS",
        &format!("Lade deutsche Piper-Stimme `{}` herunter…", canonical_id),
        10000,
    );
    atomic_curl_download(&json_url, &json, 200)?;
    atomic_curl_download(&onnx_url, &onnx, 500_000)?;
    Ok((onnx, json))
}

mod runtime;
mod text;

use runtime::notify;
pub use runtime::{
    dictate_toggle, handle_cli, pill_start, pill_stop, speak_selection, speak_text, status_json,
    stop_speaking, transcribe_wav,
};
pub use text::{
    clean_markdown_for_speech, parse_piper_sample_rate, redact_secrets_for_speech,
    speed_to_length_scale, split_sentences,
};

#[cfg(test)]
mod tests;
