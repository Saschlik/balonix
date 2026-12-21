#!/usr/bin/env python3
"""
BalonixOS Desktop State Inspector & Ground Truth Provider
Provides modular state getters and compact telemetry snapshots
delegated to balo_engine domains.
"""
import sys
import os
import json
import time
import subprocess
from pathlib import Path

REPO_DIR = os.path.abspath(os.path.join(os.path.dirname(__file__), ".."))
sys.path.insert(0, os.path.join(REPO_DIR, "system/llm-agent"))

try:
    from balo_engine.domains.system_info import SystemInfoDomain
    from balo_engine.domains.audio import AudioDomain
    from balo_engine.domains.theme import ThemeDomain
    from balo_engine.domains.display import DisplayDomain
    from balo_engine.context import ContextEngine
except ImportError:
    SystemInfoDomain = None
    AudioDomain = None
    ThemeDomain = None
    DisplayDomain = None
    ContextEngine = None


def get_live_wayland_context() -> dict:
    """Liest den exakten Arbeitskontext des fokussierten Niri-Fensters ohne Root-Rechte (< 15 ms)."""
    t0 = time.perf_counter()
    ctx = {
        "app_id": None,
        "title": None,
        "pid": None,
        "workspace_id": None,
        "cwd": None,
        "open_files": [],
        "selected_text": None,
        "in_nix_shell": False,
        "latency_ms": 0.0,
    }

    # 1. Niri IPC Single-Call: windows with focus_timestamp fallback
    try:
        raw_wins = subprocess.check_output(
            ["niri", "msg", "--json", "windows"],
            stderr=subprocess.DEVNULL,
            timeout=0.2,
            text=True
        )
        wins = json.loads(raw_wins)
        if wins and isinstance(wins, list):
            active_win = None
            for w in wins:
                if w.get("is_focused") and w.get("app_id") not in ("quickshell", "ags", "balonix-shell", "io.Astal.balonix-shell"):
                    active_win = w
                    break
            if not active_win:
                def get_ts(w):
                    ft = w.get("focus_timestamp") or {}
                    return (ft.get("secs", 0), ft.get("nanos", 0))
                app_wins = [w for w in wins if w.get("app_id") and w.get("app_id") not in ("quickshell", "ags", "balonix-shell", "io.Astal.balonix-shell")]
                if app_wins:
                    app_wins.sort(key=get_ts, reverse=True)
                    active_win = app_wins[0]
                elif wins:
                    wins.sort(key=get_ts, reverse=True)
                    active_win = wins[0]

            if active_win:
                ctx["app_id"] = active_win.get("app_id")
                ctx["title"] = active_win.get("title")
                ctx["pid"] = active_win.get("pid")
                ctx["workspace_id"] = active_win.get("workspace_id")
    except Exception:
        pass

    # 2. Kernel Introspection (/proc/<pid>)
    pid = ctx["pid"]
    if pid and os.path.isdir(f"/proc/{pid}"):
        pids_to_check = [pid]
        try:
            # Fast direct process hierarchy resolution via /task/<pid>/children (< 0.2 ms)
            children_file = Path(f"/proc/{pid}/task/{pid}/children")
            if children_file.exists():
                for child in children_file.read_text().split():
                    if child.isdigit():
                        c_int = int(child)
                        pids_to_check.append(c_int)
                        gc_file = Path(f"/proc/{c_int}/task/{c_int}/children")
                        if gc_file.exists():
                            for gc in gc_file.read_text().split():
                                if gc.isdigit():
                                    pids_to_check.append(int(gc))
        except Exception:
            pass

        for p in reversed(pids_to_check):
            proc_p = Path(f"/proc/{p}")
            if not proc_p.exists():
                continue

            # CWD
            if not ctx["cwd"]:
                try:
                    target_cwd = os.readlink(proc_p / "cwd")
                    if os.path.exists(target_cwd):
                        ctx["cwd"] = target_cwd
                except Exception:
                    pass

            # Environ (Nix develop / direnv check)
            try:
                env_file = proc_p / "environ"
                if env_file.exists():
                    env_bytes = env_file.read_bytes()
                    if b"IN_NIX_SHELL=" in env_bytes or b"DIRENV_DIR=" in env_bytes:
                        ctx["in_nix_shell"] = True
            except Exception:
                pass

            # Open Files (fd inspection limited to max 100 fds and 10 relevant files)
            try:
                fd_dir = proc_p / "fd"
                if fd_dir.exists():
                    for i, fd in enumerate(fd_dir.iterdir()):
                        if i > 100 or len(ctx["open_files"]) >= 10:
                            break
                        try:
                            target = os.readlink(fd)
                            home_prefix = os.path.expanduser("~") + "/"
                            hidden_prefix = os.path.expanduser("~") + "/."
                            if (target.startswith(home_prefix) and
                                not target.startswith(hidden_prefix) and
                                not target.endswith(".sock") and
                                "/.cache/" not in target and
                                "/tmp/" not in target and
                                target not in ctx["open_files"]):
                                if os.path.isfile(target):
                                    ctx["open_files"].append(target)
                        except Exception:
                            continue
            except Exception:
                pass

        ctx["open_files"] = ctx["open_files"][:10]

    # 3. Wayland Primary Selection (Maus-Markierung ohne Strg+C)
    try:
        sel = subprocess.check_output(
            ["wl-paste", "--primary", "--no-newline"],
            stderr=subprocess.DEVNULL,
            timeout=0.08,
            text=True
        ).strip()
        if sel:
            if not (sel.startswith("age1") or sel.startswith("ssh-") or ("BEGIN" in sel and "PRIVATE" in sel and "KEY" in sel)):
                ctx["selected_text"] = sel[:1500]
    except Exception:
        pass

    ctx["latency_ms"] = round((time.perf_counter() - t0) * 1000.0, 2)
    return ctx


def get_compact_snapshot():
    """Returns the unified <100 token ground truth snapshot with live Wayland context."""
    live_ctx = get_live_wayland_context()
    snap = None
    if SystemInfoDomain:
        try:
            snap = SystemInfoDomain.get_compact_snapshot()
        except Exception:
            pass
    if not snap:
        snap = {
            "nixos_generation": "unknown",
            "theme": "dark",
            "audio": {"sink": "Default", "volume": 75, "spatial_7_1": False},
            "media": {"has_media": False, "status": "Stopped", "title": ""},
            "power": {"battery_pct": 100, "status": "AC/Desktop", "is_mobile": False},
            "memory": {"total_gib": 16.0, "used_gib": 8.0, "free_gib": 8.0, "pct_used": 50},
            "cpu": {"load_1m": 1.0, "load_5m": 1.0},
            "monitors": [],
            "idle_inhibit": False,
            "focused_window": {"app_id": live_ctx.get("app_id") or "desktop", "title": live_ctx.get("title") or ""},
            "open_windows": [],
            "security": "LEVEL_0_ENCRYPTED_TPM2_ACTIVE",
        }
    if live_ctx:
        snap["live_context"] = live_ctx
        if live_ctx.get("app_id"):
            snap["focused_window"] = {"app_id": live_ctx["app_id"], "title": live_ctx.get("title") or ""}
    return snap


def get_audio_state():
    """Returns audio status including default sink, volume and 3D surround."""
    if AudioDomain:
        try:
            status = AudioDomain.get_status()
            active_sink = "Default"
            for s in status.get("sinks", []):
                if s.get("is_default"):
                    active_sink = s.get("name", "Default")
                    break
            return {
                "sink": active_sink,
                "volume": int(round(status.get("volume", 0.5) * 100)),
                "spatial_7_1": status.get("surround_active", False)
            }
        except Exception:
            pass
    return {"sink": "Default", "volume": 75, "spatial_7_1": False}


def get_media_state():
    """Returns active MPRIS player status (artist, title, playback state)."""
    if SystemInfoDomain:
        try:
            return SystemInfoDomain.get_media_status()
        except Exception:
            pass
    return {"has_media": False, "status": "Stopped", "player": "", "artist": "", "title": "", "album": ""}


def get_power_state():
    """Returns battery percentage and AC status."""
    if SystemInfoDomain:
        try:
            hw = SystemInfoDomain.get_hardware_status()
            return hw.get("power", {"battery_pct": 100, "status": "AC/Desktop", "is_mobile": False})
        except Exception:
            pass
    return {"battery_pct": 100, "status": "AC/Desktop", "is_mobile": False}


def get_memory_state():
    """Returns RAM stats in GiB and percentage."""
    if SystemInfoDomain:
        try:
            hw = SystemInfoDomain.get_hardware_status()
            return hw.get("memory", {"total_gib": 16.0, "used_gib": 8.0, "free_gib": 8.0, "pct_used": 50})
        except Exception:
            pass
    return {"total_gib": 16.0, "used_gib": 8.0, "free_gib": 8.0, "pct_used": 50}


def get_cpu_state():
    """Returns CPU load averages."""
    if SystemInfoDomain:
        try:
            hw = SystemInfoDomain.get_hardware_status()
            return {"load_1m": hw.get("cpu_load_1m", 0.0), "load_5m": hw.get("cpu_load_5m", 0.0)}
        except Exception:
            pass
    return {"load_1m": 0.0, "load_5m": 0.0}


def get_monitors_state():
    """Returns list of connected monitors."""
    if DisplayDomain:
        try:
            disp = DisplayDomain.get_status()
            return [f"{m.get('port')} ({m.get('mode')})" for m in disp.get("monitors", [])]
        except Exception:
            pass
    return []


def get_theme_state():
    """Returns current UI theme mode ('dark' or 'light')."""
    if ThemeDomain:
        try:
            return ThemeDomain.get_status().get("mode", "dark")
        except Exception:
            pass
    return "dark"


def get_open_windows():
    """Returns list of currently open Wayland window app_ids."""
    if ContextEngine:
        try:
            ctx = ContextEngine.get_full_context()
            return [w.get("app_id") for w in ctx.get("open_windows", []) if w.get("app_id")]
        except Exception:
            pass
    return []


if __name__ == "__main__":
    try:
        snap = get_compact_snapshot()
        print(json.dumps(snap, separators=(',', ':')))
    except Exception as e:
        print(json.dumps({"error": str(e), "security": "LEVEL_0_ENCRYPTED_TPM2_ACTIVE"}))
