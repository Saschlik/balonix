//! Zero-Cost OS `Strg+Z` Undo Manager using Btrfs Copy-on-Write (`cp --reflink=auto`).

use super::{state_io, SafetyCage, UndoFileEntry, UndoTransaction};
use std::fs;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// Monotone Sequenz gegen Kollisionen, wenn zwei Transaktionen in derselben
/// Millisekunde entstehen. Ohne sie würden sich Backup-Verzeichnisse
/// überschneiden und das Pruning könnte das falsche Verzeichnis löschen.
static TX_SEQUENCE: AtomicU64 = AtomicU64::new(0);

fn next_tx_id(now_millis: u128) -> String {
    format!(
        "tx_{}_{}",
        now_millis,
        TX_SEQUENCE.fetch_add(1, Ordering::Relaxed)
    )
}

pub struct ZeroCostUndoManager {
    home_dir: PathBuf,
    state_dir: PathBuf,
}

fn is_forbidden_undo_target(home_dir: &str, path_str: &str) -> bool {
    SafetyCage::is_forbidden_user_write_target(home_dir, path_str)
}

fn verify_undo_target_no_symlink(home_dir: &str, target: &Path) -> Result<(), String> {
    if target.is_symlink() || SafetyCage::has_symlink_ancestor_under(home_dir, target) {
        return Err(format!(
            "Sicherheitsverstoß: Undo-Ziel '{}' enthält einen symbolischen Link im Pfad.",
            target.display()
        ));
    }
    Ok(())
}

impl ZeroCostUndoManager {
    pub fn new(home_dir: &str) -> Self {
        let state_dir = PathBuf::from(home_dir).join(".local/share/balonix/state/undo_stack");
        let _ = fs::create_dir_all(&state_dir);
        let _ = fs::set_permissions(&state_dir, fs::Permissions::from_mode(0o700));
        Self {
            home_dir: PathBuf::from(home_dir),
            state_dir,
        }
    }

    fn history_file(&self) -> PathBuf {
        self.state_dir.join("undo_history.json")
    }

    fn lock_file(&self) -> PathBuf {
        self.state_dir.join("undo_history.lock")
    }

    fn load_history_unlocked(&self) -> Vec<UndoTransaction> {
        let p = self.history_file();
        if fs::symlink_metadata(&p).is_err() {
            return Vec::new();
        }
        let Ok(raw) = state_io::read_no_follow(&p) else {
            return Vec::new();
        };
        match serde_json::from_str(&raw) {
            Ok(v) => v,
            Err(_) => {
                // Korruption nicht still überschreiben: eindeutig sichern und sichtbar melden.
                state_io::preserve_corrupt_file(&p);
                Vec::new()
            }
        }
    }

    pub fn load_history(&self) -> Vec<UndoTransaction> {
        self.load_history_unlocked()
    }

    /// Atomar (eindeutiges tmp + fsync + rename) und mit 0600.
    fn save_history_unlocked(&self, history: &[UndoTransaction]) -> Result<(), String> {
        let json = serde_json::to_string_pretty(history)
            .map_err(|e| format!("Undo-Historie serialisieren fehlgeschlagen: {}", e))?;
        state_io::atomic_write_private(&self.history_file(), json.as_bytes())
    }

    fn push_transaction(&self, tx: UndoTransaction) -> Result<(), String> {
        let res = state_io::with_file_lock(&self.lock_file(), || {
            let mut history = self.load_history_unlocked();
            history.push(tx);
            if history.len() > 25 {
                let drain_count = history.len() - 25;
                let pruned: Vec<UndoTransaction> = history.drain(0..drain_count).collect();
                for old_tx in pruned {
                    let old_dir = self.state_dir.join(&old_tx.tx_id);
                    let _ = fs::remove_dir_all(&old_dir);
                }
            }
            self.save_history_unlocked(&history)
        });
        match res {
            Ok(inner) => inner,
            Err(e) => Err(e),
        }
    }

    /// Record a 0-byte Btrfs CoW reflink snapshot of all files BEFORE applying a bundled transaction.
    pub fn create_snapshot(
        &self,
        summary: &str,
        target_files: &[PathBuf],
    ) -> Result<UndoTransaction, String> {
        let home = self.home_dir.to_str().unwrap_or("");
        // INV-P09: Validate ALL target files BEFORE copying anything into the undo store.
        for file_path in target_files {
            let p_str = file_path.to_string_lossy();
            if is_forbidden_undo_target(home, &p_str) {
                return Err(format!(
                    "Snapshot blockiert: '{}' liegt außerhalb des erlaubten Undo-Bereichs.",
                    file_path.display()
                ));
            }
            verify_undo_target_no_symlink(home, file_path)?;
        }

        let now_millis = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let tx_id = next_tx_id(now_millis);
        let tx_dir = self.state_dir.join(&tx_id);
        fs::create_dir_all(&tx_dir).map_err(|e| e.to_string())?;
        let _ = fs::set_permissions(&tx_dir, fs::Permissions::from_mode(0o700));

        let mut entries = Vec::new();
        for (idx, file_path) in target_files.iter().enumerate() {
            let Ok(meta) = fs::symlink_metadata(file_path) else {
                continue;
            };
            if meta.file_type().is_symlink() {
                let _ = fs::remove_dir_all(&tx_dir);
                return Err(format!(
                    "Snapshot blockiert: '{}' ist ein symbolischer Link.",
                    file_path.display()
                ));
            }
            let file_name = file_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("file");
            let backup_path = tx_dir.join(format!("{}_{}", idx, file_name));

            let status = Command::new("cp")
                .args([
                    "--reflink=auto",
                    "-p",
                    "--",
                    &file_path.to_string_lossy(),
                    &backup_path.to_string_lossy(),
                ])
                .status();

            if status.map(|s| !s.success()).unwrap_or(true) {
                // F-68: a failed backup must NEVER be reported as a restorable snapshot.
                if let Err(e) = fs::copy(file_path, &backup_path) {
                    let _ = fs::remove_dir_all(&tx_dir);
                    return Err(format!(
                        "Backup von '{}' fehlgeschlagen: {}",
                        file_path.display(),
                        e
                    ));
                }
            }
            let _ = fs::set_permissions(&backup_path, fs::Permissions::from_mode(0o600));

            entries.push(UndoFileEntry {
                original_path: file_path.to_string_lossy().to_string(),
                backup_reflink_path: backup_path.to_string_lossy().to_string(),
                created: false,
            });
        }

        let tx = UndoTransaction {
            tx_id,
            timestamp_epoch: (now_millis / 1000) as u64,
            epoch_ms: Some(now_millis as u64),
            summary: summary.to_string(),
            files: entries,
        };
        if let Err(e) = self.push_transaction(tx.clone()) {
            let _ = fs::remove_dir_all(&tx_dir);
            return Err(e);
        }
        Ok(tx)
    }

    /// Merkt NEU angelegte Dateien: es gibt kein Backup, Undo löscht sie wieder.
    /// Verhindert das falsche Strg+Z-Versprechen bei neu erzeugten Dateien.
    pub fn record_created_paths(
        &self,
        summary: &str,
        created: &[PathBuf],
    ) -> Result<UndoTransaction, String> {
        if created.is_empty() {
            return Err("Keine neu angelegten Pfade übergeben.".to_string());
        }
        let home = self.home_dir.to_str().unwrap_or("");
        for p in created {
            if is_forbidden_undo_target(home, &p.to_string_lossy()) {
                return Err(format!(
                    "Undo-Markierung blockiert: '{}' liegt außerhalb des erlaubten Undo-Bereichs.",
                    p.display()
                ));
            }
            verify_undo_target_no_symlink(home, p)?;
        }
        let now_millis = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let tx = UndoTransaction {
            tx_id: next_tx_id(now_millis),
            timestamp_epoch: (now_millis / 1000) as u64,
            epoch_ms: Some(now_millis as u64),
            summary: summary.to_string(),
            files: created
                .iter()
                .map(|p| UndoFileEntry {
                    original_path: p.to_string_lossy().to_string(),
                    backup_reflink_path: String::new(),
                    created: true,
                })
                .collect(),
        };
        self.push_transaction(tx.clone())?;
        Ok(tx)
    }

    fn restore_single_file(home: &str, orig: &Path, backup: &Path) -> Result<(), String> {
        // Phase 2 symlink re-verification right before restore (INV-P08).
        verify_undo_target_no_symlink(home, orig)?;
        let parent = orig
            .parent()
            .ok_or_else(|| format!("Kein Elternverzeichnis für '{}'.", orig.display()))?;
        let dir_fd = fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC)
            .open(parent)
            .map_err(|e| {
                format!(
                    "Zielordner '{}' ist ein Symlink oder nicht lesbar: {}",
                    parent.display(),
                    e
                )
            })?;
        let resolved_parent = state_io::resolve_dir_fd_path(&dir_fd).map_err(|e| e.to_string())?;
        let fname = orig
            .file_name()
            .ok_or_else(|| format!("Ungültiger Dateiname: '{}'.", orig.display()))?;
        let resolved_target = resolved_parent.join(fname);
        if is_forbidden_undo_target(home, &resolved_target.to_string_lossy()) {
            return Err(format!(
                "Undo-Ziel '{}' löst außerhalb des erlaubten Undo-Bereichs auf.",
                orig.display()
            ));
        }

        // Write via unique temp sibling + reflink copy + atomic rename (never follows leaf symlink).
        let tmp = parent.join(format!(
            ".undo_restore_{}_{}",
            std::process::id(),
            state_io::random_nonce_hex()
        ));
        let cp_ok = Command::new("cp")
            .args([
                "--reflink=auto",
                "-p",
                "--",
                &backup.to_string_lossy(),
                &tmp.to_string_lossy(),
            ])
            .status()
            .is_ok_and(|s| s.success());
        if !cp_ok {
            if let Err(e) = fs::copy(backup, &tmp) {
                let _ = fs::remove_file(&tmp);
                return Err(e.to_string());
            }
        }
        verify_undo_target_no_symlink(home, orig)?;
        if let Err(e) = fs::rename(&tmp, orig) {
            let _ = fs::remove_file(&tmp);
            return Err(e.to_string());
        }
        Ok(())
    }

    /// OS-wide `Strg+Z`: Restore the most recent transaction atomically in < 2 ms.
    ///
    /// Zweiphasig, gelockt und ehrlich: erst ALLE Einträge validieren (inkl. Ancestor-Symlinks),
    /// dann sicher anwenden. Die Transaktion bleibt in der History, bis alles wiederhergestellt ist.
    pub fn undo_last(&self) -> Result<UndoTransaction, String> {
        let home = self.home_dir.to_str().unwrap_or("").to_string();
        state_io::with_file_lock(&self.lock_file(), || {
            let mut history = self.load_history_unlocked();
            let last_tx = history.last().cloned().ok_or_else(|| {
                "Kein Rückgängig-Punkt auf dem Undo-Stapel vorhanden.".to_string()
            })?;

            // Phase 1: vollständige Validierung - bei einem Fehler wird nichts verändert.
            for entry in &last_tx.files {
                if is_forbidden_undo_target(&home, &entry.original_path) {
                    return Err(format!(
                        "Undo-Ziel '{}' liegt außerhalb des erlaubten Undo-Bereichs und wurde blockiert.",
                        entry.original_path
                    ));
                }
                let orig = Path::new(&entry.original_path);
                verify_undo_target_no_symlink(&home, orig)?;
                if entry.created {
                    continue;
                }
                let backup = Path::new(&entry.backup_reflink_path);
                if !backup.starts_with(&self.state_dir) || backup.is_symlink() {
                    return Err(
                        "Ungültiger Undo-Backup-Pfad außerhalb des geschützten Undo-Speichers."
                            .to_string(),
                    );
                }
                if !backup.exists() {
                    return Err(format!(
                        "Backup fehlt für '{}' - nichts wiederhergestellt.",
                        entry.original_path
                    ));
                }
            }

            // Phase 2: anwenden und Fehler sammeln statt mittendrin abzubrechen.
            let mut restored = 0usize;
            let mut errors: Vec<String> = Vec::new();
            for entry in &last_tx.files {
                let orig = Path::new(&entry.original_path);
                if entry.created {
                    if let Err(e) = verify_undo_target_no_symlink(&home, orig) {
                        errors.push(e);
                        continue;
                    }
                    if orig.exists() {
                        match fs::remove_file(orig) {
                            Ok(()) => restored += 1,
                            Err(e) => errors.push(format!("{}: {}", entry.original_path, e)),
                        }
                    } else {
                        restored += 1;
                    }
                    continue;
                }
                let backup = Path::new(&entry.backup_reflink_path);
                match Self::restore_single_file(&home, orig, backup) {
                    Ok(()) => restored += 1,
                    Err(e) => errors.push(format!("{}: {}", entry.original_path, e)),
                }
            }
            if !errors.is_empty() {
                // History behalten (Retry möglich), Teil-Erfolg ehrlich melden.
                return Err(format!(
                    "Undo unvollständig ({} von {} wiederhergestellt): {}",
                    restored,
                    last_tx.files.len(),
                    errors.join("; ")
                ));
            }

            history.pop();
            self.save_history_unlocked(&history)?;

            // F-71: Clean up transaction backup directory after successful undo
            let tx_dir = self.state_dir.join(&last_tx.tx_id);
            let _ = fs::remove_dir_all(&tx_dir);

            Ok(last_tx)
        })?
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_refuses_targets_outside_the_write_fence() {
        let home = std::env::temp_dir().join(format!("undo-fence-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&home).unwrap();
        let target = home.join(".bashrc");
        fs::write(&target, "alt").unwrap();

        let mgr = ZeroCostUndoManager::new(&home.to_string_lossy());
        // Seed a legacy/poisoned history entry directly so Phase-1 defense-in-depth is tested
        // independently of `create_snapshot` now also rejecting forbidden targets (INV-P09).
        let tx_dir = mgr.state_dir.join("tx_poisoned");
        fs::create_dir_all(&tx_dir).unwrap();
        let backup = tx_dir.join("0_.bashrc");
        fs::write(&backup, "alt").unwrap();
        let poisoned = vec![UndoTransaction {
            tx_id: "tx_poisoned".to_string(),
            timestamp_epoch: 1,
            epoch_ms: Some(1000),
            summary: "test".to_string(),
            files: vec![UndoFileEntry {
                original_path: target.to_string_lossy().to_string(),
                backup_reflink_path: backup.to_string_lossy().to_string(),
                created: false,
            }],
        }];
        mgr.save_history_unlocked(&poisoned).unwrap();
        fs::write(&target, "neu").unwrap();

        let err = mgr.undo_last().unwrap_err();
        assert!(err.contains("blockiert"), "{}", err);
        // Nichts zurückgeschrieben und Undo-Punkt bleibt für eine Bereinigung erhalten.
        assert_eq!(fs::read_to_string(&target).unwrap(), "neu");
        assert_eq!(mgr.load_history().len(), 1);

        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn forbid_rule_blocks_persistence_but_allows_user_data() {
        let home = "/home/tester";
        assert!(is_forbidden_undo_target(home, "/home/tester/.bashrc"));
        assert!(is_forbidden_undo_target(
            home,
            "/home/tester/.config/autostart/x.desktop"
        ));
        assert!(is_forbidden_undo_target(
            home,
            "/home/tester/.local/bin/script"
        ));
        assert!(is_forbidden_undo_target(
            home,
            "/home/tester/.ssh/id_ed25519"
        ));
        assert!(is_forbidden_undo_target(home, "/etc/passwd"));
        assert!(!is_forbidden_undo_target(
            home,
            "/home/tester/.config/balonix/notes.json"
        ));
        assert!(is_forbidden_undo_target(
            home,
            // Agent-State ist bewusst als sensibel eingestuft (is_sensitive_user_path).
            "/home/tester/.local/share/balonix/state/x.json"
        ));
        assert!(!is_forbidden_undo_target(
            home,
            "/home/tester/Dokumente/notiz.md"
        ));
    }

    #[test]
    fn undo_deletes_created_files() {
        let home = std::env::temp_dir().join(format!("undo-created-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&home).unwrap();
        let mgr = ZeroCostUndoManager::new(&home.to_string_lossy());
        let new_file = home.join("notiz.md");
        fs::write(&new_file, "hi").unwrap();
        mgr.record_created_paths("neu angelegt", std::slice::from_ref(&new_file))
            .unwrap();

        let tx = mgr.undo_last().unwrap();
        assert_eq!(tx.files.len(), 1);
        assert!(
            !new_file.exists(),
            "neu angelegte Datei muss beim Undo gelöscht werden"
        );
        assert!(mgr.load_history().is_empty());
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn undo_reports_missing_backup_instead_of_fake_success() {
        let home = std::env::temp_dir().join(format!("undo-missing-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(home.join("Dokumente")).unwrap();
        let target = home.join("Dokumente/note.md");
        fs::write(&target, "inhalt").unwrap();

        let mgr = ZeroCostUndoManager::new(&home.to_string_lossy());
        let tx = mgr
            .create_snapshot("test", std::slice::from_ref(&target))
            .unwrap();
        // Backup künstlich verlieren (z. B. durch Aufräumen/pruning).
        fs::remove_dir_all(mgr.state_dir.join(&tx.tx_id)).unwrap();

        let err = mgr.undo_last().unwrap_err();
        assert!(err.contains("Backup fehlt"), "{}", err);
        // Kein stiller Erfolg und kein stiller Verlust des Undo-Punkts.
        assert_eq!(fs::read_to_string(&target).unwrap(), "inhalt");
        assert_eq!(mgr.load_history().len(), 1);
        let _ = fs::remove_dir_all(&home);
    }
}

/// Property-based regression tests for the undo write-fence and its honesty
/// guarantees (fixes 4b8c4738, 323f9b0a, 7e2206d5). Each property is the
/// general law behind a single-example regression test above.
#[cfg(test)]
mod property_tests {
    use super::*;
    use proptest::prelude::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static CASE: AtomicU64 = AtomicU64::new(0);

    fn temp_home(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "undo-prop-{}-{}-{}",
            tag,
            std::process::id(),
            CASE.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(64))]

        /// Closed structural rule (ADR-0015): any hidden first component that is
        /// not Balonix data is fenced, whatever the name.
        #[test]
        fn prop_hidden_targets_outside_balonix_data_are_forbidden(
            seg in "[a-z][a-z0-9]{0,10}",
            tail in prop::collection::vec("[a-z0-9][a-z0-9_-]{0,8}", 0..3),
        ) {
            prop_assume!(seg != "config" && seg != "local");
            let home = "/home/prop";
            let mut p = PathBuf::from(home);
            p.push(format!(".{seg}"));
            for t in &tail { p.push(t); }
            let s = p.to_string_lossy();
            prop_assert!(is_forbidden_undo_target(home, &s), "hidden path not fenced: {}", s);
        }

        /// Visible user data stays writable – the fence must not become a wall.
        #[test]
        fn prop_visible_paths_inside_home_are_writable(
            name in "[A-Za-z][A-Za-z0-9_-]{0,14}",
            tail in prop::collection::vec("[A-Za-z0-9_-]{1,10}", 0..3),
        ) {
            let home = "/home/prop";
            let mut p = PathBuf::from(home);
            p.push(&name);
            for t in &tail { p.push(t); }
            let s = p.to_string_lossy().to_string();
            prop_assume!(!SafetyCage::is_sensitive_user_path(&s));
            prop_assert!(!is_forbidden_undo_target(home, &s), "visible path fenced: {}", s);
        }

        /// Nothing outside $HOME is ever an undo target.
        #[test]
        fn prop_paths_outside_home_are_forbidden(rel in prop::collection::vec("[A-Za-z0-9_-]{1,8}", 1..4)) {
            let p = format!("/{}", rel.join("/"));
            prop_assert!(is_forbidden_undo_target("/home/prop", &p));
        }

        /// The two documented data directories remain reachable.
        #[test]
        fn prop_balonix_data_dirs_stay_writable(sub in "[A-Za-z0-9_]{1,10}") {
            prop_assume!(sub != "state");
            for base in [".config/balonix", ".local/share/balonix"] {
                let p = format!("/home/prop/{}/{}", base, sub);
                prop_assert!(!is_forbidden_undo_target("/home/prop", &p), "{}", p);
            }
        }

        /// Two-phase undo: if ANY entry is fenced, NOTHING is restored and the
        /// undo point is kept (no half-undo, no silent data loss).
        #[test]
        fn prop_undo_is_atomic_when_one_target_is_fenced(
            good in "[A-Za-z][A-Za-z0-9]{0,8}",
            hidden in "\\.[a-z]{1,8}",
        ) {
            let home = temp_home("atomic");
            let mgr = ZeroCostUndoManager::new(&home.to_string_lossy());
            let good_path = home.join(format!("{}.txt", good));
            let bad_path = home.join(&hidden);
            fs::write(&good_path, "original-good").unwrap();
            fs::write(&bad_path, "original-bad").unwrap();

            let tx = mgr.create_snapshot("mixed", std::slice::from_ref(&good_path)).unwrap();
            let tx_dir = mgr.state_dir.join(&tx.tx_id);
            let bad_bak = tx_dir.join("1_hidden");
            fs::write(&bad_bak, "original-bad").unwrap();
            let mut hist = mgr.load_history_unlocked();
            hist[0].files.push(UndoFileEntry {
                original_path: bad_path.to_string_lossy().to_string(),
                backup_reflink_path: bad_bak.to_string_lossy().to_string(),
                created: false,
            });
            mgr.save_history_unlocked(&hist).unwrap();
            fs::write(&good_path, "changed-good").unwrap();
            fs::write(&bad_path, "changed-bad").unwrap();

            let err = mgr.undo_last().unwrap_err();
            prop_assert!(err.contains("blockiert"), "{}", err);
            prop_assert_eq!(fs::read_to_string(&good_path).unwrap(), "changed-good");
            prop_assert_eq!(fs::read_to_string(&bad_path).unwrap(), "changed-bad");
            let history = mgr.load_history();
            prop_assert_eq!(history.len(), 1);
            prop_assert_eq!(&history[0].tx_id, &tx.tx_id);
            let _ = fs::remove_dir_all(&home);
        }

        /// A missing backup is reported, never faked as success, and the undo
        /// point survives for a retry.
        #[test]
        fn prop_missing_backup_is_reported_honestly(
            name in "[A-Za-z][A-Za-z0-9]{0,8}",
            content in ".{0,40}",
        ) {
            let home = temp_home("missing");
            let mgr = ZeroCostUndoManager::new(&home.to_string_lossy());
            let target = home.join(format!("{}.txt", name));
            fs::write(&target, &content).unwrap();
            let tx = mgr.create_snapshot("snap", std::slice::from_ref(&target)).unwrap();
            let _ = fs::remove_dir_all(mgr.state_dir.join(&tx.tx_id));

            let err = mgr.undo_last().unwrap_err();
            prop_assert!(err.contains("Backup fehlt"), "{}", err);
            prop_assert_eq!(fs::read_to_string(&target).unwrap(), content);
            prop_assert_eq!(mgr.load_history().len(), 1);
            let _ = fs::remove_dir_all(&home);
        }

        /// Created paths are deleted on undo, and the transaction is consumed.
        #[test]
        fn prop_created_paths_are_deleted_and_history_shrinks(
            names in prop::collection::vec("[A-Za-z][A-Za-z0-9]{0,10}", 1..6)
        ) {
            let home = temp_home("created");
            let mgr = ZeroCostUndoManager::new(&home.to_string_lossy());
            let mut paths = Vec::new();
            for (i, n) in names.iter().enumerate() {
                let p = home.join(format!("{}_{}.txt", i, n));
                fs::write(&p, "x").unwrap();
                paths.push(p);
            }
            mgr.record_created_paths("created", &paths).unwrap();
            let tx = mgr.undo_last().unwrap();
            prop_assert_eq!(tx.files.len(), paths.len());
            for p in &paths { prop_assert!(!p.exists(), "not deleted: {}", p.display()); }
            prop_assert!(mgr.load_history().is_empty());
            let _ = fs::remove_dir_all(&home);
        }

        /// Two snapshots recorded in the same millisecond must still get
        /// distinct ids – otherwise pruning deletes the wrong backup directory.
        #[test]
        fn prop_transaction_ids_are_unique(n in 2usize..12) {
            let home = temp_home("ids");
            let mgr = ZeroCostUndoManager::new(&home.to_string_lossy());
            let mut seen = std::collections::HashSet::new();
            for i in 0..n {
                let p = home.join(format!("f{}.txt", i));
                fs::write(&p, "x").unwrap();
                let tx = mgr.record_created_paths("x", &[p]).unwrap();
                prop_assert!(seen.insert(tx.tx_id.clone()), "duplicate tx id: {}", tx.tx_id);
            }
            let _ = fs::remove_dir_all(&home);
        }

        /// The undo history is bounded (25) no matter how many transactions
        /// are recorded.
        #[test]
        fn prop_history_is_capped_at_25(n in 26usize..40) {
            let home = temp_home("cap");
            let mgr = ZeroCostUndoManager::new(&home.to_string_lossy());
            for i in 0..n {
                let p = home.join(format!("f{}.txt", i));
                fs::write(&p, "x").unwrap();
                mgr.record_created_paths("x", &[p]).unwrap();
            }
            prop_assert_eq!(mgr.load_history().len(), 25);
            let _ = fs::remove_dir_all(&home);
        }
    }
}
