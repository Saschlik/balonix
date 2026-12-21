//! Lautstaerke-Parsing (aus mod.rs extrahiert, R-01).

pub(super) fn parse_volume_fraction(q: &str) -> Option<u32> {
    for part in q.split_whitespace() {
        let clean = part.trim_matches(|c: char| !c.is_ascii_digit() && c != '/');
        if let Some(slash_idx) = clean.find('/') {
            let n_s = &clean[..slash_idx];
            let d_s = &clean[slash_idx + 1..];
            if let (Ok(n), Ok(d)) = (n_s.parse::<f64>(), d_s.parse::<f64>()) {
                if d > 0.0 && n >= 0.0 && n <= d {
                    return Some(((n / d) * 100.0).round() as u32);
                }
            }
        }
    }
    None
}

pub(super) fn parse_volume_number(q: &str) -> Option<u32> {
    for token in q.split(|c: char| !c.is_ascii_digit()) {
        if !token.is_empty() {
            if let Ok(num) = token.parse::<u32>() {
                if num <= 100 {
                    return Some(num);
                }
            }
        }
    }
    None
}
