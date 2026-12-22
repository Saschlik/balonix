//! Unit-Calc-Parsing (aus wave2_slots.rs extrahiert, R-01).
use super::*;

fn looks_like_iso_or_delimited_date(expr: &str) -> bool {
    let compact: String = expr.chars().filter(|c| !c.is_whitespace()).collect();
    let dash_parts: Vec<&str> = compact.split('-').collect();
    dash_parts.len() == 3
        && dash_parts
            .iter()
            .all(|p| p.chars().all(|c| c.is_ascii_digit()))
}

fn parse_pure_math(clause: &str) -> Option<UnitCalcIntent> {
    let trimmed = clause.trim().trim_end_matches('?').trim();
    let low = trimmed.to_lowercase();
    let explicit_calc = low.starts_with("rechne ")
        || low.starts_with("berechne ")
        || low.starts_with("calc ")
        || low.starts_with("calculate ")
        || low.starts_with('=');

    let stripped = trimmed
        .strip_prefix("rechne ")
        .or_else(|| trimmed.strip_prefix("Rechne "))
        .or_else(|| trimmed.strip_prefix("berechne "))
        .or_else(|| trimmed.strip_prefix("Berechne "))
        .or_else(|| trimmed.strip_prefix("calc "))
        .or_else(|| trimmed.strip_prefix("Calc "))
        .or_else(|| trimmed.strip_prefix('='))
        .unwrap_or(trimmed)
        .trim();

    if stripped.is_empty() || looks_like_iso_or_delimited_date(stripped) {
        return None;
    }

    let valid_chars = stripped.chars().all(|c| {
        c.is_ascii_digit()
            || c.is_whitespace()
            || matches!(
                c,
                '.' | ',' | '+' | '-' | '*' | '/' | '^' | '(' | ')' | '×' | '÷'
            )
    });
    if !valid_chars || !stripped.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }

    // Require at least one non-leading arithmetic operator so bare numbers aren't hijacked.
    let body = stripped.trim_start_matches('-').trim();
    let has_binary_op = body
        .chars()
        .any(|c| matches!(c, '+' | '-' | '*' | '/' | '^' | '×' | '÷'));
    if !has_binary_op {
        return None;
    }
    // Without an explicit calc prefix or spaces, ignore bare single-hyphen tokens like "10-20".
    if !explicit_calc
        && stripped.contains('-')
        && !stripped.contains(' ')
        && !stripped
            .chars()
            .any(|c| matches!(c, '+' | '*' | '/' | '^' | '(' | '×' | '÷'))
    {
        return None;
    }

    if unit_calc::eval_math_expr(stripped).is_ok() {
        Some(UnitCalcIntent::Math {
            expr: stripped.to_string(),
        })
    } else {
        None
    }
}

fn split_num_and_unit(tok: &str) -> Option<(f64, String)> {
    let cleaned = tok.trim().replace(',', ".");
    let idx = cleaned.find(|c: char| !c.is_ascii_digit() && c != '.')?;
    if idx == 0 {
        return None;
    }
    let val = cleaned[..idx].parse::<f64>().ok()?;
    let unit = cleaned[idx..]
        .trim_end_matches(|c: char| !c.is_alphabetic())
        .to_lowercase();
    if unit.is_empty() {
        None
    } else {
        Some((val, unit))
    }
}

/// Parses deterministic design/unit math: pure arithmetic, DPI, Aspect Ratio, VAT/MwSt, Bitrate.
pub(crate) fn parse_unit_calc_clause(
    clause: &str,
    _semantic_favored: bool,
) -> Option<UnitCalcIntent> {
    let trimmed = clause.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(math) = parse_pure_math(trimmed) {
        return Some(math);
    }

    let q_low = trimmed.to_lowercase();
    if schedule::has_temporal_schedule_cue(&q_low) {
        return None;
    }
    let orig_tokens: Vec<&str> = trimmed.split_whitespace().collect();

    // 3. Weltzeit (`"wie spät ist es in tokio"`, `"uhrzeit in new york"`)
    let has_time_word = q_low.contains("wie spät")
        || q_low.contains("wieviel uhr")
        || q_low.contains("wie viel uhr")
        || q_low.contains("uhrzeit")
        || q_low.contains("weltzeit")
        || q_low.contains("zeit in");
    if has_time_word {
        if let Some((_, rest)) = q_low.split_once(" in ") {
            let words: Vec<String> = rest
                .split_whitespace()
                .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()).to_string())
                .filter(|w| !w.is_empty())
                .collect();
            for n in (1..=words.len().min(3)).rev() {
                let candidate = words[..n].join(" ");
                if unit_calc::resolve_iana_timezone(&candidate).is_some() {
                    return Some(UnitCalcIntent::Timezone {
                        location: candidate,
                    });
                }
            }
        }
    }

    // 1. DPI / PPI (`"210 mm bei 300 dpi"`, `"1920px @ 300 dpi"`)
    if q_low.contains("dpi") || q_low.contains("ppi") {
        let mut value_unit: Option<(f64, String)> = None;
        let mut dpi_val: Option<f64> = None;

        for (i, &tok) in orig_tokens.iter().enumerate() {
            let low = tok.to_lowercase();
            if let Some((v, u)) = split_num_and_unit(&low) {
                if matches!(u.as_str(), "dpi" | "ppi") {
                    dpi_val = Some(v);
                    continue;
                }
                if matches!(u.as_str(), "px" | "mm" | "cm" | "in" | "inch" | "zoll") {
                    value_unit = Some((v, u));
                    continue;
                }
            }
            if let Ok(num) = low.replace(',', ".").parse::<f64>() {
                let next_low = orig_tokens
                    .get(i + 1)
                    .map(|s| {
                        s.trim_end_matches(|c: char| !c.is_alphabetic())
                            .to_lowercase()
                    })
                    .unwrap_or_default();
                if matches!(next_low.as_str(), "dpi" | "ppi") {
                    dpi_val = Some(num);
                } else if matches!(
                    next_low.as_str(),
                    "px" | "mm" | "cm" | "in" | "inch" | "zoll"
                ) {
                    value_unit = Some((num, next_low));
                }
            }
        }

        if let Some((value, unit)) = value_unit {
            let dpi = dpi_val.unwrap_or(300.0);
            if dpi > 0.0 && dpi.is_finite() {
                return Some(UnitCalcIntent::Dpi { value, unit, dpi });
            }
        }
    }

    // 2. Aspect Ratio (`"1920x1080 seitenverhältnis"`)
    if q_low.contains("seitenverhältnis")
        || q_low.contains("seitenverhaeltnis")
        || q_low.contains("aspect")
    {
        for &tok in &orig_tokens {
            let norm = tok.replace('×', "x");
            if let Some((w_s, h_s)) = norm.split_once(['x', 'X', ':']) {
                if let (Ok(width), Ok(height)) = (w_s.parse::<u32>(), h_s.parse::<u32>()) {
                    if width > 0 && height > 0 {
                        return Some(UnitCalcIntent::Aspect {
                            width,
                            height,
                            target_w: None,
                            target_h: None,
                        });
                    }
                }
            }
        }
    }

    // 3. VAT / MwSt (`"100 euro netto 19% mwst"`)
    if q_low.contains("mwst")
        || q_low.contains("ust")
        || q_low.contains("mehrwertsteuer")
        || q_low.contains("umsatzsteuer")
        || q_low.contains("vat")
    {
        let mut amount: Option<f64> = None;
        let mut rate: f64 = 19.0;
        let from_gross = q_low.contains("brutto") || q_low.contains("gross");

        for (i, &tok) in orig_tokens.iter().enumerate() {
            let low = tok.to_lowercase();
            if low.ends_with('%') {
                if let Ok(r) = low.trim_end_matches('%').replace(',', ".").parse::<f64>() {
                    rate = r.clamp(0.0, 100.0);
                }
                continue;
            }
            let cleaned = low
                .trim_end_matches(['€', '$'])
                .replace("euro", "")
                .replace("eur", "")
                .replace(',', ".");
            if let Ok(num) = cleaned.trim().parse::<f64>() {
                let next_is_pct = orig_tokens.get(i + 1).is_some_and(|n| {
                    n.trim_matches('.').to_lowercase().starts_with("prozent") || *n == "%"
                });
                if next_is_pct {
                    rate = num.clamp(0.0, 100.0);
                } else if amount.is_none() && num >= 0.0 {
                    amount = Some(num);
                }
            }
        }
        if let Some(amt) = amount {
            return Some(UnitCalcIntent::Vat {
                amount: amt,
                rate,
                from_gross,
            });
        }
    }

    // 4. Video Bitrate (`"50 mbps 10 min"`)
    if (q_low.contains("mbps") || q_low.contains("mbit"))
        && (q_low.contains("min") || q_low.contains("minuten"))
    {
        let mut mbps: Option<f64> = None;
        let mut minutes: Option<f64> = None;
        for (i, &tok) in orig_tokens.iter().enumerate() {
            let low = tok.to_lowercase().replace(',', ".");
            if let Some((v, u)) = split_num_and_unit(&low) {
                if matches!(u.as_str(), "mbps" | "mbit") {
                    mbps = Some(v);
                } else if matches!(u.as_str(), "m" | "min" | "minute" | "minuten") {
                    minutes = Some(v);
                }
            } else if let Ok(v) = low.parse::<f64>() {
                let next_low = orig_tokens
                    .get(i + 1)
                    .map(|s| s.to_lowercase())
                    .unwrap_or_default();
                if next_low.starts_with("mbps") || next_low.starts_with("mbit") {
                    mbps = Some(v);
                } else if next_low.starts_with("min") {
                    minutes = Some(v);
                }
            }
        }
        if let (Some(m), Some(t)) = (mbps, minutes) {
            if m > 0.0 && t > 0.0 {
                return Some(UnitCalcIntent::Bitrate {
                    mbps: m,
                    minutes: t,
                });
            }
        }
    }

    None
}

/// Parses read-only calendar summary and note-list queries without intercepting note/event writes.
pub(crate) fn parse_calendar_clause(
    clause: &str,
    _semantic_favored: bool,
) -> Option<CalendarWebIntent> {
    let q_low = clause.trim().to_lowercase();
    if q_low.is_empty() {
        return None;
    }

    let words = split_words_alnum(&q_low);
    // Never hijack writes/creations or web fetches.
    if words.iter().any(|&w| {
        matches!(
            w,
            "hinzufügen"
                | "erstellen"
                | "anlegen"
                | "eintragen"
                | "speichern"
                | "schreiben"
                | "neue"
                | "neuen"
                | "add"
                | "create"
                | "save"
                | "löschen"
                | "delete"
        )
    }) {
        return None;
    }

    if words
        .iter()
        .any(|&w| matches!(w, "termine" | "termin" | "kalender" | "calendar"))
        && words.iter().any(|&w| {
            matches!(
                w,
                "heute"
                    | "today"
                    | "morgen"
                    | "tomorrow"
                    | "woche"
                    | "meine"
                    | "zeige"
                    | "zeig"
                    | "anzeigen"
                    | "status"
            )
        })
    {
        let query = if words.contains(&"morgen") || words.contains(&"tomorrow") {
            "morgen".to_string()
        } else {
            String::new()
        };
        return Some(CalendarWebIntent::CalendarSummary(query));
    }

    if words
        .iter()
        .any(|&w| matches!(w, "notizen" | "notizliste" | "notes"))
        && words.iter().any(|&w| {
            matches!(
                w,
                "zeige" | "zeig" | "anzeigen" | "liste" | "list" | "meine" | "alle"
            )
        })
    {
        return Some(CalendarWebIntent::NoteList);
    }

    None
}

/// Parses Wayland DPMS display power-off commands (`"monitore aus"`, `"bildschirme ausschalten"`),
/// never touching brightness `%` queries, temporal schedules, quoted dictation, prepositional
/// `"aus dem ..."`, or system shutdown commands.
pub(crate) fn parse_display_power_off_clause(clause: &str) -> Option<()> {
    if crate::harness::layer4_scheduler::helpers::is_dictation_or_note_prefix(clause) {
        return None;
    }
    let q_low = clause.trim().to_lowercase();
    if q_low.is_empty() || schedule::has_temporal_schedule_cue(&q_low) || q_low.contains('%') {
        return None;
    }

    let words = split_words_alnum(&q_low);
    let has_display_noun = words.iter().any(|&w| {
        matches!(
            w,
            "monitor"
                | "monitore"
                | "monitoren"
                | "bildschirm"
                | "bildschirme"
                | "bildschirmen"
                | "display"
                | "displays"
                | "screen"
                | "screens"
        )
    });
    if !has_display_noun {
        return None;
    }

    let has_forbidden_sys_or_studio = words.iter().any(|&w| {
        matches!(
            w,
            "computer"
                | "pc"
                | "rechner"
                | "system"
                | "prozent"
                | "percent"
                | "helligkeit"
                | "brightness"
                | "heller"
                | "dunkler"
                | "nachtlicht"
                | "nachtmodus"
                | "nightlight"
                | "on"
                | "an"
                | "ein"
                | "einschalten"
        )
    });
    if has_forbidden_sys_or_studio {
        return None;
    }

    let has_explicit_off_verb = words
        .iter()
        .any(|&w| matches!(w, "ausschalten" | "abschalten" | "off" | "standby"));
    let has_particle_aus = words.iter().enumerate().any(|(i, &w)| {
        if w != "aus" {
            return false;
        }
        // Closed grammatical class: German preposition "aus <dative determiner>" (e.g. "aus dem ...")
        // is directional origin, never a DPMS power-off particle.
        let next = words.get(i + 1).copied();
        !matches!(
            next,
            Some(
                "dem"
                    | "der"
                    | "den"
                    | "einem"
                    | "einer"
                    | "meinem"
                    | "meiner"
                    | "deinem"
                    | "deiner"
                    | "seinem"
                    | "seiner"
                    | "unserem"
                    | "unserer"
                    | "diesem"
                    | "dieser"
                    | "welchem"
                    | "welcher"
                    | "jedem"
                    | "jeder"
            )
        )
    });
    if has_explicit_off_verb || has_particle_aus {
        Some(())
    } else {
        None
    }
}

/// Parses unambiguous MPRIS media playback commands (`pause`, `play`, `next`, `prev`, `stop`)
/// without hijacking timer/clock, nightlight, or audio-output sink commands.
pub(crate) fn parse_media_playback_clause(clause: &str, semantic_favored: bool) -> Option<String> {
    let q_low = clause.trim().to_lowercase();
    if q_low.is_empty() || schedule::has_temporal_schedule_cue(&q_low) {
        return None;
    }

    let words = split_words_alnum(&q_low);
    if words.is_empty() {
        return None;
    }

    // Never collide with clock, studio brightness/nightlight, or audio sink selection.
    let has_other_domain = words.iter().any(|&w| {
        matches!(
            w,
            "timer"
                | "countdown"
                | "wecker"
                | "alarm"
                | "zeiterfassung"
                | "nachtlicht"
                | "nachtmodus"
                | "monitor"
                | "monitore"
                | "bildschirm"
                | "ausgang"
                | "output"
                | "sink"
        )
    });
    if has_other_domain {
        return None;
    }

    let has_media_noun = words.iter().any(|&w| {
        matches!(
            w,
            "musik"
                | "music"
                | "wiedergabe"
                | "playback"
                | "media"
                | "song"
                | "track"
                | "lied"
                | "player"
                | "spotify"
                | "audio"
                | "titel"
        )
    });

    // Standalone short commands (`"pause"`, `"pausiere"`, `"skip"`, `"play"`) or explicit media noun.
    if words.len() == 1 {
        return match words[0] {
            "pause" | "pausiere" | "pausieren" => Some("pause".to_string()),
            "play" | "abspielen" => Some("play".to_string()),
            "play-pause" | "playpause" => Some("toggle".to_string()),
            "skip" | "überspringen" => Some("next".to_string()),
            _ => None,
        };
    }

    if !has_media_noun && !semantic_favored {
        // Explicit multi-word idioms like "nächster song" already carry `has_media_noun`.
        return None;
    }

    if words.iter().any(|&w| {
        matches!(
            w,
            "pause" | "pausiere" | "pausieren" | "anhalt" | "anhalten"
        )
    }) {
        return Some("pause".to_string());
    }
    if words
        .iter()
        .any(|&w| matches!(w, "play-pause" | "playpause" | "umschalten" | "toggle"))
    {
        return Some("toggle".to_string());
    }
    if words.iter().any(|&w| {
        matches!(
            w,
            "next" | "skip" | "überspringen" | "nächster" | "nächste" | "nächstes"
        )
    }) {
        return Some("next".to_string());
    }
    if words.iter().any(|&w| {
        matches!(
            w,
            "prev" | "previous" | "vorheriger" | "vorherige" | "vorheriges" | "letzter"
        )
    }) {
        return Some("prev".to_string());
    }
    if words
        .iter()
        .any(|&w| matches!(w, "play" | "abspielen" | "fortsetzen" | "weiter" | "an"))
    {
        return Some("play".to_string());
    }
    if words
        .iter()
        .any(|&w| matches!(w, "stop" | "stopp" | "stoppen"))
    {
        return Some("stop".to_string());
    }

    None
}

/// Parses unambiguous everyday Niri & Designer Vector-OS intents (`wayland.color_picker`,
/// `niri.overview_toggle`, `niri.screenshot_*`, `niri.fullscreen_toggle`, `niri.floating_toggle`).
pub(crate) fn parse_desktop_vector_os_clause(clause: &str) -> Option<&'static str> {
    let trimmed = clause.trim();
    if trimmed.is_empty()
        || schedule::has_temporal_schedule_cue(&trimmed.to_lowercase())
        || trimmed.ends_with('?')
        || crate::harness::layer4_intent::contains_negation_polarity(trimmed)
    {
        return None;
    }

    let q_low = trimmed.to_lowercase();
    if crate::harness::layer4_intent::looks_like_question(&q_low) {
        return None;
    }

    let words = split_words_alnum(&q_low);
    if words.is_empty() || words.len() > 6 {
        return None;
    }

    // Never collide with clock, calculator, calendar, or hardware actions.
    if words.iter().any(|&w| {
        matches!(
            w,
            "timer" | "countdown" | "wecker" | "alarm" | "helligkeit" | "brightness" | "audio"
        )
    }) {
        return None;
    }

    if words
        .iter()
        .any(|&w| matches!(w, "farbpicker" | "farbwähler" | "pipette" | "colorpicker"))
        || (words.contains(&"color") && words.contains(&"picker"))
        || (words.contains(&"farb")
            && words
                .iter()
                .any(|&w| matches!(w, "picker" | "wähler" | "pipette")))
    {
        return Some("wayland.color_picker");
    }

    if words
        .iter()
        .any(|&w| matches!(w, "übersicht" | "overview" | "exposé" | "expose"))
        && !words.iter().any(|&w| {
            matches!(
                w,
                "kalender"
                    | "termin"
                    | "termine"
                    | "finanz"
                    | "finanzen"
                    | "notiz"
                    | "notizen"
                    | "projekt"
            )
        })
    {
        return Some("niri.overview_toggle");
    }

    let is_screenshot = words
        .iter()
        .any(|&w| matches!(w, "screenshot" | "bildschirmfoto"))
        || (words.contains(&"bildschirm") && words.contains(&"foto"));
    if is_screenshot {
        if words.iter().any(|&w| matches!(w, "fenster" | "window")) {
            return Some("niri.screenshot_window");
        }
        if (words.iter().any(|&w| {
            matches!(
                w,
                "bildschirm" | "screen" | "ganzer" | "ganzen" | "vollbild"
            )
        }) && !words.contains(&"foto"))
            || (words.contains(&"foto")
                && words
                    .iter()
                    .any(|&w| matches!(w, "screen" | "ganzer" | "ganzen" | "vollbild")))
        {
            return Some("niri.screenshot_screen");
        }
        return Some("niri.screenshot_area");
    }

    if words
        .iter()
        .any(|&w| matches!(w, "vollbild" | "fullscreen"))
        || (words.contains(&"voll") && words.contains(&"bild"))
    {
        let off = words.iter().any(|&w| {
            matches!(
                w,
                "aus" | "off" | "verlassen" | "beenden" | "deaktivieren" | "disable"
            )
        });
        let on = words
            .iter()
            .any(|&w| matches!(w, "an" | "on" | "einschalten" | "aktivieren" | "enable"));
        return Some(if off && !on {
            "niri.fullscreen_off"
        } else if on && !off {
            "niri.fullscreen_on"
        } else {
            "niri.fullscreen_toggle"
        });
    }

    if words
        .iter()
        .any(|&w| matches!(w, "floating" | "schwebend" | "schweben"))
    {
        let off = words.iter().any(|&w| {
            matches!(
                w,
                "aus" | "off" | "ab" | "deaktivieren" | "disable" | "docken"
            )
        });
        let on = words
            .iter()
            .any(|&w| matches!(w, "an" | "on" | "einschalten" | "aktivieren" | "enable"));
        return Some(if off && !on {
            "niri.floating_off"
        } else if on && !off {
            "niri.floating_on"
        } else {
            "niri.floating_toggle"
        });
    }

    None
}
