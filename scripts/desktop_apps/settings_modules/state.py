"""Schreibzone nach ADR-0008 — `state/` ist die einzige schreibbare Zone.

Warum diese Datei existiert
    Vorher schrieb die Einstellungs-App direkt in `settings/*.kdl` und
    `configs/niri/source/*.kdl` — beides git-verfolgt. Folgen: schmutziges
    Repository, `git checkout` löschte Nutzereinstellungen, und zwei Schreiber
    (App + Mensch) hoben sich gegenseitig auf.

    Ab jetzt gilt: Mensch schreibt in `settings/`, App/Balo schreibt in `state/`.
    Niri bindet `state/generated/niri.kdl` per `include` ein (geprüft: doppelte
    Schlüssel über Includes sind gültig, der letzte Include gewinnt).

Schreibregeln (jede Verletzung war schon einmal ein Bug)
    1. Atomar: temp-Datei im selben Verzeichnis + `os.replace`.
    2. Backup: vor dem Überschreiben `*.bak` (eine Generation).
    3. Laut: Rückgabe `{ok, path, backup, error}` statt stiller Ausnahme.
    4. Kein Pfad außerhalb von `state/` — das wird geprüft, nicht gehofft.
"""

from __future__ import annotations

import os
import shutil
import json
import subprocess
from datetime import datetime

# state.py liegt in scripts/desktop_apps/settings_modules/ → vier Ebenen hoch
REPO = os.path.dirname(os.path.dirname(os.path.dirname(os.path.dirname(
    os.path.abspath(__file__)))))
STATE_DIR = os.path.join(REPO, "state")
GENERATED = os.path.join(STATE_DIR, "generated")
RUNTIME = os.path.join(STATE_DIR, "runtime")
UNDO = os.path.join(STATE_DIR, "undo")

GENERATED_NIRI = os.path.join(GENERATED, "niri.kdl")


class OutsideStateZone(RuntimeError):
    """Ein Schreibversuch außerhalb von `state/` — Architekturverstoß."""


def ensure_dirs():
    for path in (STATE_DIR, GENERATED, RUNTIME, UNDO):
        os.makedirs(path, exist_ok=True)


def is_in_zone(path):
    """Liegt der Pfad (nach realpath) innerhalb von `state/`?"""
    target = os.path.realpath(path)
    zone = os.path.realpath(STATE_DIR)
    return target == zone or target.startswith(zone + os.sep)


def log_error(scope, error):
    """Fehler laut protokollieren statt still verschlucken.

    `except Exception: pass` war der Grund, warum die alte App Einstellungen
    scheinbar speicherte und nichts tat. Jetzt landet jeder Fehler in
    `state/runtime/errors.log` — sichtbar, ohne den JSON-Kanal zu stören.
    """
    ensure_dirs()
    line = f"{datetime.now().isoformat(timespec='seconds')} [{scope}] {error}\n"
    try:
        with open(os.path.join(RUNTIME, "errors.log"), "a", encoding="utf-8") as handle:
            handle.write(line)
    except OSError:
        pass
    return line


UNDO_STACK = os.path.join(UNDO, "stack.jsonl")
UNDO_LIMIT = 50


def push_undo(label, path, previous, kind="file", extra=None, limit=UNDO_LIMIT):
    """Vorherigen Zustand auf den Undo-Stapel legen (LIFO, begrenzt).

    Drei Arten von Rücknahme, ein Stapel (ADR-0011):
      file  — Dateiinhalt in der Schreibzone (Standard)
      dconf — GSettings-Wert (Theme, Cursor, Schrift)
      cmd   — Befehl, der den alten Zustand wiederherstellt (z. B. Theme-Schema)

    Dateiinhalt ist die Wahrheit für Dateien; für externe Systeme (dconf, Skripte)
    gibt es keinen kopierbaren Zustand, deshalb der Befehl.
    """
    if previous is None:
        return None
    ensure_dirs()
    entry = {"ts": datetime.now().isoformat(timespec="seconds"),
             "label": label, "path": path, "previous": previous, "kind": kind}
    if extra:
        entry["extra"] = extra
    try:
        with open(UNDO_STACK, "a", encoding="utf-8") as handle:
            handle.write(json.dumps(entry, ensure_ascii=False) + "\n")
        _trim_undo(limit)
    except OSError:
        return None
    return entry


def dconf_read(key):
    """GSettings-Wert lesen (Rohformat, wie `dconf read` ihn liefert)."""
    try:
        result = subprocess.run(["dconf", "read", key], capture_output=True,
                                text=True, timeout=10)
        return (result.stdout or "").strip()
    except (OSError, subprocess.SubprocessError):
        return ""


def dconf_write(key, value):
    try:
        result = subprocess.run(["dconf", "write", key, value], capture_output=True,
                                text=True, timeout=10)
        return result.returncode == 0
    except (OSError, subprocess.SubprocessError):
        return False


def _read_undo():
    if not os.path.exists(UNDO_STACK):
        return []
    entries = []
    for line in read_text(UNDO_STACK, "").splitlines():
        line = line.strip()
        if line:
            try:
                entries.append(json.loads(line))
            except ValueError:
                continue
    return entries


def _trim_undo(limit=UNDO_LIMIT):
    entries = _read_undo()
    if len(entries) <= limit:
        return
    with open(UNDO_STACK, "w", encoding="utf-8") as handle:
        for entry in entries[-limit:]:
            handle.write(json.dumps(entry, ensure_ascii=False) + "\n")


def list_undo():
    """Stapel von oben (zuletzt) nach unten."""
    return [{"ts": e.get("ts"), "label": e.get("label"), "path": e.get("path"),
             "kind": e.get("kind", "file")}
            for e in reversed(_read_undo())]


def pop_undo():
    """Letzten Schritt zurücknehmen — je nach Art Datei, dconf oder Befehl."""
    entries = _read_undo()
    if not entries:
        return None
    last = entries.pop()
    try:
        with open(UNDO_STACK, "w", encoding="utf-8") as handle:
            for entry in entries:
                handle.write(json.dumps(entry, ensure_ascii=False) + "\n")
    except OSError as exc:
        return {"ok": False, "error": str(exc)}

    kind = last.get("kind", "file")
    if kind == "dconf":
        ok = dconf_write(last["path"], last.get("previous", ""))
        result = {"ok": ok, "error": None if ok else "dconf write fehlgeschlagen"}
    elif kind == "cmd":
        argv = (last.get("extra") or {}).get("argv") or []
        try:
            run = subprocess.run(argv, capture_output=True, text=True, timeout=60)
            result = {"ok": run.returncode == 0,
                      "error": None if run.returncode == 0 else (run.stderr or "")[:200]}
        except (OSError, subprocess.SubprocessError) as exc:
            result = {"ok": False, "error": str(exc)}
    elif kind == "nix_module":
        mod_roots = [os.path.realpath(os.path.join(REPO, "settings", "modules"))]
        try:
            from . import common as _common
            mod_roots.append(os.path.realpath(os.path.join(_common.SETTINGS_DIR, "modules")))
        except ImportError:
            try:
                import common as _common
                mod_roots.append(os.path.realpath(os.path.join(_common.SETTINGS_DIR, "modules")))
            except ImportError:
                pass
        env_personal = os.environ.get("BALONIX_PERSONAL_REPO")
        if env_personal and os.path.isdir(env_personal):
            mod_roots.append(os.path.realpath(os.path.join(env_personal, "settings", "modules")))
        for candidate in ("/etc/balonix-personal", os.path.expanduser("~/balonix-personal")):
            if os.path.isdir(candidate):
                mod_roots.append(os.path.realpath(os.path.join(candidate, "settings", "modules")))
        raw_target = last["path"]
        target = os.path.realpath(raw_target)
        if (
            not os.path.islink(raw_target)
            and any(target.startswith(root + os.sep) for root in mod_roots)
            and target.endswith(".nix")
        ):
            try:
                with open(target, "w", encoding="utf-8") as handle:
                    handle.write(last.get("previous", ""))
                result = {"ok": True, "error": None}
            except OSError as exc:
                result = {"ok": False, "error": str(exc)}
        else:
            result = {"ok": False, "error": "Ungültiger Nix-Modulpfad"}
    else:
        result = write_text(last["path"], last.get("previous", ""))

    return {"ok": bool(result.get("ok")), "label": last.get("label"), "kind": kind,
            "path": last.get("path"), "remaining": len(entries),
            "error": result.get("error")}


def read_text(path, default=""):
    try:
        with open(path, encoding="utf-8") as handle:
            return handle.read()
    except OSError:
        return default


def write_text(path, content, backup=True):
    """Atomar in die Schreibzone schreiben.

    Rückgabe: {"ok": bool, "path": str, "backup": str|None, "error": str|None}
    """
    if not is_in_zone(path):
        return {"ok": False, "path": path, "backup": None,
                "error": OutsideStateZone(f"außerhalb von state/: {path}").args[0]}

    ensure_dirs()
    directory = os.path.dirname(path)
    os.makedirs(directory, exist_ok=True)
    backup_path = None
    try:
        if backup and os.path.exists(path):
            backup_path = f"{path}.bak"
            shutil.copy2(path, backup_path)
        tmp = f"{path}.tmp"
        with open(tmp, "w", encoding="utf-8") as handle:
            handle.write(content)
            handle.flush()
            os.fsync(handle.fileno())     # erst auf Platte, dann tauschen
        os.replace(tmp, path)
        return {"ok": True, "path": path, "backup": backup_path, "error": None}
    except OSError as exc:
        for leftover in (f"{path}.tmp",):
            try:
                os.unlink(leftover)
            except OSError:
                pass
        return {"ok": False, "path": path, "backup": backup_path, "error": str(exc)}
