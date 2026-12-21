//! Perceptual & Filesystem Search (Talent: perceptual_search)

use crate::harness::layer5_safety::{SafetyCage, SafetyZone};
use crate::harness::layer7_memory::MemoryStore;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::io::AsRawFd;
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Mutex, OnceLock};

/// Wartet bis zu `timeout_ms` auf lesbare Daten am FD (blockiert also nie unbegrenzt).
fn wait_readable(fd: std::os::raw::c_int, timeout_ms: i32) -> bool {
    let mut pfd = libc::pollfd {
        fd,
        events: libc::POLLIN,
        revents: 0,
    };
    // SAFETY: `pfd` zeigt auf genau ein gültiges `pollfd`-Element; poll verändert nur dieses.
    unsafe { libc::poll(&mut pfd, 1, timeout_ms) > 0 && (pfd.revents & libc::POLLIN) != 0 }
}

struct SearchStdioWorker {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

impl SearchStdioWorker {
    fn spawn(py_bin: &str, helper_script: &Path, home_dir: &str) -> Option<Self> {
        let mut child = Command::new(py_bin)
            .args([helper_script.to_string_lossy().as_ref(), "--stdio-worker"])
            .env("HOME", home_dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let stdin = child.stdin.take()?;
        let stdout = BufReader::new(child.stdout.take()?);
        Some(Self {
            child,
            stdin,
            stdout,
        })
    }

    fn query(
        &mut self,
        home_dir: &str,
        query: &str,
        limit: usize,
    ) -> Option<Vec<serde_json::Value>> {
        let req = serde_json::json!({
            "home_dir": home_dir,
            "query": query,
            "limit": limit,
        });
        writeln!(self.stdin, "{}", req).ok()?;
        self.stdin.flush().ok()?;
        // Lese-Timeout: hängt der Worker (Indexer-Lock, DB-Lock), geben wir nach 3 s auf.
        // Der Aufrufer verwirft uns dann und spawnt einen frischen Worker (Recovery).
        let fd = self.stdout.get_ref().as_raw_fd();
        if !wait_readable(fd, 3000) {
            return None;
        }
        let mut line = String::new();
        let n = self.stdout.read_line(&mut line).ok()?;
        if n == 0 {
            return None;
        }
        serde_json::from_str::<Vec<serde_json::Value>>(line.trim()).ok()
    }
}

impl Drop for SearchStdioWorker {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn search_worker_slot() -> &'static Mutex<Option<SearchStdioWorker>> {
    static SLOT: OnceLock<Mutex<Option<SearchStdioWorker>>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(None))
}

/// Fast Perceptual & Filesystem Search across watched folders and index.sqlite with Zero-Ghost guarantee.
pub fn execute_perceptual_search(
    home_dir: &str,
    query: &str,
    limit: usize,
) -> Vec<serde_json::Value> {
    // 1. Only invoke SQLite retriever if index.sqlite actually exists in home_dir (< 2 µs check).
    let db_path = Path::new(home_dir).join(".local/share/balonix/index.sqlite");
    if db_path.exists() {
        let helper_script = crate::harness::resolve_balonix_root(home_dir)
            .join("scripts/desktop_apps/balonix_search_query.py");
        if helper_script.exists() {
            let py_bin = crate::harness::resolve_system_bin("python3");

            // Fast path: on-demand stdio worker (~2.5 ms warm; auto-exits after idle timeout)
            if let Ok(mut guard) = search_worker_slot().lock() {
                if let Some(w) = guard.as_mut() {
                    if matches!(w.child.try_wait(), Ok(Some(_))) {
                        *guard = None;
                    }
                }
                if guard.is_none() {
                    *guard = SearchStdioWorker::spawn(&py_bin, &helper_script, home_dir);
                }
                let mut res = guard.as_mut().and_then(|w| w.query(home_dir, query, limit));
                if res.is_none() {
                    *guard = SearchStdioWorker::spawn(&py_bin, &helper_script, home_dir);
                    res = guard.as_mut().and_then(|w| w.query(home_dir, query, limit));
                }
                if let Some(hits) = res {
                    if !hits.is_empty() {
                        return MemoryStore::enforce_zero_ghost_files(hits);
                    }
                }
            } else if let Ok(output) = Command::new(&py_bin)
                .args([&helper_script.to_string_lossy(), query])
                .env("HOME", home_dir)
                .output()
            {
                if output.status.success() {
                    if let Ok(hits) =
                        serde_json::from_slice::<Vec<serde_json::Value>>(&output.stdout)
                    {
                        if !hits.is_empty() {
                            return MemoryStore::enforce_zero_ghost_files(hits);
                        }
                    }
                }
            }
        }
    }

    // 2. Direct filesystem fallback across watched folders with stop-word elimination
    let store = MemoryStore::new(home_dir);
    let cfg = store.load_config();
    let terms = extract_search_terms(query);

    if terms.is_empty() {
        return Vec::new();
    }

    let mut results = Vec::new();
    for folder in &cfg.watched_folders {
        let root = Path::new(folder);
        if !root.exists() {
            continue;
        }
        walk_search(root, 0, 4, &terms, &mut results, limit);
        if results.len() >= limit {
            break;
        }
    }

    MemoryStore::enforce_zero_ghost_files(results)
}

/// Strips conversational German & English stop-words and returns clean search stems.
pub fn extract_search_terms(raw_query: &str) -> Vec<String> {
    let stopwords = [
        "ich", "du", "er", "sie", "es", "wir", "ihr", "mich", "mir", "dir", "ihn", "ihm", "uns",
        "euch", "suche", "such", "sucht", "finde", "find", "findest", "zeig", "zeige", "zeigste",
        "nach", "mach", "dem", "der", "die", "das", "des", "den", "ein", "eine", "einen", "einem",
        "einer", "eines", "über", "unter", "vor", "hinter", "neben", "an", "auf", "in", "im",
        "ins", "aus", "von", "vom", "mit", "bei", "beim", "zu", "zum", "zur", "für", "fuer",
        "gegen", "ohne", "um", "durch", "ist", "sind", "war", "waren", "wird", "werden", "wurde",
        "wurden", "hat", "haben", "hatte", "hatten", "mein", "meine", "meinen", "meiner", "meines",
        "dein", "deine", "deinen", "sein", "seine", "ihr", "ihre", "wo", "wie", "bitte", "mal",
        "alle", "aller", "allen", "alles", "search", "find", "show", "look", "looking", "for",
        "the", "a", "an", "my", "your",
    ];

    let lower = raw_query.to_lowercase();
    let tokens: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric() && c != '-')
        .filter(|s| !s.is_empty())
        .collect();

    let mut terms = Vec::new();
    for t in &tokens {
        if !stopwords.contains(t) && t.len() >= 2 {
            terms.push(t.to_string());
        }
    }

    if terms.is_empty() {
        tokens
            .into_iter()
            .filter(|s| s.len() >= 2)
            .map(|s| s.to_string())
            .collect()
    } else {
        terms
    }
}

pub(crate) fn walk_search(
    dir: &Path,
    depth: usize,
    max_depth: usize,
    terms: &[String],
    results: &mut Vec<serde_json::Value>,
    limit: usize,
) {
    if depth > max_depth || results.len() >= limit {
        return;
    }
    let entries = match fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return,
    };

    for entry in entries.flatten() {
        if results.len() >= limit {
            break;
        }
        let path = entry.path();
        if entry.file_type().map(|ft| ft.is_symlink()).unwrap_or(true) {
            continue;
        }
        let path_str = path.to_string_lossy();
        if SafetyCage::classify_path_zone(&path_str) == SafetyZone::BlackForbidden {
            continue;
        }
        let fname = entry.file_name().to_string_lossy().to_string();
        if fname.starts_with('.') || fname == "target" || fname == "node_modules" {
            continue;
        }
        let fname_lower = fname.to_lowercase();
        let path_lower = path.to_string_lossy().to_lowercase();

        if path.is_file() {
            let matched = terms
                .iter()
                .all(|t| fname_lower.contains(t) || path_lower.contains(t));
            if matched {
                let ext = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("")
                    .to_lowercase();
                let media_type = match ext.as_str() {
                    "png" | "jpg" | "jpeg" | "webp" | "gif" | "svg" => "image",
                    "pdf" => "pdf",
                    "mp3" | "wav" | "flac" | "ogg" => "audio",
                    "mp4" | "mkv" | "webm" => "video",
                    "nix" | "rs" | "py" | "qml" | "kdl" | "md" => "code",
                    _ => "file",
                };
                let full_str = path.to_string_lossy().to_string();
                let preview_img = if media_type == "image" {
                    full_str.clone()
                } else {
                    String::new()
                };
                let open_cmd = match media_type {
                    "pdf" => vec!["zathura".to_string(), "--".to_string(), full_str.clone()],
                    "image" => vec!["xdg-open".to_string(), full_str.clone()],
                    _ => vec!["xdg-open".to_string(), full_str.clone()],
                };
                results.push(serde_json::json!({
                    "filename": fname,
                    "path": full_str,
                    "media_type": media_type,
                    "preview_image": preview_img,
                    "open_cmd": open_cmd
                }));
            }
        } else if path.is_dir() {
            walk_search(&path, depth + 1, max_depth, terms, results, limit);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn wait_readable_times_out_and_wakes_on_data() {
        let (reader, mut writer) = std::io::pipe().unwrap();
        assert!(
            !wait_readable(reader.as_raw_fd(), 50),
            "ohne Daten muss nach dem Timeout abgebrochen werden"
        );
        writer.write_all(b"x").unwrap();
        assert!(
            wait_readable(reader.as_raw_fd(), 500),
            "mit Daten muss es sofort weitergehen"
        );
    }
}
