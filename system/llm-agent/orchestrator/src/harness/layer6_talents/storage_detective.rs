//! Speicher-Detektiv, SHA-256-Duplikat-Finder & sichere Archive (`storage_detective`)
//!
//! - Schnelle Platzfresser-Analyse in reinem Rust (max. Tiefe 6, folgt keinen Symlinks)
//! - Bit-exakte Duplikat-Suche über `sha256_hex` (erst nach Größe vorfiltern)
//! - Sicheres Packen (`tar.zst` / `zip`) & Entpacken mit striktem Zip-Slip-Schutz

use std::collections::HashMap;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

use super::media_tools::non_clobbering_output_path;
use crate::harness::layer5_safety::SafetyCage;
use crate::harness::sha256_hex;

const MAX_DUPLICATE_FILES: usize = 2000;
const MAX_DIR_DEPTH: usize = 6;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StorageDetectiveIntent {
    TopUsage { dir_path: String, limit: usize },
    Duplicates { dir_path: String },
    Pack { source_path: String, format: String },
    Unpack { archive_path: String },
}

fn dir_size_bytes(path: &Path, depth: usize) -> u64 {
    if depth > MAX_DIR_DEPTH {
        return 0;
    }
    let Ok(meta) = fs::symlink_metadata(path) else {
        return 0;
    };
    if meta.file_type().is_symlink() {
        return 0;
    }
    if meta.is_file() {
        return meta.len();
    }
    if !meta.is_dir() {
        return 0;
    }
    let mut total = 0u64;
    if let Ok(entries) = fs::read_dir(path) {
        for entry in entries.flatten() {
            total = total.saturating_add(dir_size_bytes(&entry.path(), depth + 1));
        }
    }
    total
}

/// Ermittelt die größten direkten Einträge (Ordner/Dateien) in `dir` ohne Symlinks zu folgen.
pub fn compute_top_storage_entries(
    dir: &Path,
    limit: usize,
) -> Result<Vec<(String, u64, bool)>, String> {
    let rd = fs::read_dir(dir).map_err(|e| format!("Ordner nicht lesbar: {}", e))?;
    let mut items = Vec::new();
    for entry in rd.flatten() {
        let p = entry.path();
        let Ok(meta) = fs::symlink_metadata(&p) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        let name = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("?")
            .to_string();
        let is_dir = meta.is_dir();
        let bytes = if is_dir {
            dir_size_bytes(&p, 1)
        } else {
            meta.len()
        };
        items.push((name, bytes, is_dir));
    }
    items.sort_by_key(|a| std::cmp::Reverse(a.1));
    items.truncate(limit.clamp(1, 30));
    Ok(items)
}

/// Findet bit-exakte Datei-Duplikate über Größe + `sha256_hex` (streng read-only).
pub fn find_exact_duplicates(dir: &Path) -> Result<Vec<(u64, Vec<PathBuf>)>, String> {
    let mut by_size: HashMap<u64, Vec<PathBuf>> = HashMap::new();
    let mut stack = vec![(dir.to_path_buf(), 0usize)];
    let mut scanned = 0usize;

    while let Some((cur, depth)) = stack.pop() {
        if depth > MAX_DIR_DEPTH || scanned >= MAX_DUPLICATE_FILES {
            break;
        }
        let Ok(entries) = fs::read_dir(&cur) else {
            continue;
        };
        for entry in entries.flatten() {
            if scanned >= MAX_DUPLICATE_FILES {
                break;
            }
            let p = entry.path();
            let Ok(meta) = fs::symlink_metadata(&p) else {
                continue;
            };
            if meta.file_type().is_symlink() {
                continue;
            }
            if meta.is_dir() {
                let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
                if name != ".git" && name != "target" && name != "node_modules" {
                    stack.push((p, depth + 1));
                }
            } else if meta.is_file() && meta.len() > 0 {
                scanned += 1;
                by_size.entry(meta.len()).or_default().push(p);
            }
        }
    }

    let mut dup_groups: Vec<(u64, Vec<PathBuf>)> = Vec::new();
    for (size, paths) in by_size {
        if paths.len() < 2 {
            continue;
        }
        let mut by_hash: HashMap<String, Vec<PathBuf>> = HashMap::new();
        for p in paths {
            if let Ok(bytes) = fs::read(&p) {
                let digest = sha256_hex(&bytes);
                by_hash.entry(digest).or_default().push(p);
            }
        }
        for (_, mut group) in by_hash {
            if group.len() >= 2 {
                group.sort();
                dup_groups.push((size, group));
            }
        }
    }
    dup_groups.sort_by(|a, b| {
        let waste_a = a.0.saturating_mul((a.1.len() - 1) as u64);
        let waste_b = b.0.saturating_mul((b.1.len() - 1) as u64);
        waste_b.cmp(&waste_a)
    });
    Ok(dup_groups)
}

fn create_unique_dir(parent: &Path, stem: &str) -> Result<PathBuf, String> {
    let first = parent.join(format!("{stem}_extracted"));
    match fs::create_dir(&first) {
        Ok(()) => return Ok(first),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(format!("Zielordner konnte nicht erstellt werden: {e}")),
    }
    for idx in 1..1000 {
        let candidate = parent.join(format!("{stem}_extracted_{}_{}", std::process::id(), idx));
        match fs::create_dir(&candidate) {
            Ok(()) => return Ok(candidate),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("Zielordner konnte nicht erstellt werden: {e}")),
        }
    }
    Err("Kein eindeutiger Zielordner für das Entpacken verfügbar.".to_string())
}

/// Prüft `tar -tvf`-Ausgabe streng (INV-F01): erlaubt ausschließlich reguläre Dateien (`-`)
/// und Verzeichnisse (`d`) mit sicheren relativen Pfaden (keine Symlinks, Hardlinks, Devices, FIFOs).
pub(crate) fn validate_tar_verbose_listing(listing: &str) -> Result<(), String> {
    for line in listing.lines() {
        let trimmed = line.trim_end();
        if trimmed.is_empty() {
            continue;
        }
        let Some(kind) = trimmed.chars().next() else {
            continue;
        };
        if !matches!(kind, '-' | 'd') {
            return Err(format!(
                "🛡️ Unsicherer Archiv-Eintrag blockiert (Typ `{kind}`): `{trimmed}`"
            ));
        }
        let mut rest = trimmed;
        for _ in 0..5 {
            rest = rest.trim_start();
            let Some(ws_pos) = rest.find(char::is_whitespace) else {
                return Err(format!(
                    "🛡️ Unerwartetes tar-Listenformat blockiert: `{trimmed}`"
                ));
            };
            rest = &rest[ws_pos..];
        }
        let member = rest.trim_start();
        if !is_safe_archive_member_path(member) {
            return Err(format!(
                "🛡️ Path-Traversal blockiert! Unsicherer Archiv-Pfad: `{member}`"
            ));
        }
    }
    Ok(())
}

/// Prüft `unzip -Z -l` / `zipinfo`-Ausgabe auf Symlinks (Dateityp `l`) und Zip-Slip.
pub(crate) fn validate_zip_verbose_listing(listing: &str) -> Result<(), String> {
    for line in listing.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty()
            || trimmed.starts_with("Archive:")
            || trimmed.ends_with("uncompressed")
            || trimmed.contains(" bytes uncompressed")
        {
            continue;
        }
        let first_tok = trimmed.split_whitespace().next().unwrap_or("");
        if first_tok.starts_with('l') || first_tok.starts_with('L') {
            return Err(format!("🛡️ Symlink im ZIP-Archiv blockiert: `{trimmed}`"));
        }
    }
    Ok(())
}

/// Zip-Slip-Schutz: blockiert `..`, führende Slashes, Backslashes und NUL-Bytes.
pub fn is_safe_archive_member_path(member: &str) -> bool {
    let trimmed = member.trim();
    if trimmed.is_empty()
        || trimmed.contains('\0')
        || trimmed.starts_with('/')
        || trimmed.contains('\\')
    {
        return false;
    }
    for comp in Path::new(trimmed).components() {
        if matches!(
            comp,
            Component::ParentDir | Component::RootDir | Component::Prefix(_)
        ) {
            return false;
        }
    }
    true
}

fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{} B", bytes)
    }
}

impl StorageDetectiveIntent {
    /// Parst `[ACTION:storage <top|duplicates> ...]` und `[ACTION:archive <pack|unpack> ...]`.
    pub fn parse_tool(cmd: &str) -> Option<Result<Self, String>> {
        let trimmed = cmd.trim();
        let lower = trimmed.to_lowercase();

        if lower == "storage" || lower.starts_with("storage ") {
            let rest = trimmed.get(7..).unwrap_or("").trim();
            if rest.is_empty() {
                return Some(Ok(Self::TopUsage {
                    dir_path: "~".to_string(),
                    limit: 10,
                }));
            }
            let mut parts = rest.splitn(2, char::is_whitespace);
            let sub = parts.next()?.trim().to_lowercase();
            let tail = parts.next().unwrap_or("").trim();
            return match sub.as_str() {
                "top" | "usage" | "platz" | "groesse" => {
                    let mut limit = 10usize;
                    let mut path_toks = Vec::new();
                    for tok in tail.split_whitespace() {
                        if let Some(v) = tok.to_lowercase().strip_prefix("limit=") {
                            if let Ok(n) = v.parse::<usize>() {
                                limit = n.clamp(1, 30);
                            }
                        } else {
                            path_toks.push(tok);
                        }
                    }
                    let dir_path = if path_toks.is_empty() {
                        "~".to_string()
                    } else {
                        path_toks.join(" ")
                    };
                    Some(Ok(Self::TopUsage { dir_path, limit }))
                }
                "duplicates" | "dups" | "duplikate" | "doppelt" => {
                    let dir_path = if tail.is_empty() {
                        "~/Downloads".to_string()
                    } else {
                        tail.to_string()
                    };
                    Some(Ok(Self::Duplicates { dir_path }))
                }
                _ => Some(Ok(Self::TopUsage {
                    dir_path: rest.to_string(),
                    limit: 10,
                })),
            };
        }

        if lower == "archive" || lower.starts_with("archive ") {
            let rest = trimmed.get(7..).unwrap_or("").trim();
            let mut parts = rest.splitn(2, char::is_whitespace);
            let sub = parts.next().unwrap_or("").trim().to_lowercase();
            let tail = parts.next().unwrap_or("").trim();
            return match sub.as_str() {
                "pack" | "zip" | "compress" | "packen" => {
                    let (src, fmt) = if let Some((s, f)) = tail.split_once('|') {
                        (s.trim(), f.trim().to_lowercase())
                    } else {
                        (tail, "tar.zst".to_string())
                    };
                    if src.is_empty() {
                        return Some(Err(
                            "Format: `archive pack <pfad> | <tar.zst|zip>`".to_string()
                        ));
                    }
                    let norm_fmt = if fmt.contains("zip") {
                        "zip"
                    } else {
                        "tar.zst"
                    }
                    .to_string();
                    Some(Ok(Self::Pack {
                        source_path: src.to_string(),
                        format: norm_fmt,
                    }))
                }
                "unpack" | "extract" | "entpacken" => {
                    if tail.is_empty() {
                        Some(Err("Format: `archive unpack <archiv>`".to_string()))
                    } else {
                        Some(Ok(Self::Unpack {
                            archive_path: tail.to_string(),
                        }))
                    }
                }
                _ => Some(Err(
                    "Format: `archive pack <pfad> | <tar.zst|zip>` oder `archive unpack <archiv>`."
                        .to_string(),
                )),
            };
        }

        None
    }
}

/// Führt `StorageDetectiveIntent` aus.
pub fn execute_storage_detective_intent(
    home_dir: &str,
    intent: &StorageDetectiveIntent,
) -> Result<String, String> {
    match intent {
        StorageDetectiveIntent::TopUsage { dir_path, limit } => {
            let safe_dir = SafetyCage::resolve_safe_user_path(home_dir, dir_path, true)?;
            if !safe_dir.is_dir() {
                return Err("Angegebener Pfad ist kein Ordner.".to_string());
            }
            let items = compute_top_storage_entries(&safe_dir, *limit)?;
            if items.is_empty() {
                return Ok(format!("💾 **{}** ist leer.", safe_dir.display()));
            }
            let lines: Vec<String> = items
                .into_iter()
                .map(|(name, bytes, is_dir)| {
                    let icon = if is_dir { "📁" } else { "📄" };
                    format!("- {} **{}** — {}", icon, name, format_bytes(bytes))
                })
                .collect();
            Ok(format!(
                "💾 **Größte Speicherfresser in `{}`:**\n{}",
                safe_dir.display(),
                lines.join("\n")
            ))
        }
        StorageDetectiveIntent::Duplicates { dir_path } => {
            let safe_dir = SafetyCage::resolve_safe_user_path(home_dir, dir_path, true)?;
            if !safe_dir.is_dir() {
                return Err("Angegebener Pfad ist kein Ordner.".to_string());
            }
            let groups = find_exact_duplicates(&safe_dir)?;
            if groups.is_empty() {
                return Ok(format!(
                    "✨ Keine bit-exakten Duplikate in `{}` gefunden.",
                    safe_dir.display()
                ));
            }
            let total_waste: u64 = groups
                .iter()
                .map(|(sz, paths)| sz.saturating_mul((paths.len() - 1) as u64))
                .sum();
            let mut lines = vec![format!(
                "🧬 **{} Duplikat-Gruppe(n) in `{}`** *(Einsparpotenzial: {})*:",
                groups.len(),
                safe_dir.display(),
                format_bytes(total_waste)
            )];
            for (sz, paths) in groups.into_iter().take(10) {
                let joined: Vec<String> = paths
                    .iter()
                    .take(4)
                    .map(|p| format!("`{}`", p.display()))
                    .collect();
                lines.push(format!(
                    "- **{}** ({}×): {}",
                    format_bytes(sz),
                    paths.len(),
                    joined.join(", ")
                ));
            }
            Ok(lines.join("\n"))
        }
        StorageDetectiveIntent::Pack {
            source_path,
            format,
        } => {
            let safe_src = SafetyCage::resolve_safe_user_path(home_dir, source_path, true)?;
            let parent = safe_src
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| PathBuf::from(home_dir));
            let name = safe_src
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "archiv".to_string());

            if format == "zip" {
                let out_path =
                    non_clobbering_output_path(&parent.join(format!("{}.zip", name)), "zip");
                let zip_bin = crate::harness::resolve_system_bin("zip");
                let ok = if Path::new(&zip_bin).exists() {
                    Command::new(&zip_bin)
                        .current_dir(&parent)
                        .args(["-r", out_path.to_string_lossy().as_ref(), "--", &name])
                        .output()
                        .map(|o| o.status.success())
                        .unwrap_or(false)
                } else {
                    let py = crate::harness::resolve_system_bin("python3");
                    Command::new(&py)
                        .current_dir(&parent)
                        .args([
                            "-m",
                            "zipfile",
                            "-c",
                            out_path.to_string_lossy().as_ref(),
                            "--",
                            &name,
                        ])
                        .output()
                        .map(|o| o.status.success())
                        .unwrap_or(false)
                };
                if !ok {
                    return Err("ZIP-Archiv konnte nicht erstellt werden.".to_string());
                }
                return Ok(format!("✓ 📦 Archiv erstellt: **{}**", out_path.display()));
            }

            let out_path =
                non_clobbering_output_path(&parent.join(format!("{}.tar.zst", name)), "tar.zst");
            let tar = crate::harness::resolve_system_bin("tar");
            let out = Command::new(&tar)
                .current_dir(&parent)
                .args([
                    "--zstd",
                    "-cf",
                    out_path.to_string_lossy().as_ref(),
                    "--",
                    &name,
                ])
                .output()
                .map_err(|e| format!("`tar` Fehler: {}", e))?;
            if !out.status.success() {
                return Err("`tar.zst`-Archiv konnte nicht erstellt werden.".to_string());
            }
            Ok(format!("✓ 📦 Archiv erstellt: **{}**", out_path.display()))
        }
        StorageDetectiveIntent::Unpack { archive_path } => {
            let safe_arc = SafetyCage::resolve_safe_user_path(home_dir, archive_path, true)?;
            if !safe_arc.is_file() {
                return Err("Archivdatei existiert nicht.".to_string());
            }
            let parent = safe_arc
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| PathBuf::from(home_dir));
            let stem = safe_arc
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "archiv".to_string())
                .trim_end_matches(".zst")
                .trim_end_matches(".gz")
                .trim_end_matches(".xz")
                .trim_end_matches(".tar")
                .trim_end_matches(".zip")
                .to_string();

            let low_name = safe_arc.to_string_lossy().to_lowercase();
            if low_name.ends_with(".zip") {
                let unzip = crate::harness::resolve_system_bin("unzip");
                let list_out = Command::new(&unzip)
                    .args(["-Z1", "--", safe_arc.to_string_lossy().as_ref()])
                    .output()
                    .map_err(|e| format!("`unzip` Fehler: {}", e))?;
                if !list_out.status.success() {
                    return Err("ZIP-Inhalt konnte nicht geprüft werden.".to_string());
                }
                for entry in String::from_utf8_lossy(&list_out.stdout).lines() {
                    if !entry.trim().is_empty() && !is_safe_archive_member_path(entry) {
                        return Err(format!(
                            "🛡️ Zip-Slip blockiert! Unsicherer Archiv-Pfad: `{}`",
                            entry
                        ));
                    }
                }
                let meta_out = Command::new(&unzip)
                    .args(["-Z", "--", safe_arc.to_string_lossy().as_ref()])
                    .output()
                    .map_err(|e| format!("`unzip` Fehler: {}", e))?;
                if !meta_out.status.success() {
                    return Err("ZIP-Metadaten konnten nicht geprüft werden.".to_string());
                }
                validate_zip_verbose_listing(&String::from_utf8_lossy(&meta_out.stdout))?;
                let out_dir = create_unique_dir(&parent, &stem)?;
                let ex_out = Command::new(&unzip)
                    .args([
                        "-q",
                        "-n",
                        "--",
                        safe_arc.to_string_lossy().as_ref(),
                        "-d",
                        out_dir.to_string_lossy().as_ref(),
                    ])
                    .output()
                    .map_err(|e| format!("`unzip` Fehler: {}", e))?;
                if !ex_out.status.success() {
                    return Err("ZIP-Entpacken fehlgeschlagen.".to_string());
                }
                return Ok(format!("✓ 📂 Entpackt nach **{}**.", out_dir.display()));
            }

            let tar = crate::harness::resolve_system_bin("tar");
            let list_out = Command::new(&tar)
                .args([
                    "--quoting-style=literal",
                    "-tvf",
                    safe_arc.to_string_lossy().as_ref(),
                ])
                .output()
                .map_err(|e| format!("`tar` Fehler: {}", e))?;
            if !list_out.status.success() {
                return Err("Archivinhalt konnte mit `tar -tvf` nicht geprüft werden.".to_string());
            }
            validate_tar_verbose_listing(&String::from_utf8_lossy(&list_out.stdout))?;
            let out_dir = create_unique_dir(&parent, &stem)?;
            let ex_out = Command::new(&tar)
                .args([
                    "--no-same-owner",
                    "--no-same-permissions",
                    "--keep-old-files",
                    "-C",
                    out_dir.to_string_lossy().as_ref(),
                    "-xf",
                    safe_arc.to_string_lossy().as_ref(),
                ])
                .output()
                .map_err(|e| format!("`tar` Fehler: {}", e))?;
            if !ex_out.status.success() {
                return Err("Entpacken mit `tar` fehlgeschlagen.".to_string());
            }
            Ok(format!("✓ 📂 Entpackt nach **{}**.", out_dir.display()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zip_slip_guard_rejects_traversal_and_absolute_paths() {
        assert!(is_safe_archive_member_path("assets/logo.png"));
        assert!(!is_safe_archive_member_path("../../etc/passwd"));
        assert!(!is_safe_archive_member_path("/etc/shadow"));
        assert!(!is_safe_archive_member_path("foo\\..\\bar"));
    }

    #[test]
    fn archive_listing_guards_reject_links_devices_and_traversal() {
        let safe_tar = "\
drwxr-xr-x user/users 0 2026-01-01 12:00 assets/
-rw-r--r-- user/users 42 2026-01-01 12:00 assets/logo.png\n";
        assert!(validate_tar_verbose_listing(safe_tar).is_ok());

        for bad_line in [
            "lrwxrwxrwx user/users 0 2026-01-01 12:00 link -> /etc/passwd",
            "hrw-r--r-- user/users 0 2026-01-01 12:00 hard link to ../secret",
            "crw-r--r-- root/root 1,3 2026-01-01 12:00 dev/null",
            "prw-r--r-- user/users 0 2026-01-01 12:00 pipe",
            "-rw-r--r-- user/users 10 2026-01-01 12:00 ../../evil",
            "-rw-r--r-- user/users 10 2026-01-01 12:00 /abs/evil",
        ] {
            assert!(
                validate_tar_verbose_listing(bad_line).is_err(),
                "expected rejection for: {bad_line}"
            );
        }

        assert!(validate_zip_verbose_listing(
            "-rw-r--r-- 3.0 unx 10 tx defN 26-Jan-01 12:00 a.txt"
        )
        .is_ok());
        assert!(
            validate_zip_verbose_listing("lrwxrwxrwx 3.0 unx 10 tx stor 26-Jan-01 12:00 link")
                .is_err()
        );
    }

    #[test]
    fn unpack_blocks_symlink_tar_archive_in_temp_dir() {
        let tar = crate::harness::resolve_system_bin("tar");
        if !Path::new(&tar).exists() {
            return;
        }
        let tmp = std::env::temp_dir().join(format!("balonix-tar-sym-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let src = tmp.join("src");
        fs::create_dir_all(&src).unwrap();
        let target_dir = tmp.join("outside");
        fs::create_dir_all(&target_dir).unwrap();
        std::os::unix::fs::symlink(&target_dir, src.join("link")).unwrap();
        let arc = tmp.join("evil.tar");
        let status = Command::new(&tar)
            .current_dir(&src)
            .args(["-cf", arc.to_string_lossy().as_ref(), "--", "link"])
            .status()
            .unwrap();
        assert!(status.success());

        let err = execute_storage_detective_intent(
            tmp.to_string_lossy().as_ref(),
            &StorageDetectiveIntent::Unpack {
                archive_path: arc.to_string_lossy().to_string(),
            },
        )
        .unwrap_err();
        assert!(err.contains("Unsicherer Archiv-Eintrag"), "{err}");
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn top_usage_and_exact_duplicates_work_in_temp_dir() {
        let tmp = std::env::temp_dir().join(format!("balonix-storage-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(tmp.join("sub")).unwrap();
        fs::write(tmp.join("a.bin"), vec![42u8; 4096]).unwrap();
        fs::write(tmp.join("sub/b.bin"), vec![42u8; 4096]).unwrap();
        fs::write(tmp.join("unique.txt"), b"hello").unwrap();

        let top = compute_top_storage_entries(&tmp, 5).unwrap();
        assert_eq!(top.len(), 3);

        let dups = find_exact_duplicates(&tmp).unwrap();
        assert_eq!(dups.len(), 1);
        assert_eq!(dups[0].0, 4096);
        assert_eq!(dups[0].1.len(), 2);

        let _ = fs::remove_dir_all(&tmp);
    }
}
