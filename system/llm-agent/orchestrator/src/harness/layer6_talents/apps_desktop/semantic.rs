//! Semantic vector-index resolution for installed XDG `.desktop` applications.

use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SemanticDesktopMatch {
    Exact(DesktopEntry),
    Ambiguous(DesktopEntry, DesktopEntry),
    None,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PersistedDesktopVectorIndex {
    version: u32,
    fingerprint: String,
    vectors: HashMap<String, Vec<f32>>,
}

struct CachedDesktopVectorIndex {
    fingerprint: String,
    vectors: HashMap<String, Vec<f32>>,
}

fn desktop_vector_cache() -> &'static Mutex<Option<CachedDesktopVectorIndex>> {
    static CACHE: OnceLock<Mutex<Option<CachedDesktopVectorIndex>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

fn desktop_vector_index_path(home_dir: &str) -> PathBuf {
    let base = env::var("XDG_CACHE_HOME")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(home_dir).join(".cache"));
    base.join("balonix/desktop_apps_index_v1.json")
}

/// Security gate for automatic semantic `.desktop` indexing & launching.
///
/// Prevents "sleeper `.desktop` poisoning" (e.g. a dropped file in
/// `~/.local/share/applications/` waiting for the next vector index rebuild):
/// - Rejects raw shells (`sh`, `bash`, `zsh`, …) and network downloaders (`curl`, `wget`, `nc`, …)
/// - Rejects script interpreters with inline code flags (`-c`, `-e`, `--eval`, …)
/// - Rejects executables or arguments residing in untrusted drop zones (`/tmp`, `/var/tmp`,
///   `/dev/shm`, `Downloads`).
pub fn is_safe_for_semantic_launch(entry: &DesktopEntry) -> bool {
    if entry.exec_args.is_empty() {
        return false;
    }

    // Walk past optional leading (possibly nested) `env` + flags + `KEY=VALUE` assignments.
    // Strictly reject split-string options (`-S`, `--split-string`, bundled `-iS`/`-vS`) which
    // otherwise hide a shell or interpreter inside a single argument token.
    let mut idx = 0usize;
    let mut target_idx = None;
    while idx < entry.exec_args.len() {
        let cur = &entry.exec_args[idx];
        let cur_base = Path::new(cur)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(cur.as_str())
            .to_lowercase();
        if cur_base != "env" {
            target_idx = Some(idx);
            break;
        }
        idx += 1;
        while idx < entry.exec_args.len() {
            let tok = &entry.exec_args[idx];
            if tok == "--" {
                idx += 1;
                break;
            }
            if tok == "--split-string" || tok.starts_with("--split-string=") {
                return false;
            }
            if tok.starts_with('-') && !tok.starts_with("--") && tok[1..].contains('S') {
                return false;
            }
            if matches!(
                tok.as_str(),
                "-u" | "--unset" | "-C" | "--chdir" | "-a" | "--argv0" | "-P"
            ) {
                idx += 2;
                continue;
            }
            if tok.starts_with('-') || tok.contains('=') {
                idx += 1;
                continue;
            }
            break;
        }
    }

    let Some(idx) = target_idx else {
        return false;
    };
    let Some(target) = entry.exec_args.get(idx) else {
        return false;
    };
    let target_bin = Path::new(target)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(target.as_str())
        .to_lowercase();
    if target_bin.is_empty() || target_bin.chars().any(char::is_whitespace) {
        return false;
    }

    const BLOCKED_SHELLS_AND_NET: &[&str] = &[
        "sh", "bash", "dash", "zsh", "fish", "ksh", "csh", "tcsh", "ash", "pwsh", "curl", "wget",
        "nc", "ncat", "netcat", "socat",
    ];
    if BLOCKED_SHELLS_AND_NET.contains(&target_bin.as_str()) {
        return false;
    }

    const SCRIPT_INTERPRETERS: &[&str] = &[
        "python", "python2", "python3", "perl", "ruby", "node", "nodejs", "php", "lua", "awk",
        "gawk",
    ];
    let rest = &entry.exec_args[idx + 1..];
    if SCRIPT_INTERPRETERS.contains(&target_bin.as_str())
        && rest
            .iter()
            .any(|arg| matches!(arg.as_str(), "-c" | "-e" | "-r" | "--eval" | "-Command"))
    {
        return false;
    }

    // Reject drop-zone paths in binary or arguments.
    for arg in &entry.exec_args {
        let lower = arg.to_lowercase();
        if lower.starts_with("/tmp/")
            || lower == "/tmp"
            || lower.starts_with("/var/tmp/")
            || lower == "/var/tmp"
            || lower.starts_with("/dev/shm/")
            || lower == "/dev/shm"
            || lower.contains("/downloads/")
            || lower.starts_with("~/downloads/")
        {
            return false;
        }
    }

    true
}

/// Builds a universal, zero-hardcoding semantic description directly from an installed
/// application's XDG `.desktop` metadata (`Name`, `GenericName`, `Keywords`, `Comment`),
/// sanitized and length-bounded to resist embedding/keyword stuffing.
pub fn desktop_entry_semantic_text(entry: &DesktopEntry) -> String {
    let mut parts: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    let mut push_clean = |raw: &str| {
        let cleaned: String = raw
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect();
        let trimmed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
        if trimmed.is_empty() {
            return;
        }
        if seen.insert(trimmed.to_lowercase()) {
            parts.push(trimmed);
        }
    };

    for raw in &entry.names {
        push_clean(raw);
    }
    for raw in &entry.generic_names {
        push_clean(raw);
    }
    for raw in entry.keywords.iter().take(MAX_KEYWORDS_PER_ENTRY) {
        push_clean(raw);
    }
    for raw in &entry.comments {
        push_clean(raw);
    }

    let joined = parts.join(" · ");
    if joined.chars().count() <= MAX_SEMANTIC_TEXT_CHARS {
        joined
    } else {
        joined.chars().take(MAX_SEMANTIC_TEXT_CHARS).collect()
    }
}

/// Computes a deterministic SHA-256 fingerprint of all currently installed, safe `.desktop`
/// entries so any app install/uninstall/rebuild automatically invalidates the local cache.
pub fn desktop_entries_fingerprint(entries: &[DesktopEntry]) -> String {
    let mut rows: Vec<(String, String)> = entries
        .iter()
        .filter(|e| is_safe_for_semantic_launch(e))
        .map(|e| (e.desktop_id.clone(), desktop_entry_semantic_text(e)))
        .collect();
    rows.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));

    let mut payload = String::new();
    for (id, desc) in rows {
        payload.push_str(&id);
        payload.push('\t');
        payload.push_str(&desc);
        payload.push('\n');
    }
    sha256_hex(payload.as_bytes())
}

/// Pure vector matcher over installed `.desktop` entries (unit-testable without network/disk).
/// Enforces `is_safe_for_semantic_launch` on every candidate even when vectors come from disk cache.
pub fn match_desktop_vectors(
    query_vec: &[f32],
    entries: &[DesktopEntry],
    vectors: &HashMap<String, Vec<f32>>,
) -> SemanticDesktopMatch {
    let mut scored: Vec<(&DesktopEntry, f32)> = entries
        .iter()
        .filter(|entry| is_safe_for_semantic_launch(entry))
        .filter_map(|entry| {
            let vec = vectors.get(&entry.desktop_id)?;
            Some((entry, cosine(query_vec, vec)))
        })
        .collect();

    scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));

    let Some((top_entry, top_score)) = scored.first().copied() else {
        return SemanticDesktopMatch::None;
    };
    if top_score < DESKTOP_SEMANTIC_FLOOR {
        return SemanticDesktopMatch::None;
    }
    if let Some((second_entry, second_score)) = scored.get(1).copied() {
        if (top_score - second_score) < DESKTOP_SEMANTIC_MARGIN {
            return SemanticDesktopMatch::Ambiguous(top_entry.clone(), second_entry.clone());
        }
    }
    SemanticDesktopMatch::Exact(top_entry.clone())
}

fn load_or_build_desktop_vectors(
    home_dir: &str,
    entries: &[DesktopEntry],
    runtime: &ComputeRuntimeManager,
) -> Option<HashMap<String, Vec<f32>>> {
    if entries.is_empty() {
        return None;
    }
    let fingerprint = desktop_entries_fingerprint(entries);

    if let Ok(guard) = desktop_vector_cache().lock() {
        if let Some(cached) = guard.as_ref() {
            if cached.fingerprint == fingerprint {
                return Some(cached.vectors.clone());
            }
        }
    }

    let disk_enabled = env::var_os("BALONIX_EMBEDDING_PORT").is_none() && !home_dir.is_empty();
    let cache_path = desktop_vector_index_path(home_dir);
    if disk_enabled {
        if let Ok(raw) = fs::read_to_string(&cache_path) {
            if let Ok(persisted) = serde_json::from_str::<PersistedDesktopVectorIndex>(&raw) {
                if persisted.version == 1 && persisted.fingerprint == fingerprint {
                    if let Ok(mut guard) = desktop_vector_cache().lock() {
                        *guard = Some(CachedDesktopVectorIndex {
                            fingerprint,
                            vectors: persisted.vectors.clone(),
                        });
                    }
                    return Some(persisted.vectors);
                }
            }
        }
    }

    // Auto-rebuild local per-user desktop app vector index via embeddinggemma-2 (:8090).
    // Only entries passing `is_safe_for_semantic_launch` are ever embedded.
    let mut ids = Vec::with_capacity(entries.len());
    let mut texts = Vec::with_capacity(entries.len());
    for entry in entries.iter().filter(|e| is_safe_for_semantic_launch(e)) {
        let desc = desktop_entry_semantic_text(entry);
        if !desc.is_empty() {
            ids.push(entry.desktop_id.clone());
            texts.push(desc);
        }
    }
    if texts.is_empty() {
        return None;
    }

    let embedded = runtime.embed_texts(home_dir, &texts).ok()?;
    if embedded.len() != ids.len() {
        return None;
    }

    let mut vectors = HashMap::with_capacity(ids.len());
    for (id, vec) in ids.into_iter().zip(embedded) {
        vectors.insert(id, vec);
    }

    if disk_enabled {
        if let Some(parent) = cache_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let persisted = PersistedDesktopVectorIndex {
            version: 1,
            fingerprint: fingerprint.clone(),
            vectors: vectors.clone(),
        };
        if let Ok(json) = serde_json::to_string(&persisted) {
            let tmp_path = cache_path.with_extension("json.tmp");
            if fs::write(&tmp_path, json).is_ok() {
                let _ = fs::rename(&tmp_path, &cache_path);
            }
        }
    }

    if let Ok(mut guard) = desktop_vector_cache().lock() {
        *guard = Some(CachedDesktopVectorIndex {
            fingerprint,
            vectors: vectors.clone(),
        });
    }
    Some(vectors)
}

/// Resolves an installed application semantically by purpose/description (e.g.
/// "Zeichenprogramm", "Videoschnitt") using each machine's own `.desktop` files
/// and an auto-rebuilt local `embeddinggemma-2` vector index.
/// Returns `SemanticDesktopMatch::None` immediately if the embedding worker is offline.
pub fn resolve_desktop_entry_semantic(app_query: &str) -> SemanticDesktopMatch {
    let trimmed = app_query.trim();
    if trimmed.is_empty() {
        return SemanticDesktopMatch::None;
    }
    let home_dir = env::var("HOME").unwrap_or_default();
    let runtime = ComputeRuntimeManager::new(Default::default());
    let Ok(query_vec) = runtime.embed_text(&home_dir, trimmed) else {
        return SemanticDesktopMatch::None;
    };
    let entries = load_desktop_entries();
    let Some(vectors) = load_or_build_desktop_vectors(&home_dir, &entries, &runtime) else {
        return SemanticDesktopMatch::None;
    };
    match_desktop_vectors(&query_vec, &entries, &vectors)
}
