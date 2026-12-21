#!/usr/bin/env python3
"""
BalonixOS — Fast Perceptual Search & SQLite Index Retriever (Level 2/3)
Queries ~/.local/share/balonix/index.sqlite with FTS5, path matching, and stop-word elimination.
Returns JSON list of validated, existing file hits (Zero-Ghost Guarantee).
"""

import os
import select
import sys
import json
import re
import sqlite3
from pathlib import Path
from typing import Optional

GERMAN_STOPWORDS = {
    "ich", "du", "er", "sie", "es", "wir", "ihr", "mich", "mir", "dir", "ihn", "ihm", "uns", "euch",
    "suche", "such", "sucht", "finde", "find", "findest", "zeig", "zeige", "zeigste",
    "nach", "dem", "der", "die", "das", "des", "den", "ein", "eine", "einen", "einem", "einer", "eines",
    "über", "ueber", "unter", "vor", "hinter", "neben", "an", "auf", "in", "im", "ins", "aus", "von", "vom",
    "mit", "bei", "beim", "zu", "zum", "zur", "für", "fuer", "gegen", "ohne", "um", "durch",
    "ist", "sind", "war", "waren", "wird", "werden", "wurde", "wurden", "hat", "haben", "hatte", "hatten",
    "redet", "spricht", "geht", "behandelt", "gibt", "kann", "kannst", "worum", "welche", "welcher", "welches",
    "mein", "meine", "meinen", "meiner", "meines", "dein", "deine", "deinen", "sein", "seine", "ihr", "ihre",
    "wo", "wie", "bitte", "mal", "alle", "aller", "allen", "alles",
    "neu", "neue", "neues", "neuen", "neuer"
}

ENGLISH_STOPWORDS = {
    "i", "you", "he", "she", "it", "we", "they", "me", "him", "her", "us", "them", "my", "your", "his", "their", "our",
    "search", "find", "show", "look", "looking", "for", "about", "the", "a", "an", "of", "to", "in", "on", "at",
    "by", "with", "from", "as", "into", "like", "through", "after", "over", "between", "out", "against",
    "during", "without", "before", "under", "around", "among", "is", "are", "was", "were", "be", "been", "being",
    "have", "has", "had", "do", "does", "did", "which", "what", "where"
}

ALL_STOPWORDS = GERMAN_STOPWORDS | ENGLISH_STOPWORDS

GENERIC_PDF_CATEGORIES = {"buch", "bücher", "buecher", "büchern", "book", "books", "ebook", "ebooks", "dokument", "dokumente", "document", "documents", "pdf", "pdfs"}
GENERIC_IMAGE_CATEGORIES = {"bild", "bilder", "foto", "fotos", "image", "images", "photo", "photos", "picture", "pictures"}
GENERIC_AUDIO_CATEGORIES = {"audio", "musik", "music", "song", "songs", "track", "tracks", "mp3"}
GENERIC_VIDEO_CATEGORIES = {"video", "videos", "film", "filme", "movie", "movies", "mp4", "mkv"}
GENERIC_CODE_CATEGORIES = {"code", "script", "skript", "scripts"}

FORBIDDEN_PATH_SUBSTRINGS = (
    "/level0-secrets/",
    "/run/agenix/",
    "/.ssh/",
    "/.gnupg/",
    "/key4.db",
    "/cert9.db",
    "/.age",
    "/shadow",
)

def is_safe_path(p: str) -> bool:
    """Blocks sensitive credentials, keyrings, and Level 0 secrets from ever leaking into search results."""
    norm = p.replace("\\", "/")
    return not any(sub in norm for sub in FORBIDDEN_PATH_SUBSTRINGS)

def escape_like(s: str) -> str:
    """Escapes SQL LIKE wildcard characters to prevent index dumps via '__' or '%' (Red Team SEC-04)."""
    return s.replace("\\", "\\\\").replace("%", "\\%").replace("_", "\\_")


def parse_query(raw_query: str):
    lower = raw_query.lower()
    raw_tokens = re.findall(r'[\w\-]+', lower, re.UNICODE)
    meaningful = [t for t in raw_tokens if t not in ALL_STOPWORDS and len(t) >= 2]

    # Detect generic media-type filter only from true category words (never strip specific nouns like 'vertrag', 'rechnung', 'meme')
    is_pdf = any(t in GENERIC_PDF_CATEGORIES for t in meaningful)
    is_image = any(t in GENERIC_IMAGE_CATEGORIES for t in meaningful)
    is_audio = any(t in GENERIC_AUDIO_CATEGORIES for t in meaningful)
    is_video = any(t in GENERIC_VIDEO_CATEGORIES for t in meaningful)
    is_code = any(t in GENERIC_CODE_CATEGORIES for t in meaningful)

    all_generic_categories = (
        GENERIC_PDF_CATEGORIES | GENERIC_IMAGE_CATEGORIES |
        GENERIC_AUDIO_CATEGORIES | GENERIC_VIDEO_CATEGORIES |
        GENERIC_CODE_CATEGORIES
    )

    content_terms = [t for t in meaningful if t not in all_generic_categories]

    target_media = None
    if is_pdf:
        target_media = "pdf"
    elif is_image:
        target_media = "image"
    elif is_audio:
        target_media = "audio"
    elif is_video:
        target_media = "video"
    elif is_code:
        target_media = "code"

    if not content_terms and not target_media:
        content_terms = meaningful if meaningful else [t for t in raw_tokens if len(t) >= 2]

    return content_terms, target_media


def search_index(home_dir: str, query: str, limit: int = 12):
    """
    Hybrid Search with Reciprocal Rank Fusion (RRF, Cormack et al. 2009 / Chip Huyen Ch. 6).
    Combines:
      - Sparse Stream 1: Exact Filename & Path Token Matching
      - Dense/Content Stream 2: Content Snippet & Chunk Search
    Fused via RRF: score(d) = sum(1 / (60 + rank_i(d)))
    """
    db_path = os.path.join(home_dir, ".local/share/balonix/index.sqlite")
    if not os.path.exists(db_path):
        return []

    content_terms, target_media = parse_query(query)
    if not content_terms and not target_media:
        return []

    conn = sqlite3.connect(db_path)
    conn.execute("PRAGMA busy_timeout = 3000;")
    cursor = conn.cursor()

    sparse_ranks = {}   # path -> (rank, meta)
    content_ranks = {}  # path -> (rank, meta)
    all_metas = {}      # path -> (mtype, thumb, mtime)

    # 1. Stream 1: Path & Filename Search (Sparse Lexical)
    where_clauses = []
    params = []

    if target_media:
        where_clauses.append("media_type = ?")
        params.append(target_media)

    term_clauses = []
    for t in content_terms:
        term_clauses.append("lower(path) LIKE ? ESCAPE '\\'")
        params.append(f"%{escape_like(t)}%")

    if term_clauses:
        where_clauses.append("(" + " AND ".join(term_clauses) + ")")

    sql = "SELECT path, media_type, thumbnail_path, mtime FROM files"
    if where_clauses:
        sql += " WHERE " + " AND ".join(where_clauses)
    sql += " ORDER BY mtime DESC LIMIT ?"
    params.append(limit * 3)

    try:
        cursor.execute(sql, params)
        for rank, (path, mtype, thumb, mtime) in enumerate(cursor.fetchall(), 1):
            if os.path.exists(path) and is_safe_path(path):
                sparse_ranks[path] = rank
                all_metas[path] = (mtype, thumb, mtime or 0)
    except Exception:
        pass

    # 2. Stream 2: Content Chunks & Snippets Search (Trigram FTS5 fast-path with LIKE fallback)
    if content_terms:
        used_fts = False
        if all(len(t) >= 3 for t in content_terms):
            try:
                fts_match_expr = " AND ".join('"' + t.replace('"', '""') + '"' for t in content_terms)
                fts_sql = """
                    SELECT f.path, f.media_type, f.thumbnail_path, f.mtime
                    FROM fts_chunks fts
                    JOIN chunks c ON fts.rowid = c.chunk_id
                    JOIN files f ON c.file_id = f.file_id
                    WHERE fts_chunks MATCH ?
                """
                fts_params = [fts_match_expr]
                if target_media:
                    fts_sql += " AND f.media_type = ?"
                    fts_params.append(target_media)
                fts_sql += " ORDER BY f.mtime DESC LIMIT ?"
                fts_params.append(limit * 3)

                cursor.execute(fts_sql, fts_params)
                for rank, (path, mtype, thumb, mtime) in enumerate(cursor.fetchall(), 1):
                    if os.path.exists(path) and is_safe_path(path):
                        content_ranks[path] = rank
                        if path not in all_metas:
                            all_metas[path] = (mtype, thumb, mtime or 0)
                used_fts = True
            except Exception:
                used_fts = False

        if not used_fts:
            try:
                snippet_clauses = ["lower(c.content_snippet) LIKE ? ESCAPE '\\'" for _ in content_terms]
                fts_sql = f"""
                    SELECT f.path, f.media_type, f.thumbnail_path, f.mtime
                    FROM chunks c
                    JOIN files f ON c.file_id = f.file_id
                    WHERE ({" AND ".join(snippet_clauses)})
                """
                fts_params = [f"%{escape_like(t)}%" for t in content_terms]
                if target_media:
                    fts_sql += " AND f.media_type = ?"
                    fts_params.append(target_media)
                fts_sql += " ORDER BY f.mtime DESC LIMIT ?"
                fts_params.append(limit * 3)

                cursor.execute(fts_sql, fts_params)
                for rank, (path, mtype, thumb, mtime) in enumerate(cursor.fetchall(), 1):
                    if os.path.exists(path) and is_safe_path(path):
                        content_ranks[path] = rank
                        if path not in all_metas:
                            all_metas[path] = (mtype, thumb, mtime or 0)
            except Exception:
                pass

    conn.close()

    if not all_metas:
        return []

    # 3. Reciprocal Rank Fusion (RRF, k=60)
    # RRF(d) = sum(1 / (k + rank_i))
    K_RRF = 60.0
    scored_items = []

    for path, (mtype, thumb, mtime) in all_metas.items():
        score = 0.0
        if path in sparse_ranks:
            score += 1.0 / (K_RRF + sparse_ranks[path])
        if path in content_ranks:
            score += 1.0 / (K_RRF + content_ranks[path])

        # Monotonic recency tie-breaker (newer files get micro-bonus, SEC-05 fixed: no modulo overflow)
        recency_bonus = (float(mtime) / 2_000_000_000.0) * 0.0001
        scored_items.append((score + recency_bonus, path, mtype, thumb))

    # Sort by RRF score descending
    scored_items.sort(key=lambda x: x[0], reverse=True)

    results = []
    for _, path, mtype, thumb in scored_items[:limit]:
        fname = os.path.basename(path)
        open_cmd = ["zathura", "--", path] if mtype == "pdf" else ["xdg-open", path]
        results.append({
            "filename": fname,
            "path": path,
            "media_type": mtype,
            "preview_image": thumb if thumb else (path if mtype == "image" else ""),
            "open_cmd": open_cmd
        })

    return results


def prune_ghosts(home_dir: str) -> int:
    """Removes deleted/moved files and their orphaned chunks/vectors from index.sqlite."""
    db_path = os.path.join(home_dir, ".local/share/balonix/index.sqlite")
    if not os.path.exists(db_path):
        return 0

    conn = sqlite3.connect(db_path)
    # Enable vector extension if available to prune vector tables as well
    ext_path = os.environ.get("SQLITE_VEC_EXT", "")
    if not ext_path:
        # Check standard nix store location
        import glob
        matches = glob.glob("/nix/store/*sqlite-vec*/lib/vec0.so") + glob.glob("/nix/store/*sqlite-vec*/lib/vec0")
        if matches:
            ext_path = matches[0]

    if ext_path and os.path.exists(ext_path if ext_path.endswith(".so") else ext_path + ".so"):
        try:
            conn.enable_load_extension(True)
            conn.load_extension(ext_path)
        except Exception:
            pass

    cursor = conn.cursor()
    pruned_count = 0

    try:
        cursor.execute("SELECT file_id, path FROM files")
        rows = cursor.fetchall()
        ghost_ids = []
        for file_id, path in rows:
            if not os.path.exists(path):
                ghost_ids.append(file_id)

        if ghost_ids:
            cursor.executemany("DELETE FROM chunks WHERE file_id = ?", [(gid,) for gid in ghost_ids])
            cursor.executemany("DELETE FROM files WHERE file_id = ?", [(gid,) for gid in ghost_ids])

            # Clean vector orphans if vec tables exist
            try:
                cursor.execute("DELETE FROM vec_chunks WHERE chunk_id NOT IN (SELECT chunk_id FROM chunks)")
                cursor.execute("DELETE FROM vec_images WHERE chunk_id NOT IN (SELECT chunk_id FROM chunks)")
            except Exception:
                pass

            # Rebuild FTS
            try:
                cursor.execute("INSERT INTO fts_chunks(fts_chunks) VALUES('rebuild')")
            except Exception:
                pass

            conn.commit()
            pruned_count = len(ghost_ids)
    except Exception:
        pass
    finally:
        conn.close()

    return pruned_count


def _resolve_worker_idle_timeout(idle_timeout: Optional[float]) -> float:
    if idle_timeout is not None:
        return max(0.0, float(idle_timeout))
    raw = os.environ.get("BALONIX_SEARCH_WORKER_IDLE_SECS", "60")
    try:
        return max(0.0, float(raw))
    except (TypeError, ValueError):
        return 60.0


def run_stdio_worker(default_home: str, idle_timeout: Optional[float] = None):
    """On-demand JSON-lines stdio worker with automatic idle exit to save RAM."""
    timeout = _resolve_worker_idle_timeout(idle_timeout)
    while True:
        if timeout > 0.0:
            try:
                ready, _, _ = select.select([sys.stdin], [], [], timeout)
            except (OSError, ValueError):
                break
            if not ready:
                break

        raw_line = sys.stdin.readline()
        if not raw_line:
            break
        line = raw_line.strip()
        if not line:
            continue
        try:
            req = json.loads(line)
            h = req.get("home_dir") or default_home
            q = req.get("query") or ""
            lim = int(req.get("limit") or 12)
            res = search_index(h, q, lim)
            sys.stdout.write(json.dumps(res) + "\n")
            sys.stdout.flush()
        except Exception:
            sys.stdout.write("[]\n")
            sys.stdout.flush()


def main():
    if len(sys.argv) < 2:
        print("[]")
        return

    home_dir = os.environ.get("HOME") or os.path.expanduser("~")

    if sys.argv[1] == "--stdio-worker":
        run_stdio_worker(home_dir)
        return

    if sys.argv[1] == "--prune-ghosts":
        count = prune_ghosts(home_dir)
        print(count)
        return

    query = " ".join(sys.argv[1:])
    limit = 12

    results = search_index(home_dir, query, limit)
    print(json.dumps(results))


if __name__ == "__main__":
    main()
