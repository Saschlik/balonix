//! Kalender-, Notizen- & Web-Abruf-Talent (`calendar_notes_web`)
//!
//! Bindet BalonixOS' lokale Kalender-/Markdown-Vault-Domäne (`calendar_notes.py`)
//! sowie den SSRF-geschützten Abruf öffentlicher Webseiten (`web read`) direkt ein.

use crate::harness::layer5_safety::{SafetyCage, ZeroCostUndoManager};
use crate::harness::layer6_talents::documents::neutralize_external_text;
use std::path::PathBuf;
use std::process::Command;

const MAX_WEB_BYTES: usize = 12 * 1024;

fn is_valid_iso_date(s: &str) -> bool {
    s.len() == 10
        && s.as_bytes()[4] == b'-'
        && s.as_bytes()[7] == b'-'
        && s.bytes()
            .enumerate()
            .all(|(i, b)| i == 4 || i == 7 || b.is_ascii_digit())
}

fn is_valid_clock_time(s: &str) -> bool {
    let mut parts = s.split(':');
    match (parts.next(), parts.next(), parts.next()) {
        (Some(h), Some(m), None) => {
            if let (Ok(hh), Ok(mm)) = (h.parse::<u8>(), m.parse::<u8>()) {
                hh < 24 && mm < 60 && h.len() <= 2 && m.len() == 2
            } else {
                false
            }
        }
        _ => false,
    }
}

fn compute_default_end_time(start: &str) -> String {
    let mut parts = start.split(':');
    if let (Some(h), Some(m), None) = (parts.next(), parts.next(), parts.next()) {
        if let (Ok(hh), Ok(mm)) = (h.parse::<u8>(), m.parse::<u8>()) {
            let next_h = (hh + 1) % 24;
            return format!("{:02}:{:02}", next_h, mm);
        }
    }
    "13:00".to_string()
}

fn date_with_day_offset(days: i32) -> Result<String, String> {
    let arg = if days == 0 {
        "+%Y-%m-%d".to_string()
    } else {
        format!("+{} days", days)
    };
    let out = if days == 0 {
        Command::new("date").arg("+%Y-%m-%d").output()
    } else {
        Command::new("date")
            .args(["-d", &arg, "+%Y-%m-%d"])
            .output()
    }
    .map_err(|e| format!("Datum konnte nicht bestimmt werden: {}", e))?;
    if !out.status.success() {
        return Err("Systemdatum konnte nicht ermittelt werden.".to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn infer_day_offset_from_text(text: &str) -> i32 {
    let lower = text.to_lowercase();
    let has_word = |needle: &str| {
        lower
            .split(|c: char| !c.is_alphanumeric() && c != 'ü' && c != 'ä' && c != 'ö')
            .any(|w| w == needle)
    };
    if has_word("übermorgen") || has_word("uebermorgen") {
        2
    } else if has_word("morgen") || has_word("tomorrow") {
        1
    } else {
        0
    }
}

fn resolve_calendar_date(explicit_or_rel: &str, raw_query: &str) -> Result<String, String> {
    let trimmed = explicit_or_rel.trim();
    if is_valid_iso_date(trimmed) {
        return Ok(trimmed.to_string());
    }
    let offset = if trimmed.is_empty() {
        infer_day_offset_from_text(raw_query)
    } else {
        infer_day_offset_from_text(trimmed)
    };
    date_with_day_offset(offset)
}

/// Strukturierte Absicht für Kalender, Notizen & Web-Abruf (ADR-0014).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CalendarWebIntent {
    CalendarSummary(String),
    CalendarAdd {
        title: String,
        date: String,
        start: String,
        end: String,
    },
    NoteList,
    NoteRead(String),
    NoteAdd {
        title: String,
        content: String,
    },
    WebOpen(String),
    WebRead(String),
}

impl CalendarWebIntent {
    /// Parst `[ACTION:calendar ...]`, `[ACTION:note ...]`, `[ACTION:web ...]`.
    pub fn parse_tool(cmd: &str) -> Option<Self> {
        let trimmed = cmd.trim();
        let lower = trimmed.to_lowercase();

        if lower == "calendar" || lower == "calendar today" || lower == "calendar upcoming" {
            return Some(Self::CalendarSummary(String::new()));
        }
        if let Some(rest) = trimmed
            .strip_prefix("calendar add ")
            .or_else(|| trimmed.strip_prefix("CALENDAR ADD "))
        {
            // Akzeptiert `"Titel" | YYYY-MM-DD HH:MM HH:MM`, `"Titel | YYYY-MM-DD"`,
            // `"Titel" YYYY-MM-DD HH:MM HH:MM` (ohne Pipe) sowie bloßes `"Titel"`.
            let raw_rest = rest.trim();
            let (raw_title, raw_meta) = if let Some((t, m)) = raw_rest.split_once('|') {
                (t, m)
            } else if let Some(quote) = raw_rest.chars().next().filter(|&c| c == '"' || c == '\'') {
                let after = &raw_rest[quote.len_utf8()..];
                if let Some(end_idx) = after.find(quote) {
                    (
                        &after[..end_idx],
                        after[end_idx + quote.len_utf8()..].trim(),
                    )
                } else {
                    (raw_rest, "")
                }
            } else {
                (raw_rest, "")
            };

            let title = raw_title
                .trim()
                .trim_matches(|c| c == '"' || c == '\'')
                .to_string();
            if title.is_empty() {
                return None;
            }
            let meta = raw_meta.trim().trim_matches(|c| c == '"' || c == '\'');
            let meta_parts: Vec<&str> = meta
                .split_whitespace()
                .map(|p| p.trim_matches(|c| c == '"' || c == '\'' || c == ','))
                .filter(|p| !p.is_empty())
                .collect();

            let mut date = String::new();
            let mut start_opt: Option<String> = None;
            let mut end_opt: Option<String> = None;

            for part in meta_parts {
                let part_low = part.to_lowercase();
                if date.is_empty()
                    && (is_valid_iso_date(part)
                        || matches!(
                            part_low.as_str(),
                            "heute"
                                | "today"
                                | "morgen"
                                | "tomorrow"
                                | "übermorgen"
                                | "uebermorgen"
                        ))
                {
                    date = part_low;
                } else if is_valid_clock_time(part) {
                    if start_opt.is_none() {
                        start_opt = Some(part.to_string());
                    } else if end_opt.is_none() {
                        end_opt = Some(part.to_string());
                    }
                }
            }

            let start = start_opt.unwrap_or_else(|| "12:00".to_string());
            let end = end_opt.unwrap_or_else(|| compute_default_end_time(&start));
            return Some(Self::CalendarAdd {
                title,
                date,
                start,
                end,
            });
        }
        if let Some(q) = trimmed.strip_prefix("calendar ") {
            return Some(Self::CalendarSummary(q.trim().to_string()));
        }

        if lower == "note" || lower == "note list" || lower == "notes" {
            return Some(Self::NoteList);
        }
        if let Some(rest) = trimmed.get("note read ".len()..) {
            if lower.starts_with("note read ") && !rest.trim().is_empty() {
                return Some(Self::NoteRead(rest.trim().to_string()));
            }
        }
        if let Some(rest) = trimmed.get("note add ".len()..) {
            if lower.starts_with("note add ") {
                let cleaned_rest = rest.trim().trim_matches(|c| c == '"' || c == '\'');
                let mut segs = cleaned_rest.splitn(2, '|');
                let title = segs
                    .next()?
                    .trim()
                    .trim_matches(|c| c == '"' || c == '\'')
                    .to_string();
                let content = segs
                    .next()
                    .unwrap_or("")
                    .trim()
                    .trim_matches(|c| c == '"' || c == '\'')
                    .to_string();
                if !title.is_empty() {
                    return Some(Self::NoteAdd { title, content });
                }
            }
        }

        if let Some(rest) = trimmed.get("web read ".len()..) {
            if lower.starts_with("web read ") && !rest.trim().is_empty() {
                return Some(Self::WebRead(rest.trim().to_string()));
            }
        }
        if let Some(rest) = trimmed.get("web open ".len()..) {
            if lower.starts_with("web open ") && !rest.trim().is_empty() {
                return Some(Self::WebOpen(rest.trim().to_string()));
            }
        }
        if let Some(rest) = trimmed.get("web search ".len()..) {
            if lower.starts_with("web search ") && !rest.trim().is_empty() {
                return Some(Self::WebOpen(rest.trim().to_string()));
            }
        }

        None
    }
}

/// Extrahiert `(host, port)` aus einer bereits validierten `http(s)://`-URL für DNS-Pinning.
pub(crate) fn parse_url_host_port(url: &str) -> Option<(String, u16)> {
    let (default_port, rest) = if let Some(r) = url.strip_prefix("https://") {
        (443u16, r)
    } else {
        let r = url.strip_prefix("http://")?;
        (80u16, r)
    };
    let authority = rest.split(['/', '?', '#']).next()?;
    if authority.is_empty() || authority.contains('@') {
        return None;
    }
    if let Some(after_open) = authority.strip_prefix('[') {
        let (host, tail) = after_open.split_once(']')?;
        if host.is_empty() {
            return None;
        }
        let port = if let Some(p_str) = tail.strip_prefix(':') {
            p_str.parse::<u16>().ok()?
        } else if tail.is_empty() {
            default_port
        } else {
            return None;
        };
        return Some((host.to_string(), port));
    }
    match authority.split_once(':') {
        Some((host, p_str)) if !host.is_empty() => Some((host.to_string(), p_str.parse().ok()?)),
        None => Some((authority.to_string(), default_port)),
        _ => None,
    }
}

/// Führt `CalendarWebIntent` aus.
pub fn execute_calendar_web_intent(
    home_dir: &str,
    intent: &CalendarWebIntent,
    raw_query: &str,
) -> Result<String, String> {
    let root = crate::harness::resolve_balonix_root(home_dir);
    let py = crate::harness::resolve_system_bin("python3");
    let cal_script = root.join("system/llm-agent/balo_engine/domains/calendar_notes.py");
    let web_script = root.join("system/llm-agent/balo_engine/web.py");

    match intent {
        CalendarWebIntent::CalendarSummary(query) => {
            if !cal_script.exists() {
                return Err(
                    "Kalender-Domain-Skript (`calendar_notes.py`) nicht gefunden.".to_string(),
                );
            }
            let mut cmd = Command::new(&py);
            cmd.arg(&cal_script).arg("summary").env("HOME", home_dir);
            if !query.is_empty() {
                cmd.arg(query);
            }
            let out = cmd.output().map_err(|e| e.to_string())?;
            if !out.status.success() {
                return Err("Kalender konnte nicht geladen werden.".to_string());
            }
            let text = neutralize_external_text(&String::from_utf8_lossy(&out.stdout), 6000);
            Ok(format!("📅 **Kalender & Notizen:**\n\n{}", text))
        }
        CalendarWebIntent::CalendarAdd {
            title,
            date,
            start,
            end,
        } => {
            if !cal_script.exists() {
                return Err(
                    "Kalender-Domain-Skript (`calendar_notes.py`) nicht gefunden.".to_string(),
                );
            }
            let resolved_date = resolve_calendar_date(date, raw_query)?;
            let cal_file = PathBuf::from(home_dir).join(".config/balonix/calendar_events.json");
            let undo_mgr = ZeroCostUndoManager::new(home_dir);
            let mut snapshot_created = false;
            if cal_file.exists() {
                if let Ok(tx) = undo_mgr.create_snapshot(
                    &format!("Kalendertermin »{}« ({})", title, resolved_date),
                    &[cal_file],
                ) {
                    snapshot_created = !tx.files.is_empty();
                }
            }
            let out = Command::new(&py)
                .args([
                    cal_script.to_string_lossy().as_ref(),
                    "add-event",
                    title,
                    &resolved_date,
                    start,
                    end,
                ])
                .env("HOME", home_dir)
                .output()
                .map_err(|e| {
                    if snapshot_created {
                        let _ = undo_mgr.undo_last();
                    }
                    e.to_string()
                })?;
            if !out.status.success() {
                if snapshot_created {
                    let _ = undo_mgr.undo_last();
                }
                return Err("Termin konnte nicht gespeichert werden.".to_string());
            }
            Ok(format!(
                "✓ 📅 Termin **»{}«** am **{}** ({}–{}) gespeichert.",
                title, resolved_date, start, end
            ))
        }
        CalendarWebIntent::NoteList => {
            if !cal_script.exists() {
                return Err(
                    "Notizen-Domain-Skript (`calendar_notes.py`) nicht gefunden.".to_string(),
                );
            }
            let out = Command::new(&py)
                .args([cal_script.to_string_lossy().as_ref()])
                .env("HOME", home_dir)
                .output()
                .map_err(|e| e.to_string())?;
            let val: serde_json::Value = serde_json::from_slice(&out.stdout)
                .map_err(|e| format!("Notizen-JSON ungültig: {}", e))?;
            let notes = val
                .get("notes")
                .and_then(|n| n.get("notes"))
                .and_then(|arr| arr.as_array())
                .cloned()
                .unwrap_or_default();
            if notes.is_empty() {
                return Ok("🗒️ Noch keine Notizen gespeichert.".to_string());
            }
            let lines: Vec<String> = notes
                .iter()
                .take(20)
                .map(|n| {
                    let t = n
                        .get("title")
                        .and_then(|v| v.as_str())
                        .unwrap_or("Ohne Titel");
                    let preview = n
                        .get("content")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .lines()
                        .next()
                        .unwrap_or("");
                    format!("• **{}** — {}", t, neutralize_external_text(preview, 80))
                })
                .collect();
            Ok(format!(
                "🗒️ **Gespeicherte Notizen:**\n{}",
                lines.join("\n")
            ))
        }
        CalendarWebIntent::NoteRead(query) => {
            if cal_script.exists() {
                if let Ok(out) = Command::new(&py)
                    .args([cal_script.to_string_lossy().as_ref()])
                    .env("HOME", home_dir)
                    .output()
                {
                    if let Ok(val) = serde_json::from_slice::<serde_json::Value>(&out.stdout) {
                        let notes = val
                            .get("notes")
                            .and_then(|n| n.get("notes"))
                            .and_then(|arr| arr.as_array())
                            .cloned()
                            .unwrap_or_default();
                        let q_low = query.to_lowercase();
                        if let Some(found) = notes.iter().find(|n| {
                            n.get("title")
                                .and_then(|v| v.as_str())
                                .is_some_and(|t| t.to_lowercase().contains(&q_low))
                        }) {
                            let title = found
                                .get("title")
                                .and_then(|v| v.as_str())
                                .unwrap_or("Notiz");
                            let content =
                                found.get("content").and_then(|v| v.as_str()).unwrap_or("");
                            return Ok(format!(
                                "✓ 🗒️ **Notiz `{}`:**\n\n{}",
                                neutralize_external_text(title, 120),
                                neutralize_external_text(content, 8000)
                            ));
                        }
                    }
                }
            }
            if let Ok(safe_path) = SafetyCage::resolve_safe_user_path(home_dir, query, true) {
                if safe_path.is_file() {
                    let raw = std::fs::read_to_string(&safe_path).map_err(|e| e.to_string())?;
                    return Ok(format!(
                        "✓ 🗒️ **Notiz `{}`:**\n\n{}",
                        safe_path.display(),
                        neutralize_external_text(&raw, 8000)
                    ));
                }
            }
            Err(format!("Keine passende Notiz zu »{}« gefunden.", query))
        }
        CalendarWebIntent::NoteAdd { title, content } => {
            if !cal_script.exists() {
                return Err(
                    "Notizen-Domain-Skript (`calendar_notes.py`) nicht gefunden.".to_string(),
                );
            }
            let notes_file = PathBuf::from(home_dir).join(".config/balonix/notes.json");
            let undo_mgr = ZeroCostUndoManager::new(home_dir);
            let mut snapshot_created = false;
            if notes_file.exists() {
                if let Ok(tx) =
                    undo_mgr.create_snapshot(&format!("Notiz »{}«", title), &[notes_file])
                {
                    snapshot_created = !tx.files.is_empty();
                }
            }
            let out = Command::new(&py)
                .args([
                    cal_script.to_string_lossy().as_ref(),
                    "add-note",
                    title,
                    content,
                ])
                .env("HOME", home_dir)
                .output()
                .map_err(|e| {
                    if snapshot_created {
                        let _ = undo_mgr.undo_last();
                    }
                    e.to_string()
                })?;
            if !out.status.success() {
                if snapshot_created {
                    let _ = undo_mgr.undo_last();
                }
                return Err("Notiz konnte nicht gespeichert werden.".to_string());
            }
            Ok(format!(
                "✓ 🗒️ Notiz **»{}«** im Balonix-Vault gespeichert.",
                title
            ))
        }
        CalendarWebIntent::WebOpen(query) => {
            if !web_script.exists() {
                return Err("Web-Öffnungszaun (`web.py`) nicht gefunden.".to_string());
            }
            let out = Command::new(&py)
                .args([web_script.to_string_lossy().as_ref(), query])
                .env("HOME", home_dir)
                .output()
                .map_err(|e| e.to_string())?;
            if !out.status.success() {
                return Err(format!(
                    "Web-Suche für »{}« konnte nicht ausgeführt werden.",
                    query
                ));
            }
            let msg = String::from_utf8_lossy(&out.stdout).trim().to_string();
            Ok(if msg.is_empty() {
                format!("🌐 Web-Suche für **»{}«** geöffnet.", query)
            } else {
                msg
            })
        }
        CalendarWebIntent::WebRead(raw_url) => {
            let safe_url = SafetyCage::validate_public_web_url(raw_url)?;
            let (host, port) = parse_url_host_port(&safe_url)
                .ok_or_else(|| format!("Ungültige URL-Struktur: {}", safe_url))?;
            // DNS-Rebinding-Schutz: Host in Rust auflösen, gegen SSRF prüfen und IP an Python pinnen.
            let pinned_addrs = SafetyCage::validate_resolved_ips(&host, port)?;
            let pinned_ip = pinned_addrs[0].ip().to_string();
            let extractor = "import sys, urllib.request, socket, ipaddress, re, html\n\
                class NoRedirect(urllib.request.HTTPRedirectHandler):\n\
                    def redirect_request(self, req, fp, code, msg, headers, newurl):\n\
                        raise urllib.error.HTTPError(newurl, code, 'Redirects blocked (SSRF guard)', headers, fp)\n\
                url, pinned_ip, pinned_port = sys.argv[1], sys.argv[2], int(sys.argv[3])\n\
                ip = ipaddress.ip_address(pinned_ip.split('%')[0])\n\
                if ip.is_private or ip.is_loopback or ip.is_link_local or ip.is_reserved or ip.is_multicast or ip.is_unspecified:\n\
                    raise RuntimeError(f'SSRF IP blocked: {ip}')\n\
                _orig_conn = socket.create_connection\n\
                def _pinned_conn(address, timeout=socket._GLOBAL_DEFAULT_TIMEOUT, source_address=None):\n\
                    return _orig_conn((pinned_ip, pinned_port), timeout=timeout, source_address=source_address)\n\
                socket.create_connection = _pinned_conn\n\
                opener = urllib.request.build_opener(NoRedirect())\n\
                req = urllib.request.Request(url, headers={'User-Agent': 'BalonixOS/1.0'})\n\
                with opener.open(req, timeout=8) as r:\n\
                    raw = r.read(65536).decode('utf-8', errors='ignore')\n\
                raw = re.sub(r'(?is)<(script|style|noscript).*?>.*?</\\1>', ' ', raw)\n\
                txt = html.unescape(re.sub(r'<[^>]+>', ' ', raw))\n\
                print(re.sub(r'\\s+', ' ', txt).strip())";
            let out = Command::new(&py)
                .args(["-c", extractor, &safe_url, &pinned_ip, &port.to_string()])
                .output()
                .map_err(|e| format!("Web-Abruf fehlgeschlagen: {}", e))?;
            if !out.status.success() {
                return Err(format!(
                    "Webseite **{}** konnte nicht abgerufen werden.",
                    safe_url
                ));
            }
            let body =
                neutralize_external_text(&String::from_utf8_lossy(&out.stdout), MAX_WEB_BYTES);
            if body.is_empty() {
                return Err("Webseite enthielt keinen lesbaren Text.".to_string());
            }
            Ok(format!("🌐 **Inhalt von {}:**\n\n{}", safe_url, body))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_calendar_note_and_web_intents() {
        assert_eq!(
            CalendarWebIntent::parse_tool("calendar today"),
            Some(CalendarWebIntent::CalendarSummary(String::new()))
        );
        assert_eq!(
            CalendarWebIntent::parse_tool("calendar add \"Team Sync\" | 2026-11-18 14:00 15:00"),
            Some(CalendarWebIntent::CalendarAdd {
                title: "Team Sync".into(),
                date: "2026-11-18".into(),
                start: "14:00".into(),
                end: "15:00".into(),
            })
        );
        assert_eq!(
            CalendarWebIntent::parse_tool("calendar add \"Zahnarzt | 2026-11-18\""),
            Some(CalendarWebIntent::CalendarAdd {
                title: "Zahnarzt".into(),
                date: "2026-11-18".into(),
                start: "12:00".into(),
                end: "13:00".into(),
            })
        );
        assert_eq!(
            CalendarWebIntent::parse_tool("calendar add \"Familienbesuch\""),
            Some(CalendarWebIntent::CalendarAdd {
                title: "Familienbesuch".into(),
                date: "".into(),
                start: "12:00".into(),
                end: "13:00".into(),
            })
        );
        assert_eq!(
            CalendarWebIntent::parse_tool("calendar add \"Kurzmeeting\" | 2026-11-19 09:30"),
            Some(CalendarWebIntent::CalendarAdd {
                title: "Kurzmeeting".into(),
                date: "2026-11-19".into(),
                start: "09:30".into(),
                end: "10:30".into(),
            })
        );
        assert_eq!(
            CalendarWebIntent::parse_tool("calendar add \"Tagesausflug\" 2026-11-18 00:00 23:59"),
            Some(CalendarWebIntent::CalendarAdd {
                title: "Tagesausflug".into(),
                date: "2026-11-18".into(),
                start: "00:00".into(),
                end: "23:59".into(),
            })
        );
        assert_eq!(infer_day_offset_from_text("Bitte morgen eintragen"), 1);
        assert_eq!(infer_day_offset_from_text("Übermorgen um 10 Uhr"), 2);
        assert_eq!(infer_day_offset_from_text("Heute noch erledigen"), 0);
        assert_eq!(
            CalendarWebIntent::parse_tool("note add \"Idee\" | Btrfs Snapshot testen"),
            Some(CalendarWebIntent::NoteAdd {
                title: "Idee".into(),
                content: "Btrfs Snapshot testen".into(),
            })
        );
        assert_eq!(
            CalendarWebIntent::parse_tool("web read https://nixos.org"),
            Some(CalendarWebIntent::WebRead("https://nixos.org".into()))
        );
    }

    #[test]
    fn ssrf_blocks_private_and_local_urls() {
        assert!(SafetyCage::validate_public_web_url("http://127.0.0.1:8080/admin").is_err());
        assert!(SafetyCage::validate_public_web_url("http://192.168.178.1/").is_err());
        assert!(SafetyCage::validate_public_web_url("http://localhost/metrics").is_err());
        assert!(SafetyCage::validate_public_web_url("file:///etc/passwd").is_err());
        assert!(SafetyCage::validate_public_web_url("https://nixos.org/manual").is_ok());
        assert_eq!(
            parse_url_host_port("https://nixos.org/manual?x=1"),
            Some(("nixos.org".into(), 443))
        );
        assert_eq!(
            parse_url_host_port("http://example.org:8080/a"),
            Some(("example.org".into(), 8080))
        );
        assert_eq!(
            parse_url_host_port("https://[2001:db8::1]:8443/"),
            Some(("2001:db8::1".into(), 8443))
        );
        assert_eq!(parse_url_host_port("https://user@nixos.org/"), None);
    }
}
