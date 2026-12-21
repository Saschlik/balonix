"""
BalonixOS First-Boot Onboarding — State, Package Discovery & Declarative Nix Writers.

All paths resolve dynamically across both standalone (`~/balonixOS`) and
split-repo (`~/balonix-personal` + `~/balonixOS`) installations without
hardcoding any username or machine-specific directory.
"""

from __future__ import annotations

import json
import os
import re
import shutil
import subprocess
import tempfile
import threading
import time
from typing import Callable

STATE_DIR = os.path.expanduser("~/.local/state/balonix")
STATE_FILE = os.path.join(STATE_DIR, "onboarding.json")

_PKG_RE = re.compile(r"^[a-zA-Z0-9_.\-]+$")
_LIST_HEADER_RE = re.compile(
    r"balonix\.personal\.packages\s*=\s*(?:with\s+[\w.]+\s*;\s*)?\["
)

# Browser catalog: factual attributes only (no promo badges, FOSS Firefox preinstalled)
BROWSER_CATALOG = [
    {
        "id": "firefox",
        "name": "Firefox",
        "engine": "Gecko",
        "license": "Open Source (MPL-2.0)",
        "preinstalled": True,
        "desktop_ids": ["firefox.desktop"],
    },
    {
        "id": "chromium",
        "name": "Chromium",
        "engine": "Chromium",
        "license": "Open Source (BSD)",
        "preinstalled": False,
        "desktop_ids": ["chromium-browser.desktop", "chromium.desktop"],
    },
    {
        "id": "librewolf",
        "name": "LibreWolf",
        "engine": "Gecko · Datenschutz",
        "license": "Open Source (MPL-2.0)",
        "preinstalled": False,
        "desktop_ids": ["librewolf.desktop"],
    },
    {
        "id": "vivaldi",
        "name": "Vivaldi",
        "engine": "Chromium · Europäisch (NO)",
        "license": "Freeware",
        "preinstalled": False,
        "desktop_ids": ["vivaldi-stable.desktop", "vivaldi.desktop"],
    },
    {
        "id": "brave",
        "name": "Brave",
        "engine": "Chromium",
        "license": "Open Source (MPL-2.0)",
        "preinstalled": False,
        "desktop_ids": ["brave-browser.desktop", "brave.desktop"],
    },
    {
        "id": "google-chrome",
        "name": "Google Chrome",
        "engine": "Chromium",
        "license": "Proprietär",
        "preinstalled": False,
        "desktop_ids": ["google-chrome.desktop"],
    },
]

# Neutral topic triggers: clicking a chip searches nixpkgs directly (no fixed brand picks)
TOPIC_CHIPS = [
    ("Bildbearbeitung", "image editor"),
    ("Büro", "office"),
    ("Video", "video editor"),
    ("Audio", "audio"),
    ("Kommunikation", "messenger"),
    ("Entwicklung", "editor"),
    ("Spiele", "game launcher"),
]


def is_completed() -> bool:
    """Fast check (<5ms) whether onboarding has already been completed."""
    if not os.path.isfile(STATE_FILE):
        return False
    try:
        with open(STATE_FILE, "r", encoding="utf-8") as fh:
            data = json.load(fh)
        return bool(data.get("completed"))
    except Exception:
        return False


def mark_completed(extra: dict | None = None) -> None:
    os.makedirs(STATE_DIR, exist_ok=True)
    payload = {
        "completed": True,
        "completedAt": int(time.time()),
    }
    if extra:
        payload.update(extra)
    fd, tmp_path = tempfile.mkstemp(dir=STATE_DIR, prefix="onboarding-", suffix=".tmp")
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as fh:
            json.dump(payload, fh, indent=2, ensure_ascii=False)
            fh.flush()
            os.fsync(fh.fileno())
        os.replace(tmp_path, STATE_FILE)
    finally:
        if os.path.exists(tmp_path):
            try:
                os.unlink(tmp_path)
            except OSError:
                pass


def reset_completed() -> None:
    try:
        if os.path.exists(STATE_FILE):
            os.unlink(STATE_FILE)
    except OSError:
        pass


def resolve_os_repo() -> str:
    for cand in (
        os.environ.get("BALONIX_REPO", ""),
        os.path.expanduser("~/balonixOS"),
        "/etc/balonix",
    ):
        if cand and os.path.isdir(cand):
            return os.path.realpath(cand)
    return os.path.expanduser("~/balonixOS")


def resolve_target_repo() -> str:
    for cand in (
        os.environ.get("BALONIX_PERSONAL_REPO", ""),
        "/etc/balonix-personal",
        os.path.expanduser("~/balonix-personal"),
    ):
        if cand and os.path.isdir(os.path.join(cand, "settings")):
            return os.path.realpath(cand)
    return resolve_os_repo()


def resolve_settings_backend() -> str:
    os_repo = resolve_os_repo()
    return os.path.join(os_repo, "scripts", "desktop_apps", "settings_backend.py")


def fetch_backend_status() -> dict:
    backend = resolve_settings_backend()
    if not os.path.isfile(backend):
        return {}
    try:
        res = subprocess.run(
            ["python3", backend, "status"],
            capture_output=True,
            text=True,
            timeout=10,
        )
        if res.returncode == 0 and res.stdout.strip():
            return json.loads(res.stdout)
    except Exception:
        pass
    return {}


def run_backend_action(action: str, *args: str) -> tuple[bool, str]:
    backend = resolve_settings_backend()
    if not os.path.isfile(backend):
        return False, "settings_backend.py nicht gefunden"
    try:
        res = subprocess.run(
            ["python3", backend, "set", action, *[str(a) for a in args]],
            capture_output=True,
            text=True,
            timeout=15,
        )
        if res.returncode == 0:
            return True, res.stdout.strip()
        return False, res.stderr.strip() or f"Exit-Code {res.returncode}"
    except Exception as exc:
        return False, str(exc)


def resolve_packages_file() -> str:
    target_repo = resolve_target_repo()
    return os.path.join(target_repo, "settings", "modules", "06-apps", "02-packages.nix")


def resolve_gaming_runtime_file() -> str:
    target_repo = resolve_target_repo()
    return os.path.join(target_repo, "settings", "modules", "06-apps", "04-gaming-runtime.nix")


def _find_package_list_span(content: str) -> tuple[int, int] | None:
    """Return (body_start, closing_bracket_idx) for `balonix.personal.packages = [ ... ];`."""
    m = _LIST_HEADER_RE.search(content)
    if not m:
        return None
    idx = m.end()
    depth = 1
    n = len(content)
    in_line_comment = False
    in_block_comment = False
    in_string = False
    escape = False
    while idx < n and depth > 0:
        ch = content[idx]
        nxt = content[idx + 1] if idx + 1 < n else ""
        if in_line_comment:
            if ch == "\n":
                in_line_comment = False
        elif in_block_comment:
            if ch == "*" and nxt == "/":
                in_block_comment = False
                idx += 1
        elif in_string:
            if escape:
                escape = False
            elif ch == "\\":
                escape = True
            elif ch == '"':
                in_string = False
        else:
            if ch == "#":
                in_line_comment = True
            elif ch == "/" and nxt == "*":
                in_block_comment = True
                idx += 1
            elif ch == '"':
                in_string = True
            elif ch == "[":
                depth += 1
            elif ch == "]":
                depth -= 1
                if depth == 0:
                    return m.end(), idx
        idx += 1
    return None


def read_declared_packages() -> list[str]:
    pkg_file = resolve_packages_file()
    if not os.path.isfile(pkg_file):
        return []
    try:
        with open(pkg_file, "r", encoding="utf-8") as fh:
            content = fh.read()
    except OSError:
        return []

    span = _find_package_list_span(content)
    if not span:
        return []
    body = content[span[0]:span[1]]
    no_block = re.sub(r"/\*.*?\*/", "", body, flags=re.DOTALL)
    clean_lines = [line.split("#", 1)[0] for line in no_block.splitlines()]
    tokens: list[str] = []
    for tok in " ".join(clean_lines).split():
        if tok.startswith("pkgs."):
            tok = tok[5:]
        if _PKG_RE.fullmatch(tok):
            tokens.append(tok)
    return tokens


def _validate_nix_syntax(text: str) -> tuple[bool, str]:
    with tempfile.NamedTemporaryFile(
        mode="w", encoding="utf-8", suffix=".nix", delete=False
    ) as tmp:
        tmp.write(text)
        tmp_path = tmp.name
    try:
        if not shutil.which("nix-instantiate"):
            return True, ""
        res = subprocess.run(
            ["nix-instantiate", "--parse", tmp_path],
            capture_output=True,
            text=True,
            timeout=10,
        )
        if res.returncode == 0:
            return True, ""
        return False, (res.stderr or res.stdout or "Nix-Syntaxfehler").strip()
    except Exception as exc:
        return False, str(exc)
    finally:
        try:
            os.unlink(tmp_path)
        except OSError:
            pass


def _atomic_write_text(target_path: str, text: str) -> None:
    parent = os.path.dirname(target_path)
    os.makedirs(parent, exist_ok=True)
    fd, tmp_path = tempfile.mkstemp(dir=parent, prefix=".balonix-tmp-", suffix=".nix")
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as fh:
            fh.write(text)
            fh.flush()
            os.fsync(fh.fileno())
        os.replace(tmp_path, target_path)
        repo_root = resolve_target_repo()
        if os.path.isdir(os.path.join(repo_root, ".git")) and shutil.which("git"):
            subprocess.run(
                ["git", "-C", repo_root, "add", "-N", target_path],
                check=False,
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
                timeout=5,
            )
    finally:
        if os.path.exists(tmp_path):
            try:
                os.unlink(tmp_path)
            except OSError:
                pass


def _default_packages_template() -> str:
    return (
        '# @section title="Persönliche Nix-Pakete" icon="package-x-generic-symbolic" '
        'desc="Deklarative Liste deiner Benutzer-Programme (settings/modules/06-apps/02-packages.nix)"\n'
        "{ pkgs, ... }:\n\n"
        "{\n"
        '  # @block title="Installierte Benutzer-Pakete"\n'
        '  # @desc="Jeder Eintrag in dieser Nix-Liste wird deklarativ bereitgestellt."\n'
        '  # @widget nix_list item_kind="pkg"\n'
        '  # @icon="package-x-generic-symbolic"\n'
        "  balonix.personal.packages = with pkgs; [\n"
        "  ];\n"
        "}\n"
    )


def write_declared_packages(packages_to_add: list[str]) -> tuple[bool, str]:
    """Append verified nixpkgs attribute names into `settings/modules/06-apps/02-packages.nix`."""
    clean_new: list[str] = []
    for raw in packages_to_add:
        pkg = str(raw or "").strip()
        if pkg.startswith("pkgs."):
            pkg = pkg[5:]
        if not pkg or pkg.startswith("-") or not _PKG_RE.fullmatch(pkg):
            return False, f"Ungültiger Paketname: {raw}"
        if pkg not in clean_new:
            clean_new.append(pkg)

    if not clean_new:
        return True, "Keine neuen Pakete hinzuzufügen."

    pkg_file = resolve_packages_file()
    if os.path.isfile(pkg_file):
        with open(pkg_file, "r", encoding="utf-8") as fh:
            content = fh.read()
    else:
        content = _default_packages_template()

    existing = set(read_declared_packages()) if os.path.isfile(pkg_file) else set()
    to_insert = [p for p in clean_new if p not in existing]
    if not to_insert:
        return True, "Alle gewählten Pakete sind bereits eingetragen."

    span = _find_package_list_span(content)
    if not span:
        return False, f"Konnte `balonix.personal.packages = [ ... ];` in {pkg_file} nicht finden."

    body_start, close_idx = span
    before_close = content[:close_idx]
    after_close = content[close_idx:]

    # Determine indentation from preceding lines inside the list
    indent = "    "
    for line in reversed(content[body_start:close_idx].splitlines()):
        stripped = line.strip()
        if stripped and not stripped.startswith("#"):
            indent = line[: len(line) - len(line.lstrip())] or "    "
            break

    insertion = "".join(f"{indent}{pkg}\n" for pkg in to_insert)
    if before_close and not before_close.endswith("\n"):
        insertion = "\n" + insertion
    new_content = f"{before_close}{insertion}{after_close}"

    ok, err = _validate_nix_syntax(new_content)
    if not ok:
        return False, f"Nix-Syntaxprüfung fehlgeschlagen: {err}"

    _atomic_write_text(pkg_file, new_content)
    return True, f"{len(to_insert)} Paket(e) in {os.path.relpath(pkg_file, resolve_target_repo())} gespeichert."


def write_gaming_runtime_module(enable: bool) -> tuple[bool, str]:
    """Create or update optional Gaming runtime module (`04-gaming-runtime.nix`)."""
    target = resolve_gaming_runtime_file()
    if not enable and not os.path.isfile(target):
        return True, "Gaming-Laufzeit unverändert deaktiviert."

    val = "true" if enable else "false"
    content = (
        '# @section title="Gaming-Laufzeit (System-Integration)" icon="input-gaming-symbolic" '
        'desc="Systemweite Treiber- & Kompatibilitätsschicht für Spiele (settings/modules/06-apps/04-gaming-runtime.nix)"\n'
        "{ lib, ... }:\n\n"
        "{\n"
        '  # @block title="Steam System-Integration"\n'
        '  # @desc="Aktiviert Steam inkl. 32-Bit-Vulkan/OpenGL, Proton-Laufzeit und Controller-Regeln."\n'
        "  # @widget switch\n"
        '  # @icon="input-gaming-symbolic"\n'
        f"  programs.steam.enable = lib.mkForce {val};\n\n"
        '  # @block title="GameMode Leistungsoptimierung"\n'
        '  # @desc="Aktiviert Feral GameMode für automatische CPU-/GPU-Priorisierung beim Spielen."\n'
        "  # @widget switch\n"
        '  # @icon="speedometer-symbolic"\n'
        f"  programs.gamemode.enable = lib.mkForce {val};\n\n"
        '  # @block title="Gamescope Micro-Compositor"\n'
        '  # @desc="Aktiviert Gamescope-Integration für isolierte Vollbild- und Upscaling-Sitzungen."\n'
        "  # @widget switch\n"
        '  # @icon="video-display-symbolic"\n'
        f"  programs.gamescope.enable = lib.mkForce {val};\n\n"
        '  # @block title="Gamescope Echtzeit-Priorität (capSysNice)"\n'
        '  # @desc="Gewährt Gamescope erhöhte Scheduling-Priorität für ruckelfreie Frame-Times."\n'
        "  # @widget switch\n"
        '  # @icon="preferences-system-symbolic"\n'
        f"  programs.gamescope.capSysNice = lib.mkForce {val};\n"
        "}\n"
    )
    ok, err = _validate_nix_syntax(content)
    if not ok:
        return False, f"Nix-Syntaxprüfung fehlgeschlagen: {err}"
    _atomic_write_text(target, content)
    return True, "Gaming-Laufzeit aktualisiert."


def verify_package_exists(attr: str) -> tuple[bool, dict]:
    """Fast nixpkgs attribute check via `nix eval` (~0.3-1s) so broken names are caught early."""
    clean = str(attr or "").strip()
    if clean.startswith("pkgs."):
        clean = clean[5:]
    if not clean or clean.startswith("-") or not _PKG_RE.fullmatch(clean):
        return False, {}

    env = dict(os.environ, NIXPKGS_ALLOW_UNFREE="1")
    try:
        res = subprocess.run(
            ["nix", "eval", "--impure", "--raw", f"nixpkgs#{clean}.name"],
            capture_output=True,
            text=True,
            timeout=10,
            env=env,
        )
        if res.returncode != 0:
            return False, {}
        drv_name = res.stdout.strip()
        meta: dict = {}
        m_res = subprocess.run(
            ["nix", "eval", "--impure", "--json", f"nixpkgs#{clean}.meta"],
            capture_output=True,
            text=True,
            timeout=10,
            env=env,
        )
        if m_res.returncode == 0 and m_res.stdout.strip():
            try:
                meta = json.loads(m_res.stdout)
            except Exception:
                meta = {}
        pname = clean
        version = ""
        if "-" in drv_name:
            parts = drv_name.rsplit("-", 1)
            if parts[1] and parts[1][0].isdigit():
                pname, version = parts[0], parts[1]
        return True, {
            "attr": clean,
            "pname": pname,
            "version": version,
            "description": str(meta.get("description") or ""),
            "score": 120,
        }
    except Exception:
        return False, {}


def search_nixpkgs(
    query: str,
    cancel_event: threading.Event | None = None,
    on_fast_match: Callable[[dict], None] | None = None,
    on_full_results: Callable[[list[dict], str | None], None] | None = None,
) -> None:
    """Run fast exact-name eval + full `nix search --json` asynchronously."""
    q = str(query or "").strip()
    if not q:
        if on_full_results:
            on_full_results([], None)
        return

    def _worker():
        fast_item = None
        if _PKG_RE.fullmatch(q) and not q.startswith("-"):
            ok, item = verify_package_exists(q.lower())
            if not ok and q != q.lower():
                ok, item = verify_package_exists(q)
            if ok and item and not (cancel_event and cancel_event.is_set()):
                fast_item = item
                if on_fast_match:
                    on_fast_match(item)

        if cancel_event and cancel_event.is_set():
            return

        try:
            res = subprocess.run(
                ["nix", "search", "--json", "nixpkgs", q],
                capture_output=True,
                text=True,
                timeout=60,
            )
            if cancel_event and cancel_event.is_set():
                return
            if res.returncode != 0:
                fallback = [fast_item] if fast_item else []
                err = None if fast_item else (res.stderr.strip() or "Suche fehlgeschlagen")
                if on_full_results:
                    on_full_results(fallback, err)
                return

            raw = json.loads(res.stdout or "{}")
            q_low = q.lower()
            items: list[dict] = []
            seen: set[str] = set()
            if fast_item:
                items.append(fast_item)
                seen.add(fast_item["attr"])

            for key, val in raw.items():
                # key looks like "legacyPackages.x86_64-linux.gimp"
                parts = key.split(".", 2)
                attr = parts[2] if len(parts) == 3 else key
                if attr in seen:
                    continue
                seen.add(attr)
                pname = str(val.get("pname") or attr)
                desc = str(val.get("description") or "")
                version = str(val.get("version") or "")

                if attr.lower() == q_low or pname.lower() == q_low:
                    score = 100
                elif attr.lower().startswith(q_low) or pname.lower().startswith(q_low):
                    score = 80
                elif q_low in attr.lower() or q_low in pname.lower():
                    score = 60
                else:
                    score = 20

                if "." in attr:
                    score -= 30

                items.append(
                    {
                        "attr": attr,
                        "pname": pname,
                        "version": version,
                        "description": desc,
                        "score": score,
                    }
                )

            items.sort(key=lambda x: (-x["score"], len(x["attr"]), x["attr"]))
            if on_full_results:
                on_full_results(items[:16], None)
        except subprocess.TimeoutExpired:
            if cancel_event and cancel_event.is_set():
                return
            fallback = [fast_item] if fast_item else []
            err = None if fast_item else "Zeitüberschreitung bei der Paketsuche."
            if on_full_results:
                on_full_results(fallback, err)
        except Exception as exc:
            if cancel_event and cancel_event.is_set():
                return
            fallback = [fast_item] if fast_item else []
            err = None if fast_item else str(exc)
            if on_full_results:
                on_full_results(fallback, err)

    threading.Thread(target=_worker, daemon=True).start()
