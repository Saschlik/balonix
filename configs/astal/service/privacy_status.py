#!/usr/bin/env python3
"""
BalonixOS Privacy Status Detection Daemon Helper
Inspects PipeWire nodes and V4L2 video devices for active streams.
"""
import glob
import os
import subprocess
import json
import sys
from concurrent.futures import ThreadPoolExecutor

def _check_pipewire():
    mic_apps = set()
    screen_apps = set()
    try:
        pw_out = subprocess.check_output(["pw-dump"], text=True, timeout=1.5)
        dump = json.loads(pw_out)
        for obj in dump:
            if obj.get("type") != "PipeWire:Interface:Node":
                continue
            info = obj.get("info", {})
            if info.get("state") != "running":
                continue
            props = info.get("props", {})
            media_class = props.get("media.class", "")
            if media_class not in ("Stream/Input/Audio", "Stream/Input/Video"):
                continue
            app_name = (
                props.get("application.name")
                or props.get("node.name")
                or props.get("node.description")
                or ""
            )
            binary = props.get("application.process.binary", "")
            lower_app = app_name.lower()
            if lower_app in [".quickshell-wrapped", "quickshell", ".ags-wrapped", "ags", "wireplumber", "balonix-shell", "gjs", "pipewire"]:
                continue
            if (lower_app in ["electron", ""] or "wrapper" in lower_app) and binary:
                app_name = binary
            display_name = app_name.capitalize()
            if not display_name or display_name == "Niri":
                continue

            if media_class == "Stream/Input/Audio":
                mic_apps.add(display_name)
            elif media_class == "Stream/Input/Video":
                screen_apps.add(display_name)
    except Exception:
        pass
    return mic_apps, screen_apps


def _check_v4l2():
    cam_apps = set()
    video_devs = glob.glob("/dev/video*")
    if not video_devs:
        return cam_apps
    try:
        p = subprocess.run(
            ["fuser", *video_devs],
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
            text=True,
            timeout=1.0,
        )
        for pid in (p.stdout or "").split():
            pid_clean = "".join(ch for ch in pid if ch.isdigit())
            if not pid_clean:
                continue
            try:
                with open(f"/proc/{pid_clean}/comm", "r", encoding="utf-8", errors="ignore") as fh:
                    comm = fh.read().strip()
                if comm and comm.lower() not in ("pipewire", "wireplumber"):
                    cam_apps.add(comm.capitalize())
            except OSError:
                pass
    except Exception:
        pass
    return cam_apps


def _check_mic_mute():
    try:
        wp_vol = subprocess.check_output(
            ["wpctl", "get-volume", "@DEFAULT_AUDIO_SOURCE@"], text=True, timeout=0.5
        )
        return "MUTED" in wp_vol
    except Exception:
        return False


def detect_privacy():
    with ThreadPoolExecutor(max_workers=3) as pool:
        f_pw = pool.submit(_check_pipewire)
        f_cam = pool.submit(_check_v4l2)
        f_mute = pool.submit(_check_mic_mute)
        mic_apps, screen_apps = f_pw.result()
        cam_apps = f_cam.result()
        mic_muted = f_mute.result()

    mic_list = sorted(list(mic_apps))
    cam_list = sorted(list(cam_apps))
    screen_list = sorted(list(screen_apps))

    result = {
        "mic": len(mic_list) > 0,
        "camera": len(cam_list) > 0,
        "screen": len(screen_list) > 0,
        "mic_apps": mic_list,
        "cam_apps": cam_list,
        "screen_apps": screen_list,
        "mic_muted": mic_muted
    }
    return result

if __name__ == "__main__":
    try:
        print(json.dumps(detect_privacy()))
    except Exception as e:
        print(json.dumps({
            "mic": False,
            "camera": False,
            "screen": False,
            "mic_apps": [],
            "cam_apps": [],
            "screen_apps": [],
            "mic_muted": False
        }))
