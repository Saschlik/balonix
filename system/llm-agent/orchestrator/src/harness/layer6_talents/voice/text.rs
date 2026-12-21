//! Pure TTS text normalization, secret redaction & sentence chunking.

use super::DEFAULT_PIPER_SAMPLE_RATE;
use crate::harness::layer5_safety::SafetyCage;

/// Liest die Sample-Rate aus der Piper-`.onnx.json`-Konfiguration (Standard: 22050 Hz).
pub fn parse_piper_sample_rate(json_raw: &str) -> u32 {
    serde_json::from_str::<serde_json::Value>(json_raw)
        .ok()
        .and_then(|v| v.get("audio")?.get("sample_rate")?.as_u64())
        .map(|sr| sr.clamp(8000, 48000) as u32)
        .unwrap_or(DEFAULT_PIPER_SAMPLE_RATE)
}

/// Wandelt die gewünschte Sprechgeschwindigkeit (`0.75`..`1.5`) in Piper's `length_scale` um.
pub fn speed_to_length_scale(speed: f32) -> f32 {
    let clamped = if speed.is_finite() {
        speed.clamp(0.7, 1.6)
    } else {
        1.0
    };
    (1.0 / clamped).clamp(0.625, 1.43)
}

/// SecretShield für TTS: Schützt API-Tokens, SSH-Schlüssel, Age-Keys und Passwörter vor dem Vorlesen.
pub fn redact_secrets_for_speech(text: &str) -> String {
    let mut redacted_lines = Vec::new();
    let mut in_private_key = false;

    for line in text.lines() {
        let trimmed = line.trim();
        let upper = trimmed.to_uppercase();
        if upper.contains("-----BEGIN") && upper.contains("PRIVATE KEY") {
            in_private_key = true;
            redacted_lines.push("[Privater Schlüssel ausgeblendet]".to_string());
            continue;
        }
        if in_private_key {
            if upper.contains("-----END") {
                in_private_key = false;
            }
            continue;
        }

        let working_line = redact_sensitive_kv_line(line).unwrap_or_else(|| line.to_string());

        let words: Vec<String> = working_line
            .split_whitespace()
            .map(|tok| {
                let stripped = tok
                    .trim_matches(|c: char| matches!(c, '"' | '\'' | ',' | ';' | '(' | ')' | '`'));
                if looks_like_secret_token(stripped) {
                    "[Geheimnis ausgeblendet]".to_string()
                } else if let Some(redacted_kv) = redact_inline_kv_token(stripped) {
                    redacted_kv
                } else {
                    tok.to_string()
                }
            })
            .collect();
        redacted_lines.push(words.join(" "));
    }

    redacted_lines.join("\n")
}

fn is_sensitive_key_name(key: &str) -> bool {
    let sensitive_keys = [
        "password",
        "passwort",
        "secret",
        "api_key",
        "apikey",
        "access_token",
        "refresh_token",
        "private_key",
        "token",
        "bearer",
    ];
    sensitive_keys
        .iter()
        .any(|k| key == *k || key.ends_with(&format!("_{}", k)))
}

fn redact_inline_kv_token(tok: &str) -> Option<String> {
    let sep_idx = tok.find(['=', ':'])?;
    let key = tok[..sep_idx].trim().to_lowercase();
    let val = tok[sep_idx + 1..].trim();
    if val.is_empty() || val == "[Geheimnis ausgeblendet]" {
        return None;
    }
    if is_sensitive_key_name(&key) {
        let sep = tok.as_bytes()[sep_idx] as char;
        return Some(format!(
            "{}{}[Geheimnis ausgeblendet]",
            &tok[..sep_idx],
            sep
        ));
    }
    None
}

fn looks_like_secret_token(tok: &str) -> bool {
    let prefixes = [
        "sk-",
        "ghp_",
        "gho_",
        "github_pat_",
        "AIza",
        "age1",
        "AGE-SECRET-KEY-",
        "xoxb-",
        "xoxp-",
        "glpat-",
    ];
    prefixes
        .iter()
        .any(|p| tok.starts_with(p) && tok.len() >= p.len() + 10)
}

fn redact_sensitive_kv_line(line: &str) -> Option<String> {
    let sep_idx = line.find(['=', ':'])?;
    let left = line[..sep_idx].trim();
    let last_word = left.split_whitespace().last()?.to_lowercase();
    let val = line[sep_idx + 1..].trim();
    if val.is_empty() || val == "[Geheimnis ausgeblendet]" {
        return None;
    }
    if is_sensitive_key_name(&last_word) {
        let prefix = line[..sep_idx + 1].trim();
        return Some(format!("{} [Geheimnis ausgeblendet]", prefix));
    }
    None
}

/// Bereinigt Markdown-Formatierung, Codeblöcke und Prompt-Marker für flüssige Sprachausgabe.
pub fn clean_markdown_for_speech(raw: &str) -> String {
    let safe = SafetyCage::neutralize_prompt_markers(raw, true);
    let mut out = String::with_capacity(safe.len());
    let mut in_code_fence = false;

    for line in safe.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            in_code_fence = !in_code_fence;
            if in_code_fence {
                out.push_str(" Code-Block ausgelassen. ");
            }
            continue;
        }
        if in_code_fence {
            continue;
        }

        let mut s = trimmed
            .trim_start_matches('#')
            .trim_start_matches('>')
            .trim_start_matches(['-', '*', '•'])
            .trim()
            .to_string();

        // Markdown-Links [Label](https://...) -> Label
        while let Some(open_b) = s.find('[') {
            let Some(close_b) = s[open_b..].find("](").map(|i| open_b + i) else {
                break;
            };
            let Some(close_p) = s[close_b + 2..].find(')').map(|i| close_b + 2 + i) else {
                break;
            };
            let label = s[open_b + 1..close_b].to_string();
            s.replace_range(open_b..=close_p, &label);
        }

        let s = s.replace("**", "").replace("__", "").replace('`', "");
        if !s.is_empty() {
            out.push_str(&s);
            if !s.ends_with(['.', '!', '?', ':', ';']) {
                out.push('.');
            }
            out.push(' ');
        }
    }

    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Zerlegt langen Vorlesetext in handliche Sätze/Chunks für latenzarmes Streaming.
pub fn split_sentences(text: &str, max_chunk_chars: usize) -> Vec<String> {
    let normalized = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if normalized.is_empty() {
        return Vec::new();
    }
    let limit = max_chunk_chars.max(60);
    let mut chunks = Vec::new();
    let mut current = String::new();

    for word in normalized.split_whitespace() {
        let candidate_len = if current.is_empty() {
            word.len()
        } else {
            current.len() + 1 + word.len()
        };
        if candidate_len > limit && !current.is_empty() {
            chunks.push(std::mem::take(&mut current));
        }
        if !current.is_empty() {
            current.push(' ');
        }
        current.push_str(word);
        if word.ends_with(['.', '!', '?']) && current.len() >= 24 {
            chunks.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        chunks.push(current);
    }
    chunks
}
