//! Zero-Cost OS `Strg+Z` Undo Manager using Btrfs Copy-on-Write (`cp --reflink=auto`).

use super::{SafetyCage, SafetyZone, UndoFileEntry, UndoTransaction};
use std::fs;
use std::os::unix::fs::PermissionsExt;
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

/// Ziele, die Undo niemals beschreiben darf: außerhalb von `$HOME`, Tresore,
/// verbotene Zonen und versteckte Persistenz-Pfade (Shell-RC, Autostart, systemd-user,
/// `.local/bin`, SSH/GPG ...). In `$HOME` sind nur sichtbare Nutzerdateien und die
/// Balonix-Datenverzeichnisse (`.config/balonix`, `.local/share/balonix`) erlaubt.
/// Geschlossene Struktur-Regel statt offener Wortliste (ADR-0015).
fn is_forbidden_undo_target(home_dir: &str, path_str: &str) -> bool {
    if SafetyCage::classify_path_zone(path_str) == SafetyZone::BlackForbidden
        || SafetyCage::is_sensitive_user_path(path_str)
    {
        return true;
    }
    let Ok(rel) = Path::new(path_str).strip_prefix(Path::new(home_dir)) else {
        return true;
    };
    let comps: Vec<&str> = rel.iter().filter_map(|c| c.to_str()).collect();
    let Some(first) = comps.first() else {
        return true;
    };
    if !first.starts_with('.') {
        return false;
    }
    let balonix_data = (*first == ".config" && comps.get(1) == Some(&"balonix"))
        || (*first == ".local"
            && comps.get(1) == Some(&"share")
            && comps.get(2) == Some(&"balonix"));
    !balonix_data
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

    pub fn load_history(&self) -> Vec<UndoTransaction> {
        let p = self.history_file();
        if !p.exists() {
            return Vec::new();
        }
        let Ok(raw) = fs::read_to_string(&p) else {
            return Vec::new();
        };
        match serde_json::from_str(&raw) {
            Ok(v) => v,
            Err(_) => {
                // Korruption nicht still überschreiben: sichern und sichtbar melden.
                let corrupt = p.with_extension("json.corrupt");
                let _ = fs::rename(&p, &corrupt);
                eprintln!(
                    "⚠ Undo-Historie war korrupt und wurde als {} gesichert.",
                    corrupt.display()
                );
                Vec::new()
            }
        }
    }

    /// Atomar (tmp + rename) und mit 0600 - ein Absturz darf die Historie nicht abschneiden.
    fn save_history(&self, history: &[UndoTransaction]) {
        let Ok(json) = serde_json::to_string_pretty(history) else {
            return;
        };
        let tmp = self
            .state_dir
            .join(format!("undo_history.json.tmp.{}", std::process::id()));
        if fs::write(&tmp, json).is_err() {
            return;
        }
        let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600));
        let _ = fs::rename(&tmp, self.history_file());
    }

    fn push_transaction(&self, tx: UndoTransaction) {
        let mut history = self.load_history();
        history.push(tx);
        if history.len() > 25 {
            let drain_count = history.len() - 25;
            let pruned: Vec<UndoTransaction> = history.drain(0..drain_count).collect();
            for old_tx in pruned {
                let old_dir = self.state_dir.join(&old_tx.tx_id);
                let _ = fs::remove_dir_all(&old_dir);
            }
        }
        self.save_history(&history);
    }

    /// Record a 0-byte Btrfs CoW reflink snapshot of all files BEFORE applying a bundled transaction.
    pub fn create_snapshot(
        &self,
        summary: &str,
        target_files: &[PathBuf],
    ) -> Result<UndoTransaction, String> {
        let now_millis = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let tx_id = next_tx_id(now_millis);
        let tx_dir = self.state_dir.join(&tx_id);
        fs::create_dir_all(&tx_dir).map_err(|e| e.to_string())?;

        let mut entries = Vec::new();
        for (idx, file_path) in target_files.iter().enumerate() {
            if !file_path.exists() {
                continue;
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
                    &file_path.to_string_lossy(),
                    &backup_path.to_string_lossy(),
                ])
                .status();

            if status.map(|s| !s.success()).unwrap_or(true) {
                // F-68: a failed backup must NEVER be reported as a restorable snapshot.
                fs::copy(file_path, &backup_path).map_err(|e| {
                    format!("Backup von '{}' fehlgeschlagen: {}", file_path.display(), e)
                })?;
            }

            entries.push(UndoFileEntry {
                original_path: file_path.to_string_lossy().to_string(),
                backup_reflink_path: backup_path.to_string_lossy().to_string(),
                created: false,
            });
        }

        let tx = UndoTransaction {
            tx_id,
            timestamp_epoch: (now_millis / 1000) as u64,
            summary: summary.to_string(),
            files: entries,
        };
        self.push_transaction(tx.clone());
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
        let now_millis = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let tx = UndoTransaction {
            tx_id: next_tx_id(now_millis),
            timestamp_epoch: (now_millis / 1000) as u64,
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
        self.push_transaction(tx.clone());
        Ok(tx)
    }

    /// OS-wide `Strg+Z`: Restore the most recent transaction atomically in < 2 ms.
    ///
    /// Zweiphasig und ehrlich: erst ALLE Einträge validieren, dann anwenden.
    /// Die Transaktion bleibt in der History, solange nicht alles wiederhergestellt ist.
    pub fn undo_last(&self) -> Result<UndoTransaction, String> {
        let mut history = self.load_history();
        let last_tx = history
            .last()
            .cloned()
            .ok_or_else(|| "Kein Rückgängig-Punkt auf dem Undo-Stapel vorhanden.".to_string())?;

        // Phase 1: vollständige Validierung - bei einem Fehler wird nichts verändert.
        for entry in &last_tx.files {
            let home = self.home_dir.to_str().unwrap_or("");
            if is_forbidden_undo_target(home, &entry.original_path) {
                return Err(format!(
                    "Undo-Ziel '{}' liegt außerhalb des erlaubten Undo-Bereichs und wurde blockiert.",
                    entry.original_path
                ));
            }
            let orig = Path::new(&entry.original_path);
            if orig.is_symlink() {
                return Err(format!(
                    "Sicherheitsverstoß: Undo-Ziel '{}' ist ein symbolischer Link.",
                    entry.original_path
                ));
            }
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
            let status = Command::new("cp")
                .args([
                    "--reflink=auto",
                    "-f",
                    &entry.backup_reflink_path,
                    &entry.original_path,
                ])
                .status();
            if status.map(|s| s.success()).unwrap_or(false) {
                restored += 1;
            } else {
                match fs::copy(backup, orig) {
                    Ok(_) => restored += 1,
                    Err(e) => errors.push(format!("{}: {}", entry.original_path, e)),
                }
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
        self.save_history(&history);

        // F-71: Clean up transaction backup directory after successful undo
        let tx_dir = self.state_dir.join(&last_tx.tx_id);
        let _ = fs::remove_dir_all(&tx_dir);

        Ok(last_tx)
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
        let _tx = mgr
            .create_snapshot("test", std::slice::from_ref(&target))
            .unwrap();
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

            let tx = mgr
                .create_snapshot("mixed", &[good_path.clone(), bad_path.clone()])
                .unwrap();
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
