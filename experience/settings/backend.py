"""
BalonixOS Settings 2.0 — Backend-Bridge

Spreche mit `scripts/desktop_apps/settings_backend.py` (kanonische
Desktop-Action-API: 20 Domains, 101 Actions, 89–209 ms gemessen).

Bewusst KEIN Socket und kein Daemon: der Prozess-Aufruf ist billig genug,
und ein Daemon wäre ein zweiter Zustand, der synchron gehalten werden müsste.
Alles läuft in Threads; Ergebnisse werden über GLib.idle_add in die
GTK-Schleife zurückgegeben (GTK ist nicht threadsafe).
"""

import json
import os
import subprocess
import sys
import threading
import time

from gi.repository import GLib

def _resolve_dir(env_var: str, candidates: tuple[str, ...], fallback: str) -> str:
    env_dir = os.environ.get(env_var)
    if env_dir and os.path.isdir(env_dir):
        return env_dir
    for candidate in candidates:
        if candidate and os.path.isdir(candidate):
            return candidate
    return fallback


_HOME_OS_REPO = os.path.join(os.path.expanduser("~"), "balonixOS")
_FILE_OS_REPO = os.path.dirname(
    os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
)

REPO_DIR = _resolve_dir(
    "BALONIX_REPO",
    (_HOME_OS_REPO, "/etc/balonix", _FILE_OS_REPO),
    _HOME_OS_REPO,
)
PERSONAL_REPO_DIR = _resolve_dir(
    "BALONIX_PERSONAL_REPO",
    (
        os.path.join(os.path.expanduser("~"), "balonix-personal"),
        "/etc/balonix-personal",
    ),
    REPO_DIR,
)
BACKEND = os.path.join(REPO_DIR, "scripts", "desktop_apps", "settings_backend.py")


def settings_path(rel: str) -> str:
    """Resolve a path inside the active settings/ directory (personal repo first)."""
    rel_clean = str(rel or "").lstrip("/")
    personal_settings = os.path.join(PERSONAL_REPO_DIR, "settings")
    if os.path.isdir(personal_settings):
        return os.path.join(personal_settings, rel_clean)
    return os.path.join(REPO_DIR, "settings", rel_clean)

CACHE_TTL = 5.0
_domain_cache: dict[str, tuple[float, dict]] = {}
_status_cache: tuple[float, dict] | None = None


def available() -> bool:
    return os.path.exists(BACKEND)


def _run(args: list[str], timeout: int = 35) -> dict:
    if not available():
        return {"_error": f"backend not found: {BACKEND}"}
    try:
        res = subprocess.run(
            [sys.executable, BACKEND, *args],
            capture_output=True,
            text=True,
            timeout=timeout,
        )
        if not res.stdout.strip():
            # `action` liefert bei vielen Pfaden nichts zurück — das ist Erfolg.
            if args and args[0] == "action":
                return {"ok": True}
            return {"_error": (res.stderr or "empty response").strip()[:400]}
        return json.loads(res.stdout)
    except subprocess.TimeoutExpired:
        return {"_error": "backend timeout"}
    except json.JSONDecodeError as exc:
        return {"_error": f"invalid JSON: {exc}"}
    except Exception as exc:
        return {"_error": str(exc)}


def _async(fn, on_done):
    """Im Thread ausführen, im GTK-Hauptthread zurückmelden."""

    def worker():
        result = fn()
        GLib.idle_add(lambda: (on_done(result), False)[1])

    threading.Thread(target=worker, daemon=True).start()


def status(on_done, force: bool = False):
    """Vollstatus (20 Domains). Ein Aufruf beim Start, nicht alle 3 Sekunden."""
    global _status_cache
    if not force and _status_cache and (time.time() - _status_cache[0]) < CACHE_TTL:
        GLib.idle_add(lambda: (on_done(_status_cache[1]), False)[1])
        return

    def load():
        data = _run(["status"])
        if "_error" not in data:
            _status_cache = (time.time(), data)
        return data

    _async(load, on_done)


def query(domain: str, on_done, force: bool = False):
    """Ein Domain-Objekt (z. B. `theme`, `audio`). Gecacht mit TTL."""
    now = time.time()
    hit = _domain_cache.get(domain)
    if not force and hit and (now - hit[0]) < CACHE_TTL:
        result = hit[1]
        GLib.idle_add(lambda: (on_done(result), False)[1])
        return

    def load():
        data = _run(["query", domain])
        if "_error" not in data:
            _domain_cache[domain] = (time.time(), data)
            # Vollstatus ist damit veraltet
            global _status_cache
            _status_cache = None
        return data

    _async(load, on_done)


def action(name: str, *args, on_done=None):
    """Mutation auslösen. Signatur = Name + Positionsargumente (Strings)."""

    def run():
        return _run(["action", name, *[str(a) for a in args[:8]]], timeout=120)

    def finish(result):
        invalidate()
        if on_done:
            on_done(result)

    _async(run, finish)


def invalidate():
    global _status_cache
    _status_cache = None
    _domain_cache.clear()


def _check_git_repo(repo_dir: str) -> tuple[int | None, int | None]:
    """Return (commits_behind_upstream, dirty_file_count) for a git checkout."""
    if not os.path.isdir(os.path.join(repo_dir, ".git")):
        return None, None

    behind: int | None = None
    up = subprocess.run(
        ["git", "-C", repo_dir, "rev-parse", "--abbrev-ref", "--symbolic-full-name", "@{u}"],
        capture_output=True,
        text=True,
        timeout=10,
    )
    if up.returncode == 0 and up.stdout.strip():
        try:
            subprocess.run(
                ["git", "-C", repo_dir, "fetch", "--quiet"],
                capture_output=True,
                timeout=25,
            )
        except subprocess.TimeoutExpired:
            pass
        out = subprocess.run(
            ["git", "-C", repo_dir, "rev-list", "--count", "HEAD..@{u}"],
            capture_output=True,
            text=True,
            timeout=15,
        )
        if out.returncode == 0 and out.stdout.strip().isdigit():
            behind = int(out.stdout.strip())

    st = subprocess.run(
        ["git", "-C", repo_dir, "status", "--porcelain"],
        capture_output=True,
        text=True,
        timeout=15,
    )
    dirty: int | None = None
    if st.returncode == 0:
        dirty = len([ln for ln in st.stdout.splitlines() if ln.strip()])
    return behind, dirty


def _sum_optional(a: int | None, b: int | None) -> int | None:
    if a is None and b is None:
        return None
    return (a or 0) + (b or 0)


def _check_flake_balonix_update(flake_dir: str) -> dict:
    """Inspect flake.lock in `flake_dir` to detect BalonixOS updates (remote or local dev)."""
    result: dict = {
        "update_mode": "single-repo",
        "locked_rev": None,
        "upstream_rev": None,
        "os_update_available": None,
        "os_lock_behind": None,
        "locked_last_modified": None,
    }
    lock_path = os.path.join(flake_dir, "flake.lock")
    if not os.path.isfile(lock_path):
        return result
    try:
        with open(lock_path, encoding="utf-8") as fh:
            lock_data = json.load(fh)
    except (OSError, ValueError):
        return result

    nodes = lock_data.get("nodes") or {}
    root_inputs = (nodes.get("root") or {}).get("inputs") or {}
    balonix_ref = root_inputs.get("balonix")
    if isinstance(balonix_ref, list):
        balonix_ref = balonix_ref[0] if balonix_ref else None
    if not isinstance(balonix_ref, str) or balonix_ref not in nodes:
        return result

    node = nodes.get(balonix_ref) or {}
    locked = node.get("locked") or {}
    original = node.get("original") or {}
    locked_rev = str(locked.get("rev") or "").strip()
    if locked_rev:
        result["locked_rev"] = locked_rev[:7]
    if locked.get("lastModified") is not None:
        result["locked_last_modified"] = locked.get("lastModified")

    orig_type = str(original.get("type") or "")
    upstream_rev = ""

    if orig_type == "github":
        result["update_mode"] = "2-layer-remote"
        owner = str(original.get("owner") or "").strip()
        repo = str(original.get("repo") or "").strip()
        ref = str(original.get("ref") or "").strip()
        if owner and repo:
            url = f"https://github.com/{owner}/{repo}.git"
            ls_ref = f"refs/heads/{ref}" if ref else "HEAD"
            try:
                ls = subprocess.run(
                    ["git", "ls-remote", url, ls_ref],
                    capture_output=True,
                    text=True,
                    timeout=10,
                )
                if ls.returncode == 0 and ls.stdout.strip():
                    upstream_rev = ls.stdout.strip().splitlines()[0].split()[0]
                elif ref:
                    ls2 = subprocess.run(
                        ["git", "ls-remote", url, ref],
                        capture_output=True,
                        text=True,
                        timeout=10,
                    )
                    if ls2.returncode == 0 and ls2.stdout.strip():
                        upstream_rev = ls2.stdout.strip().splitlines()[0].split()[0]
            except (OSError, subprocess.SubprocessError):
                pass
    elif orig_type == "git" and str(original.get("url") or "").startswith("file://"):
        result["update_mode"] = "2-layer-dev"
        raw_url = str(original.get("url") or "")
        local_os_path = raw_url[7:].split("?", 1)[0]
        orig_ref = str(original.get("ref") or "").strip()
        if os.path.isdir(os.path.join(local_os_path, ".git")):
            target_ref = "HEAD"
            if orig_ref:
                chk = subprocess.run(
                    ["git", "-C", local_os_path, "rev-parse", "--verify", f"refs/heads/{orig_ref}"],
                    capture_output=True,
                    text=True,
                    timeout=5,
                )
                if chk.returncode == 0:
                    target_ref = f"refs/heads/{orig_ref}"
            rev_out = subprocess.run(
                ["git", "-C", local_os_path, "rev-parse", target_ref],
                capture_output=True,
                text=True,
                timeout=5,
            )
            if rev_out.returncode == 0:
                upstream_rev = rev_out.stdout.strip()
            if locked_rev and upstream_rev:
                cnt_out = subprocess.run(
                    ["git", "-C", local_os_path, "rev-list", "--count", f"{locked_rev}..{upstream_rev}"],
                    capture_output=True,
                    text=True,
                    timeout=5,
                )
                if cnt_out.returncode == 0 and cnt_out.stdout.strip().isdigit():
                    result["os_lock_behind"] = int(cnt_out.stdout.strip())

    if upstream_rev:
        result["upstream_rev"] = upstream_rev[:7]
    if locked_rev and upstream_rev:
        result["os_update_available"] = (locked_rev != upstream_rev)
        if result["os_update_available"] and result["os_lock_behind"] is None:
            result["os_lock_behind"] = 1
        elif not result["os_update_available"] and result["os_lock_behind"] is None:
            result["os_lock_behind"] = 0

    return result


# ── Update-Prüfung (lesend, kein Rebuild) ───────────────────────────────────
def update_check(on_done):
    def run():
        has_personal = os.path.realpath(PERSONAL_REPO_DIR) != os.path.realpath(REPO_DIR)
        info = {
            "behind": None,
            "lock_age_days": None,
            "dirty": None,
            "os_behind": None,
            "os_dirty": None,
            "personal_behind": None,
            "personal_dirty": None,
            "has_personal": has_personal,
            "update_mode": "single-repo",
            "locked_rev": None,
            "upstream_rev": None,
            "os_update_available": None,
            "os_lock_behind": None,
            "locked_last_modified": None,
            "error": None,
        }
        try:
            personal_lock = os.path.join(PERSONAL_REPO_DIR, "flake.lock")
            os_lock = os.path.join(REPO_DIR, "flake.lock")
            use_personal_lock = has_personal and os.path.exists(personal_lock)
            lock = personal_lock if use_personal_lock else os_lock
            if os.path.exists(lock):
                info["lock_age_days"] = int((time.time() - os.path.getmtime(lock)) / 86400)

            flake_dir = PERSONAL_REPO_DIR if use_personal_lock else REPO_DIR
            flake_info = _check_flake_balonix_update(os.path.realpath(flake_dir))
            info.update(flake_info)

            os_behind, os_dirty = _check_git_repo(REPO_DIR)
            info["os_behind"] = os_behind
            info["os_dirty"] = os_dirty

            if has_personal:
                p_behind, p_dirty = _check_git_repo(PERSONAL_REPO_DIR)
                info["personal_behind"] = p_behind
                info["personal_dirty"] = p_dirty
            else:
                p_behind, _p_dirty = None, None

            info["behind"] = _sum_optional(os_behind, p_behind)
            info["dirty"] = _sum_optional(os_dirty, info["personal_dirty"])

            if flake_info.get("os_update_available") is True:
                lock_behind = int(flake_info.get("os_lock_behind") or 1)
                info["behind"] = max(int(info["behind"] or 0), lock_behind)
            elif info["behind"] is None and flake_info.get("os_update_available") is False:
                info["behind"] = 0
        except Exception as exc:
            info["error"] = str(exc)
        return info

    _async(run, on_done)
