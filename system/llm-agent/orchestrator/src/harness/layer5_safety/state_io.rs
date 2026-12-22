//! Shared crash-safe, private (`0o600`), symlink-safe state persistence and advisory
//! file locking for Level-2/3 agent stores (R-01: one implementation, pure safe Rust).

use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

static TMP_SEQ: AtomicU64 = AtomicU64::new(1);
static LOCK_MAP: OnceLock<Mutex<HashMap<PathBuf, Arc<Mutex<()>>>>> = OnceLock::new();

pub fn now_epoch_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn now_epoch_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Generates a unique hex nonce (128-bit from `/dev/urandom`, falling back to
/// pid + timestamp + atomic sequence only if `/dev/urandom` is unavailable).
pub fn random_nonce_hex() -> String {
    use std::io::Read;
    let mut buf = [0u8; 16];
    if let Ok(mut f) = fs::File::open("/dev/urandom") {
        if f.read_exact(&mut buf).is_ok() {
            return buf.iter().map(|b| format!("{:02x}", b)).collect();
        }
    }
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!(
        "{:08x}{:016x}{:08x}",
        std::process::id(),
        nanos as u64,
        seq as u32
    )
}

/// Reads Linux `/proc/<pid>/stat` field 22 (`starttime` in clock ticks since boot).
/// Splits after the LAST `)` so process names containing spaces or parens cannot shift fields.
pub fn read_proc_starttime(pid: u32) -> Option<u64> {
    let raw = fs::read_to_string(format!("/proc/{}/stat", pid)).ok()?;
    let rparen = raw.rfind(')')?;
    let tail = raw.get(rparen + 1..)?;
    let fields: Vec<&str> = tail.split_whitespace().collect();
    // Field 3 (`state`) is index 0, so field 22 (`starttime`) is index 19.
    fields.get(19)?.parse::<u64>().ok()
}

/// Atomically writes `data` via a unique sibling temp file (`create_new`, `O_NOFOLLOW`,
/// mode `0o600`), calls `sync_all()`, and atomically renames onto `path`.
pub fn atomic_write_private(path: &Path, data: &[u8]) -> Result<(), String> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)
        .map_err(|e| format!("Verzeichnis {} nicht anlegbar: {}", parent.display(), e))?;
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("state");

    let mut tmp_path = PathBuf::new();
    let mut file = None;
    for _ in 0..16 {
        let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        tmp_path = parent.join(format!(
            ".{}.tmp.{}_{}_{}",
            name,
            std::process::id(),
            seq,
            nanos
        ));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
            .mode(0o600)
            .open(&tmp_path)
        {
            Ok(f) => {
                file = Some(f);
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => {
                return Err(format!(
                    "Temp-Datei {} nicht anlegbar: {}",
                    tmp_path.display(),
                    e
                ))
            }
        }
    }

    let mut file = file.ok_or_else(|| {
        format!(
            "Konnte nach 16 Versuchen keine eindeutige Temp-Datei für {} anlegen.",
            path.display()
        )
    })?;

    if let Err(e) = file.write_all(data).and_then(|_| file.sync_all()) {
        let _ = fs::remove_file(&tmp_path);
        return Err(format!("Schreibfehler bei {}: {}", path.display(), e));
    }
    drop(file);

    // Ensure target itself is not a directory; rename replaces symlinks atomically.
    if let Err(e) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(format!(
            "Atomares Umbenennen nach {} fehlgeschlagen: {}",
            path.display(),
            e
        ));
    }
    Ok(())
}

/// Reads a UTF-8 state file without following a leaf symlink (`O_NOFOLLOW`).
pub fn read_no_follow(path: &Path) -> std::io::Result<String> {
    use std::io::Read;
    let mut file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(path)?;
    let mut out = String::new();
    file.read_to_string(&mut out)?;
    Ok(out)
}

/// Preserves a corrupt state file under `<path>.corrupt-<epoch_ms>-<seq>` without
/// overwriting any previous backup, so user state is never silently wiped.
pub fn preserve_corrupt_file(path: &Path) -> Option<PathBuf> {
    if fs::symlink_metadata(path).is_err() {
        return None;
    }
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let fname = path.file_name()?.to_string_lossy();
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let backup = parent.join(format!("{}.corrupt-{}-{}", fname, now_epoch_millis(), seq));
    match fs::rename(path, &backup) {
        Ok(()) => {
            eprintln!(
                "⚠ Korrupte Zustandsdatei wurde als {} gesichert.",
                backup.display()
            );
            Some(backup)
        }
        Err(e) => {
            eprintln!(
                "⚠ Konnte korrupte Zustandsdatei {} nicht sichern: {}",
                path.display(),
                e
            );
            None
        }
    }
}

/// Resolves the kernel-verified path of an open directory file descriptor via `/proc/self/fd`.
pub fn resolve_dir_fd_path(dir_file: &fs::File) -> std::io::Result<PathBuf> {
    use std::os::fd::AsRawFd;
    fs::read_link(format!("/proc/self/fd/{}", dir_file.as_raw_fd()))
}

fn process_mutex_for(lock_path: &Path) -> Arc<Mutex<()>> {
    let key = fs::canonicalize(lock_path).unwrap_or_else(|_| lock_path.to_path_buf());
    let map = LOCK_MAP.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = map.lock().unwrap_or_else(|e| e.into_inner());
    guard
        .entry(key)
        .or_insert_with(|| Arc::new(Mutex::new(())))
        .clone()
}

fn lock_holder_is_stale(lock_path: &Path) -> bool {
    let Ok(raw) = read_no_follow(lock_path) else {
        return false;
    };
    let mut parts = raw.split_whitespace();
    let Some(pid) = parts.next().and_then(|s| s.parse::<u32>().ok()) else {
        // Empty/partial lock file: wait for grace period instead of stealing immediately.
        return fs::symlink_metadata(lock_path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| SystemTime::now().duration_since(t).ok())
            .is_some_and(|age| age >= Duration::from_secs(5));
    };
    let expected_start = parts.next().and_then(|s| s.parse::<u64>().ok());
    let actual_start = read_proc_starttime(pid);
    match (expected_start, actual_start) {
        (_, None) => true,
        (Some(exp), Some(act)) => exp != act,
        (None, Some(_)) => false,
    }
}

/// Runs `f` while holding both an intra-process mutex and an inter-process `create_new`
/// lockfile stamped with `<pid> <starttime>`. Cleans up stale locks from dead PIDs.
pub fn with_file_lock<T, F>(lock_path: &Path, f: F) -> Result<T, String>
where
    F: FnOnce() -> T,
{
    let proc_mutex = process_mutex_for(lock_path);
    let _in_proc = proc_mutex.lock().unwrap_or_else(|e| e.into_inner());

    if let Some(parent) = lock_path.parent() {
        let _ = fs::create_dir_all(parent);
    }

    let deadline = SystemTime::now() + Duration::from_secs(3);
    let my_pid = std::process::id();
    let my_start = read_proc_starttime(my_pid);
    let stamp = match my_start {
        Some(st) => format!("{} {}\n", my_pid, st),
        None => format!("{}\n", my_pid),
    };

    loop {
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
            .mode(0o600)
            .open(lock_path)
        {
            Ok(mut lf) => {
                let _ = lf.write_all(stamp.as_bytes());
                let _ = lf.sync_all();
                drop(lf);
                struct LockGuard(PathBuf);
                impl Drop for LockGuard {
                    fn drop(&mut self) {
                        let _ = fs::remove_file(&self.0);
                    }
                }
                let _guard = LockGuard(lock_path.to_path_buf());
                return Ok(f());
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                if lock_holder_is_stale(lock_path) {
                    let _ = fs::remove_file(lock_path);
                    continue;
                }
                if SystemTime::now() >= deadline {
                    return Err(format!(
                        "Timeout beim Warten auf Dateisperre {}.",
                        lock_path.display()
                    ));
                }
                thread::sleep(Duration::from_millis(5));
            }
            Err(e) => {
                return Err(format!(
                    "Dateisperre {} nicht anlegbar: {}",
                    lock_path.display(),
                    e
                ))
            }
        }
    }
}
