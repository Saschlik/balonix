//! Gestaltungs-, Medien- & Einheiten-Rechner (`unit_calc`)
//!
//! 100 % deterministisches Rechnen in Rust (kein LLM-Raten):
//! - Print/Screen DPI (`px ↔ mm/cm/in`)
//! - Seitenverhältnis & Skalierung (`aspect`)
//! - Video/Audio Dateigröße aus Bitrate & Dauer (`bitrate`)
//! - Netto/Brutto MwSt (`vat`)
//! - Mathematische Ausdrücke (`math` mit sicherem Recursive-Descent-Parser)
//! - Weltzeiten (`tz`)

use std::process::Command;

#[derive(Debug, Clone, PartialEq)]
pub enum UnitCalcIntent {
    Dpi {
        value: f64,
        unit: String,
        dpi: f64,
    },
    Aspect {
        width: u32,
        height: u32,
        target_w: Option<u32>,
        target_h: Option<u32>,
    },
    Bitrate {
        mbps: f64,
        minutes: f64,
    },
    Vat {
        amount: f64,
        rate: f64,
        from_gross: bool,
    },
    Math {
        expr: String,
    },
    Timezone {
        location: String,
    },
}

fn gcd_u32(mut a: u32, mut b: u32) -> u32 {
    while b != 0 {
        let r = a % b;
        a = b;
        b = r;
    }
    a.max(1)
}

/// Löst gängige Städte/Kürzel oder prüft direkte IANA-Zeitzonen (`Continent/City`).
pub fn resolve_iana_timezone(loc: &str) -> Option<String> {
    let trimmed = loc.trim();
    if trimmed.is_empty() {
        return None;
    }
    let low = trimmed.to_lowercase();
    let mapped = match low.as_str() {
        "utc" | "gmt" => Some("UTC"),
        "berlin" | "deutschland" | "germany" | "de" | "frankfurt" | "münchen" | "muenchen" => {
            Some("Europe/Berlin")
        }
        "wien" | "vienna" | "at" => Some("Europe/Vienna"),
        "zürich" | "zurich" | "zuerich" | "ch" => Some("Europe/Zurich"),
        "london" | "uk" => Some("Europe/London"),
        "paris" | "fr" => Some("Europe/Paris"),
        "new york" | "new_york" | "nyc" | "est" | "edt" => Some("America/New_York"),
        "san francisco" | "los angeles" | "la" | "sf" | "pst" | "pdt" => {
            Some("America/Los_Angeles")
        }
        "tokio" | "tokyo" | "japan" | "jp" => Some("Asia/Tokyo"),
        "singapur" | "singapore" | "sg" => Some("Asia/Singapore"),
        "sydney" | "au" => Some("Australia/Sydney"),
        _ => None,
    };
    if let Some(iana) = mapped {
        return Some(iana.to_string());
    }
    if trimmed.contains('/')
        && trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '_' | '-' | '+'))
    {
        return Some(trimmed.to_string());
    }
    None
}

/// Sicherer Recursive-Descent-Rechner für `+`, `-`, `*`, `/`, `%`, `^`, Klammern & unäres `-`.
pub fn eval_math_expr(expr: &str) -> Result<f64, String> {
    let clean = expr.replace(',', ".").replace('×', "*").replace('÷', "/");
    let bytes = clean.as_bytes();
    let mut pos = 0usize;
    let val = parse_expr(bytes, &mut pos)?;
    skip_ws(bytes, &mut pos);
    if pos != bytes.len() {
        return Err(format!(
            "Unerwartetes Zeichen ab Position {} in `{}`.",
            pos, expr
        ));
    }
    if !val.is_finite() {
        return Err("Ergebnis ist keine endliche Zahl.".to_string());
    }
    Ok(val)
}

fn skip_ws(b: &[u8], pos: &mut usize) {
    while *pos < b.len() && b[*pos].is_ascii_whitespace() {
        *pos += 1;
    }
}

fn parse_expr(b: &[u8], pos: &mut usize) -> Result<f64, String> {
    let mut lhs = parse_term(b, pos)?;
    loop {
        skip_ws(b, pos);
        if *pos >= b.len() {
            break;
        }
        match b[*pos] {
            b'+' => {
                *pos += 1;
                lhs += parse_term(b, pos)?;
            }
            b'-' => {
                *pos += 1;
                lhs -= parse_term(b, pos)?;
            }
            _ => break,
        }
    }
    Ok(lhs)
}

fn parse_term(b: &[u8], pos: &mut usize) -> Result<f64, String> {
    let mut lhs = parse_power(b, pos)?;
    loop {
        skip_ws(b, pos);
        if *pos >= b.len() {
            break;
        }
        match b[*pos] {
            b'*' => {
                *pos += 1;
                lhs *= parse_power(b, pos)?;
            }
            b'/' => {
                *pos += 1;
                let rhs = parse_power(b, pos)?;
                if rhs == 0.0 {
                    return Err("Division durch Null.".to_string());
                }
                lhs /= rhs;
            }
            b'%' => {
                *pos += 1;
                let rhs = parse_power(b, pos)?;
                if rhs == 0.0 {
                    return Err("Modulo durch Null.".to_string());
                }
                lhs %= rhs;
            }
            _ => break,
        }
    }
    Ok(lhs)
}

fn parse_power(b: &[u8], pos: &mut usize) -> Result<f64, String> {
    let base = parse_unary(b, pos)?;
    skip_ws(b, pos);
    if *pos < b.len() && b[*pos] == b'^' {
        *pos += 1;
        let exp = parse_power(b, pos)?;
        return Ok(base.powf(exp));
    }
    Ok(base)
}

fn parse_unary(b: &[u8], pos: &mut usize) -> Result<f64, String> {
    skip_ws(b, pos);
    if *pos < b.len() && b[*pos] == b'-' {
        *pos += 1;
        return Ok(-parse_unary(b, pos)?);
    }
    if *pos < b.len() && b[*pos] == b'+' {
        *pos += 1;
        return parse_unary(b, pos);
    }
    parse_primary(b, pos)
}

fn parse_primary(b: &[u8], pos: &mut usize) -> Result<f64, String> {
    skip_ws(b, pos);
    if *pos >= b.len() {
        return Err("Ausdruck unerwartet beendet.".to_string());
    }
    if b[*pos] == b'(' {
        *pos += 1;
        let inner = parse_expr(b, pos)?;
        skip_ws(b, pos);
        if *pos >= b.len() || b[*pos] != b')' {
            return Err("Schließende Klammer `)` fehlt.".to_string());
        }
        *pos += 1;
        return Ok(inner);
    }
    let start = *pos;
    let mut saw_dot = false;
    while *pos < b.len() && (b[*pos].is_ascii_digit() || (b[*pos] == b'.' && !saw_dot)) {
        if b[*pos] == b'.' {
            saw_dot = true;
        }
        *pos += 1;
    }
    if *pos == start {
        return Err("Zahl erwartet.".to_string());
    }
    let s = std::str::from_utf8(&b[start..*pos]).map_err(|_| "Ungültige Zahl.".to_string())?;
    s.parse::<f64>()
        .map_err(|_| format!("Ungültige Zahl: »{}«", s))
}

fn parse_value_and_unit(raw: &str) -> Option<(f64, String)> {
    let trimmed = raw.trim().replace(',', ".");
    let idx = trimmed
        .find(|c: char| !c.is_ascii_digit() && c != '.' && c != '-')
        .unwrap_or(trimmed.len());
    let num: f64 = trimmed[..idx].trim().parse().ok()?;
    let unit = trimmed[idx..].trim().to_lowercase();
    if unit.is_empty() {
        None
    } else {
        Some((num, unit))
    }
}

impl UnitCalcIntent {
    /// Parst `[ACTION:calc <dpi|aspect|bitrate|vat|math|tz> ...]`.
    pub fn parse_tool(cmd: &str) -> Option<Result<Self, String>> {
        let trimmed = cmd.trim();
        let lower = trimmed.to_lowercase();
        let rest = if lower == "calc" {
            return Some(Err(
                "Format: `calc dpi 210mm 300`, `calc aspect 1920x1080 target_w=1280`, `calc bitrate 25 12`, `calc vat 450 satz=19 netto`, `calc math (1920*1080)/1000`, `calc tz Tokyo`."
                    .to_string(),
            ));
        } else if lower.starts_with("calc ") {
            trimmed.get(5..)?.trim()
        } else {
            return None;
        };

        let mut parts = rest.splitn(2, char::is_whitespace);
        let sub = parts.next()?.trim().to_lowercase();
        let tail = parts.next().unwrap_or("").trim();

        match sub.as_str() {
            "dpi" | "ppi" => {
                let toks: Vec<&str> = tail.split_whitespace().collect();
                if toks.is_empty() {
                    return Some(Err("Format: `calc dpi 210mm 300`".to_string()));
                }
                let (val, unit) = match parse_value_and_unit(toks[0]) {
                    Some(v) => v,
                    None if toks.len() >= 2 => {
                        let Ok(num) = toks[0].replace(',', ".").parse::<f64>() else {
                            return Some(Err("Ungültiger Zahlenwert für DPI.".to_string()));
                        };
                        (num, toks[1].to_lowercase())
                    }
                    None => {
                        return Some(Err(
                            "Einheit fehlt (z. B. `210mm` oder `1920px`).".to_string()
                        ))
                    }
                };
                let dpi_tok = toks
                    .iter()
                    .rev()
                    .find(|t| t.trim_end_matches("dpi").parse::<f64>().is_ok() && *t != &toks[0]);
                let dpi = dpi_tok
                    .and_then(|t| t.trim_end_matches("dpi").parse::<f64>().ok())
                    .unwrap_or(300.0);
                if dpi <= 0.0 || !dpi.is_finite() {
                    return Some(Err("DPI muss > 0 sein.".to_string()));
                }
                Some(Ok(Self::Dpi {
                    value: val,
                    unit,
                    dpi,
                }))
            }
            "aspect" | "ratio" | "seitenverhaeltnis" => {
                let toks: Vec<&str> = tail.split_whitespace().collect();
                let dim_raw = toks.first().copied().unwrap_or("");
                let Some((w_str, h_str)) = dim_raw.split_once(['x', 'X', ':']) else {
                    return Some(Err(
                        "Format: `calc aspect 1920x1080 [target_w=1280]`".to_string()
                    ));
                };
                let (Ok(width), Ok(height)) = (w_str.parse::<u32>(), h_str.parse::<u32>()) else {
                    return Some(Err(
                        "Breite und Höhe müssen ganze Zahlen > 0 sein.".to_string()
                    ));
                };
                if width == 0 || height == 0 {
                    return Some(Err("Breite und Höhe müssen > 0 sein.".to_string()));
                }
                let mut target_w = None;
                let mut target_h = None;
                for t in toks.iter().skip(1) {
                    let low = t.to_lowercase();
                    if let Some(v) = low
                        .strip_prefix("target_w=")
                        .or_else(|| low.strip_prefix("w="))
                    {
                        target_w = v.parse::<u32>().ok().filter(|&x| x > 0);
                    } else if let Some(v) = low
                        .strip_prefix("target_h=")
                        .or_else(|| low.strip_prefix("h="))
                    {
                        target_h = v.parse::<u32>().ok().filter(|&x| x > 0);
                    }
                }
                Some(Ok(Self::Aspect {
                    width,
                    height,
                    target_w,
                    target_h,
                }))
            }
            "bitrate" | "video" => {
                let toks: Vec<&str> = tail.split_whitespace().collect();
                if toks.len() < 2 {
                    return Some(Err("Format: `calc bitrate <mbps> <minuten>`".to_string()));
                }
                let mbps = toks[0]
                    .replace(',', ".")
                    .trim_end_matches("mbps")
                    .parse::<f64>();
                let minutes = toks[1]
                    .replace(',', ".")
                    .trim_end_matches("min")
                    .parse::<f64>();
                match (mbps, minutes) {
                    (Ok(m), Ok(t)) if m > 0.0 && t > 0.0 => Some(Ok(Self::Bitrate {
                        mbps: m,
                        minutes: t,
                    })),
                    _ => Some(Err(
                        "Bitrate (Mbps) und Dauer (Minuten) müssen > 0 sein.".to_string()
                    )),
                }
            }
            "vat" | "mwst" | "steuer" => {
                let toks: Vec<&str> = tail.split_whitespace().collect();
                let Some(amount) = toks
                    .first()
                    .and_then(|s| s.replace(',', ".").parse::<f64>().ok())
                else {
                    return Some(Err(
                        "Format: `calc vat <betrag> [satz=19] [brutto|netto]`".to_string()
                    ));
                };
                let mut rate = 19.0f64;
                let mut from_gross = false;
                for t in toks.iter().skip(1) {
                    let low = t.to_lowercase();
                    if let Some(r) = low
                        .strip_prefix("satz=")
                        .or_else(|| low.strip_prefix("rate="))
                    {
                        if let Ok(parsed) = r.trim_end_matches('%').replace(',', ".").parse::<f64>()
                        {
                            rate = parsed.clamp(0.0, 100.0);
                        }
                    } else if low == "brutto" || low == "gross" {
                        from_gross = true;
                    } else if low == "netto" || low == "net" {
                        from_gross = false;
                    } else if let Ok(parsed) =
                        low.trim_end_matches('%').replace(',', ".").parse::<f64>()
                    {
                        rate = parsed.clamp(0.0, 100.0);
                    }
                }
                Some(Ok(Self::Vat {
                    amount,
                    rate,
                    from_gross,
                }))
            }
            "math" | "rechne" => {
                if tail.is_empty() {
                    Some(Err("Mathematischer Ausdruck fehlt.".to_string()))
                } else {
                    Some(Ok(Self::Math {
                        expr: tail.to_string(),
                    }))
                }
            }
            "tz" | "time" | "zeit" | "zeitzone" => {
                if tail.is_empty() {
                    Some(Err(
                        "Ort oder Zeitzone fehlt (z. B. `calc tz Tokyo`).".to_string()
                    ))
                } else {
                    Some(Ok(Self::Timezone {
                        location: tail.to_string(),
                    }))
                }
            }
            _ => Some(Ok(Self::Math {
                expr: rest.to_string(),
            })),
        }
    }
}

/// Führt `UnitCalcIntent` deterministisch aus.
pub fn execute_unit_calc_intent(intent: &UnitCalcIntent) -> Result<String, String> {
    match intent {
        UnitCalcIntent::Dpi { value, unit, dpi } => match unit.as_str() {
            "px" => {
                let inches = value / dpi;
                let mm = inches * 25.4;
                Ok(format!(
                    "📐 **{:.0} px @ {:.0} DPI** = **{:.2} mm** ({:.2} cm · {:.3} in)",
                    value,
                    dpi,
                    mm,
                    mm / 10.0,
                    inches
                ))
            }
            "mm" => {
                let inches = value / 25.4;
                let px = inches * dpi;
                Ok(format!(
                    "📐 **{:.2} mm @ {:.0} DPI** = **{:.0} px** ({:.3} in)",
                    value, dpi, px, inches
                ))
            }
            "cm" => {
                let inches = (value * 10.0) / 25.4;
                let px = inches * dpi;
                Ok(format!(
                    "📐 **{:.2} cm @ {:.0} DPI** = **{:.0} px** ({:.1} mm)",
                    value,
                    dpi,
                    px,
                    value * 10.0
                ))
            }
            "in" | "inch" | "zoll" => {
                let px = value * dpi;
                let mm = value * 25.4;
                Ok(format!(
                    "📐 **{:.2} in @ {:.0} DPI** = **{:.0} px** ({:.2} mm)",
                    value, dpi, px, mm
                ))
            }
            _ => Err(format!(
                "Unbekannte Einheit »{}« (erlaubt: px, mm, cm, in).",
                unit
            )),
        },
        UnitCalcIntent::Aspect {
            width,
            height,
            target_w,
            target_h,
        } => {
            let g = gcd_u32(*width, *height);
            let rw = width / g;
            let rh = height / g;
            let mut extra = String::new();
            if let Some(tw) = target_w {
                let nh = ((*tw as f64) * (*height as f64) / (*width as f64)).round() as u32;
                extra = format!("\n- Skaliert auf Breite {} px → **{} × {} px**", tw, tw, nh);
            } else if let Some(th) = target_h {
                let nw = ((*th as f64) * (*width as f64) / (*height as f64)).round() as u32;
                extra = format!("\n- Skaliert auf Höhe {} px → **{} × {} px**", th, nw, th);
            }
            Ok(format!(
                "📐 **Seitenverhältnis von {} × {} px:** **{}:{}** (Faktor {:.4}){}",
                width,
                height,
                rw,
                rh,
                (*width as f64) / (*height as f64),
                extra
            ))
        }
        UnitCalcIntent::Bitrate { mbps, minutes } => {
            let secs = minutes * 60.0;
            let mbytes = (mbps * secs) / 8.0;
            let gbytes = mbytes / 1024.0;
            Ok(format!(
                "🎞️ **{:.1} Mbps über {:.1} Min:** **{:.1} MB** (**{:.2} GB**)",
                mbps, minutes, mbytes, gbytes
            ))
        }
        UnitCalcIntent::Vat {
            amount,
            rate,
            from_gross,
        } => {
            let factor = 1.0 + rate / 100.0;
            if *from_gross {
                let net = amount / factor;
                let tax = amount - net;
                Ok(format!(
                    "💶 **Aus Brutto {:.2} € ({:.1} % MwSt):** Netto **{:.2} €** · MwSt **{:.2} €**",
                    amount, rate, net, tax
                ))
            } else {
                let tax = amount * (rate / 100.0);
                let gross = amount + tax;
                Ok(format!(
                    "💶 **Auf Netto {:.2} € (+{:.1} % MwSt):** Brutto **{:.2} €** · MwSt **{:.2} €**",
                    amount, rate, gross, tax
                ))
            }
        }
        UnitCalcIntent::Math { expr } => {
            let res = eval_math_expr(expr)?;
            let formatted = if (res.fract()).abs() < 1e-9 && res.abs() < 1e15 {
                format!("{:.0}", res)
            } else {
                format!("{:.6}", res)
                    .trim_end_matches('0')
                    .trim_end_matches('.')
                    .to_string()
            };
            Ok(format!("🧮 `{}` = **{}**", expr.trim(), formatted))
        }
        UnitCalcIntent::Timezone { location } => {
            let iana = resolve_iana_timezone(location).ok_or_else(|| {
                format!(
                    "Unbekannte Zeitzone »{}« (z. B. Berlin, London, New York, Tokyo, UTC oder `Europe/Berlin`).",
                    location
                )
            })?;
            let out = Command::new("date")
                .env("TZ", &iana)
                .arg("+%Y-%m-%d %H:%M %Z")
                .output()
                .map_err(|e| format!("`date` Fehler: {}", e))?;
            if !out.status.success() {
                return Err(format!(
                    "Zeitzone `{}` konnte nicht abgefragt werden.",
                    iana
                ));
            }
            Ok(format!(
                "🌍 **Aktuelle Zeit ({}):** {}",
                iana,
                String::from_utf8_lossy(&out.stdout).trim()
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dpi_aspect_bitrate_vat_and_math_are_exact() {
        let dpi_out = execute_unit_calc_intent(&UnitCalcIntent::Dpi {
            value: 25.4,
            unit: "mm".into(),
            dpi: 300.0,
        })
        .unwrap();
        assert!(dpi_out.contains("300 px"));

        let aspect = execute_unit_calc_intent(&UnitCalcIntent::Aspect {
            width: 1920,
            height: 1080,
            target_w: Some(1280),
            target_h: None,
        })
        .unwrap();
        assert!(aspect.contains("16:9"));
        assert!(aspect.contains("1280 × 720 px"));

        let vat = execute_unit_calc_intent(&UnitCalcIntent::Vat {
            amount: 100.0,
            rate: 19.0,
            from_gross: false,
        })
        .unwrap();
        assert!(vat.contains("119.00"));

        assert!((eval_math_expr("2 + 3 * (4 + 1)^2").unwrap() - 77.0).abs() < 1e-9);
        assert!(eval_math_expr("10 / 0").is_err());
    }
}
