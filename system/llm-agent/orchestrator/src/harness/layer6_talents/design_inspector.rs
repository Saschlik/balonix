//! Mediengestalter- & Farb-/Metadaten-Toolkit (`design_inspector`)
//!
//! - Exakter WCAG 2.1 Kontrast-Check (pure Rust, 0 ms)
//! - EXIF/Kamera/GPS-Metadaten lesen & sicher strippen (non-clobbering, Landlock)
//! - Installierte System-Schriften durchsuchen (`fc-list`)
//! - Favicon-/App-Icon-Set aus einer Quelldatei exportieren (`magick`)

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::media_tools::non_clobbering_output_path;
use crate::harness::layer5_safety::landlock::{confine_command, LandlockProfile};
use crate::harness::layer5_safety::SafetyCage;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DesignInspectorIntent {
    Contrast { fg_hex: String, bg_hex: String },
    Exif { path: String },
    StripMetadata { path: String },
    Fonts { filter: Option<String> },
    Favicons { path: String },
}

/// Parst `#RGB` oder `#RRGGBB` in `(r, g, b)`.
pub fn parse_hex_rgb(raw: &str) -> Option<(u8, u8, u8)> {
    let clean = raw.trim().trim_start_matches('#');
    if clean.len() == 3 && clean.chars().all(|c| c.is_ascii_hexdigit()) {
        let r = u8::from_str_radix(&clean[0..1], 16).ok()? * 17;
        let g = u8::from_str_radix(&clean[1..2], 16).ok()? * 17;
        let b = u8::from_str_radix(&clean[2..3], 16).ok()? * 17;
        return Some((r, g, b));
    }
    if clean.len() == 6 && clean.chars().all(|c| c.is_ascii_hexdigit()) {
        let r = u8::from_str_radix(&clean[0..2], 16).ok()?;
        let g = u8::from_str_radix(&clean[2..4], 16).ok()?;
        let b = u8::from_str_radix(&clean[4..6], 16).ok()?;
        return Some((r, g, b));
    }
    None
}

fn srgb_channel_luminance(c: u8) -> f64 {
    let s = f64::from(c) / 255.0;
    if s <= 0.03928 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

/// Berechnet das exakte WCAG 2.1 Kontrastverhältnis (`1.0` bis `21.0`).
pub fn wcag_contrast_ratio(fg: (u8, u8, u8), bg: (u8, u8, u8)) -> f64 {
    let l_fg = 0.2126 * srgb_channel_luminance(fg.0)
        + 0.7152 * srgb_channel_luminance(fg.1)
        + 0.0722 * srgb_channel_luminance(fg.2);
    let l_bg = 0.2126 * srgb_channel_luminance(bg.0)
        + 0.7152 * srgb_channel_luminance(bg.1)
        + 0.0722 * srgb_channel_luminance(bg.2);
    let (l1, l2) = if l_fg >= l_bg {
        (l_fg, l_bg)
    } else {
        (l_bg, l_fg)
    };
    (l1 + 0.05) / (l2 + 0.05)
}

/// Parst eindeutige, sortierte Schriftfamilien aus `fc-list : family`.
pub fn parse_fc_list_families(stdout: &str, filter: Option<&str>) -> Vec<String> {
    let f_low = filter.map(|s| s.trim().to_lowercase()).unwrap_or_default();
    let mut set = BTreeSet::new();
    for line in stdout.lines() {
        for fam in line.split(',') {
            let trimmed = fam.trim();
            if trimmed.is_empty() {
                continue;
            }
            if f_low.is_empty() || trimmed.to_lowercase().contains(&f_low) {
                set.insert(trimmed.to_string());
            }
        }
    }
    set.into_iter().take(40).collect()
}

impl DesignInspectorIntent {
    /// Parst `[ACTION:design <contrast|exif|strip|fonts|favicons> ...]`.
    pub fn parse_tool(cmd: &str) -> Option<Result<Self, String>> {
        let trimmed = cmd.trim();
        let lower = trimmed.to_lowercase();
        let rest = if lower == "design" {
            return Some(Err(
                "Format: `design contrast #192436 #FFFFFF`, `design exif <bild>`, `design strip <bild>`, `design fonts [filter]`, `design favicons <logo.png>`."
                    .to_string(),
            ));
        } else if lower.starts_with("design ") {
            trimmed.get(7..)?.trim()
        } else {
            return None;
        };

        let mut parts = rest.splitn(2, char::is_whitespace);
        let sub = parts.next()?.trim().to_lowercase();
        let tail = parts.next().unwrap_or("").trim();

        match sub.as_str() {
            "contrast" | "kontrast" | "wcag" => {
                let hexes: Vec<&str> = tail
                    .split(|c: char| c.is_whitespace() || c == '/' || c == ',')
                    .map(str::trim)
                    .filter(|s| {
                        !s.is_empty() && !matches!(s.to_lowercase().as_str(), "auf" | "on" | "vs")
                    })
                    .collect();
                if hexes.len() < 2 {
                    return Some(Err("Format: `design contrast #192436 #FFFFFF`".to_string()));
                }
                Some(Ok(Self::Contrast {
                    fg_hex: hexes[0].to_string(),
                    bg_hex: hexes[1].to_string(),
                }))
            }
            "exif" | "meta" | "metadata" => {
                if tail.is_empty() {
                    Some(Err(
                        "Bitte Bildpfad angeben: `design exif <bild>`.".to_string()
                    ))
                } else {
                    Some(Ok(Self::Exif {
                        path: tail.to_string(),
                    }))
                }
            }
            "strip" | "clean" | "bereinigen" => {
                if tail.is_empty() {
                    Some(Err(
                        "Bitte Bildpfad angeben: `design strip <bild>`.".to_string()
                    ))
                } else {
                    Some(Ok(Self::StripMetadata {
                        path: tail.to_string(),
                    }))
                }
            }
            "fonts" | "font" | "schriften" | "schrift" => Some(Ok(Self::Fonts {
                filter: (!tail.is_empty()).then(|| tail.to_string()),
            })),
            "favicons" | "favicon" | "icons" => {
                if tail.is_empty() {
                    Some(Err(
                        "Bitte Logo-Pfad angeben: `design favicons <logo.png>`.".to_string(),
                    ))
                } else {
                    Some(Ok(Self::Favicons {
                        path: tail.to_string(),
                    }))
                }
            }
            _ => Some(Err(format!(
                "Unbekannte Design-Aktion »{}« (erlaubt: contrast, exif, strip, fonts, favicons).",
                sub
            ))),
        }
    }
}

/// Führt `DesignInspectorIntent` aus.
pub fn execute_design_inspector_intent(
    home_dir: &str,
    intent: &DesignInspectorIntent,
) -> Result<String, String> {
    match intent {
        DesignInspectorIntent::Contrast { fg_hex, bg_hex } => {
            let fg = parse_hex_rgb(fg_hex).ok_or_else(|| {
                format!(
                    "Ungültige Vordergrundfarbe »{}« (erwartet `#RRGGBB`).",
                    fg_hex
                )
            })?;
            let bg = parse_hex_rgb(bg_hex).ok_or_else(|| {
                format!(
                    "Ungültige Hintergrundfarbe »{}« (erwartet `#RRGGBB`).",
                    bg_hex
                )
            })?;
            let ratio = wcag_contrast_ratio(fg, bg);
            let aa_norm = if ratio >= 4.5 { "✅ PASS" } else { "❌ FAIL" };
            let aa_large = if ratio >= 3.0 { "✅ PASS" } else { "❌ FAIL" };
            let aaa_norm = if ratio >= 7.0 {
                "✅ PASS"
            } else {
                "⚠️ FAIL"
            };
            let tip = if ratio < 4.5 {
                "\n💡 Tipp: Für Fließtext (AA ≥ 4.5:1) Vordergrund weiter abdunkeln bzw. Hintergrund aufhellen."
            } else {
                ""
            };
            Ok(format!(
                "🎨 **WCAG 2.1 Kontrast-Check (`#{:02X}{:02X}{:02X}` auf `#{:02X}{:02X}{:02X}`):**\n\
                 - Kontrastverhältnis: **{:.2}:1**\n\
                 - AA Normaltext (≥ 4.5): {}\n\
                 - AA Großer Text / UI (≥ 3.0): {}\n\
                 - AAA Normaltext (≥ 7.0): {}{}",
                fg.0, fg.1, fg.2, bg.0, bg.1, bg.2, ratio, aa_norm, aa_large, aaa_norm, tip
            ))
        }
        DesignInspectorIntent::Exif { path } => {
            let safe_in = SafetyCage::resolve_safe_user_path(home_dir, path, true)?;
            if !safe_in.is_file() {
                return Err("Bildpfad ist keine reguläre Datei.".to_string());
            }
            let workdir = safe_in
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| PathBuf::from("/tmp"));

            let exiftool = crate::harness::resolve_system_bin("exiftool");
            let out = if Path::new(&exiftool).exists() {
                let mut cmd = Command::new(&exiftool);
                cmd.arg(safe_in.to_string_lossy().as_ref());
                let profile = LandlockProfile {
                    workdir,
                    extra_ro: Vec::new(),
                    extra_rw: Vec::new(),
                    deny_git_hooks: true,
                };
                confine_command(&mut cmd, &profile);
                cmd.output()
                    .map_err(|e| format!("`exiftool` Fehler: {}", e))?
            } else {
                let magick = crate::harness::resolve_system_bin("magick");
                let mut cmd = Command::new(&magick);
                cmd.args([
                    "identify",
                    "-format",
                    "%wx%h %m (%[colorspace])\n%[EXIF:*]",
                    safe_in.to_string_lossy().as_ref(),
                ]);
                let profile = LandlockProfile {
                    workdir,
                    extra_ro: Vec::new(),
                    extra_rw: Vec::new(),
                    deny_git_hooks: true,
                };
                confine_command(&mut cmd, &profile);
                cmd.output()
                    .map_err(|e| format!("`magick` Fehler: {}", e))?
            };
            if !out.status.success() {
                return Err("Metadaten konnten nicht ausgelesen werden.".to_string());
            }
            let body: Vec<&str> = std::str::from_utf8(&out.stdout)
                .unwrap_or_default()
                .lines()
                .filter(|l| !l.trim().is_empty())
                .take(25)
                .collect();
            if body.is_empty() {
                return Ok(format!(
                    "📷 **`{}`:** Keine EXIF-/GPS-Metadaten enthalten.",
                    safe_in.display()
                ));
            }
            Ok(format!(
                "📷 **Metadaten (`{}`):**\n```\n{}\n```",
                safe_in.display(),
                body.join("\n")
            ))
        }
        DesignInspectorIntent::StripMetadata { path } => {
            let safe_in = SafetyCage::resolve_safe_user_path(home_dir, path, true)?;
            if !safe_in.is_file() {
                return Err("Bildpfad ist keine reguläre Datei.".to_string());
            }
            let parent = safe_in
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| PathBuf::from(home_dir));
            let stem = safe_in
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "image".to_string());
            let ext = safe_in
                .extension()
                .map(|e| e.to_string_lossy().to_lowercase())
                .unwrap_or_else(|| "png".to_string());
            let out_path =
                non_clobbering_output_path(&parent.join(format!("{}_clean.{}", stem, ext)), &ext);
            let magick = crate::harness::resolve_system_bin("magick");
            let mut cmd = Command::new(&magick);
            cmd.args([
                safe_in.to_string_lossy().as_ref(),
                "-strip",
                out_path.to_string_lossy().as_ref(),
            ]);
            let profile = LandlockProfile {
                workdir: parent,
                extra_ro: Vec::new(),
                extra_rw: Vec::new(),
                deny_git_hooks: true,
            };
            confine_command(&mut cmd, &profile);
            let out = cmd
                .output()
                .map_err(|e| format!("`magick` Fehler: {}", e))?;
            if !out.status.success() {
                return Err("EXIF-Bereinigung mit `magick -strip` fehlgeschlagen.".to_string());
            }
            Ok(format!(
                "✓ 🛡️ Alle EXIF-/GPS-Metadaten entfernt → **{}** (Original unverändert).",
                out_path.display()
            ))
        }
        DesignInspectorIntent::Fonts { filter } => {
            let fc_list = crate::harness::resolve_system_bin("fc-list");
            let out = Command::new(&fc_list)
                .args([":", "family"])
                .output()
                .map_err(|e| format!("`fc-list` Fehler: {}", e))?;
            if !out.status.success() {
                return Err("Schriften konnten nicht über `fc-list` abgefragt werden.".to_string());
            }
            let families =
                parse_fc_list_families(&String::from_utf8_lossy(&out.stdout), filter.as_deref());
            if families.is_empty() {
                return Ok("🔤 Keine passenden installierten Schriften gefunden.".to_string());
            }
            Ok(format!(
                "🔤 **Installierte Schriften ({} Treffer{}):**\n{}",
                families.len(),
                filter
                    .as_deref()
                    .map(|f| format!(" für »{}«", f))
                    .unwrap_or_default(),
                families.join(" · ")
            ))
        }
        DesignInspectorIntent::Favicons { path } => {
            let safe_in = SafetyCage::resolve_safe_user_path(home_dir, path, true)?;
            if !safe_in.is_file() {
                return Err("Logo-Datei nicht gefunden.".to_string());
            }
            let parent = safe_in
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| PathBuf::from(home_dir));
            let stem = safe_in
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "logo".to_string());
            let mut out_dir = parent.join(format!("{}_favicons", stem));
            if out_dir.exists() {
                out_dir = parent.join(format!("{}_favicons_{}", stem, std::process::id()));
            }
            fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;

            let magick = crate::harness::resolve_system_bin("magick");
            let sizes = [16u32, 32, 48, 180, 192, 512];
            let mut created = 0usize;
            for sz in sizes {
                let target = out_dir.join(format!("icon-{}x{}.png", sz, sz));
                let mut cmd = Command::new(&magick);
                cmd.args([
                    safe_in.to_string_lossy().as_ref(),
                    "-background",
                    "none",
                    "-resize",
                    &format!("{}x{}", sz, sz),
                    target.to_string_lossy().as_ref(),
                ]);
                let profile = LandlockProfile {
                    workdir: out_dir.clone(),
                    extra_ro: vec![parent.clone()],
                    extra_rw: Vec::new(),
                    deny_git_hooks: true,
                };
                confine_command(&mut cmd, &profile);
                if cmd.output().map(|o| o.status.success()).unwrap_or(false) {
                    created += 1;
                }
            }
            if created == 0 {
                return Err("Favicon-Export mit `magick` fehlgeschlagen.".to_string());
            }
            Ok(format!(
                "✓ 🎯 **{} Icon-Größen** (16–512 px) exportiert nach **{}**.",
                created,
                out_dir.display()
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wcag_contrast_and_hex_parsing_are_exact() {
        assert_eq!(parse_hex_rgb("#fff"), Some((255, 255, 255)));
        assert_eq!(parse_hex_rgb("#192436"), Some((25, 36, 54)));
        assert!(parse_hex_rgb("not-a-hex").is_none());

        let bw = wcag_contrast_ratio((0, 0, 0), (255, 255, 255));
        assert!((bw - 21.0).abs() < 0.01);

        let same = wcag_contrast_ratio((100, 120, 140), (100, 120, 140));
        assert!((same - 1.0).abs() < 0.001);
    }

    #[test]
    fn parses_design_inspector_intents_and_fonts() {
        assert_eq!(
            DesignInspectorIntent::parse_tool("design contrast #192436 auf #FFFFFF")
                .unwrap()
                .unwrap(),
            DesignInspectorIntent::Contrast {
                fg_hex: "#192436".into(),
                bg_hex: "#FFFFFF".into(),
            }
        );
        assert_eq!(
            DesignInspectorIntent::parse_tool("design fonts mono")
                .unwrap()
                .unwrap(),
            DesignInspectorIntent::Fonts {
                filter: Some("mono".into()),
            }
        );
        let fams = parse_fc_list_families(
            "JetBrains Mono,JetBrains Mono NL\nInter\nJetBrains Mono\n",
            Some("mono"),
        );
        assert_eq!(fams, vec!["JetBrains Mono", "JetBrains Mono NL"]);
    }
}
