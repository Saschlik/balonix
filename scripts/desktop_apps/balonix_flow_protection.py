#!/usr/bin/env python3
"""
BalonixOS — Stylus- & Render-Flow-Protection Engine (Level 2/3)
Shields creative workflows (Blender rendering, DaVinci Resolve video export,
PipeWire audio recording, OBS live streaming) from disruptive notifications and CPU/GPU contention.

100% Clean-Room Implementation under the MIT License.
Zero external pip dependencies (uses standard library os, sys, subprocess, signal, json, pathlib).
"""

import os
import sys
import json
import time
import signal
import subprocess
from pathlib import Path

CREATIVE_RENDER_PROCESSES = {
    "blender": "Blender 3D Render",
    "blender-bin": "Blender 3D Render",
    "resolve": "DaVinci Resolve Video Export",
    "davinci-resolve": "DaVinci Resolve Video Export",
    "kdenlive": "Kdenlive Video Render",
    "ffmpeg": "FFmpeg Video Transcode",
    "HandBrake": "HandBrake Video Encode",
    "obs": "OBS Studio Streaming / Recording",
    "obs64": "OBS Studio Streaming / Recording",
    "reaper": "Reaper DAW Audio Session",
    "ardour": "Ardour DAW Audio Session",
}

RUN_DIR = Path(os.environ.get("XDG_RUNTIME_DIR") or f"/run/user/{os.getuid()}") / "balonix"
STATE_FILE = RUN_DIR / "flow_protection_state.json"
PAUSE_LOCKFILE = Path(os.environ.get("HOME") or os.path.expanduser("~")) / ".local" / "share" / "balonix" / "indexer.paused"

REPO_DIR = Path(__file__).resolve().parents[2]
ASTAL_IPC = REPO_DIR / "configs" / "astal" / "astal-ipc.sh"


def ensure_dirs():
    RUN_DIR.mkdir(parents=True, exist_ok=True)
    PAUSE_LOCKFILE.parent.mkdir(parents=True, exist_ok=True)


def detect_creative_workloads() -> list[dict]:
    """Scans running user processes for active creative rendering or recording jobs."""
    active = []
    try:
        # Check running processes using pgrep
        for proc_name, label in CREATIVE_RENDER_PROCESSES.items():
            cmd = ["pgrep", "-x", proc_name]
            res = subprocess.run(cmd, capture_output=True, text=True)
            if res.returncode == 0:
                pids = [int(p) for p in res.stdout.strip().splitlines() if p.isdigit()]
                if pids:
                    active.append({
                        "name": proc_name,
                        "label": label,
                        "pids": pids
                    })
    except Exception:
        pass

    # PipeWire low-latency recording / pro-audio check
    try:
        pw_check = subprocess.run(["wpctl", "status"], capture_output=True, text=True, timeout=1.0)
        if pw_check.returncode == 0 and "Streams:" in pw_check.stdout:
            # Check for recording streams (capture)
            if "capture." in pw_check.stdout or "record" in pw_check.stdout.lower():
                active.append({
                    "name": "pipewire-capture",
                    "label": "PipeWire Audio Recording Stream",
                    "pids": []
                })
    except Exception:
        pass

    return active


def get_current_dnd_state() -> bool:
    """Queries the AGS/Astal DND state if possible, or checks saved state."""
    try:
        res = subprocess.run(["bash", str(ASTAL_IPC), "get-dnd"], capture_output=True, text=True, timeout=1.0)
        if res.returncode == 0:
            return res.stdout.strip().lower() == "true"
    except Exception:
        pass
    
    # Check state file
    if STATE_FILE.exists():
        try:
            with open(STATE_FILE, "r", encoding="utf-8") as f:
                data = json.load(f)
                return bool(data.get("shield_active", False))
        except Exception:
            pass
    return False


def set_shell_dnd(enable: bool):
    """Sets the AGS/Astal DND state explicitly (idempotent)."""
    try:
        subprocess.run(
            ["bash", str(ASTAL_IPC), "set-dnd", "on" if enable else "off"],
            capture_output=True,
            timeout=1.0,
        )
    except Exception:
        pass


def pause_background_services():
    """Pauses background indexing and resource-heavy background jobs."""
    ensure_dirs()
    try:
        PAUSE_LOCKFILE.touch(exist_ok=True)
    except Exception:
        pass

    # Freeze any running balo-indexer process to yield 100% CPU/GPU
    try:
        res = subprocess.run(["pgrep", "-f", "balo-indexer"], capture_output=True, text=True)
        if res.returncode == 0:
            for pid_str in res.stdout.strip().splitlines():
                if pid_str.isdigit():
                    os.kill(int(pid_str), signal.SIGSTOP)
    except Exception:
        pass


def resume_background_services():
    """Resumes background indexing and unfreezes paused workers."""
    try:
        if PAUSE_LOCKFILE.exists():
            PAUSE_LOCKFILE.unlink(missing_ok=True)
    except Exception:
        pass

    try:
        res = subprocess.run(["pgrep", "-f", "balo-indexer"], capture_output=True, text=True)
        if res.returncode == 0:
            for pid_str in res.stdout.strip().splitlines():
                if pid_str.isdigit():
                    os.kill(int(pid_str), signal.SIGCONT)
    except Exception:
        pass


def enable_flow_protection(reason: str = "Manuell aktiviert") -> dict:
    ensure_dirs()
    workloads = detect_creative_workloads()
    set_shell_dnd(True)
    pause_background_services()

    state = {
        "shield_active": True,
        "activated_at": int(time.time()),
        "reason": reason,
        "workloads": workloads,
        "indexer_paused": True,
        "dnd_active": True
    }
    with open(STATE_FILE, "w", encoding="utf-8") as f:
        json.dump(state, f, indent=2)

    return state


def disable_flow_protection() -> dict:
    ensure_dirs()
    set_shell_dnd(False)
    resume_background_services()

    state = {
        "shield_active": False,
        "deactivated_at": int(time.time()),
        "indexer_paused": False,
        "dnd_active": False
    }
    with open(STATE_FILE, "w", encoding="utf-8") as f:
        json.dump(state, f, indent=2)

    return state


def get_flow_status() -> dict:
    workloads = detect_creative_workloads()
    is_active = False
    saved_state = {}
    if STATE_FILE.exists():
        try:
            with open(STATE_FILE, "r", encoding="utf-8") as f:
                saved_state = json.load(f)
                is_active = saved_state.get("shield_active", False)
        except Exception:
            pass

    indexer_paused = PAUSE_LOCKFILE.exists()
    dnd_active = get_current_dnd_state()

    return {
        "shield_active": is_active or bool(workloads),
        "is_rendering": len(workloads) > 0,
        "active_workloads": workloads,
        "indexer_paused": indexer_paused,
        "dnd_active": dnd_active,
        "details": saved_state
    }


def auto_shield():
    """Auto-mode: if creative workloads are active, activate shield; otherwise release."""
    workloads = detect_creative_workloads()
    if workloads:
        labels = ", ".join(w["label"] for w in workloads)
        return enable_flow_protection(reason=f"Erkannte Workloads: {labels}")
    else:
        # Only disable if was previously auto-activated
        if STATE_FILE.exists():
            try:
                with open(STATE_FILE, "r") as f:
                    state = json.load(f)
                    if state.get("shield_active", False) and "Erkannte Workloads" in state.get("reason", ""):
                        return disable_flow_protection()
            except Exception:
                pass
        return get_flow_status()


def main():
    if len(sys.argv) < 2 or sys.argv[1] in ("-h", "--help"):
        print("Usage: balonix_flow_protection.py <status|enable|disable|auto> [reason]")
        sys.exit(0)

    cmd = sys.argv[1].lower()
    reason = sys.argv[2] if len(sys.argv) > 2 else "Manuell aktiviert"

    if cmd == "status":
        print(json.dumps(get_flow_status(), indent=2))
    elif cmd in ("enable", "on", "start"):
        print(json.dumps(enable_flow_protection(reason), indent=2))
    elif cmd in ("disable", "off", "stop"):
        print(json.dumps(disable_flow_protection(), indent=2))
    elif cmd == "auto":
        print(json.dumps(auto_shield(), indent=2))
    else:
        print(json.dumps({"error": f"Unknown command '{cmd}'"}, indent=2))
        sys.exit(1)


if __name__ == "__main__":
    main()
