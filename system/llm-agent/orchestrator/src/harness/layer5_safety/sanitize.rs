//! Prompt-Marker Neutralization & LLM Response Sanitization.

use super::{CognitiveMode, SafetyCage};

impl SafetyCage {
    /// Gemeinsamer case-insensitiver, leerzeichen-toleranter Filter für eingebettete
    /// `[ACTION...:` / `[AKTION...:` und Prompt-Rahmenmarker (B-05 / B-08).
    pub fn neutralize_prompt_markers(raw: &str, strip_action_brackets: bool) -> String {
        Self::neutralize_prompt_markers_with_tag(
            raw,
            if strip_action_brackets {
                None
            } else {
                Some("[INFO:")
            },
        )
    }

    fn neutralize_prompt_markers_with_tag(raw: &str, replacement: Option<&str>) -> String {
        let mut s = raw.replace("<|", "").replace("|>", "");
        for marker in [
            "<system_vitals>",
            "</system_vitals>",
            "<untrusted_context>",
            "</untrusted_context>",
        ] {
            // Case-insensitive removal via ASCII scan
            while let Some(pos) = s.to_lowercase().find(marker) {
                if pos + marker.len() <= s.len()
                    && s.is_char_boundary(pos)
                    && s.is_char_boundary(pos + marker.len())
                {
                    s.drain(pos..pos + marker.len());
                } else {
                    break;
                }
            }
        }
        // Neutralize [ACTION ... : or [AKTION ... : regardless of casing/spaces
        let mut out = String::with_capacity(s.len());
        let mut rest = s.as_str();
        while let Some(lb) = rest.find('[') {
            out.push_str(&rest[..lb]);
            let after_lb = &rest[lb + 1..];
            let trimmed_after = after_lb.trim_start();
            let low = trimmed_after.to_lowercase();
            let is_tag = ["action", "aktion", "_action_"].iter().any(|kw| {
                low.strip_prefix(kw)
                    .is_some_and(|tail| tail.trim_start().starts_with(':'))
            });
            if is_tag {
                match replacement {
                    None => {
                        if let Some(rb) = after_lb.find(']') {
                            rest = &after_lb[rb + 1..];
                            continue;
                        } else {
                            rest = "";
                            break;
                        }
                    }
                    Some(prefix) => {
                        out.push_str(prefix);
                        if let Some(colon) = after_lb.find(':') {
                            rest = &after_lb[colon + 1..];
                            continue;
                        }
                    }
                }
            }
            out.push('[');
            rest = after_lb;
        }
        out.push_str(rest);
        out
    }

    /// Strips any `[ACTION:...]` tags from LLM output when `CognitiveMode::ReadOnlyCognitive` is active
    /// (used for final text sanitization after `gate_post_llm_tool_call`).
    pub fn enforce_readonly_on_llm_output(cleaned_output: &str, mode: CognitiveMode) -> String {
        if mode != CognitiveMode::ReadOnlyCognitive {
            return cleaned_output.to_string();
        }
        Self::neutralize_prompt_markers_with_tag(cleaned_output, None)
            .trim()
            .to_string()
    }

    /// Sanitize untrusted ambient window titles & clipboard selections against Indirect Prompt Injection.
    pub fn sanitize_untrusted_ambient(raw: &str) -> String {
        Self::neutralize_prompt_markers_with_tag(raw, Some("[_action_:"))
            .replace("[[", "[")
            .replace("]]", "]")
            .replace(['\r', '\n'], " ")
            .chars()
            .take(220)
            .collect()
    }

    /// Sanitize raw LLM completions: strip unclosed or closed internal telemetry/context blocks,
    /// reasoning tags (<think>...</think>), prompt echoes, and clean up trailing artifacts.
    pub fn sanitize_llm_response(raw: &str) -> String {
        let mut cleaned = raw.to_string();

        // 1. Drain closed internal blocks
        for (start_tag, end_tag) in &[
            ("<system_vitals>", "</system_vitals>"),
            ("<untrusted_context>", "</untrusted_context>"),
            ("<think>", "</think>"),
            ("<context>", "</context>"),
        ] {
            while let (Some(s), Some(e)) = (cleaned.find(start_tag), cleaned.find(end_tag)) {
                if s <= e {
                    cleaned.drain(s..=e + end_tag.len() - 1);
                } else {
                    break;
                }
            }
        }

        // 2. Cut off at any unclosed prompt or telemetry tags (hallucinated prompt echo or token truncation)
        for tag in &[
            "<system_vitals>",
            "<untrusted_context>",
            "<think>",
            "<context>",
            "<system",
            "<untrusted",
        ] {
            if let Some(pos) = cleaned.find(tag) {
                cleaned.truncate(pos);
            }
        }

        // 3. Remove stray closing tags
        cleaned = cleaned
            .replace("</system_vitals>", "")
            .replace("</untrusted_context>", "")
            .replace("</think>", "")
            .replace("</context>", "")
            .replace("</system>", "");

        // 4. Clean up formatting artifacts for Markdown rendering:
        let mut final_lines: Vec<String> = Vec::new();

        for raw_line in cleaned.lines() {
            let mut line = raw_line.to_string();

            // Replace `<...>` angle brackets around words/phrases with bold `**...**`
            while let Some(open_idx) = line.find('<') {
                if let Some(close_rel) = line[open_idx + 1..].find('>') {
                    let close_idx = open_idx + 1 + close_rel;
                    let inner = line[open_idx + 1..close_idx].trim().to_string();
                    let replacement = if inner.is_empty() {
                        String::new()
                    } else {
                        format!("**{}**", inner)
                    };
                    line.replace_range(open_idx..=close_idx, &replacement);
                } else {
                    let after_ch = line[open_idx + 1..].chars().next().unwrap_or(' ');
                    if after_ch.is_ascii_digit() {
                        line.replace_range(open_idx..=open_idx, "unter ");
                    } else {
                        line.replace_range(open_idx..=open_idx, "");
                    }
                }
            }

            if line.contains('>') && !line.trim_start().starts_with('>') {
                line = line.replace('>', "");
            }

            let trimmed_start = line.trim_start();
            if trimmed_start.is_empty() {
                if !final_lines.is_empty()
                    && final_lines.last().map(|l| !l.is_empty()).unwrap_or(false)
                {
                    final_lines.push(String::new());
                }
                continue;
            }

            let mut is_bullet = false;
            let mut bullet_content = trimmed_start.to_string();

            let lower_candidate = trimmed_start.to_lowercase();
            if lower_candidate.starts_with("stichpunkt") || lower_candidate.starts_with("punkt ") {
                let delim_pos = trimmed_start.find(':').or_else(|| trimmed_start.find('-'));
                if let Some(pos) = delim_pos {
                    if pos <= 16 {
                        bullet_content = trimmed_start[pos + 1..].trim_start().to_string();
                        is_bullet = true;
                    }
                }
            } else if lower_candidate.starts_with("thema / aspekt")
                || lower_candidate.starts_with("weiterer aspekt")
                || lower_candidate.starts_with("aspekt")
            {
                if let Some(colon_pos) = trimmed_start.find(':') {
                    let before_colon = &trimmed_start[..colon_pos];
                    let after_colon = trimmed_start[colon_pos + 1..].trim_start();
                    let inner_label = if let (Some(op), Some(cp)) =
                        (before_colon.find('('), before_colon.find(')'))
                    {
                        if op < cp {
                            before_colon[op + 1..cp].trim()
                        } else {
                            "Funktion"
                        }
                    } else {
                        "Funktion"
                    };
                    bullet_content = format!("**{}:** {}", inner_label, after_colon);
                    is_bullet = true;
                }
            }

            if !is_bullet {
                for prefix in &["• ", "◦ ", "* ", "- ", "+ "] {
                    if let Some(rest) = trimmed_start.strip_prefix(prefix) {
                        bullet_content = rest.trim_start().to_string();
                        is_bullet = true;
                        break;
                    }
                }
            }

            if is_bullet {
                line = format!("- {}", bullet_content);
            }
            if !final_lines.is_empty() && final_lines.last().map(|l| !l.is_empty()).unwrap_or(false)
            {
                final_lines.push(String::new());
            }

            let bold_count = line.matches("**").count();
            if bold_count % 2 == 1 {
                if line.trim_end().ends_with("**") {
                    let trimmed = line.trim_end();
                    line = trimmed[..trimmed.len() - 2].to_string();
                } else {
                    line.push_str("**");
                }
            }

            let tick_count = line.chars().filter(|&c| c == '`').count();
            if tick_count % 2 == 1 {
                line = line.replace('`', "");
            }

            final_lines.push(line);
        }

        while final_lines.first().map(|l| l.is_empty()).unwrap_or(false) {
            final_lines.remove(0);
        }
        while final_lines.last().map(|l| l.is_empty()).unwrap_or(false) {
            final_lines.pop();
        }

        final_lines.join("\n").trim().to_string()
    }
}
