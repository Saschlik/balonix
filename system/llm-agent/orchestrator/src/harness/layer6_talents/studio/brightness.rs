//! Hardware DDC/CI Monitor Brightness & Multi-Monitor Target Resolution.

use crate::harness::post_verify;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::process::{Command, Stdio};
use std::time::Duration;

pub(crate) fn write_and_ack(stream: &mut UnixStream, cmd: &str) -> bool {
    if stream.write_all(cmd.as_bytes()).is_err() {
        return false;
    }
    let _ = stream.set_read_timeout(Some(Duration::from_millis(120)));
    let mut buf = [0u8; 16];
    match stream.read(&mut buf) {
        // INV-S09: EOF (0 Bytes) bedeutet abgebrochene Verbindung, niemals Erfolg.
        Ok(0) => false,
        Ok(n) => buf[..n].starts_with(b"OK"),
        Err(_) => false,
    }
}

/// Sends a command to the DDC/CI brightness daemon socket with self-healing auto-restart
/// and waits briefly for the `"OK"` ack (guaranteeing `balonix_brightness.json` was written).
pub(crate) fn send_brightness_socket_command(sock_path: &str, cmd: &str, home_dir: &str) -> bool {
    if let Ok(mut stream) = UnixStream::connect(sock_path) {
        if write_and_ack(&mut stream, cmd) {
            return true;
        }
    }
    // Socket was dead or missing. Clean up and auto-start brightness daemon
    let _ = std::fs::remove_file(sock_path);
    let daemon_script = format!(
        "{}/balonixOS/scripts/desktop_apps/brightness_daemon.py",
        home_dir.trim_end_matches('/')
    );
    if std::path::Path::new(&daemon_script).exists() {
        let py_bin = crate::harness::resolve_system_bin("python3");
        let _ = Command::new(py_bin)
            .arg(&daemon_script)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        std::thread::sleep(Duration::from_millis(150));
        if let Ok(mut stream) = UnixStream::connect(sock_path) {
            return write_and_ack(&mut stream, cmd);
        }
    }
    false
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OutputGeometry {
    pub(crate) name: String,
    pub(crate) x: i64,
    pub(crate) y: i64,
    pub(crate) width: i64,
    pub(crate) height: i64,
}

/// Dynamically resolves target monitor connectors from Niri live outputs (ports, orientation, or layout).
pub fn resolve_dynamic_monitor_targets(q: &str) -> Vec<String> {
    resolve_dynamic_monitor_targets_with_context(q, &[])
}

/// Dynamically resolves target monitor connectors from Niri live outputs, supporting
/// pronominal complement phrases (e.g. "beide anderen") via `previously_selected`.
pub(crate) fn resolve_dynamic_monitor_targets_with_context(
    q: &str,
    previously_selected: &[String],
) -> Vec<String> {
    if let Ok(out) = Command::new("niri").args(["msg", "-j", "outputs"]).output() {
        if out.status.success() {
            if let Ok(outputs) =
                serde_json::from_slice::<serde_json::Map<String, serde_json::Value>>(&out.stdout)
            {
                let mut parsed: Vec<OutputGeometry> = outputs
                    .iter()
                    .map(|(name, val)| {
                        let logical = val.get("logical");
                        let x = logical
                            .and_then(|l| l.get("x"))
                            .and_then(|v| v.as_i64())
                            .unwrap_or(0);
                        let y = logical
                            .and_then(|l| l.get("y"))
                            .and_then(|v| v.as_i64())
                            .unwrap_or(0);
                        let raw_w = logical
                            .and_then(|l| l.get("width"))
                            .and_then(|v| v.as_i64())
                            .unwrap_or(0);
                        let raw_h = logical
                            .and_then(|l| l.get("height"))
                            .and_then(|v| v.as_i64())
                            .unwrap_or(0);
                        let transform = logical
                            .and_then(|l| l.get("transform"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("Normal");
                        let is_rotated =
                            matches!(transform, "90" | "270" | "Flipped90" | "Flipped270");
                        let (width, height) = if raw_w > 0 && raw_h > 0 {
                            (raw_w, raw_h)
                        } else if is_rotated {
                            (1080, 1920)
                        } else {
                            (1920, 1080)
                        };
                        OutputGeometry {
                            name: name.clone(),
                            x,
                            y,
                            width,
                            height,
                        }
                    })
                    .collect();
                return pick_monitor_targets_with_context(q, &mut parsed, previously_selected);
            }
        }
    }

    vec!["all".to_string()]
}

/// Dynamically resolves the primary target monitor from Niri live outputs without any hardcoded ports.
pub fn resolve_dynamic_monitor_target(q: &str) -> String {
    resolve_dynamic_monitor_targets(q)
        .into_iter()
        .next()
        .unwrap_or_else(|| "all".to_string())
}

/// Ermittelt die gewünschte Monitor-Anzahl für eine Seitenangabe („beide linke“, „2 rechte“, „linke monitore“).
fn extract_side_monitor_count(words: &[&str], output_count: usize) -> usize {
    if output_count == 0 {
        return 0;
    }
    for (idx, &w) in words.iter().enumerate() {
        match w {
            "beide" | "beiden" | "both" | "zwei" | "two" => return 2.min(output_count),
            "drei" | "three" => return 3.min(output_count),
            "vier" | "four" => return 4.min(output_count),
            _ => {}
        }
        if let Ok(n) = w.parse::<usize>() {
            if (2..=output_count).contains(&n) {
                let prev = idx.checked_sub(1).and_then(|i| words.get(i)).copied();
                let next = words.get(idx + 1).copied();
                let prev_is_value_prep = matches!(prev, Some("auf" | "um" | "to" | "by" | "set"));
                let next_is_target_word = next.is_some_and(|nw| {
                    nw.starts_with("link")
                        || nw.starts_with("recht")
                        || nw == "left"
                        || nw == "right"
                        || nw.starts_with("monitor")
                        || nw.starts_with("bildschirm")
                        || nw.starts_with("display")
                        || nw.starts_with("screen")
                });
                if !prev_is_value_prep && next_is_target_word {
                    return n;
                }
            }
        }
    }

    let is_plural_side = words.iter().any(|&w| {
        matches!(
            w,
            "alle" | "all" | "monitore" | "monitors" | "bildschirme" | "displays" | "screens"
        )
    });
    if is_plural_side && output_count >= 2 {
        return (output_count / 2).max(1);
    }

    1
}

/// Parses structured LLM side tokens (`left:2`, `right:2`, `links:2`, `rechts:2`).
fn parse_structured_side_token(q_low: &str, output_count: usize) -> Option<(bool, usize)> {
    if output_count == 0 {
        return None;
    }
    for tok in q_low.split_whitespace() {
        let clean = tok.trim_matches(|c: char| !c.is_alphanumeric() && c != ':');
        if let Some((side, count_str)) = clean.split_once(':') {
            let is_left = match side {
                "left" | "links" => true,
                "right" | "rechts" => false,
                _ => continue,
            };
            if let Ok(n) = count_str.parse::<usize>() {
                if n > 0 {
                    return Some((is_left, n.min(output_count)));
                }
            }
        }
    }
    None
}

/// Picks the connector(s) a brightness command refers to from live outputs (explicit ports,
/// structured `left:N`/`right:N`, orientation, spatial left/right/center, or complement).
#[allow(dead_code)]
pub(crate) fn pick_monitor_targets(q: &str, outputs: &mut [OutputGeometry]) -> Vec<String> {
    pick_monitor_targets_with_context(q, outputs, &[])
}

pub(crate) fn pick_monitor_targets_with_context(
    q: &str,
    outputs: &mut [OutputGeometry],
    previously_selected: &[String],
) -> Vec<String> {
    // Räumliche Achsen sind nur mit stabiler Reihenfolge sinnvoll: erst x, dann y.
    outputs.sort_by_key(|o| (o.x, o.y));

    let q_low = q.to_lowercase();
    let q_clean = q_low.replace('-', "");
    let words: Vec<&str> = q_low
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let has_word = |needle: &str| words.contains(&needle);
    let has_prefix = |prefix: &str| words.iter().any(|w| w.starts_with(prefix));

    let explicit: Vec<String> = outputs
        .iter()
        .filter(|o| {
            let name_low = o.name.to_lowercase();
            let name_clean = name_low.replace('-', "");
            q_low.contains(&name_low) || q_clean.contains(&name_clean)
        })
        .map(|o| o.name.clone())
        .collect();
    if !explicit.is_empty() {
        return explicit;
    }

    if let Some((is_left, n)) = parse_structured_side_token(&q_low, outputs.len()) {
        return if is_left {
            outputs.iter().take(n).map(|o| o.name.clone()).collect()
        } else {
            let start = outputs.len().saturating_sub(n);
            outputs[start..].iter().map(|o| o.name.clone()).collect()
        };
    }

    let wants_portrait = has_prefix("hochkant")
        || has_prefix("portrait")
        || has_prefix("vertikal")
        || has_prefix("vertical")
        || has_prefix("senkrecht");
    let wants_landscape = has_prefix("horizontal")
        || has_prefix("querformat")
        || has_word("quer")
        || has_prefix("landscape")
        || has_prefix("waagerecht");

    if wants_portrait && !wants_landscape {
        let matched: Vec<String> = outputs
            .iter()
            .filter(|o| o.height > o.width)
            .map(|o| o.name.clone())
            .collect();
        if !matched.is_empty() {
            return matched;
        }
    }
    if wants_landscape && !wants_portrait {
        let matched: Vec<String> = outputs
            .iter()
            .filter(|o| o.width > o.height)
            .map(|o| o.name.clone())
            .collect();
        if !matched.is_empty() {
            return matched;
        }
    }

    if has_prefix("link") || has_word("left") {
        let n = extract_side_monitor_count(&words, outputs.len());
        if n > 0 {
            return outputs.iter().take(n).map(|o| o.name.clone()).collect();
        }
    }

    // Vertikale Achse: „oben"/„unten" kommen aus den live y-Positionen, nie aus Portnamen.
    let wants_top = has_prefix("ob") || has_word("top") || has_prefix("upper") || has_word("above");
    let wants_bottom =
        has_prefix("unt") || has_word("bottom") || has_prefix("lower") || has_word("below");
    if wants_top != wants_bottom {
        let mut by_y: Vec<&OutputGeometry> = outputs.iter().collect();
        by_y.sort_by_key(|o| (o.y, o.x));
        // Ohne echte vertikale Ausdehnung ist „oben" bedeutungslos -> nicht raten.
        let has_vertical_spread = by_y
            .first()
            .zip(by_y.last())
            .is_some_and(|(first, last)| first.y != last.y);
        if has_vertical_spread {
            let n = extract_side_monitor_count(&words, outputs.len());
            if n > 0 {
                let picked: Vec<String> = if wants_top {
                    by_y.iter().take(n).map(|o| o.name.clone()).collect()
                } else {
                    by_y[by_y.len().saturating_sub(n)..]
                        .iter()
                        .map(|o| o.name.clone())
                        .collect()
                };
                if !picked.is_empty() {
                    return picked;
                }
            }
        }
    }

    if has_prefix("recht") || has_word("right") {
        let n = extract_side_monitor_count(&words, outputs.len());
        if n > 0 {
            let start = outputs.len().saturating_sub(n);
            return outputs[start..].iter().map(|o| o.name.clone()).collect();
        }
    }

    let wants_complement = !previously_selected.is_empty()
        && words.iter().any(|&w| {
            matches!(
                w,
                "andere"
                    | "anderen"
                    | "übrige"
                    | "übrigen"
                    | "uebrige"
                    | "uebrigen"
                    | "rest"
                    | "restliche"
                    | "restlichen"
                    | "other"
                    | "others"
                    | "remaining"
            )
        });
    if wants_complement {
        let remaining: Vec<String> = outputs
            .iter()
            .filter(|o| !previously_selected.contains(&o.name))
            .map(|o| o.name.clone())
            .collect();
        if !remaining.is_empty() {
            let has_explicit_count = words.iter().any(|&w| {
                matches!(
                    w,
                    "beide"
                        | "beiden"
                        | "both"
                        | "zwei"
                        | "two"
                        | "drei"
                        | "three"
                        | "vier"
                        | "four"
                ) || w.parse::<usize>().is_ok()
            });
            if has_explicit_count {
                let n = extract_side_monitor_count(&words, remaining.len());
                if n > 0 {
                    return remaining.into_iter().take(n).collect();
                }
            }
            return remaining;
        }
    }

    if (has_word("mitte") || has_word("center")) && outputs.len() >= 3 {
        return vec![outputs[outputs.len() / 2].name.clone()];
    }

    vec!["all".to_string()]
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum BrightnessMode {
    Set(u32),
    Step(i32),
}

fn parse_percent_value(raw: &str) -> Option<f64> {
    let normalized = raw.trim().replace(',', ".");
    if normalized.is_empty()
        || !normalized
            .chars()
            .all(|c| c.is_ascii_digit() || c == '.' || c == '-')
    {
        return None;
    }
    let val = normalized.parse::<f64>().ok()?;
    val.is_finite().then_some(val)
}

enum ExplicitPercent {
    Valid(u32),
    Invalid,
    Absent,
}

fn extract_explicit_percentage(text: &str) -> ExplicitPercent {
    // 1. Prefer explicit percentage tokens (e.g. "10%", "12,5%", "12.5%", "20 prozent") so leading
    //    monitor counts ("2 linken monitore auf 10%") are never mistaken for brightness.
    let raw_toks: Vec<&str> = text.split_whitespace().collect();
    for token in &raw_toks {
        let clean = token.trim_matches(|c: char| {
            !c.is_ascii_digit() && c != '%' && c != ',' && c != '.' && c != '-'
        });
        if let Some(num_str) = clean.strip_suffix('%') {
            if let Some(val) = parse_percent_value(num_str) {
                if (0.0..=100.0).contains(&val) {
                    return ExplicitPercent::Valid(val.round() as u32);
                }
                return ExplicitPercent::Invalid;
            }
        }
    }
    for pair in raw_toks.windows(2) {
        let unit = pair[1].trim_matches(|c: char| !c.is_alphanumeric());
        if matches!(unit, "prozent" | "percent") {
            let clean = pair[0]
                .trim_matches(|c: char| !c.is_ascii_digit() && c != ',' && c != '.' && c != '-');
            if let Some(val) = parse_percent_value(clean) {
                if (0.0..=100.0).contains(&val) {
                    return ExplicitPercent::Valid(val.round() as u32);
                }
                return ExplicitPercent::Invalid;
            }
        }
    }
    ExplicitPercent::Absent
}

fn extract_brightness_percentage(text: &str) -> Option<Option<u32>> {
    match extract_explicit_percentage(text) {
        ExplicitPercent::Valid(n) => return Some(Some(n)),
        ExplicitPercent::Invalid => return None,
        ExplicitPercent::Absent => {}
    }

    // 2. Bevorzuge die Zahl direkt nach einem Helligkeits-Cue ("helligkeit 70 für monitor 2"
    //    darf nicht die Monitor-Nummer 2 als Prozentwert nehmen).
    const CUES: [&str; 6] = [
        "helligkeit",
        "brightness",
        "dimm",
        "prozent",
        "percent",
        "set",
    ];
    let toks: Vec<&str> = text.split_whitespace().collect();
    if let Some(pos) = toks
        .iter()
        .rposition(|t| CUES.iter().any(|c| t.contains(c)))
    {
        for tok in &toks[pos + 1..] {
            let clean =
                tok.trim_matches(|c: char| !c.is_ascii_digit() && c != ',' && c != '.' && c != '-');
            if let Some(val) = parse_percent_value(clean) {
                if (0.0..=100.0).contains(&val) {
                    return Some(Some(val.round() as u32));
                }
                return None;
            }
        }
    }

    // 3. Fallback: last numeric value <= 100 (after target counts/ports).
    let last_val = text
        .split_whitespace()
        .filter_map(|tok| {
            let clean =
                tok.trim_matches(|c: char| !c.is_ascii_digit() && c != ',' && c != '.' && c != '-');
            parse_percent_value(clean)
        })
        .next_back();
    if let Some(val) = last_val {
        if val < 0.0 || val > 100.0 {
            return None;
        }
        return Some(Some(val.round() as u32));
    }

    Some(None)
}

pub(crate) fn parse_brightness_command(
    query: &str,
    target_ports: &[String],
) -> Option<BrightnessMode> {
    let mut text = query
        .to_lowercase()
        .split_whitespace()
        .filter(|tok| {
            let clean = tok.trim_matches(|c: char| !c.is_alphanumeric() && c != ':');
            !matches!(
                clean.split_once(':'),
                Some(("left" | "right" | "links" | "rechts", _))
            )
        })
        .collect::<Vec<_>>()
        .join(" ");
    for port in target_ports {
        if port != "all" {
            let connector = port.to_lowercase();
            text = text.replace(&connector, " ");
            text = text.replace(&connector.replace('-', ""), " ");
        }
    }

    let words: Vec<&str> = text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let has_word = |needle: &str| words.contains(&needle);
    let has_part = |part: &str| words.iter().any(|w| w.contains(part));

    // Explizite negative oder >100%-Werte niemals still auf Monitor-Nummern oder Positivwerte biegen.
    let pct = extract_brightness_percentage(&text)?;

    let darker = has_word("down")
        || has_part("dunkler")
        || has_part("dimm")
        || has_part("senk")
        || has_part("reduzier");
    let brighter = has_word("up") || has_part("heller") || has_part("erhöh") || has_part("steiger");

    if darker {
        Some(BrightnessMode::Step(-(pct.unwrap_or(15).min(100) as i32)))
    } else if brighter {
        Some(BrightnessMode::Step(pct.unwrap_or(15).min(100) as i32))
    } else {
        pct.map(BrightnessMode::Set)
    }
}

/// Executes a monitor brightness command while tracking selected connectors for multi-clause complements.
pub(crate) fn execute_brightness_with_context(
    home_dir: &str,
    query: &str,
    previously_selected: &[String],
) -> Option<(String, Vec<String>)> {
    let q = query.to_lowercase();
    let runtime_dir = crate::harness::get_user_runtime_dir();
    let sock_path = format!("{}/balonix_brightness.sock", runtime_dir);
    let target_ports = resolve_dynamic_monitor_targets_with_context(&q, previously_selected);
    let targets_desc = if target_ports.len() == 1 && target_ports[0] == "all" {
        "Alle Monitore".to_string()
    } else if target_ports.len() == 1 {
        format!("Monitor {}", target_ports[0])
    } else {
        format!("Monitore {}", target_ports.join(", "))
    };

    let msg = {
        let parsed = parse_brightness_command(&q, &target_ports);
        if parsed.is_some() {
            let _ = crate::harness::layer5_safety::desktop_undo::record(
                home_dir,
                "brightness",
                &format!("Helligkeit ({})", targets_desc),
            );
        }
        match parsed {
            Some(BrightnessMode::Set(pct)) => {
                let mut all_acked = true;
                for port in &target_ports {
                    let cmd_str = format!("SET {} {}\n", port, pct);
                    all_acked &= send_brightness_socket_command(&sock_path, &cmd_str, home_dir);
                }
                let base = format!(
                    "✓ {} (DDC/CI) auf {} % Helligkeit gesetzt",
                    targets_desc, pct
                );
                let outcome = post_verify::verify_brightness_set_acked(
                    &runtime_dir,
                    &target_ports,
                    pct.min(100) as u8,
                    all_acked,
                );
                post_verify::format_verified_action(&base, &outcome)
            }
            Some(BrightnessMode::Step(delta)) => {
                for port in &target_ports {
                    let _ = send_brightness_socket_command(
                        &sock_path,
                        &format!("STEP {} {}\n", port, delta),
                        home_dir,
                    );
                }
                if delta <= -100 {
                    format!("✓ {} (DDC/CI) auf das Minimum (0 %) gedimmt", targets_desc)
                } else if delta >= 100 {
                    format!("✓ {} (DDC/CI) auf das Maximum (100 %) erhöht", targets_desc)
                } else if delta < 0 {
                    format!("✓ {} (DDC/CI) um {} % gedimmt", targets_desc, delta.abs())
                } else {
                    format!("✓ {} (DDC/CI) um +{} % erhöht", targets_desc, delta)
                }
            }
            None => return None,
        }
    };

    Some((msg, target_ports))
}
