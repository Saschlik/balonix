//! PDF- & Dokumenten-Werkstatt (`pdf_studio`)
//!
//! Bietet sichere PDF-Operationen (Merge, Split, Kompression, Offline-OCR)
//! über lokale FOSS-Werkzeuge (`pdfunite`/`qpdf`/`pdfseparate`/`gs`/`magick`/`tesseract`),
//! vollständig über `SafetyCage`, Landlock und non-clobbering Ausgabepfade abgesichert.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::media_tools::non_clobbering_output_path;
use crate::harness::layer5_safety::landlock::{confine_command, LandlockProfile};
use crate::harness::layer5_safety::SafetyCage;
use crate::i18n::{t, t_args};

const MAX_PDF_SPLIT_PAGES: u32 = 500;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PdfStudioIntent {
    Merge {
        inputs: Vec<String>,
        output_name: String,
    },
    Split {
        input_path: String,
        start_page: u32,
        end_page: u32,
    },
    Compress {
        input_path: String,
        quality: String,
    },
    Ocr {
        input_path: String,
        lang: String,
    },
}

/// Parst 1-basierte Seitenbereiche (`"2-5"` oder `"3"`).
pub fn parse_page_range(raw: &str) -> Result<(u32, u32), String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Seitenbereich darf nicht leer sein (z. B. `2-5` oder `3`).".to_string());
    }
    if let Some((a_raw, b_raw)) = trimmed.split_once('-') {
        let start = a_raw
            .trim()
            .parse::<u32>()
            .map_err(|_| t_args("pdf.invalid.first_page", &[("value", a_raw.trim())]))?;
        let end = b_raw
            .trim()
            .parse::<u32>()
            .map_err(|_| t_args("pdf.invalid.last_page", &[("value", b_raw.trim())]))?;
        if start < 1 || end < start {
            return Err(t("pdf.invalid.range"));
        }
        if (end - start + 1) > MAX_PDF_SPLIT_PAGES {
            return Err(format!(
                "Maximal {} Seiten pro Teil-Export erlaubt.",
                MAX_PDF_SPLIT_PAGES
            ));
        }
        Ok((start, end))
    } else {
        let single = trimmed
            .parse::<u32>()
            .map_err(|_| t_args("pdf.invalid.page_number", &[("value", trimmed)]))?;
        if single < 1 {
            return Err("Seitenzahl muss >= 1 sein.".to_string());
        }
        Ok((single, single))
    }
}

impl PdfStudioIntent {
    /// Parst `[ACTION:pdf <merge|split|compress|ocr> ...]`.
    pub fn parse_tool(cmd: &str) -> Option<Result<Self, String>> {
        let trimmed = cmd.trim();
        let lower = trimmed.to_lowercase();
        let rest = if lower == "pdf" {
            return Some(Err(
                "Format: `pdf merge a.pdf; b.pdf | out.pdf`, `pdf split in.pdf | 2-5`, `pdf compress in.pdf [ebook]`, `pdf ocr scan.png [lang=deu+eng]`."
                    .to_string(),
            ));
        } else if lower.starts_with("pdf ") {
            trimmed.get(4..)?.trim()
        } else {
            return None;
        };

        let mut parts = rest.splitn(2, char::is_whitespace);
        let sub = parts.next()?.trim().to_lowercase();
        let tail = parts.next().unwrap_or("").trim();

        match sub.as_str() {
            "merge" | "combine" | "zusammen" => {
                let Some((in_raw, out_raw)) = tail.split_once('|') else {
                    return Some(Err(
                        "Format: `pdf merge a.pdf; b.pdf | ausgabe.pdf`".to_string()
                    ));
                };
                let inputs: Vec<String> = in_raw
                    .split(';')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect();
                let output_name = out_raw.trim().to_string();
                if inputs.len() < 2 || output_name.is_empty() {
                    return Some(Err(t("pdf.merge.needs_two")));
                }
                Some(Ok(Self::Merge {
                    inputs,
                    output_name,
                }))
            }
            "split" | "extract" | "teilen" => {
                let Some((in_raw, range_raw)) = tail.split_once('|') else {
                    return Some(Err("Format: `pdf split datei.pdf | 2-5`".to_string()));
                };
                let input_path = in_raw.trim().to_string();
                if input_path.is_empty() {
                    return Some(Err("Eingabe-PDF fehlt.".to_string()));
                }
                match parse_page_range(range_raw) {
                    Ok((start_page, end_page)) => Some(Ok(Self::Split {
                        input_path,
                        start_page,
                        end_page,
                    })),
                    Err(e) => Some(Err(e)),
                }
            }
            "compress" | "shrink" | "komprimieren" => {
                if tail.is_empty() {
                    return Some(Err(
                        "Format: `pdf compress datei.pdf [screen|ebook|printer]`".to_string(),
                    ));
                }
                let mut segs = tail.split_whitespace();
                let input_path = segs.next().unwrap_or("").to_string();
                let q_raw = segs.next().unwrap_or("ebook").to_lowercase();
                let quality = match q_raw.as_str() {
                    "screen" | "klein" | "email" => "screen",
                    "printer" | "hoch" | "print" => "printer",
                    _ => "ebook",
                }
                .to_string();
                Some(Ok(Self::Compress {
                    input_path,
                    quality,
                }))
            }
            "ocr" | "text" => {
                if tail.is_empty() {
                    return Some(Err("Format: `pdf ocr datei.png [lang=deu+eng]`".to_string()));
                }
                let mut lang = "deu+eng".to_string();
                let mut path_tokens = Vec::new();
                for tok in tail.split_whitespace() {
                    let low_tok = tok.to_lowercase();
                    if let Some(l) = low_tok.strip_prefix("lang=") {
                        let clean: String = l
                            .chars()
                            .filter(|c| c.is_ascii_alphanumeric() || *c == '+' || *c == '_')
                            .collect();
                        if !clean.is_empty() {
                            lang = clean;
                        }
                    } else {
                        path_tokens.push(tok);
                    }
                }
                let input_path = path_tokens.join(" ");
                if input_path.is_empty() {
                    return Some(Err(t("pdf.ocr.missing_input")));
                }
                Some(Ok(Self::Ocr { input_path, lang }))
            }
            _ => Some(Err(format!(
                "Unbekannte PDF-Aktion »{}« (erlaubt: merge, split, compress, ocr).",
                sub
            ))),
        }
    }
}

fn tool_exists(bin_name: &str) -> Option<String> {
    let resolved = crate::harness::resolve_system_bin(bin_name);
    if Path::new(&resolved).exists() {
        Some(resolved)
    } else {
        None
    }
}

fn sanitize_pdf_output(parent: &Path, raw_name: &str) -> PathBuf {
    let base_name = Path::new(raw_name)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "merged.pdf".to_string());
    let with_ext = if base_name.to_lowercase().ends_with(".pdf") {
        base_name
    } else {
        format!("{}.pdf", base_name)
    };
    let candidate = parent.join(&with_ext);
    non_clobbering_output_path(&candidate, "pdf")
}

/// Führt eine `PdfStudioIntent`-Operation sicher und non-clobbering aus.
pub fn execute_pdf_studio_intent(
    home_dir: &str,
    intent: &PdfStudioIntent,
) -> Result<String, String> {
    match intent {
        PdfStudioIntent::Merge {
            inputs,
            output_name,
        } => {
            let mut safe_inputs = Vec::with_capacity(inputs.len());
            for raw in inputs {
                let p = SafetyCage::resolve_safe_user_path(home_dir, raw, true)?;
                if !p.is_file() {
                    return Err(format!("Eingabedatei nicht gefunden: {}", raw));
                }
                safe_inputs.push(p);
            }
            let first_parent = safe_inputs[0]
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| PathBuf::from(home_dir));
            let out_path = sanitize_pdf_output(&first_parent, output_name);
            let extra_ro: Vec<PathBuf> = safe_inputs
                .iter()
                .filter_map(|p| p.parent().map(Path::to_path_buf))
                .collect();

            if let Some(pdfunite) = tool_exists("pdfunite") {
                let mut cmd = Command::new(&pdfunite);
                for p in &safe_inputs {
                    cmd.arg(p.to_string_lossy().as_ref());
                }
                cmd.arg(out_path.to_string_lossy().as_ref());
                let profile = LandlockProfile {
                    workdir: first_parent,
                    extra_ro,
                    extra_rw: Vec::new(),
                    deny_git_hooks: true,
                };
                confine_command(&mut cmd, &profile);
                let out = cmd
                    .output()
                    .map_err(|e| format!("`pdfunite` Fehler: {}", e))?;
                if !out.status.success() {
                    return Err(t("pdf.merge.pdfunite_failed"));
                }
            } else if let Some(qpdf) = tool_exists("qpdf") {
                let mut cmd = Command::new(&qpdf);
                cmd.args(["--empty", "--pages"]);
                for p in &safe_inputs {
                    cmd.arg(p.to_string_lossy().as_ref());
                }
                cmd.args(["--", out_path.to_string_lossy().as_ref()]);
                let profile = LandlockProfile {
                    workdir: first_parent,
                    extra_ro,
                    extra_rw: Vec::new(),
                    deny_git_hooks: true,
                };
                confine_command(&mut cmd, &profile);
                let out = cmd.output().map_err(|e| format!("`qpdf` Fehler: {}", e))?;
                if !out.status.success() {
                    return Err(t("pdf.merge.qpdf_failed"));
                }
            } else {
                return Err("Weder `pdfunite` noch `qpdf` ist installiert.".to_string());
            }

            Ok(t_args(
                "pdf.merge.done",
                &[
                    ("count", &safe_inputs.len().to_string()),
                    ("output", &out_path.display().to_string()),
                ],
            ))
        }
        PdfStudioIntent::Split {
            input_path,
            start_page,
            end_page,
        } => {
            let safe_in = SafetyCage::resolve_safe_user_path(home_dir, input_path, true)?;
            if !safe_in.is_file() {
                return Err(t("pdf.input.not_regular"));
            }
            let parent = safe_in
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| PathBuf::from(home_dir));
            let stem = safe_in
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "doc".to_string());
            let out_path = non_clobbering_output_path(
                &parent.join(format!("{}_p{}-{}.pdf", stem, start_page, end_page)),
                "pdf",
            );

            if let Some(qpdf) = tool_exists("qpdf") {
                let mut cmd = Command::new(&qpdf);
                cmd.args([
                    safe_in.to_string_lossy().as_ref(),
                    "--pages",
                    ".",
                    &format!("{}-{}", start_page, end_page),
                    "--",
                    out_path.to_string_lossy().as_ref(),
                ]);
                let profile = LandlockProfile {
                    workdir: parent,
                    extra_ro: Vec::new(),
                    extra_rw: Vec::new(),
                    deny_git_hooks: true,
                };
                confine_command(&mut cmd, &profile);
                let out = cmd.output().map_err(|e| format!("`qpdf` Fehler: {}", e))?;
                if !out.status.success() {
                    return Err("PDF-Seitenextraktion (`qpdf`) fehlgeschlagen.".to_string());
                }
            } else if let (Some(pdfsep), Some(pdfunite)) =
                (tool_exists("pdfseparate"), tool_exists("pdfunite"))
            {
                let tmp_dir =
                    std::env::temp_dir().join(format!("balonix-pdfsplit-{}", std::process::id()));
                let _ = fs::remove_dir_all(&tmp_dir);
                fs::create_dir_all(&tmp_dir).map_err(|e| e.to_string())?;
                let pattern = tmp_dir.join("page-%04d.pdf");
                let status = Command::new(&pdfsep)
                    .args([
                        "-f",
                        &start_page.to_string(),
                        "-l",
                        &end_page.to_string(),
                        safe_in.to_string_lossy().as_ref(),
                        pattern.to_string_lossy().as_ref(),
                    ])
                    .output()
                    .map_err(|e| format!("`pdfseparate` Fehler: {}", e))?;
                let mut page_files: Vec<PathBuf> = fs::read_dir(&tmp_dir)
                    .into_iter()
                    .flatten()
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("pdf"))
                    .collect();
                page_files.sort();
                if !status.status.success() || page_files.is_empty() {
                    let _ = fs::remove_dir_all(&tmp_dir);
                    return Err(
                        "Seiten konnten mit `pdfseparate` nicht extrahiert werden.".to_string()
                    );
                }
                let mut unite_cmd = Command::new(&pdfunite);
                for pf in &page_files {
                    unite_cmd.arg(pf.to_string_lossy().as_ref());
                }
                unite_cmd.arg(out_path.to_string_lossy().as_ref());
                let unite_out = unite_cmd.output();
                let _ = fs::remove_dir_all(&tmp_dir);
                if !unite_out.map(|o| o.status.success()).unwrap_or(false) {
                    return Err("PDF-Zusammenbau (`pdfunite`) fehlgeschlagen.".to_string());
                }
            } else {
                return Err(t("pdf.split.no_tool"));
            }

            Ok(format!(
                "✓ ✂️ Seiten **{}–{}** extrahiert nach **{}**.",
                start_page,
                end_page,
                out_path.display()
            ))
        }
        PdfStudioIntent::Compress {
            input_path,
            quality,
        } => {
            let safe_in = SafetyCage::resolve_safe_user_path(home_dir, input_path, true)?;
            if !safe_in.is_file() {
                return Err(t("pdf.input.not_regular"));
            }
            let parent = safe_in
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| PathBuf::from(home_dir));
            let stem = safe_in
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "doc".to_string());
            let out_path =
                non_clobbering_output_path(&parent.join(format!("{}_compressed.pdf", stem)), "pdf");

            if let Some(gs) = tool_exists("gs") {
                let mut cmd = Command::new(&gs);
                cmd.args([
                    "-sDEVICE=pdfwrite",
                    "-dCompatibilityLevel=1.4",
                    &format!("-dPDFSETTINGS=/{}", quality),
                    "-dNOPAUSE",
                    "-dQUIET",
                    "-dBATCH",
                    &format!("-sOutputFile={}", out_path.display()),
                    safe_in.to_string_lossy().as_ref(),
                ]);
                let profile = LandlockProfile {
                    workdir: parent,
                    extra_ro: Vec::new(),
                    extra_rw: Vec::new(),
                    deny_git_hooks: true,
                };
                confine_command(&mut cmd, &profile);
                let out = cmd.output().map_err(|e| format!("`gs` Fehler: {}", e))?;
                if !out.status.success() {
                    return Err("PDF-Kompression mit Ghostscript fehlgeschlagen.".to_string());
                }
            } else if let Some(magick) = tool_exists("magick") {
                let mut cmd = Command::new(&magick);
                cmd.args([
                    "-density",
                    if quality == "screen" { "96" } else { "144" },
                    safe_in.to_string_lossy().as_ref(),
                    "-compress",
                    "jpeg",
                    "-quality",
                    if quality == "screen" { "65" } else { "78" },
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
                    return Err("PDF-Kompression mit ImageMagick fehlgeschlagen.".to_string());
                }
            } else {
                return Err(t("pdf.image.no_tool"));
            }

            let in_kb = fs::metadata(&safe_in).map(|m| m.len() / 1024).unwrap_or(0);
            let out_kb = fs::metadata(&out_path).map(|m| m.len() / 1024).unwrap_or(0);
            Ok(format!(
                "✓ 🗜️ Komprimiert ({} KB → **{} KB**) nach **{}**.",
                in_kb,
                out_kb,
                out_path.display()
            ))
        }
        PdfStudioIntent::Ocr { input_path, lang } => {
            let safe_in = SafetyCage::resolve_safe_user_path(home_dir, input_path, true)?;
            if !safe_in.is_file() {
                return Err(t("pdf.ocr.input_missing"));
            }
            let Some(tesseract) = tool_exists("tesseract") else {
                return Err("`tesseract` ist nicht installiert.".to_string());
            };
            let ext = safe_in
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_lowercase();

            if ext == "pdf" {
                let Some(pdftoppm) = tool_exists("pdftoppm") else {
                    return Err(t("pdf.ocr.needs_pdftoppm"));
                };
                let tmp_dir =
                    std::env::temp_dir().join(format!("balonix-ocr-{}", std::process::id()));
                let _ = fs::remove_dir_all(&tmp_dir);
                fs::create_dir_all(&tmp_dir).map_err(|e| e.to_string())?;
                let prefix = tmp_dir.join("page");
                let rend = Command::new(&pdftoppm)
                    .args([
                        "-png",
                        "-f",
                        "1",
                        "-l",
                        "5",
                        safe_in.to_string_lossy().as_ref(),
                        prefix.to_string_lossy().as_ref(),
                    ])
                    .output();
                let mut pages: Vec<PathBuf> = fs::read_dir(&tmp_dir)
                    .into_iter()
                    .flatten()
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("png"))
                    .collect();
                pages.sort();
                if !rend.map(|o| o.status.success()).unwrap_or(false) || pages.is_empty() {
                    let _ = fs::remove_dir_all(&tmp_dir);
                    return Err(t("pdf.ocr.render_failed"));
                }
                let mut collected = Vec::new();
                for page_img in pages {
                    if let Ok(o) = Command::new(&tesseract)
                        .args([page_img.to_string_lossy().as_ref(), "stdout", "-l", lang])
                        .output()
                    {
                        if o.status.success() {
                            collected.push(String::from_utf8_lossy(&o.stdout).trim().to_string());
                        }
                    }
                }
                let _ = fs::remove_dir_all(&tmp_dir);
                let text = collected.join("\n\n").trim().to_string();
                if text.is_empty() {
                    return Ok("🔍 OCR abgeschlossen, aber kein lesbarer Text erkannt.".to_string());
                }
                return Ok(format!(
                    "🔍 **Offline-OCR (`{}`):**\n{}",
                    safe_in.display(),
                    text.chars().take(1800).collect::<String>()
                ));
            }

            let workdir = safe_in
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| PathBuf::from("/tmp"));
            let mut cmd = Command::new(&tesseract);
            cmd.args([safe_in.to_string_lossy().as_ref(), "stdout", "-l", lang]);
            let profile = LandlockProfile {
                workdir,
                extra_ro: Vec::new(),
                extra_rw: Vec::new(),
                deny_git_hooks: true,
            };
            confine_command(&mut cmd, &profile);
            let out = cmd
                .output()
                .map_err(|e| format!("`tesseract` Fehler: {}", e))?;
            if !out.status.success() {
                return Err(t_args("pdf.ocr.failed", &[("lang", lang)]));
            }
            let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if text.is_empty() {
                return Ok("🔍 OCR abgeschlossen, aber kein Text erkannt.".to_string());
            }
            Ok(format!(
                "🔍 **Offline-OCR (`{}`):**\n{}",
                safe_in.display(),
                text.chars().take(1800).collect::<String>()
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_page_range_validates_bounds() {
        assert_eq!(parse_page_range("2-5").unwrap(), (2, 5));
        assert_eq!(parse_page_range("3").unwrap(), (3, 3));
        assert!(parse_page_range("0-3").is_err());
        assert!(parse_page_range("5-2").is_err());
        assert!(parse_page_range("1-999").is_err());
    }

    #[test]
    fn parse_tool_covers_all_pdf_intents() {
        assert_eq!(
            PdfStudioIntent::parse_tool("pdf merge ~/a.pdf; ~/b.pdf | gesamt.pdf")
                .unwrap()
                .unwrap(),
            PdfStudioIntent::Merge {
                inputs: vec!["~/a.pdf".into(), "~/b.pdf".into()],
                output_name: "gesamt.pdf".into(),
            }
        );
        assert_eq!(
            PdfStudioIntent::parse_tool("pdf split ~/portfolio.pdf | 2-4")
                .unwrap()
                .unwrap(),
            PdfStudioIntent::Split {
                input_path: "~/portfolio.pdf".into(),
                start_page: 2,
                end_page: 4,
            }
        );
        assert_eq!(
            PdfStudioIntent::parse_tool("pdf compress ~/portfolio.pdf screen")
                .unwrap()
                .unwrap(),
            PdfStudioIntent::Compress {
                input_path: "~/portfolio.pdf".into(),
                quality: "screen".into(),
            }
        );
        assert_eq!(
            PdfStudioIntent::parse_tool("pdf ocr ~/scan.png lang=eng")
                .unwrap()
                .unwrap(),
            PdfStudioIntent::Ocr {
                input_path: "~/scan.png".into(),
                lang: "eng".into(),
            }
        );
    }
}
