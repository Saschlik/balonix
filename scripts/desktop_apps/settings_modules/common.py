#!/usr/bin/env python3
"""
BalonixOS Settings Backend — Common definitions, paths and helpers.
"""

import sys
import os
import json
import subprocess
import shutil
import re
import time
import datetime
import shlex

HOME_DIR = os.path.expanduser("~")
_FILE_REPO_ROOT = os.path.dirname(
    os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
)


def _resolve_balonix_dir():
    env_dir = os.environ.get("BALONIX_REPO")
    if env_dir and os.path.isdir(env_dir):
        return env_dir
    for candidate in (
        "/etc/balonix",
        os.path.join(HOME_DIR, "balonixOS"),
        _FILE_REPO_ROOT,
    ):
        if os.path.isdir(candidate):
            return candidate
    return _FILE_REPO_ROOT


BALONIX_DIR = _resolve_balonix_dir()


def _resolve_personal_dir():
    env_dir = os.environ.get("BALONIX_PERSONAL_REPO")
    if env_dir and os.path.isdir(env_dir):
        return env_dir
    for candidate in (
        "/etc/balonix-personal",
        os.path.join(HOME_DIR, "balonix-personal"),
    ):
        if os.path.isdir(candidate):
            return candidate
    return BALONIX_DIR


BALONIX_PERSONAL_DIR = _resolve_personal_dir()
SCRIPTS_DIR = os.path.join(BALONIX_DIR, "scripts")
CONFIG_DIR = os.path.join(HOME_DIR, ".config", "balonix")
CALENDAR_EVENTS_FILE = os.path.join(CONFIG_DIR, "calendar_events.json")
SESSION_RESTORE_FILE = os.path.join(CONFIG_DIR, "session_restore.json")
NIRI_CONFIG_DIR = os.path.join(BALONIX_DIR, "configs", "niri", "source")
NIRI_INPUT_FILE = os.path.join(NIRI_CONFIG_DIR, "input.kdl")
NIRI_LAYOUT_FILE = os.path.join(NIRI_CONFIG_DIR, "layout.kdl")
NIRI_SETTINGS_FILE = os.path.join(NIRI_CONFIG_DIR, "settings.kdl")
SETTINGS_DIR = os.path.join(BALONIX_PERSONAL_DIR, "settings")
USER_INPUT_FILE = os.path.join(SETTINGS_DIR, "input.kdl")
USER_MONITORS_FILE = os.path.join(SETTINGS_DIR, "monitors.kdl")
USER_KEYBINDS_FILE = os.path.join(SETTINGS_DIR, "keybinds.kdl")
USER_PERSONA_FILE = os.path.join(SETTINGS_DIR, "ai_persona.json")
USER_TABLET_MOUSE_FILE = os.path.join(SETTINGS_DIR, "tablet_mouse.json")
USER_MONITORS_NIX_FILE = os.path.join(SETTINGS_DIR, "monitors.nix")
FLAKE_TARGET_DIR = (
    BALONIX_PERSONAL_DIR
    if os.path.exists(os.path.join(BALONIX_PERSONAL_DIR, "flake.nix"))
    else BALONIX_DIR
)

# Import unified Domains
sys.path.insert(0, os.path.join(BALONIX_DIR, "system/llm-agent"))
try:
    from balo_engine.domains.audio import AudioDomain
    from balo_engine.domains.display import DisplayDomain
    from balo_engine.domains.theme import ThemeDomain
    from balo_engine.domains.system_info import SystemInfoDomain
except Exception:
    AudioDomain = None
    DisplayDomain = None
    ThemeDomain = None
    SystemInfoDomain = None


def unique_paths(*paths):
    """Pfade deduplizieren, die auf dieselbe Datei zeigen.

    `settings/input.kdl` und `configs/niri/source/input.kdl` sind per Symlink
    DIESELBE Datei. Wer beide nacheinander bearbeitet, macht die erste
    Änderung mit der zweiten wieder rückgängig (gemessen: Toggle blieb ohne
    Wirkung). Deshalb vor dem Schreiben auf realpath reduzieren.
    """
    seen = set()
    out = []
    for path in paths:
        try:
            real = os.path.realpath(path)
        except OSError:
            real = path
        if real in seen:
            continue
        seen.add(real)
        out.append(path)
    return out


def resolve_orchestrator():
    """Find the balonixos-orchestrator binary dynamically across PATH and repo target dirs."""
    found = shutil.which("balonixos-orchestrator")
    if found:
        return found
    for rel in (
        os.path.join("system", "llm-agent", "orchestrator", "target", "release", "balonixos-orchestrator"),
        os.path.join("system", "llm-agent", "orchestrator", "target", "debug", "balonixos-orchestrator"),
    ):
        cand = os.path.join(BALONIX_DIR, rel)
        if os.path.isfile(cand) and os.access(cand, os.X_OK):
            return cand
    return None


def run_cmd(cmd, timeout=3):
    """Run a shell command safely and return stripped stdout."""
    try:
        res = subprocess.run(
            cmd,
            shell=isinstance(cmd, str),
            capture_output=True,
            text=True,
            timeout=timeout
        )
        return res.stdout.strip()
    except Exception:
        return ""


def read_matugen_palette():
    """Read generated Matugen Material 3 colors from user config with repo fallback."""
    xdg_cfg = os.environ.get("XDG_CONFIG_HOME") or os.path.join(HOME_DIR, ".config")
    candidates = unique_paths(
        os.path.join(xdg_cfg, "matugen", "generated", "astal-colors.json"),
        os.path.join(HOME_DIR, ".config", "matugen", "generated", "astal-colors.json"),
        os.path.join(BALONIX_DIR, "configs", "matugen", "generated", "astal-colors.json"),
    )
    for path in candidates:
        if os.path.exists(path):
            try:
                with open(path, "r", encoding="utf-8") as f:
                    data = json.load(f)
                if isinstance(data, dict):
                    return data
            except Exception:
                continue
    return {}
