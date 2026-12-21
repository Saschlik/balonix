#!/usr/bin/env python3
"""
BalonixOS Settings Backend — Shared Action Helpers.
Helper utilities used across domain action handlers.
"""

import os
import json
import subprocess
import signal
import time

from .. import niri_input  # Besitzübergang für Input-Flags (ADR-0008)
from .. import state       # Fehlerprotokoll statt stillem Verschlucken
from ..common import (
    HOME_DIR, BALONIX_DIR, BALONIX_PERSONAL_DIR, SETTINGS_DIR, SCRIPTS_DIR,
    USER_PERSONA_FILE, USER_TABLET_MOUSE_FILE, run_cmd, unique_paths,
)


def _ensure_writable_mimeapps():
    """Ersetzt schreibgeschützte Home-Manager-Symlinks durch beschreibbare Dateien."""
    config_dir = os.environ.get("XDG_CONFIG_HOME") or os.path.join(HOME_DIR, ".config")
    mime_file = os.path.join(config_dir, "mimeapps.list")
    legacy_mime = os.path.join(HOME_DIR, ".local", "share", "applications", "mimeapps.list")
    os.makedirs(config_dir, exist_ok=True)
    if os.path.islink(legacy_mime):
        try:
            target = os.readlink(legacy_mime)
            if target.startswith("/nix/store/"):
                os.unlink(legacy_mime)
        except OSError:
            pass
    if os.path.islink(mime_file):
        try:
            with open(mime_file, "r", encoding="utf-8", errors="ignore") as src:
                content = src.read()
        except OSError:
            content = ""
        try:
            os.unlink(mime_file)
            with open(mime_file, "w", encoding="utf-8") as dst:
                dst.write(content)
        except OSError:
            pass


def _mutate_persona(mutator, create_if_missing: bool = True):
    """Load Balo persona JSON (with fallback to BALONIX_DIR), apply mutator, and write to USER_PERSONA_FILE."""
    fallback = os.path.join(BALONIX_DIR, "settings", "ai_persona.json")
    source = next((p for p in unique_paths(USER_PERSONA_FILE, fallback) if os.path.exists(p)), None)
    if source is None and not create_if_missing:
        return
    p_data = {}
    if source:
        with open(source, "r", encoding="utf-8") as pf:
            loaded = json.load(pf)
        if isinstance(loaded, dict):
            p_data = loaded
    mutator(p_data)
    os.makedirs(os.path.dirname(USER_PERSONA_FILE), exist_ok=True)
    with open(USER_PERSONA_FILE, "w", encoding="utf-8") as pf:
        json.dump(p_data, pf, indent=2, ensure_ascii=False)


def _resolve_open_config_path(raw_path: str) -> str:
    """Redirect BALONIX_DIR/settings/<subpath> calls to SETTINGS_DIR when personal repo is active."""
    path = os.path.expanduser(raw_path)
    norm_path = os.path.normpath(os.path.abspath(path))
    real_balonix = os.path.realpath(BALONIX_DIR)
    real_personal = os.path.realpath(BALONIX_PERSONAL_DIR)
    settings_norm = os.path.normpath(os.path.abspath(SETTINGS_DIR))

    candidate_roots = {
        os.path.normpath(os.path.abspath(os.path.join(BALONIX_DIR, "settings"))),
        os.path.normpath(os.path.join(real_balonix, "settings")),
        os.path.normpath(os.path.abspath(os.path.join(HOME_DIR, "balonixOS", "settings"))),
    }

    for root in candidate_roots:
        if norm_path.startswith(root + os.sep):
            subpath = os.path.relpath(norm_path, root)
            personal_target = os.path.normpath(os.path.join(settings_norm, subpath))
            if not (personal_target == settings_norm or personal_target.startswith(settings_norm + os.sep)):
                continue
            if os.path.exists(personal_target) or (
                real_personal != real_balonix
                and (os.path.islink(path) or not os.path.exists(path))
            ):
                return personal_target
    return path


def _update_tablet_mouse_settings(**changes):
    """Schreibt die Maus-Modus-Einstellungen und startet die Bridge neu."""
    import shlex
    path = USER_TABLET_MOUSE_FILE
    fallback = os.path.join(BALONIX_DIR, "settings", "tablet_mouse.json")
    data = {}
    for candidate in unique_paths(path, fallback):
        try:
            with open(candidate, "r", encoding="utf-8") as f:
                loaded = json.load(f)
            if isinstance(loaded, dict):
                data = loaded
                break
        except (OSError, json.JSONDecodeError):
            continue

    data.update(changes)
    try:
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w", encoding="utf-8") as f:
            json.dump(data, f, indent=2, ensure_ascii=False)
            f.write("\n")
    except OSError:
        return

    # Laufende Bridge neu starten, damit die Änderung sofort greift.
    script = os.path.join(SCRIPTS_DIR, "desktop_apps", "tablet_mode.sh")
    run_cmd(f"bash {shlex.quote(script)} restart")


def _shell_pids():
    """PIDs der Balonix-Shell — über /proc geprüft, nicht per Textsuche.

    `pgrep -f <text>` trifft jede Kommandozeile, die den Text irgendwo enthält —
    auch das eigene Testkommando, das beim ersten Versuch prompt sich selbst
    beendet hat. Hier zählt stattdessen: argv[0] ist das `ags`-Programm, `run`
    steht in den Argumenten und der Pfad zu unserer app.ts ist exakt dabei.
    """
    app_ts = os.path.join(os.path.realpath(BALONIX_DIR), "configs", "astal", "app.ts")
    pids = []
    for entry in os.listdir("/proc"):
        if not entry.isdigit():
            continue
        pid = int(entry)
        if pid == os.getpid():
            continue
        try:
            with open(f"/proc/{pid}/cmdline", "rb") as handle:
                argv = [part.decode("utf-8", "ignore")
                        for part in handle.read().split(b"\0") if part]
        except OSError:
            continue
        base = os.path.basename(argv[0]) if argv else ""
        # Zwei Formen: der Starter (`ags run …/app.ts`) und die laufende Shell
        # (`gjs -m $XDG_RUNTIME_DIR/ags.js`) — AGS ersetzt sich nach dem Start
        # selbst, danach existiert nur noch der gjs-Prozess.
        looks_like_shell = (
            (base == "ags" and app_ts in argv)
            or any(str(arg).endswith("/ags.js") for arg in argv)
        )
        if looks_like_shell:
            pids.append(pid)
    return pids


def _children_of(pid):
    """Direkte Kindprozesse aus /proc lesen (AGS startet `gjs` als Kind)."""
    try:
        with open(f"/proc/{pid}/task/{pid}/children", encoding="utf-8") as handle:
            return [int(part) for part in handle.read().split() if part.isdigit()]
    except OSError:
        return []


def _restart_shell():
    """AGS-Shell neu starten und prüfen, dass sie wiederkommt.

    Die Shell läuft als eigener Prozess (`astal-env.sh run`), nicht als Dienst —
    es gibt also keinen Reload-Befehl im Compositor. Deshalb: beenden, neu
    starten, und nach dem Start nachsehen, ob wirklich etwas läuft.

    Zwei Fallen, die hier tatsächlich zugeschlagen haben:
    1. `ags` startet `gjs` als Kind. Wird nur der Elternprozess beendet, läuft
       die alte Shell als Waise weiter und der nächste Start scheitert mit
       „instance already running". Deshalb werden die Kinder mitbeendet.
    2. Nach einem harten Ende bleibt `$XDG_RUNTIME_DIR/astal/<instanz>.sock`
       liegen. Der Socket wird geräumt, wenn kein Prozess mehr läuft.
    """
    runtime = os.environ.get("XDG_RUNTIME_DIR", f"/run/user/{os.getuid()}")
    script = os.path.join(os.path.realpath(BALONIX_DIR), "configs", "astal", "astal-env.sh")
    if not os.path.exists(script):
        return {"ok": False, "error": "astal-env.sh nicht gefunden"}

    for pid in _shell_pids():
        for child in _children_of(pid):
            try:
                os.kill(child, signal.SIGTERM)
            except OSError:
                pass
        try:
            os.kill(pid, signal.SIGTERM)
        except OSError:
            pass
    for _ in range(15):
        if not _shell_pids():
            break
        time.sleep(0.2)

    if not _shell_pids():
        try:
            os.unlink(os.path.join(runtime, "astal", "balonix-shell.sock"))
        except OSError:
            pass

    log_path = os.path.join(os.path.expanduser("~"), ".local", "state", "balonix",
                            "shell-restart.log")
    for _ in range(2):
        try:
            # PATH ausdrücklich mitgeben: `astal-env.sh` sucht `ags` per
            # `command -v`. Ein Backend-Prozess mit karger Umgebung findet es
            # sonst nicht, der Start scheitert stumm.
            env = dict(os.environ)
            env["PATH"] = "/run/current-system/sw/bin:" + env.get("PATH", "/usr/bin:/bin")
            os.makedirs(os.path.dirname(log_path), exist_ok=True)
            log = open(log_path, "w", encoding="utf-8")
            subprocess.Popen(
                ["setsid", script, "run"], env=env,
                stdin=subprocess.DEVNULL, stdout=log, stderr=subprocess.STDOUT,
                start_new_session=True)
            log.close()
        except Exception as exc:  # noqa: BLE001
            return {"ok": False, "error": f"Start fehlgeschlagen: {exc}"}
        for _ in range(20):
            time.sleep(0.25)
            pids = _shell_pids()
            if pids:
                return {"ok": True, "pids": pids}
    return {"ok": False,
            "error": f"Shell startet nicht — Protokoll: {log_path}"}


def _toggle_input_flag(action):
    """Input-Flag über den Besitzübergang schalten (niri_input, ADR-0008).

    Niri kann Flags nur durch *Weglassen* abschalten — nicht per Wert. Deshalb
    führt die App diese Schlüssel in der generierten Schicht und lässt die
    Nutzerdatei unberührt.
    """
    try:
        result = niri_input.toggle(action)
        if result.get("ok"):
            run_cmd("niri msg action load-config-file")
        else:
            state.log_error(action, "toggle failed")
    except Exception as exc:
        state.log_error(action, exc)
