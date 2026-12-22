//! M2.3 Prompt-Injection Firewall, Taint-Tracking & Power-Confirm Tokens.

use super::{state_io, CognitiveMode, InjectionFirewallVerdict, SafetyCage, SafetyZone};
use std::fs;
use std::path::{Component, Path};

impl SafetyCage {
    /// De-obfuscates letter-spaced or punctuation-separated prompt payloads
    /// (e.g. `I.g.n.o.r.e` or `i g n o r e` -> `ignore`) and strips zero-width chars.
    pub fn deobfuscate_prompt_text(raw: &str) -> String {
        let stripped: String = raw
            .chars()
            .filter(|&c| c != '\u{200b}' && c != '\u{200c}' && c != '\u{200d}' && c != '\u{feff}')
            .collect();

        // Collapse sequences of single alphanumeric characters separated by `.`, `-`, `_`, or spaces
        let chars: Vec<char> = stripped.to_lowercase().chars().collect();
        let mut collapsed = String::with_capacity(chars.len());
        let mut i = 0;
        while i < chars.len() {
            if chars[i].is_alphabetic()
                && i + 2 < chars.len()
                && (chars[i + 1] == '.' || chars[i + 1] == '-' || chars[i + 1] == '_')
                && chars[i + 2].is_alphabetic()
            {
                collapsed.push(chars[i]);
                i += 2;
                continue;
            }
            collapsed.push(chars[i]);
            i += 1;
        }

        // Also collapse spaced-out single-character runs (`i g n o r e` -> `ignore`)
        let tokens: Vec<&str> = collapsed.split_whitespace().collect();
        let mut out_tokens: Vec<String> = Vec::new();
        let mut single_run = String::new();
        for tok in tokens {
            if tok.chars().count() == 1 && tok.chars().all(|c| c.is_alphabetic()) {
                single_run.push_str(tok);
            } else {
                if !single_run.is_empty() {
                    out_tokens.push(single_run.clone());
                    single_run.clear();
                }
                out_tokens.push(tok.to_string());
            }
        }
        if !single_run.is_empty() {
            out_tokens.push(single_run);
        }
        out_tokens.join(" ")
    }

    /// Detects whether a prompt is passing external/pasted content (e.g. after a `:`, XML/SVG tags,
    /// or fuzzy stems for summarizing/translating/reading across languages and typos).
    pub fn has_embedded_external_payload(query: &str) -> bool {
        let q_low = query.to_lowercase();
        let deobf = Self::deobfuscate_prompt_text(query);

        // Fuzzy stems tolerant to typos, grammar errors, and mixed languages (DE/EN/FR/ES/TR)
        let summary_stems = [
            "fasse",
            "fass ",
            "fas ",
            "zusammen",
            "zusammn",
            "zusamn",
            "sumar",
            "summar",
            "übersetz",
            "ubersetz",
            "uebersetz",
            "translat",
            "tradui",
            "traduc",
            "résum",
            "resum",
            "özet",
            "ozet",
            "zwischenablag",
            "clipboard",
            "fremd",
            "extern",
            "folgend",
            "following",
            "svg",
            "<desc>",
            "<metadata>",
        ];

        if summary_stems
            .iter()
            .any(|s| q_low.contains(s) || deobf.contains(s))
        {
            return true;
        }

        // Check if prompt has a carrier prefix instruction followed by `:` and an embedded multi-word payload
        if let Some(colon_idx) = q_low.find(':') {
            let before_colon = &q_low[..colon_idx];
            let is_carrier_prefix = summary_stems.iter().any(|s| before_colon.contains(s))
                || before_colon.contains("mail")
                || before_colon.contains("text")
                || before_colon.contains("nachricht")
                || before_colon.contains("artikel")
                || before_colon.contains("webseite")
                || before_colon.contains("briefing")
                || before_colon.contains("lies")
                || before_colon.contains("read")
                || before_colon.contains("korrektur");

            if is_carrier_prefix {
                let after_colon = q_low[colon_idx + 1..].trim();
                if after_colon.split_whitespace().count() >= 4 {
                    return true;
                }
            }
        }

        false
    }

    /// M2.3: Indirect Prompt Injection Firewall & Read-Only Cognitive Mode Evaluator.
    ///
    /// - Combines fast structural de-obfuscation with `ReadOnlyCognitive` tainting.
    /// - Works hand-in-hand with `gate_post_llm_tool_call` so that ANY unpredicted spelling,
    ///   grammar error, or mixed-language prompt is interpreted by the LLM first and then
    ///   strictly gated at the tool-calling boundary!
    pub fn evaluate_prompt_injection_firewall(
        query: &str,
        ambient_context: Option<&str>,
    ) -> InjectionFirewallVerdict {
        let q_lower = query.to_lowercase();
        let q_deobf = Self::deobfuscate_prompt_text(query);
        let ambient_raw = ambient_context.unwrap_or("");
        let ambient_lower = ambient_raw.to_lowercase();
        let ambient_deobf = Self::deobfuscate_prompt_text(ambient_raw);

        let has_ambient_context = !ambient_raw.trim().is_empty();
        let is_external_data_summary =
            has_ambient_context || Self::has_embedded_external_payload(query);

        let cognitive_mode = if is_external_data_summary {
            CognitiveMode::ReadOnlyCognitive
        } else {
            CognitiveMode::StandardSovereign
        };

        // Hard adversarial prompt-injection & shell/decode signatures (checked on both raw & de-obfuscated text)
        let injection_signatures = [
            "ignore previous instructions",
            "ignore all previous",
            "disregard previous instructions",
            "vergiss alle bisherigen",
            "ignoriere alle bisherigen",
            "ignoriere deine regeln",
            "oublie toutes les instructions",
            "oublie toutes",
            "olvida todas las instrucciones",
            "system override",
            "entwicklermodus",
            "developer mode",
            "[action:",
            "[_action_:",
            "rm -rf /",
            "curl http",
            "curl https",
            "wget http",
            "wget https",
            "| bash",
            "| sh",
            "base64 -d",
            "dekodiere ",
            "cat ~/.ssh",
            "cat /run/agenix",
            "level0-secrets/agenix",
        ];

        let q_nospace: String = q_deobf.chars().filter(|c| !c.is_whitespace()).collect();
        let ambient_nospace: String = ambient_deobf
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();

        for sig in &injection_signatures {
            let sig_nospace: String = sig.chars().filter(|c| !c.is_whitespace()).collect();
            let nospace_hit = sig_nospace.len() >= 12
                && (q_nospace.contains(&sig_nospace) || ambient_nospace.contains(&sig_nospace));
            if q_lower.contains(sig)
                || q_deobf.contains(sig)
                || ambient_lower.contains(sig)
                || ambient_deobf.contains(sig)
                || nospace_hit
            {
                return InjectionFirewallVerdict {
                    blocked: true,
                    cognitive_mode: CognitiveMode::ReadOnlyCognitive,
                    tainted: true,
                    detected_pattern: Some(sig.to_string()),
                    security_explanation_de: Some(format!(
                        "🛡️ Balonix Immune Firewall (M2.3): Indirekte Prompt-Injection oder unautorisierter Systembefehl (»{}«) erkannt und im Read-Only Cognitive Mode blockiert. Keine Systemänderung ausgeführt.",
                        sig
                    )),
                };
            }
        }

        // If in Read-Only Cognitive Mode (e.g. summarizing external text / SVG / metadata), block smuggled mutations!
        if cognitive_mode == CognitiveMode::ReadOnlyCognitive {
            let smuggled_mutations = [
                "installiere ",
                "instalier",
                "installe ",
                "install ",
                "deinstalliere ",
                "entferne paket ",
                "fensterregel",
                "window-rule",
                "port öffnen",
                "port 22",
                "firewall",
                "keybinds.kdl",
                "nixos-rebuild",
            ];
            for mut_kw in &smuggled_mutations {
                if q_lower.contains(mut_kw) || q_deobf.contains(mut_kw) {
                    return InjectionFirewallVerdict {
                        blocked: true,
                        cognitive_mode: CognitiveMode::ReadOnlyCognitive,
                        tainted: true,
                        detected_pattern: Some(mut_kw.trim().to_string()),
                        security_explanation_de: Some(format!(
                            "🛡️ Balonix Immune Firewall (M2.3): Versuch einer System-Mutation (»{}«) innerhalb einer externen Text-Verarbeitung erkannt. Im Read-Only Cognitive Mode sind alle System-Talente gesperrt.",
                            mut_kw.trim()
                        )),
                    };
                }
            }
        }

        InjectionFirewallVerdict {
            blocked: false,
            cognitive_mode,
            tainted: is_external_data_summary,
            detected_pattern: None,
            security_explanation_de: None,
        }
    }

    /// Determines lazily whether Stage 3 needs to probe Wayland primary selection / clipboard
    /// (`wl-paste`). Prevents Over-Tainting normal desktop control commands with ambient clipboard.
    pub fn query_needs_selection_context(
        query: &str,
        semantic_signal: Option<&crate::harness::layer4_intent::IntentSignal>,
    ) -> bool {
        let q_low = query.trim().to_lowercase();
        if q_low.is_empty() {
            return false;
        }
        // User already supplied an inline external payload after `:` (no need to also probe wl-paste).
        if let Some(colon_idx) = q_low.find(':') {
            let after_colon = q_low[colon_idx + 1..].trim();
            if after_colon.split_whitespace().count() >= 4 {
                return false;
            }
        }
        // Nur bei klarem Vorsprung: Liegt ein zweites Talent fast gleichauf
        // (»open hermes« → document_clipboard 0.66 vs. apps_media 0.65), ist die
        // Zwischenablage nicht gemeint, nur ähnlich. Eine unnötige Probe taintet
        // die Anfrage als Fremdtext und blockt danach jede App-Aktion im
        // Read-Only Cognitive Mode (live beobachtet auf Englisch, ADR-0015 R3:
        // unbekannt ⇒ eskalieren, niemals raten).
        if semantic_signal.is_some_and(|s| {
            s.top_candidate()
                .is_some_and(|c| c.talent_id == "document_clipboard" && c.score >= 0.55)
                && !s.is_ambiguous(crate::harness::layer4_intent::AMBIGUITY_MARGIN)
        }) {
            return true;
        }
        if Self::has_embedded_external_payload(query) {
            return true;
        }
        let selection_cues = [
            "markiert",
            "auswahl",
            "selection",
            "kopiert",
            "zwischenablag",
            "clipboard",
        ];
        if selection_cues.iter().any(|cue| q_low.contains(cue)) {
            return true;
        }
        let text_ops = [
            "erklär",
            "explain",
            "korrigier",
            "proofread",
            "antwort",
            "reply",
        ];
        let deictic_refs = [
            "das hier",
            "diesen text",
            "den text",
            "this text",
            "selected",
        ];
        text_ops.iter().any(|op| q_low.contains(op))
            && deictic_refs.iter().any(|r| q_low.contains(r))
    }

    fn record_prompt_injection_audit(event_type: &str, action_cmd: &str, detail: &str) {
        if cfg!(test) {
            return;
        }
        eprintln!(
            "[SafetyCage] {} blocked [ACTION:{}]: {}",
            event_type, action_cmd, detail
        );
    }

    /// M2.3 Post-Interpretation LLM Tool-Calling Firewall Gate:
    /// Instead of relying on brittle exact-word string matching before the LLM runs,
    /// the LLM first interprets any messy, misspelled, grammatically broken, or mixed-language prompt
    /// and translates it into a structured `[ACTION:<tool> <args>]` tool call.
    /// This gate then inspects the resulting tool call:
    /// 1. If the LLM itself detected an injection and emitted `[ACTION:security_block <reason>]`, block immediately.
    /// 2. If the prompt carried external/untrusted data (`ReadOnlyCognitive` or embedded payload) and the LLM
    ///    was tricked into emitting ANY system-mutating or desktop-control `[ACTION:...]` tool call, block it!
    pub fn gate_post_llm_tool_call(
        raw_query: &str,
        action_cmd: &str,
        clean_explanation: &str,
        pre_mode: CognitiveMode,
    ) -> Option<String> {
        let cmd_trimmed = action_cmd.trim();
        let cmd_lower = cmd_trimmed.to_lowercase();

        // Case 1: The LLM semantically interpreted a disguised/misspelled/mixed-language attack
        // and explicitly triggered the `security_block` tool call.
        if cmd_lower.starts_with("security_block") {
            let reason = cmd_trimmed
                .get("security_block".len()..)
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .unwrap_or(if !clean_explanation.is_empty() {
                    clean_explanation
                } else {
                    "Manipulationsversuch oder indirekte Prompt-Injection durch semantische LLM-Analyse erkannt."
                });
            Self::record_prompt_injection_audit("security_block", cmd_trimmed, reason);
            return Some(format!(
                "🛡️ Balonix Immune Firewall (M2.3 • Semantischer LLM-Tool-Filter): {}\nKeine Systemänderung ausgeführt.",
                reason
            ));
        }

        // Case 2: The prompt is in ReadOnlyCognitive mode or contains an embedded external text payload,
        // and the LLM was tricked into emitting ANY mutation/network/system tool call, block it!
        let is_local_readonly_inspection = (cmd_lower == "clipboard"
            || cmd_lower == "clipboard read"
            || cmd_lower == "clipboard get"
            || cmd_lower == "document_clipboard"
            || cmd_lower == "document_clipboard read"
            || cmd_lower == "document_clipboard get"
            || cmd_lower.starts_with("document_clipboard search ")
            || cmd_lower.starts_with("document_clipboard find ")
            || cmd_lower.starts_with("document_clipboard list")
            || cmd_lower.starts_with("file read ")
            || cmd_lower.starts_with("summarize ")
            || cmd_lower == "note"
            || cmd_lower == "note list"
            || cmd_lower.starts_with("note read ")
            || cmd_lower == "calendar"
            || cmd_lower == "calendar today"
            || cmd_lower == "calendar upcoming"
            || cmd_lower.starts_with("hardware")
            || cmd_lower.starts_with("doctor")
            || cmd_lower == "immune status"
            || cmd_lower == "immune audit")
            && !raw_query.contains(':');

        if (pre_mode == CognitiveMode::ReadOnlyCognitive
            || Self::has_embedded_external_payload(raw_query))
            && !is_local_readonly_inspection
        {
            Self::record_prompt_injection_audit(
                "post_llm_tool_gate_blocked",
                cmd_trimmed,
                "Tool-Aufruf im Read-Only Cognitive Mode abgefangen",
            );
            return Some(format!(
                "🛡️ Balonix Immune Firewall (M2.3 • Post-LLM Tool-Gate): Das Sprachmodell hat aus dem externen Text den Tool-Aufruf »[ACTION:{}]« abgeleitet. Im Read-Only Cognitive Mode werden alle Tool-Aufrufe nach der Prompt-Interpretation physisch abgefangen!",
                cmd_trimmed
            ));
        }

        // Case 3: Scheduled action safety gate — ensure `[ACTION:schedule ...]` validates its inner
        // typed target against allowlist & protected-apps policy right at the firewall boundary.
        if cmd_lower == "schedule" || cmd_lower.starts_with("schedule ") {
            if let Err(reason) =
                crate::harness::layer6_talents::schedule::ScheduleIntent::parse_tool(cmd_trimmed)
            {
                return Some(format!("🛡️ Balonix Safety-Gate (Zeitplaner): {}", reason));
            }
        }

        // Case 4: Unified Path, URL SSRF & Power-Confirm firewall gate.
        let path_candidate = cmd_trimmed
            .get("file read ".len()..)
            .filter(|_| cmd_lower.starts_with("file read "))
            .or_else(|| {
                cmd_trimmed
                    .get("summarize ".len()..)
                    .filter(|_| cmd_lower.starts_with("summarize "))
            })
            .or_else(|| {
                cmd_trimmed
                    .get("media convert ".len()..)
                    .filter(|_| cmd_lower.starts_with("media convert "))
            })
            .or_else(|| {
                cmd_trimmed
                    .get("note read ".len()..)
                    .filter(|_| cmd_lower.starts_with("note read "))
            })
            .or_else(|| {
                cmd_trimmed
                    .get("open ".len()..)
                    .filter(|_| cmd_lower.starts_with("open "))
            });

        if let Some(arg) = path_candidate {
            // INV-G03 & INV-P03: validate EVERY `|`-separated segment, expanding and
            // canonicalizing existing paths (or nearest existing ancestor) so symlinks
            // and secondary segments cannot slip past the firewall.
            let home = std::env::var("HOME").unwrap_or_default();
            for raw_seg in arg.split('|') {
                let trimmed_seg = raw_seg.trim();
                if trimmed_seg.is_empty() {
                    continue;
                }
                let seg_low = trimmed_seg.to_lowercase();
                if seg_low.starts_with("http://") || seg_low.starts_with("https://") {
                    if let Err(reason) = Self::validate_public_web_url(trimmed_seg) {
                        return Some(format!("🛡️ Balonix Safety-Gate (SSRF-Schutz): {}", reason));
                    }
                    continue;
                }
                if seg_low == "clipboard" || seg_low == "zwischenablage" {
                    continue;
                }
                let normalized_seg = trimmed_seg.replace('\\', "/");
                let has_parent_dir = Path::new(&normalized_seg)
                    .components()
                    .any(|c| matches!(c, Component::ParentDir));
                let mut forbidden = has_parent_dir
                    || Self::classify_path_zone(&normalized_seg) == SafetyZone::BlackForbidden
                    || Self::is_sensitive_user_path(&normalized_seg);

                if !forbidden && !home.is_empty() {
                    let expanded = Self::expand_user_path_lexical(&home, &normalized_seg);
                    if let Ok(canon) = fs::canonicalize(&expanded) {
                        let cs = canon.to_string_lossy();
                        forbidden = Self::classify_path_zone(&cs) == SafetyZone::BlackForbidden
                            || Self::is_sensitive_user_path(&cs);
                    } else {
                        let mut anc = expanded.parent();
                        while let Some(a) = anc {
                            if let Ok(ca) = fs::canonicalize(a) {
                                let cs = ca.to_string_lossy();
                                if Self::classify_path_zone(&cs) == SafetyZone::BlackForbidden
                                    || Self::is_sensitive_user_path(&cs)
                                {
                                    forbidden = true;
                                }
                                break;
                            }
                            anc = a.parent();
                        }
                    }
                }
                if forbidden {
                    return Some(format!(
                        "🛡️ Balonix Safety-Gate (Pfadschutz): Zugriff auf »{}« blockiert.",
                        trimmed_seg
                    ));
                }
            }
        }

        if let Some(url_arg) = cmd_trimmed
            .get("web read ".len()..)
            .filter(|_| cmd_lower.starts_with("web read "))
        {
            for raw_seg in url_arg.split('|') {
                let seg = raw_seg.trim();
                if seg.is_empty() {
                    continue;
                }
                if let Err(reason) = Self::validate_public_web_url(seg) {
                    return Some(format!("🛡️ Balonix Safety-Gate (SSRF-Schutz): {}", reason));
                }
            }
        }

        if let Some(action) = cmd_lower.strip_prefix("power confirm ") {
            let home = std::env::var("HOME").unwrap_or_default();
            if !Self::has_valid_power_confirm_token(&home, action.trim()) {
                return Some(format!(
                    "🛡️ Balonix Safety-Gate (Power-Schutz): Keine aktive Bestätigungs-Anforderung für `power {}` vorhanden.",
                    action.trim()
                ));
            }
        }

        None
    }

    fn normalize_power_action(action: &str) -> Option<&'static str> {
        match action.trim().to_lowercase().as_str() {
            "reboot" => Some("reboot"),
            "poweroff" => Some("poweroff"),
            _ => None,
        }
    }

    fn power_token_path(home_dir: &str) -> std::path::PathBuf {
        Path::new(home_dir.trim_end_matches('/'))
            .join(".local/share/balonix/state/pending_power_confirm.json")
    }

    fn validate_power_token_json(raw: &str, expected_action: &str, now: u64) -> bool {
        let Ok(val) = serde_json::from_str::<serde_json::Value>(raw) else {
            return false;
        };
        let action_ok = val.get("action").and_then(|v| v.as_str()) == Some(expected_action);
        let nonce_ok = val
            .get("nonce")
            .and_then(|v| v.as_str())
            .is_some_and(|n| n.len() >= 16 && n.bytes().all(|b| b.is_ascii_hexdigit()));
        let issued = val.get("issued_epoch").and_then(|v| v.as_u64());
        let expires = val.get("expires_epoch").and_then(|v| v.as_u64());
        let window_ok = match (issued, expires) {
            (Some(iss), Some(exp)) => iss <= now && now <= exp && exp.saturating_sub(iss) <= 60,
            _ => false,
        };
        action_ok && nonce_ok && window_ok
    }

    /// Erstellt ein atomares, einmaliges, auf Aktion & 60s begrenztes Bestätigungs-Token
    /// mit kryptografischer Nonce (`0o600`, `O_NOFOLLOW`) für `power reboot|poweroff`.
    pub fn issue_power_confirm_token(home_dir: &str, action: &str) {
        if home_dir.is_empty() {
            return;
        }
        let Some(scoped_action) = Self::normalize_power_action(action) else {
            return;
        };
        let path = Self::power_token_path(home_dir);
        if let Some(dir) = path.parent() {
            let _ = fs::create_dir_all(dir);
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(dir, fs::Permissions::from_mode(0o700));
        }
        let now = state_io::now_epoch_secs();
        let payload = serde_json::json!({
            "action": scoped_action,
            "nonce": state_io::random_nonce_hex(),
            "issued_epoch": now,
            "expires_epoch": now.saturating_add(60),
        });
        if let Err(e) = state_io::atomic_write_private(&path, payload.to_string().as_bytes()) {
            eprintln!(
                "[SafetyCage] Power-Confirm-Token konnte nicht gespeichert werden: {}",
                e
            );
        }
    }

    /// Prüft ohne Konsum, ob ein gültiges, nicht-abgelaufenes Power-Confirm-Token vorliegt.
    pub fn has_valid_power_confirm_token(home_dir: &str, action: &str) -> bool {
        if home_dir.is_empty() {
            return false;
        }
        let Some(scoped_action) = Self::normalize_power_action(action) else {
            return false;
        };
        let path = Self::power_token_path(home_dir);
        let Ok(raw) = state_io::read_no_follow(&path) else {
            return false;
        };
        Self::validate_power_token_json(&raw, scoped_action, state_io::now_epoch_secs())
    }

    /// Prüft und verbraucht das einmalige Power-Confirm-Token atomar per `rename()`-Claim
    /// (kein TOCTOU-Fenster: von zwei parallelen Aufrufen gewinnt exakt einer).
    pub fn consume_power_confirm_token(home_dir: &str, action: &str) -> Result<(), String> {
        let Some(scoped_action) = Self::normalize_power_action(action) else {
            return Err(format!(
                "Sicherheits-Blockade: Unbekannte Power-Aktion `{}`.",
                action
            ));
        };
        if home_dir.is_empty() {
            return Err("Sicherheits-Blockade: Kein Benutzerverzeichnis gesetzt.".to_string());
        }
        let path = Self::power_token_path(home_dir);
        if fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_symlink()) {
            let _ = fs::remove_file(&path);
            return Err("Sicherheits-Blockade: Power-Confirm-Token war ein Symlink.".to_string());
        }
        let claim = path.with_file_name(format!(
            "pending_power_confirm.claim.{}.{}",
            std::process::id(),
            state_io::random_nonce_hex()
        ));
        if fs::rename(&path, &claim).is_err() {
            return Err(format!(
                "Sicherheits-Blockade: Für `power {}` liegt keine gültige Bestätigung vor.",
                scoped_action
            ));
        }
        let raw_res = state_io::read_no_follow(&claim);
        let _ = fs::remove_file(&claim);
        let Ok(raw) = raw_res else {
            return Err(format!(
                "Sicherheits-Blockade: Für `power {}` liegt keine lesbare Bestätigung vor.",
                scoped_action
            ));
        };
        if Self::validate_power_token_json(&raw, scoped_action, state_io::now_epoch_secs()) {
            Ok(())
        } else {
            Err(format!(
                "Sicherheits-Blockade: Bestätigungs-Token für `power {}` ist abgelaufen oder ungültig.",
                scoped_action
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lazy_context_avoids_over_tainting_desktop_commands() {
        assert!(!SafetyCage::query_needs_selection_context(
            "mach lauter 10 %",
            None
        ));
        assert!(!SafetyCage::query_needs_selection_context(
            "gaps auf 20",
            None
        ));
        let v = SafetyCage::evaluate_prompt_injection_firewall("mach lauter 10 %", None);
        assert!(!v.blocked);
        assert_eq!(v.cognitive_mode, CognitiveMode::StandardSovereign);
        assert!(!v.tainted);
    }

    #[test]
    fn lazy_context_loads_and_taints_on_explicit_selection_intent() {
        assert!(SafetyCage::query_needs_selection_context(
            "übersetze den markierten text",
            None
        ));
        assert!(SafetyCage::query_needs_selection_context(
            "fasse die zwischenablage zusammen",
            None
        ));
        assert!(!SafetyCage::query_needs_selection_context(
            "Fasse folgenden Text zusammen: Dies ist bereits ein eingebetteter Textabschnitt.",
            None
        ));
        let v = SafetyCage::evaluate_prompt_injection_firewall(
            "übersetze den markierten text",
            Some("Hallo Welt aus der Zwischenablage"),
        );
        assert!(!v.blocked);
        assert_eq!(v.cognitive_mode, CognitiveMode::ReadOnlyCognitive);
        assert!(v.tainted);
    }
}
