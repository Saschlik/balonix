//! Btrfs-Zeitreise & Backup-Status (`btrfs_timetravel`)
//!
//! Streng read-only-Inspektion lokaler Btrfs-Mounts & Snapshots/Backups sowie
//! sicheres, nicht-überschreibendes Wiederherstellen einzelner Dateien aus
//! verifizierten Snapshot-/Backup-Wurzeln.

use std::fs::{self, OpenOptions};
use std::io;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

use super::media_tools::open_non_clobbering_file;
use crate::harness::layer5_safety::{SafetyCage, SafetyZone};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BtrfsTimeTravelIntent {
    Status,
    List {
        limit: usize,
    },
    Restore {
        snapshot_file: String,
        target_dir: String,
    },
}

/// Parst Btrfs-Mountpunkte `(mount_point, options)` aus `/proc/mounts`.
pub fn parse_btrfs_mounts(proc_mounts: &str) -> Vec<(String, String)> {
    let mut mounts = Vec::new();
    for line in proc_mounts.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() >= 4 && parts[2] == "btrfs" {
            let mp = parts[1].to_string();
            let opts = parts[3].to_string();
            if !mounts.iter().any(|(m, _)| m == &mp) {
                mounts.push((mp, opts));
            }
        }
    }
    mounts
}

fn candidate_snapshot_roots(home_dir: &str) -> Vec<PathBuf> {
    let mut roots = vec![
        PathBuf::from("/.snapshots"),
        PathBuf::from("/home/.snapshots"),
        PathBuf::from("/var/backups"),
    ];
    if !home_dir.is_empty() {
        roots.push(Path::new(home_dir).join(".snapshots"));
        roots.push(Path::new(home_dir).join("balonix-backups"));
    }
    roots
}

fn collect_snapshot_entries(roots: &[PathBuf], limit: usize) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for root in roots {
        if !root.is_dir() {
            continue;
        }
        if let Ok(rd) = fs::read_dir(root) {
            for entry in rd.flatten() {
                let p = entry.path();
                let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
                if !name.starts_with('.') {
                    found.push(p);
                }
            }
        }
    }
    found.sort();
    found.reverse();
    found.truncate(limit.clamp(1, 50));
    found
}

impl BtrfsTimeTravelIntent {
    /// Parst `[ACTION:timetravel <status|list|restore ...>]`.
    pub fn parse_tool(cmd: &str) -> Option<Result<Self, String>> {
        let trimmed = cmd.trim();
        let lower = trimmed.to_lowercase();
        let rest = if lower == "timetravel" {
            return Some(Ok(Self::Status));
        } else if lower.starts_with("timetravel ") {
            trimmed.get(11..)?.trim()
        } else {
            return None;
        };

        let mut parts = rest.splitn(2, char::is_whitespace);
        let sub = parts.next()?.trim().to_lowercase();
        let tail = parts.next().unwrap_or("").trim();

        match sub.as_str() {
            "status" | "info" => Some(Ok(Self::Status)),
            "list" | "liste" | "snapshots" => {
                let limit = tail
                    .split_whitespace()
                    .find_map(|t| {
                        t.to_lowercase()
                            .strip_prefix("limit=")
                            .and_then(|v| v.parse().ok())
                    })
                    .or_else(|| tail.parse::<usize>().ok())
                    .unwrap_or(15)
                    .clamp(1, 50);
                Some(Ok(Self::List { limit }))
            }
            "restore" | "recover" | "zurueck" | "zurück" => {
                let Some((src, dst)) = tail.split_once('|') else {
                    return Some(Err(
                        "Format: `timetravel restore <snapshot_datei> | <zielordner>`".to_string(),
                    ));
                };
                let snapshot_file = src.trim().to_string();
                let target_dir = dst.trim().to_string();
                if snapshot_file.is_empty() || target_dir.is_empty() {
                    return Some(Err(
                        "Snapshot-Dateipfad und Zielordner dürfen nicht leer sein.".to_string(),
                    ));
                }
                Some(Ok(Self::Restore {
                    snapshot_file,
                    target_dir,
                }))
            }
            _ => Some(Err(format!(
                "Unbekannte Zeitreise-Aktion »{}« (erlaubt: status, list, restore).",
                sub
            ))),
        }
    }
}

/// Testbare Wiederherstellung mit explizit erlaubten Snapshot-Wurzeln (kopiert non-clobbering).
pub fn restore_file_from_roots(
    home_dir: &str,
    snapshot_roots: &[PathBuf],
    snapshot_file: &str,
    target_dir: &str,
) -> Result<String, String> {
    let raw_src = Path::new(snapshot_file.trim());
    if raw_src
        .components()
        .any(|c| matches!(c, Component::ParentDir))
    {
        return Err("Pfad-Traversal (`..`) ist im Snapshot-Pfad blockiert.".to_string());
    }
    if SafetyCage::classify_path_zone(snapshot_file) == SafetyZone::BlackForbidden {
        return Err("Zugriff auf geschützte Secrets-Pfade (Zone Schwarz) blockiert.".to_string());
    }
    let meta = fs::symlink_metadata(raw_src)
        .map_err(|_| format!("Snapshot-Datei nicht gefunden: {}", snapshot_file))?;
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err("Quelle muss eine reguläre Datei (kein Symlink) im Snapshot sein.".to_string());
    }

    let canon_src = fs::canonicalize(raw_src).map_err(|e| e.to_string())?;
    let inside_root = snapshot_roots
        .iter()
        .filter_map(|r| fs::canonicalize(r).ok())
        .any(|r| canon_src.starts_with(&r));
    if !inside_root {
        return Err(
            "Sicherheits-Schranke: Quelle liegt außerhalb verifizierter Snapshot-/Backup-Ordner."
                .to_string(),
        );
    }

    let safe_dst_dir = SafetyCage::resolve_safe_user_path(home_dir, target_dir, true)?;
    if !safe_dst_dir.is_dir() {
        return Err("Zielpfad ist kein vorhandener Ordner.".to_string());
    }

    let stem = canon_src
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "restored".to_string());
    let ext = canon_src
        .extension()
        .map(|e| e.to_string_lossy().to_string())
        .unwrap_or_default();
    let restore_stem = format!("{}_restored", stem);
    let mut src_file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(&canon_src)
        .map_err(|e| format!("Quelldatei konnte nicht sicher geöffnet werden: {e}"))?;
    let (out_path, mut dst_file) = open_non_clobbering_file(&safe_dst_dir, &restore_stem, &ext)?;
    if let Err(e) = io::copy(&mut src_file, &mut dst_file).and_then(|_| dst_file.sync_all()) {
        drop(dst_file);
        let _ = fs::remove_file(&out_path);
        return Err(format!("Kopieren fehlgeschlagen: {e}"));
    }
    Ok(format!(
        "✓ 🕰️ Datei aus Snapshot wiederhergestellt nach **{}** (Bestehendes unverändert).",
        out_path.display()
    ))
}

/// Führt `BtrfsTimeTravelIntent` aus.
pub fn execute_btrfs_timetravel_intent(
    home_dir: &str,
    intent: &BtrfsTimeTravelIntent,
) -> Result<String, String> {
    let roots = candidate_snapshot_roots(home_dir);
    match intent {
        BtrfsTimeTravelIntent::Status => {
            let mounts_raw = fs::read_to_string("/proc/mounts").unwrap_or_default();
            let mounts = parse_btrfs_mounts(&mounts_raw);
            let snaps = collect_snapshot_entries(&roots, 5);
            let mut out = vec!["🕰️ **Btrfs-Zeitreise & Backup-Status:**".to_string()];
            if mounts.is_empty() {
                out.push("- Btrfs-Mounts: Keine in `/proc/mounts` gefunden.".to_string());
            } else {
                for (mp, opts) in mounts.into_iter().take(5) {
                    out.push(format!("- Btrfs-Mount `{}` (`{}`)", mp, opts));
                }
            }
            if snaps.is_empty() {
                out.push(
                    "- Snapshots/Backups: Keine lesbaren Snapshot-Ordner in den Standardpfaden gefunden."
                        .to_string(),
                );
            } else {
                out.push(format!(
                    "- Gefundene Snapshots/Backups (neueste {}):",
                    snaps.len()
                ));
                for s in snaps {
                    out.push(format!("  - `{}`", s.display()));
                }
            }
            Ok(out.join("\n"))
        }
        BtrfsTimeTravelIntent::List { limit } => {
            let mut items: Vec<String> = collect_snapshot_entries(&roots, *limit)
                .into_iter()
                .map(|p| format!("- `{}`", p.display()))
                .collect();

            if items.is_empty() {
                let btrfs = crate::harness::resolve_system_bin("btrfs");
                if let Ok(o) = Command::new(&btrfs)
                    .args(["subvolume", "list", "-s", "/home"])
                    .output()
                {
                    if o.status.success() {
                        for line in String::from_utf8_lossy(&o.stdout).lines().take(*limit) {
                            items.push(format!("- `{}`", line.trim()));
                        }
                    }
                }
            }
            if items.is_empty() {
                return Ok(
                    "🕰️ Keine lesbaren Btrfs-Snapshots oder Backups für diesen Benutzer gefunden."
                        .to_string(),
                );
            }
            Ok(format!(
                "🕰️ **Verfügbare Snapshots & Backups ({}):**\n{}",
                items.len(),
                items.join("\n")
            ))
        }
        BtrfsTimeTravelIntent::Restore {
            snapshot_file,
            target_dir,
        } => restore_file_from_roots(home_dir, &roots, snapshot_file, target_dir),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_btrfs_mounts_and_restores_safely_from_snapshot_roots() {
        let mounts = "/dev/mapper/luks-1 /home btrfs rw,noatime,subvol=/@home 0 0\n\
                      tmpfs / tmpfs rw 0 0\n";
        let parsed = parse_btrfs_mounts(mounts);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].0, "/home");

        let tmp = std::env::temp_dir().join(format!("balonix-btrfs-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let snap_root = tmp.join("snapshots");
        let restore_dir = tmp.join("Documents");
        fs::create_dir_all(snap_root.join("2026-11-25")).unwrap();
        fs::create_dir_all(&restore_dir).unwrap();
        let snap_file = snap_root.join("2026-11-25/entwurf.txt");
        fs::write(&snap_file, b"alt-entwurf").unwrap();
        let outside_file = tmp.join("outside.txt");
        fs::write(&outside_file, b"nicht-erlaubt").unwrap();

        let home = tmp.to_string_lossy().to_string();
        let ok = restore_file_from_roots(
            &home,
            std::slice::from_ref(&snap_root),
            snap_file.to_string_lossy().as_ref(),
            restore_dir.to_string_lossy().as_ref(),
        )
        .unwrap();
        assert!(ok.contains("entwurf_restored.txt"));
        assert_eq!(
            fs::read_to_string(restore_dir.join("entwurf_restored.txt")).unwrap(),
            "alt-entwurf"
        );

        assert!(restore_file_from_roots(
            &home,
            std::slice::from_ref(&snap_root),
            outside_file.to_string_lossy().as_ref(),
            restore_dir.to_string_lossy().as_ref(),
        )
        .is_err());

        // INV-F03: Dangling Symlink am Zielpfad darf niemals verfolgt oder überschrieben werden.
        let victim = tmp.join("victim.txt");
        let dangling = restore_dir.join("entwurf_restored_1.txt");
        std::os::unix::fs::symlink(&victim, &dangling).unwrap();
        let second = restore_file_from_roots(
            &home,
            &[snap_root],
            snap_file.to_string_lossy().as_ref(),
            restore_dir.to_string_lossy().as_ref(),
        )
        .unwrap();
        assert!(second.contains("entwurf_restored_2.txt"), "{second}");
        assert!(
            !victim.exists(),
            "dangling symlink target must never be created"
        );

        let _ = fs::remove_dir_all(&tmp);
    }
}
