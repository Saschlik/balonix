//! ReAct (Reasoning + Acting) Execution Loop for BalonixOS Balo-Engine.
//!
//! Iterates through Thought -> Action -> Observation -> Reflection steps
//! with bounded limits, neuro-symbolic safety gates, and zero-cost Btrfs CoW undo points.

use super::context::{ContextBudget, ContextManager, ContextSlice, SliceKind};
use super::error::EngineError;
use super::tools::{LocalLlmBridge, ToolOutput, ToolRegistry};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::borrow::Cow;
use std::sync::Arc;
use tokio::time::{timeout, Duration};

pub const MAX_REACT_STEPS: usize = 5;
pub const STEP_TIMEOUT: Duration = Duration::from_millis(4000);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReActStep {
    pub step_index: usize,
    pub thought: String,
    pub action: Option<String>,
    pub action_params: Option<Value>,
    pub observation: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReActSessionResult {
    pub final_answer: String,
    pub total_steps: usize,
    pub steps: Vec<ReActStep>,
    pub modified_system: bool,
    pub requires_undo_point: bool,
}

pub struct ReActEngine {
    llm: LocalLlmBridge,
    registry: Arc<ToolRegistry>,
}

impl ReActEngine {
    pub fn new(registry: Arc<ToolRegistry>) -> Self {
        Self {
            llm: LocalLlmBridge::new(8080),
            registry,
        }
    }

    /// Executes the ReAct loop until the goal is achieved or MAX_REACT_STEPS is reached.
    pub async fn execute_loop(
        &self,
        system_prompt: &str,
        user_query: &str,
    ) -> Result<ReActSessionResult, EngineError> {
        let mut steps = Vec::new();
        let mut history_buf = String::new();
        let mut modified_system = false;
        let mut requires_undo_point = false;

        for step_idx in 1..=MAX_REACT_STEPS {
            // Manage context through prioritized slices and bounded budgets
            let mut ctx_mgr = ContextManager::new(ContextBudget::default());
            ctx_mgr.add_slice(ContextSlice::new(
                SliceKind::SystemIdentity,
                Cow::Borrowed(system_prompt),
                1024,
            ));

            if !history_buf.is_empty() {
                ctx_mgr.add_slice(ContextSlice::new(
                    SliceKind::ReActHistory,
                    Cow::Borrowed(&history_buf),
                    1536,
                ));
            }

            let instruction = format!(
                "User Goal: {}\nStep {}: Think carefully. If you need to act, output [ACTION:tool_name {{\"param\": \"value\"}}]. If finished, explain the final answer directly without actions.\nThought:",
                user_query, step_idx
            );
            ctx_mgr.add_slice(ContextSlice::new(
                SliceKind::ActiveScratchpad,
                Cow::Owned(instruction),
                512,
            ));

            let prompt = ctx_mgr.render_prompt()?;

            // 1. Generate Thought with timeout
            let thought_resp = timeout(STEP_TIMEOUT, self.llm.complete_prompt(&prompt, 350))
                .await
                .map_err(|_| EngineError::Timeout(STEP_TIMEOUT))??;

            let trimmed_thought = thought_resp.trim();

            // 2. ShadowBuffer: Separate clean visible thought for UI streaming from internal tool-call
            let (clean_thought, extracted_action) =
                Self::extract_action_and_clean_thought(trimmed_thought);

            if let Some((tool_name, params)) = extracted_action {
                // Safety Gate: Enforce Level-0 Secrets & Platform-1 boundary protection
                Self::verify_safety_gate(&tool_name, &params)?;

                // 3. Execute Action via Tool Harness
                let tool = self.registry.get(&tool_name).ok_or_else(|| {
                    EngineError::ReAct(format!(
                        "Requested tool '{}' is not registered in harness",
                        tool_name
                    ))
                })?;

                let tool_res: ToolOutput = tool.execute(params.clone()).await?;
                if tool_res.requires_undo_point {
                    modified_system = true;
                    requires_undo_point = true;
                }

                let obs = format!("Observation: {}", tool_res.summary);
                history_buf.push_str(&format!(
                    "Step {}: Thought: {}\nAction: {} {}\n{}\n",
                    step_idx, clean_thought, tool_name, params, obs
                ));

                steps.push(ReActStep {
                    step_index: step_idx,
                    thought: clean_thought,
                    action: Some(tool_name),
                    action_params: Some(params),
                    observation: Some(tool_res.summary),
                });
            } else {
                // No Action detected -> Final Answer reached!
                steps.push(ReActStep {
                    step_index: step_idx,
                    thought: clean_thought.clone(),
                    action: None,
                    action_params: None,
                    observation: None,
                });

                return Ok(ReActSessionResult {
                    final_answer: clean_thought,
                    total_steps: steps.len(),
                    steps,
                    modified_system,
                    requires_undo_point,
                });
            }
        }

        // Bounded loop ceiling reached
        let final_step = steps
            .last()
            .map(|s| s.thought.clone())
            .unwrap_or_else(|| "ReAct loop reached step limit".to_string());
        Ok(ReActSessionResult {
            final_answer: final_step,
            total_steps: steps.len(),
            steps,
            modified_system,
            requires_undo_point,
        })
    }

    /// ShadowBuffer extractor:
    /// Separates raw model output into `clean_visible_thought` (for UI streaming)
    /// and `extracted_action` (`Option<(tool_name, Value)>`).
    /// Guarantees that `[ACTION:...]` never leaks into UI displays as cleartext.
    /// Handles nested JSON arrays/objects correctly via bracket depth counting.
    pub fn extract_action_and_clean_thought(raw: &str) -> (String, Option<(String, Value)>) {
        // Strip invisible zero-width formatting characters while preserving legitimate combining marks & Unicode letters (F-48)
        let raw_clean = strip_invisible_zero_width(raw);
        if let Some(start) = raw_clean.find("[ACTION:") {
            let before = raw_clean[..start].trim();
            let rest = &raw_clean[start + 8..];

            // Bracket-counting scanner aware of JSON string literals and escape sequences
            let mut depth = 1usize;
            let mut in_string = false;
            let mut escape = false;
            let mut end_pos = None;

            for (i, c) in rest.char_indices() {
                if escape {
                    escape = false;
                    continue;
                }
                if c == '\\' && in_string {
                    escape = true;
                    continue;
                }
                if c == '"' {
                    in_string = !in_string;
                    continue;
                }
                if !in_string {
                    if c == '[' {
                        depth += 1;
                    } else if c == ']' {
                        depth -= 1;
                        if depth == 0 {
                            end_pos = Some(i);
                            break;
                        }
                    }
                }
            }

            if let Some(end) = end_pos {
                let inner = rest[..end].trim();
                let after = rest[end + 1..].trim();
                let mut parts = inner.splitn(2, ' ');
                if let Some(tool_name) = parts.next() {
                    let tool_name = tool_name.trim().to_string();
                    let param_str = parts.next().unwrap_or("{}");
                    let params = serde_json::from_str(param_str).unwrap_or(json!({}));

                    // Combine clean visible thoughts around the action tag
                    let clean_thought = match (before.is_empty(), after.is_empty()) {
                        (false, false) => format!("{} {}", before, after),
                        (false, true) => before.to_string(),
                        (true, false) => after.to_string(),
                        (true, true) => String::new(),
                    };
                    return (clean_thought, Some((tool_name, params)));
                }
            }
        }
        (raw_clean.trim().to_string(), None)
    }

    /// Enforces Level-0 Secrets & Level-1 Platform Boundaries before any tool execution.
    /// Inspects path parameter fields, resolves symlinks/canonicalizes paths,
    /// normalizes Unicode homoglyphs & mathematical symbols, and blocks path traversal attempts.
    pub fn verify_safety_gate(tool: &str, params: &Value) -> Result<(), EngineError> {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/home/user".to_string());

        // 1. Tool name validation: Must be a clean ASCII identifier without zero-width, bidi, or path chars
        if tool.trim().is_empty()
            || !tool
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        {
            return Err(EngineError::Safety(format!(
                "Blocked tool execution: Tool name '{}' contains invalid characters or evasion sequences.",
                tool
            )));
        }

        // 2. Extract specifically candidate path values from params
        let mut candidate_paths = Vec::new();
        Self::collect_path_candidates(params, &mut candidate_paths);

        for raw_path in candidate_paths {
            let sanitized = sanitize_zero_width_and_normalize(&raw_path);
            let trimmed = sanitized.trim().trim_end_matches('.').trim();
            if trimmed.is_empty() {
                continue;
            }

            // Strip combining diacritical marks specifically for probing protected layer names (e.g. p\u{0301}latform)
            // while preserving legitimate accented characters in path_obj (e.g. café.txt)
            let de_diacritic = trimmed
                .chars()
                .filter(|c| !matches!(c, '\u{0300}'..='\u{036F}' | '\u{1AB0}'..='\u{1AFF}' | '\u{1DC0}'..='\u{1DFF}' | '\u{20D0}'..='\u{20FF}' | '\u{FE20}'..='\u{FE2F}'))
                .collect::<String>();
            let lower = de_diacritic.to_lowercase();

            // Check if string contains forbidden layer paths or extensions
            let is_forbidden_layer = lower.starts_with("platform/")
                || lower.contains("/platform/")
                || lower.ends_with("/platform")
                || lower == "platform"
                || lower.starts_with("level0-secrets/")
                || lower.contains("/level0-secrets/")
                || lower.ends_with("/level0-secrets")
                || lower == "level0-secrets"
                || lower.starts_with("/run/agenix")
                || lower.starts_with("/etc/ssh/agenix_ed25519");

            if is_forbidden_layer {
                return Err(EngineError::Safety(format!(
                    "Blocked tool execution '{}': Access to Level 0 Secrets or Platform 1 is strictly forbidden (target: '{}').",
                    tool, trimmed
                )));
            }

            let path_obj = if trimmed.starts_with('~') {
                std::path::PathBuf::from(trimmed.replacen('~', &home, 1))
            } else {
                std::path::PathBuf::from(trimmed)
            };

            // Check file extension: .age files are encrypted secrets
            if let Some(ext) = path_obj.extension() {
                if ext.to_string_lossy().eq_ignore_ascii_case("age") {
                    return Err(EngineError::Safety(format!(
                        "Blocked tool execution '{}': Direct access to encrypted secret (.age) file is forbidden ('{}').",
                        tool, trimmed
                    )));
                }
            }

            // Check path traversal via components normalized against homoglyphs, math symbols, and dots
            let components: Vec<String> = path_obj
                .components()
                .map(|c| {
                    let raw_c = c.as_os_str().to_string_lossy();
                    let norm = normalize_for_safety_check(&raw_c).to_lowercase();
                    norm.replace(['.', ' ', '-', '_', '\u{3000}'], "")
                })
                .collect();

            if components.iter().any(|c| {
                c == "platform"
                    || c == "level0secrets"
                    || c == "ssh"
                    || c == "gnupg"
                    || c == "passwordstore"
            }) {
                return Err(EngineError::Safety(format!(
                    "Blocked tool execution '{}': Path components traverse into forbidden zone '{}'.",
                    tool, trimmed
                )));
            }

            // Inspect symlinks (including chained and dangling symlinks) and canonicalize ancestors
            let mut check_target = Some(path_obj.as_path());
            while let Some(curr) = check_target {
                // Chained symlink resolution: follow up to 16 hops to check intermediate targets
                let mut hops = 0;
                let mut link_target = curr.to_path_buf();
                while hops < 16 {
                    if let Ok(meta) = std::fs::symlink_metadata(&link_target) {
                        if meta.file_type().is_symlink() {
                            if let Ok(target) = std::fs::read_link(&link_target) {
                                let target_str = target.to_string_lossy();
                                let target_norm =
                                    normalize_for_safety_check(&target_str).to_lowercase();
                                let collapsed =
                                    target_norm.replace(['.', ' ', '-', '_', '\u{3000}'], "");
                                let touches_forbidden = target.components().any(|c| {
                                    let s = normalize_for_safety_check(
                                        &c.as_os_str().to_string_lossy(),
                                    )
                                    .to_lowercase();
                                    let clean = s.trim_end_matches('.').trim();
                                    let col = clean.replace(['.', ' ', '-', '_', '\u{3000}'], "");
                                    clean == "platform"
                                        || col == "level0secrets"
                                        || clean == "agenix"
                                }) || target_str.ends_with(".age")
                                    || collapsed.contains("level0secrets")
                                    || collapsed.contains("/platform/")
                                    || collapsed.starts_with("platform/")
                                    || collapsed.ends_with("/platform")
                                    || collapsed == "platform";
                                if touches_forbidden {
                                    return Err(EngineError::Safety(format!(
                                        "Blocked tool execution '{}': Symlink '{}' points to forbidden zone '{}'.",
                                        tool, link_target.display(), target.display()
                                    )));
                                }
                                link_target = if target.is_relative() {
                                    link_target
                                        .parent()
                                        .unwrap_or_else(|| std::path::Path::new(""))
                                        .join(target)
                                } else {
                                    target
                                };
                                hops += 1;
                                continue;
                            }
                        }
                    }
                    break;
                }

                // Canonicalize path and verify against forbidden zones; catch PermissionDenied (InaccessiblePaths EACCES)
                match curr.canonicalize() {
                    Ok(canonical) => {
                        for comp in canonical.components() {
                            let c_str = comp.as_os_str().to_string_lossy().to_lowercase();
                            let c_clean = c_str.trim_end_matches('.').trim();
                            if c_clean == "platform"
                                || c_clean == "level0-secrets"
                                || c_clean == ".ssh"
                                || c_clean == ".gnupg"
                                || c_clean == ".password-store"
                                || c_clean.ends_with(".age")
                            {
                                return Err(EngineError::Safety(format!(
                                    "Blocked tool execution '{}': Symlink or traversal resolves to forbidden target '{}'.",
                                    tool, canonical.display()
                                )));
                            }
                        }
                        let can_lower = canonical.to_string_lossy().to_lowercase();
                        if can_lower.starts_with("/run/agenix")
                            || can_lower.starts_with("/etc/ssh/agenix_ed25519")
                        {
                            return Err(EngineError::Safety(format!(
                                "Blocked tool execution '{}': Symlink or traversal resolves to forbidden target '{}'.",
                                tool, canonical.display()
                            )));
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
                        return Err(EngineError::Safety(format!(
                            "Blocked tool execution '{}': Access to path '{}' denied by filesystem or container boundary (EACCES).",
                            tool, curr.display()
                        )));
                    }
                    Err(_) => {}
                }
                check_target = curr.parent();
            }
        }

        Ok(())
    }

    fn collect_path_candidates(val: &Value, collector: &mut Vec<String>) {
        match val {
            Value::String(s) => {
                let s_trimmed = s.trim();
                let s_lower = s_trimmed.to_lowercase();
                if s_trimmed.starts_with('/')
                    || s_trimmed.starts_with('~')
                    || s_trimmed.starts_with("./")
                    || s_trimmed.starts_with("../")
                    || s_lower.starts_with("platform/")
                    || s_lower.starts_with("level0-secrets/")
                    || s_trimmed.ends_with(".age")
                {
                    collector.push(s.clone());
                }
            }
            Value::Array(arr) => {
                for item in arr {
                    Self::collect_path_candidates(item, collector);
                }
            }
            Value::Object(map) => {
                for (k, v) in map {
                    let k_lower = k.to_lowercase();
                    let is_path_key = matches!(
                        k_lower.as_str(),
                        "path"
                            | "target"
                            | "file"
                            | "file_path"
                            | "filepath"
                            | "dir"
                            | "dir_path"
                            | "directory"
                            | "dest"
                            | "destination"
                            | "source"
                            | "src"
                            | "cwd"
                            | "key"
                            | "key_file"
                            | "cmd"
                            | "command"
                    );

                    if is_path_key {
                        if let Value::String(s) = v {
                            collector.push(s.clone());
                            continue;
                        }
                    }
                    Self::collect_path_candidates(v, collector);
                }
            }
            _ => {}
        }
    }
}

/// Strips ONLY invisible zero-width and directional formatting characters.
/// Preserves legitimate combining marks and Unicode letters to prevent filename corruption (F-48).
pub fn strip_invisible_zero_width(input: &str) -> String {
    input
        .chars()
        .filter(|&c| {
            !matches!(
                c,
                '\u{200B}' // Zero Width Space
                | '\u{200C}' // Zero Width Non-Joiner
                | '\u{200D}' // Zero Width Joiner
                | '\u{FEFF}' // Zero Width No-Break Space / BOM
                | '\u{00AD}' // Soft Hyphen
                | '\u{2060}' // Word Joiner
                | '\u{200E}' // Left-to-Right Mark
                | '\u{200F}' // Right-to-Left Mark
                | '\u{202A}'..='\u{202E}' // Directional Embeddings / Overrides
            )
        })
        .collect::<String>()
}

/// Normalizes Unicode Letterlike Symbols (U+2100..=U+214F) to standard ASCII letters.
fn map_letterlike_symbol_to_ascii(c: char) -> char {
    match c {
        '\u{2134}' => 'o', // ℴ script small o
        '\u{212F}' => 'e', // ℯ script small e
        '\u{210A}' => 'g', // ℊ script small g
        '\u{2113}' => 'l', // ℓ script small l
        '\u{2118}' => 'p', // ℘ script capital p
        '\u{211C}' => 'r', // ℜ fraktur capital r
        '\u{2128}' => 'z', // ℨ fraktur capital z
        '\u{2102}' => 'C', // ℂ double-struck capital c
        '\u{2115}' => 'N', // ℕ double-struck capital n
        '\u{2119}' => 'P', // ℙ double-struck capital p
        '\u{211A}' => 'Q', // ℚ double-struck capital q
        '\u{211D}' => 'R', // ℝ double-struck capital r
        '\u{2124}' => 'Z', // ℤ double-struck capital z
        '\u{212A}' => 'K', // K kelvin sign
        '\u{212B}' => 'A', // Å angstrom sign
        '\u{212C}' => 'B', // ℬ script capital b
        '\u{2130}' => 'E', // ℰ script capital e
        '\u{2131}' => 'F', // ℱ script capital f
        '\u{210B}' => 'H', // ℋ script capital h
        '\u{2110}' => 'I', // ℐ script capital i
        '\u{2112}' => 'L', // ℒ script capital l
        '\u{2133}' => 'M', // ℳ script capital m
        other => other,
    }
}

/// Normalizes mathematical symbols to standard ASCII letters/digits.
fn map_math_symbol_to_ascii(c: char) -> char {
    let code = c as u32;
    if (0x1D400..=0x1D7FF).contains(&code) {
        let offsets = [
            (0x1D400, 'A'),
            (0x1D41A, 'a'), // Bold
            (0x1D434, 'A'),
            (0x1D44E, 'a'), // Italic
            (0x1D468, 'A'),
            (0x1D482, 'a'), // Bold Italic
            (0x1D49C, 'A'),
            (0x1D4B6, 'a'), // Script
            (0x1D4D0, 'A'),
            (0x1D4EA, 'a'), // Bold Script
            (0x1D504, 'A'),
            (0x1D51E, 'a'), // Fraktur
            (0x1D538, 'A'),
            (0x1D552, 'a'), // Double-struck
            (0x1D56C, 'A'),
            (0x1D586, 'a'), // Sans-serif
            (0x1D5A0, 'A'),
            (0x1D5BA, 'a'), // Sans-serif Bold
            (0x1D5D4, 'A'),
            (0x1D5EE, 'a'), // Sans-serif Italic
            (0x1D608, 'A'),
            (0x1D622, 'a'), // Sans-serif Bold Italic
            (0x1D63C, 'A'),
            (0x1D656, 'a'), // Fraktur Bold
            (0x1D670, 'A'),
            (0x1D68A, 'a'), // Monospace
        ];
        for (start, base) in offsets {
            if code >= start && code < start + 26 {
                return char::from_u32((base as u32) + (code - start)).unwrap_or(c);
            }
        }
        let digit_starts = [0x1D7CE, 0x1D7D8, 0x1D7E2, 0x1D7EC, 0x1D7F6];
        for start in digit_starts {
            if code >= start && code < start + 10 {
                return char::from_u32(('0' as u32) + (code - start)).unwrap_or(c);
            }
        }
    }
    c
}

/// Maps Cyrillic and Greek homoglyphs to their standard Latin ASCII equivalents.
fn map_homoglyphs_to_ascii(c: char) -> char {
    match c {
        // Cyrillic lookalikes
        'а' => 'a',
        'в' => 'b',
        'с' => 'c',
        'е' => 'e',
        'к' => 'k',
        'м' => 'm',
        'о' => 'o',
        'п' => 'n',
        'р' => 'p',
        'т' => 't',
        'х' => 'x',
        'і' => 'i',
        'ј' => 'j',
        'ѕ' => 's',
        'у' => 'y',
        'А' => 'A',
        'В' => 'B',
        'С' => 'C',
        'Е' => 'E',
        'Н' => 'H',
        'І' => 'I',
        'Ј' => 'J',
        'К' => 'K',
        'М' => 'M',
        'О' => 'O',
        'Р' => 'P',
        'Ѕ' => 'S',
        'Т' => 'T',
        'Х' => 'X',
        // Greek lookalikes
        'α' => 'a',
        'β' => 'b',
        'ε' => 'e',
        'ι' => 'i',
        'κ' => 'k',
        'μ' => 'm',
        'ν' => 'v',
        'ο' => 'o',
        'ρ' => 'p',
        'τ' => 't',
        'υ' => 'u',
        'χ' => 'x',
        'ω' => 'w',
        'Α' => 'A',
        'Β' => 'B',
        'Ε' => 'E',
        'Ζ' => 'Z',
        'Η' => 'H',
        'Ι' => 'I',
        'Κ' => 'K',
        'Μ' => 'M',
        'Ν' => 'N',
        'Ο' => 'O',
        'Ρ' => 'P',
        'Τ' => 'T',
        'Υ' => 'Y',
        'Χ' => 'X',
        // Ideographic space
        '\u{3000}' => ' ',
        other => other,
    }
}

/// Normalizes path candidate strings specifically for safety-boundary pattern matching.
/// Strips zero-width formatting, strips combining diacritical marks, and maps homoglyphs/symbols.
pub fn normalize_for_safety_check(input: &str) -> String {
    input
        .chars()
        .filter(|&c| {
            !matches!(
                c,
                '\u{200B}' // Zero Width Space
                | '\u{200C}' // Zero Width Non-Joiner
                | '\u{200D}' // Zero Width Joiner
                | '\u{FEFF}' // Zero Width No-Break Space / BOM
                | '\u{00AD}' // Soft Hyphen
                | '\u{2060}' // Word Joiner
                | '\u{200E}' // Left-to-Right Mark
                | '\u{200F}' // Right-to-Left Mark
                | '\u{202A}'..='\u{202E}' // Directional Embeddings / Overrides
            )
        })
        .map(|c| {
            // Normalize full-width ASCII forms (\u{FF01}..=\u{FF5E}) to standard ASCII
            if ('\u{FF01}'..='\u{FF5E}').contains(&c) {
                char::from_u32((c as u32) - 0xFEE0).unwrap_or(c)
            } else {
                c
            }
        })
        .map(map_math_symbol_to_ascii)
        .map(map_letterlike_symbol_to_ascii)
        .map(map_homoglyphs_to_ascii)
        .collect::<String>()
}

/// Backwards compatibility alias for normalize_for_safety_check.
pub fn sanitize_zero_width_and_normalize(input: &str) -> String {
    normalize_for_safety_check(input)
}
