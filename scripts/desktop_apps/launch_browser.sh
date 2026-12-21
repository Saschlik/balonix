#!/usr/bin/env bash
# Launches the user's configured default web browser (`xdg-settings`),
# resolving its `.desktop` file cleanly across XDG, Flatpak, and NixOS paths
# and falling back to any installed WebBrowser `.desktop` entry.

set -euo pipefail

exec python3 - <<'PY'
import os
import shlex
import shutil
import subprocess

HOME = os.path.expanduser("~")
SEARCH_DIRS = [
    os.path.join(HOME, ".local", "share", "applications"),
    os.path.join(HOME, ".local", "share", "flatpak", "exports", "share", "applications"),
    "/var/lib/flatpak/exports/share/applications",
    os.path.join(HOME, ".nix-profile", "share", "applications"),
    "/run/current-system/sw/share/applications",
]


def _desktop_files():
    seen = set()
    for d in SEARCH_DIRS:
        if not os.path.isdir(d):
            continue
        for name in sorted(os.listdir(d)):
            if name.endswith(".desktop") and name not in seen:
                seen.add(name)
                yield name, os.path.join(d, name)


def _find_desktop(desktop_id: str) -> str | None:
    if not desktop_id:
        return None
    for d in SEARCH_DIRS:
        p = os.path.join(d, desktop_id)
        if os.path.isfile(p):
            return p
    return None


def _parse_exec(path: str) -> list[str] | None:
    try:
        with open(path, encoding="utf-8", errors="ignore") as fh:
            lines = fh.read().splitlines()
    except OSError:
        return None

    in_entry = False
    exec_line = ""
    hidden = False
    for raw in lines:
        s = raw.strip()
        if s.startswith("["):
            in_entry = s == "[Desktop Entry]"
            continue
        if not in_entry:
            continue
        if s == "Hidden=true":
            hidden = True
        elif s.startswith("Exec=") and not exec_line:
            exec_line = s[5:].strip()

    if hidden or not exec_line:
        return None

    tokens = shlex.split(exec_line)
    # Strip desktop entry field codes (%u, %U, %f, %F, ...) and Flatpak @@u / @@ markers
    cleaned = [
        t
        for t in tokens
        if t not in ("@@u", "@@")
        and not (t.startswith("%") and len(t) == 2 and t[1].isalpha())
    ]
    if not cleaned:
        return None

    exe = cleaned[0]
    if os.path.isabs(exe):
        if not os.access(exe, os.X_OK):
            return None
    elif shutil.which(exe) is None:
        return None

    return cleaned


def _configured_default() -> str:
    for cmd in (
        ["xdg-settings", "get", "default-web-browser"],
        ["xdg-mime", "query", "default", "x-scheme-handler/https"],
    ):
        try:
            out = subprocess.check_output(
                cmd, stderr=subprocess.DEVNULL, text=True, timeout=2
            ).strip()
            if out.endswith(".desktop"):
                return out
        except Exception:
            pass
    return ""


candidates = []
default_id = _configured_default()
if default_id:
    p = _find_desktop(default_id)
    if p:
        candidates.append(p)

for _, path in _desktop_files():
    try:
        with open(path, encoding="utf-8", errors="ignore") as fh:
            text = fh.read()
    except OSError:
        continue
    if "WebBrowser" in text and "NoDisplay=true" not in text and path not in candidates:
        candidates.append(path)

for path in candidates:
    cmd = _parse_exec(path)
    if cmd:
        os.execvp(cmd[0], cmd)

raise SystemExit("Kein installierter Webbrowser gefunden.")
PY
