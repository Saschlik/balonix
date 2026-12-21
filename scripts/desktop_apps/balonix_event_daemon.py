#!/usr/bin/env python3
"""
BalonixOS — Proaktiver Event-Daemon (Level 2 & 3)
Lauscht auf Hardware- und System-Events (Monitor-Hotplug, Audio-Geräte,
Batteriestatus) und sendet interaktive Aktions-Vorschläge an die Dynamic Island
(MorphingPill) und das Benachrichtigungssystem.
"""

import os
import sys
import time
import json
import subprocess
import signal
import re
import argparse
import shutil
import threading

RUNTIME_DIR = os.environ.get("XDG_RUNTIME_DIR") or f"/run/user/{os.getuid()}"
BALONIX_RUN_DIR = os.path.join(RUNTIME_DIR, "balonix")
PID_FILE = os.path.join(BALONIX_RUN_DIR, "event_daemon.pid")
STATE_FILE = os.path.join(BALONIX_RUN_DIR, "event_daemon_state.json")

REPO_PATH = os.path.realpath(os.environ.get("BALONIX_REPO") or os.path.expanduser("~/balonixOS"))
SETTINGS_ENTRY = os.path.join(REPO_PATH, "experience/settings/main.py")
MONITOR_WIZARD = os.path.join(REPO_PATH, "scripts/niri/monitor_wizard.py")
SURROUND_PROFILE = os.path.join(REPO_PATH, "scripts/audio/set_surround_profile.py")


def launch_settings(page: str) -> bool:
    """Öffnet Settings 2.0 direkt auf der gewünschten Route."""
    exe = shutil.which("balonix-settings")
    if exe:
        subprocess.Popen([exe, f"--page={page}"])
        return True
    if os.path.exists(SETTINGS_ENTRY):
        subprocess.Popen([sys.executable, SETTINGS_ENTRY, f"--page={page}"])
        return True
    return False

def ensure_dirs():
    os.makedirs(BALONIX_RUN_DIR, exist_ok=True)

def send_event_notification(title: str, message: str, icon: str, action_key: str, action_label: str, urgency: str = "normal"):
    """
    Sends an interactive desktop notification that integrates into the
    AGS/Astal Dynamic Island and NotificationPopup.
    Runs `notify-send --wait` asynchronously so clicking the action button
    immediately executes `handle_action(action_key)` without blocking the loop.
    """
    cmd = [
        "notify-send",
        "--wait",
        "-a", "Balonix Event-Bus",
        "-i", icon,
        "-u", urgency,
        f"--action={action_key}={action_label}",
        title,
        message
    ]

    def _dispatch():
        try:
            res = subprocess.run(cmd, capture_output=True, text=True, timeout=120.0, check=False)
            chosen = (res.stdout or "").strip()
            if chosen:
                handle_action(chosen)
        except subprocess.TimeoutExpired:
            pass
        except Exception as e:
            print(f"[EventDaemon] Fehler beim Senden von notify-send: {e}", file=sys.stderr)

    threading.Thread(target=_dispatch, daemon=True).start()


# ── Design-Kontext-Sinn (100 % generisch via XDG-Kategorien) ──────────────────

COLOR_CRITICAL_CATEGORIES = {
    "Graphics",
    "2DGraphics",
    "3DGraphics",
    "RasterGraphics",
    "VectorGraphics",
    "Photography",
    "AudioVideoEditing",
    "Video",
}
EXCLUDED_NON_CREATIVE_CATEGORIES = {
    "WebBrowser",
    "InstantMessaging",
    "Email",
    "Chat",
    "FileManager",
    "TerminalEmulator",
    "Game",
}


def is_color_critical_categories(categories: set[str]) -> bool:
    """Erkennt farbverbindliche Kreativ-Apps rein anhand von XDG-.desktop-Kategorien."""
    if not categories:
        return False
    if categories & EXCLUDED_NON_CREATIVE_CATEGORIES:
        return False
    # Reine Betrachter ohne eigene Grafik-/Foto-/Video-Bearbeitungskategorie ausnehmen
    if "Viewer" in categories and not (categories & {"Graphics", "2DGraphics", "3DGraphics", "RasterGraphics", "VectorGraphics", "Photography", "AudioVideoEditing"}):
        return False
    return bool(categories & COLOR_CRITICAL_CATEGORIES)


def _xdg_application_dirs() -> list[str]:
    dirs: list[str] = []
    seen: set[str] = set()

    def _push(path: str):
        if path and path not in seen and os.path.isdir(path):
            seen.add(path)
            dirs.append(path)

    user = os.environ.get("USER") or ""
    for base in (os.environ.get("XDG_DATA_DIRS") or "").split(":"):
        base = base.strip()
        if base:
            _push(os.path.join(base, "applications"))
    _push(os.path.expanduser("~/.local/share/applications"))
    _push(os.path.expanduser("~/.nix-profile/share/applications"))
    if user:
        _push(f"/etc/profiles/per-user/{user}/share/applications")
    _push("/run/current-system/sw/share/applications")
    _push("/usr/share/applications")
    return dirs


def build_color_critical_app_map() -> dict[str, str]:
    """
    Scannt installierte `.desktop`-Dateien nach farbverbindlichen Kreativ-Kategorien
    und liefert ein Mapping von normalisierter `app_id` / `StartupWMClass` / Binary -> App-Name.
    """
    mapping: dict[str, str] = {}
    for app_dir in _xdg_application_dirs():
        try:
            entries = sorted(os.listdir(app_dir))
        except OSError:
            continue
        for fname in entries:
            if not fname.endswith(".desktop"):
                continue
            fpath = os.path.join(app_dir, fname)
            try:
                with open(fpath, "r", encoding="utf-8", errors="replace") as handle:
                    lines = handle.read().splitlines()
            except OSError:
                continue

            in_main = False
            entry_type = ""
            no_display = False
            hidden = False
            name = ""
            name_de = ""
            wm_class = ""
            exec_raw = ""
            categories: set[str] = set()

            for line in lines:
                stripped = line.strip()
                if not stripped or stripped.startswith("#"):
                    continue
                if stripped.startswith("[") and stripped.endswith("]"):
                    if stripped == "[Desktop Entry]":
                        in_main = True
                        continue
                    if in_main:
                        break
                    continue
                if not in_main or "=" not in stripped:
                    continue
                key, val = stripped.split("=", 1)
                key = key.strip()
                val = val.strip()
                if not val:
                    continue
                if key == "Type":
                    entry_type = val
                elif key == "NoDisplay":
                    no_display = val.lower() == "true"
                elif key == "Hidden":
                    hidden = val.lower() == "true"
                elif key == "Name":
                    name = val
                elif key == "Name[de]":
                    name_de = val
                elif key == "StartupWMClass":
                    wm_class = val
                elif key == "Exec":
                    exec_raw = val
                elif key == "Categories":
                    categories.update(c.strip() for c in val.split(";") if c.strip())

            if entry_type.lower() != "application" or no_display or hidden:
                continue
            if not is_color_critical_categories(categories):
                continue

            display = name_de or name or fname[:-8]
            desktop_id = fname[:-8].lower()
            mapping.setdefault(desktop_id, display)
            if wm_class:
                mapping.setdefault(wm_class.lower(), display)
            if exec_raw:
                first_tok = exec_raw.split()[0].strip("\"'")
                if first_tok and os.path.basename(first_tok) != "env":
                    mapping.setdefault(os.path.basename(first_tok).lower(), display)
    return mapping


def is_nightlight_active() -> bool:
    """Prüft ohne Subprozess über `/proc`, ob `wlsunset` aktiv ist."""
    try:
        for pid in os.listdir("/proc"):
            if not pid.isdigit():
                continue
            comm_path = f"/proc/{pid}/comm"
            try:
                with open(comm_path, "r", encoding="utf-8", errors="replace") as f:
                    if f.read().strip() == "wlsunset":
                        return True
            except OSError:
                continue
    except OSError:
        pass
    return False


def check_disk_usage_percent(path: str) -> tuple[float, float] | None:
    """Liest Belegung in % und freien Speicher in GB per `os.statvfs` (0 Subprozesse)."""
    try:
        st = os.statvfs(path)
        if st.f_blocks == 0:
            return None
        total_bytes = st.f_blocks * st.f_frsize
        free_bytes = st.f_bavail * st.f_frsize
        used_pct = max(0.0, min(100.0, (1.0 - (free_bytes / total_bytes)) * 100.0))
        free_gb = free_bytes / (1024 ** 3)
        return (used_pct, free_gb)
    except OSError:
        return None

def get_drm_connected_outputs() -> set[str] | None:
    """Reads connected DRM connectors directly from sysfs (0 subprocesses)."""
    drm_dir = "/sys/class/drm"
    if not os.path.isdir(drm_dir):
        return None
    connected = set()
    found_any = False
    try:
        with os.scandir(drm_dir) as it:
            for entry in it:
                if not entry.name.startswith("card") or "-" not in entry.name:
                    continue
                status_path = os.path.join(entry.path, "status")
                if not os.path.exists(status_path):
                    continue
                found_any = True
                try:
                    with open(status_path, "r", encoding="utf-8") as f:
                        if f.read().strip() == "connected":
                            connected.add(entry.name.split("-", 1)[1])
                except OSError:
                    pass
    except OSError:
        return None
    return connected if found_any else None


def get_niri_outputs() -> set:
    """Returns the set of currently connected display output names."""
    try:
        res = subprocess.run(["niri", "msg", "outputs"], capture_output=True, text=True, timeout=2.0)
        if res.returncode == 0:
            outputs = set()
            for line in res.stdout.splitlines():
                m = re.match(r'^Output\s+"([^"]+)"\s*\(([^)]+)\)', line.strip())
                if m:
                    outputs.add(m.group(2))  # e.g. DP-1, HDMI-A-1
            return outputs
    except Exception:
        pass
    return set()

def get_audio_sinks() -> set:
    """Returns the set of currently active audio sink devices."""
    try:
        res = subprocess.run(["wpctl", "status"], capture_output=True, text=True, timeout=2.0)
        if res.returncode == 0:
            sinks = set()
            in_audio = False
            for line in res.stdout.splitlines():
                if "Audio" in line and "Devices:" in line:
                    in_audio = True
                elif in_audio and "Video" in line:
                    break
                elif in_audio:
                    m = re.search(r'│\s+(\d+)\.\s+(.+?)\s+\[alsa\]', line)
                    if m:
                        sinks.add(m.group(2).strip())
            return sinks
    except Exception:
        pass
    return set()

def has_battery_device() -> bool:
    """Checks once whether this machine has any battery in sysfs."""
    power_dir = "/sys/class/power_supply"
    if not os.path.isdir(power_dir):
        return False
    try:
        return any(entry.startswith("BAT") for entry in os.listdir(power_dir))
    except OSError:
        return False


def get_battery_info() -> dict:
    """Returns battery percentage and charging state if present."""
    power_dir = "/sys/class/power_supply"
    if not os.path.exists(power_dir):
        return {"has_battery": False}

    for entry in os.listdir(power_dir):
        if entry.startswith("BAT"):
            bat_path = os.path.join(power_dir, entry)
            cap_file = os.path.join(bat_path, "capacity")
            stat_file = os.path.join(bat_path, "status")
            if os.path.exists(cap_file):
                try:
                    with open(cap_file, "r") as f:
                        cap = int(f.read().strip())
                    status = "Unknown"
                    if os.path.exists(stat_file):
                        with open(stat_file, "r") as f:
                            status = f.read().strip()
                    return {
                        "has_battery": True,
                        "capacity": cap,
                        "status": status
                    }
                except Exception:
                    pass
    return {"has_battery": False}

def handle_action(action_key: str):
    """Executes the action triggered by user interaction in the UI."""
    print(f"[EventDaemon] Führe Aktion aus: {action_key}")
    if action_key == "setup_display":
        if not launch_settings("display") and os.path.exists(MONITOR_WIZARD):
            subprocess.Popen(["python3", MONITOR_WIZARD])
    elif action_key == "setup_audio":
        launch_settings("audio")
    elif action_key == "power_save":
        send_event_notification("Stromsparmodus", "Creator-Stromsparmodus wurde aktiviert.", "battery-good", "setup_power", "Einstellungen")
    elif action_key == "open_settings":
        launch_settings("ai")
    elif action_key == "pause_nightlight":
        subprocess.run(["pkill", "-x", "wlsunset"], check=False)
        send_event_notification(
            "Nachtlicht pausiert",
            "Farben sind jetzt wieder neutral (6500 K).",
            "display-brightness-symbolic",
            "open_display_settings",
            "Display-Einstellungen",
        )
    elif action_key in ("open_system_generations", "open_display_settings"):
        page = "system" if action_key == "open_system_generations" else "display"
        launch_settings(page)


def _start_niri_focus_watcher(stop_event: threading.Event):
    """
    Lauscht event-getrieben auf Niri-Fokuswechsel (`niri msg --json event-stream`,
    0 Polling) und weist dezent darauf hin, falls eine farbverbindliche Kreativ-App
    bei aktivem Nachtlicht (`wlsunset`) fokussiert wird.
    """
    niri_bin = shutil.which("niri")
    if not niri_bin:
        return None

    def _watch():
        color_apps = build_color_critical_app_map()
        last_map_refresh = time.monotonic()
        last_notice_at = 0.0
        cooldown_secs = 45.0 * 60.0
        windows_by_id: dict[int, str] = {}

        while not stop_event.is_set():
            proc = None
            try:
                proc = subprocess.Popen(
                    [niri_bin, "msg", "--json", "event-stream"],
                    stdout=subprocess.PIPE,
                    stderr=subprocess.DEVNULL,
                    text=True,
                    bufsize=1,
                )
                assert proc.stdout is not None
                for raw_line in iter(proc.stdout.readline, ""):
                    if stop_event.is_set():
                        break
                    line = raw_line.strip()
                    if not line:
                        continue
                    try:
                        event = json.loads(line)
                    except ValueError:
                        continue

                    if "WindowsChanged" in event:
                        windows_by_id.clear()
                        for w in event["WindowsChanged"].get("windows") or []:
                            wid = w.get("id")
                            app_id = (w.get("app_id") or "").strip().lower()
                            if isinstance(wid, int) and app_id:
                                windows_by_id[wid] = app_id
                    elif "WindowOpenedOrChanged" in event:
                        w = event["WindowOpenedOrChanged"].get("window") or {}
                        wid = w.get("id")
                        app_id = (w.get("app_id") or "").strip().lower()
                        if isinstance(wid, int) and app_id:
                            windows_by_id[wid] = app_id
                    elif "WindowClosed" in event:
                        wid = event["WindowClosed"].get("id")
                        if isinstance(wid, int):
                            windows_by_id.pop(wid, None)
                    elif "WindowFocusChanged" in event:
                        fid = event["WindowFocusChanged"].get("id")
                        if not isinstance(fid, int):
                            continue
                        app_id = windows_by_id.get(fid, "")
                        if not app_id:
                            continue

                        now_mono = time.monotonic()
                        if (now_mono - last_map_refresh) >= 1800.0:
                            color_apps = build_color_critical_app_map()
                            last_map_refresh = now_mono

                        display_name = color_apps.get(app_id)
                        if not display_name and "." in app_id:
                            display_name = color_apps.get(app_id.rsplit(".", 1)[-1])
                        if not display_name:
                            continue

                        if (now_mono - last_notice_at) < cooldown_secs:
                            continue
                        if not is_nightlight_active():
                            continue

                        last_notice_at = now_mono
                        print(f"[EventDaemon] Design-Kontext-Sinn: »{display_name}« bei aktivem Nachtlicht")
                        send_event_notification(
                            "Farbverbindlicher Modus",
                            f"»{display_name}« ist aktiv, aber das Nachtlicht läuft noch. Für echte Farben pausieren?",
                            "display-brightness-symbolic",
                            "pause_nightlight",
                            "Nachtlicht pausieren",
                        )
            except Exception:
                pass
            finally:
                if proc is not None and proc.poll() is None:
                    try:
                        proc.terminate()
                        proc.wait(timeout=1.0)
                    except Exception:
                        try:
                            proc.kill()
                        except Exception:
                            pass
            if not stop_event.is_set():
                stop_event.wait(5.0)

    t = threading.Thread(target=_watch, daemon=True)
    t.start()
    return t

def _start_pipewire_watcher(audio_dirty_event: threading.Event, stop_event: threading.Event):
    """Watches PipeWire device/node changes via `pw-mon` so `wpctl status` is not triggered by transient clients."""
    pw_mon = shutil.which("pw-mon")
    if not pw_mon:
        return None

    relevant_types = {"PipeWire:Interface:Device", "PipeWire:Interface:Node"}

    def _norm_type(raw: str) -> str:
        return raw.split(" (", 1)[0].strip()

    def _watch():
        while not stop_event.is_set():
            proc = None
            try:
                proc = subprocess.Popen(
                    [pw_mon, "-N", "-o", "-a", "-p"],
                    stdout=subprocess.PIPE,
                    stderr=subprocess.DEVNULL,
                    text=True,
                    bufsize=1,
                )
                started_at = time.monotonic()
                known_types: dict[int, str] = {}
                block_action = ""
                block_id: int | None = None
                block_type = ""

                def _flush_block():
                    nonlocal block_action, block_id, block_type
                    if not block_action:
                        return
                    relevant = False
                    if block_action in ("added", "changed"):
                        if block_id is not None and block_type:
                            known_types[block_id] = block_type
                        relevant = block_type in relevant_types
                    elif block_action == "removed":
                        prev_type = known_types.pop(block_id, None) if block_id is not None else None
                        relevant = prev_type in relevant_types if prev_type else True
                    block_action = ""
                    block_id = None
                    block_type = ""
                    # Skip initial object dump burst during first 0.5s
                    if relevant and (time.monotonic() - started_at) > 0.5:
                        audio_dirty_event.set()

                assert proc.stdout is not None
                for raw_line in iter(proc.stdout.readline, ""):
                    if stop_event.is_set():
                        break
                    trimmed = raw_line.strip()
                    if trimmed == "":
                        _flush_block()
                    elif trimmed == "added:":
                        _flush_block()
                        block_action = "added"
                    elif trimmed == "changed:":
                        _flush_block()
                        block_action = "changed"
                    elif trimmed == "removed:":
                        _flush_block()
                        block_action = "removed"
                    elif trimmed.startswith("id:"):
                        try:
                            block_id = int(trimmed[3:].strip())
                        except ValueError:
                            pass
                    elif trimmed.startswith("type:"):
                        block_type = _norm_type(trimmed[5:].strip())
                _flush_block()
            except Exception:
                pass
            finally:
                if proc is not None and proc.poll() is None:
                    try:
                        proc.terminate()
                        proc.wait(timeout=1.0)
                    except Exception:
                        try:
                            proc.kill()
                        except Exception:
                            pass
            if not stop_event.is_set():
                stop_event.wait(5.0)

    t = threading.Thread(target=_watch, daemon=True)
    t.start()
    return t


def run_daemon_loop():
    """Main event loop monitoring outputs, audio, and power states."""
    ensure_dirs()
    with open(PID_FILE, "w") as f:
        f.write(str(os.getpid()))

    print(f"[EventDaemon] Starte BalonixOS Proaktiven Event-Bus (PID: {os.getpid()})...")

    stop_event = threading.Event()
    audio_dirty_event = threading.Event()

    def _handle_stop(_sig, _frame):
        stop_event.set()

    signal.signal(signal.SIGTERM, _handle_stop)
    signal.signal(signal.SIGINT, _handle_stop)

    # Initial state capture
    known_drm = get_drm_connected_outputs()
    known_outputs = get_niri_outputs()
    known_sinks = get_audio_sinks()
    has_battery = has_battery_device()
    last_bat_warn = False
    last_bat_check = 0.0
    last_disk_check = 0.0
    last_disk_warn = 0.0
    last_audio_fallback_check = time.monotonic()

    pw_watcher = _start_pipewire_watcher(audio_dirty_event, stop_event)
    niri_focus_watcher = _start_niri_focus_watcher(stop_event)

    script_dir = os.path.dirname(os.path.abspath(__file__))
    if script_dir not in sys.path:
        sys.path.insert(0, script_dir)
    try:
        from settings_modules import niri_input as _niri_input
    except Exception:
        _niri_input = None

    def _kdl_mtime_sig():
        if _niri_input is None:
            return None
        sig = []
        for path in _niri_input.tracked_source_files():
            try:
                sig.append((path, os.stat(os.path.realpath(path)).st_mtime_ns))
            except OSError:
                pass
        return tuple(sig)

    last_kdl_sig = _kdl_mtime_sig()
    if _niri_input is not None:
        try:
            sync_rep = _niri_input.sync_if_source_changed(reload_niri=True)
            if sync_rep.get("synced"):
                print(f"[EventDaemon] Quell-KDL-Drift synchronisiert ({sync_rep.get('sha256', '')[:12]})")
        except Exception as exc:
            print(f"[EventDaemon] KDL-Initialsync fehlgeschlagen: {exc}", file=sys.stderr)

    while not stop_event.is_set():
        try:
            now_mono = time.monotonic()

            # 0. KDL Source-Drift Watcher (A6: sync mirror_device_scalars on manual user edits)
            if _niri_input is not None:
                cur_kdl_sig = _kdl_mtime_sig()
                if cur_kdl_sig is not None and cur_kdl_sig != last_kdl_sig:
                    last_kdl_sig = cur_kdl_sig
                    sync_rep = _niri_input.sync_if_source_changed(reload_niri=True)
                    if sync_rep.get("synced"):
                        print(f"[EventDaemon] Manuelle KDL-Änderung erkannt → Niri-Skalare synchronisiert ({sync_rep.get('sha256', '')[:12]})")

            # 1. Monitor Output Hotplug Check (sysfs DRM first; 0 subprocesses unless changed)
            cur_drm = get_drm_connected_outputs()
            if cur_drm is None or cur_drm != known_drm:
                known_drm = cur_drm
                cur_outputs = get_niri_outputs()
                new_outputs = cur_outputs - known_outputs
                if new_outputs and known_outputs:  # Only if already initialized
                    for out in new_outputs:
                        print(f"[EventDaemon] Neuer Monitor erkannt: {out}")
                        send_event_notification(
                            "Neuer Monitor erkannt",
                            f"Display '{out}' wurde angeschlossen. Bildwiederholrate & Skalierung konfigurieren?",
                            "video-display",
                            "setup_display",
                            "Monitor konfigurieren"
                        )
                known_outputs = cur_outputs

            # 2. Audio Sinks Hotplug Check (triggered by pw-mon; fallback every 60s if no pw-mon)
            audio_due = audio_dirty_event.is_set() or (
                pw_watcher is None and (now_mono - last_audio_fallback_check) >= 60.0
            )
            if audio_due:
                audio_dirty_event.clear()
                last_audio_fallback_check = now_mono
                cur_sinks = get_audio_sinks()
                new_sinks = cur_sinks - known_sinks
                if new_sinks and known_sinks:
                    for sink in new_sinks:
                        print(f"[EventDaemon] Neues Audiogerät erkannt: {sink}")
                        send_event_notification(
                            "Neues Audiogerät verbunden",
                            f"'{sink}' ist jetzt aktiv. 3D-Surround / HRTF-Profil einstellen?",
                            "audio-headphones",
                            "setup_audio",
                            "Audio-Profil wählen"
                        )
                known_sinks = cur_sinks

            # 3. Battery Low Warning Check (only on machines with a battery, every 30s)
            if has_battery and (now_mono - last_bat_check) >= 30.0:
                last_bat_check = now_mono
                bat = get_battery_info()
                if bat.get("has_battery") and bat.get("status") == "Discharging":
                    cap = bat.get("capacity", 100)
                    if cap <= 15 and not last_bat_warn:
                        print(f"[EventDaemon] Niedriger Akkustand: {cap}%")
                        send_event_notification(
                            f"Akkustand niedrig ({cap}%)",
                            "Möchtest du den Creator-Stromsparmodus aktivieren?",
                            "battery-low",
                            "power_save",
                            "Stromsparmodus",
                            urgency="critical"
                        )
                        last_bat_warn = True
                    elif cap > 20:
                        last_bat_warn = False

            # 4. Quiet Disk Space Check (every 15 min via statvfs, deduplicated by st_dev)
            if (now_mono - last_disk_check) >= 900.0:
                last_disk_check = now_mono
                if (now_mono - last_disk_warn) >= (6.0 * 3600.0):
                    seen_devs: set[int] = set()
                    for mount_path in ("/nix/store", os.path.expanduser("~")):
                        try:
                            dev = os.stat(mount_path).st_dev
                        except OSError:
                            continue
                        if dev in seen_devs:
                            continue
                        seen_devs.add(dev)
                        usage = check_disk_usage_percent(mount_path)
                        if usage is None:
                            continue
                        used_pct, free_gb = usage
                        if used_pct >= 90.0:
                            last_disk_warn = now_mono
                            print(f"[EventDaemon] Speicherplatz knapp auf {mount_path}: {used_pct:.1f}% ({free_gb:.1f} GB frei)")
                            send_event_notification(
                                f"Speicherplatz wird knapp ({used_pct:.0f} % belegt)",
                                f"Nur noch {free_gb:.1f} GB frei. Alte NixOS-Generationen in den Einstellungen aufräumen?",
                                "drive-harddisk",
                                "open_system_generations",
                                "Generationen öffnen",
                            )
                            break

            stop_event.wait(5.0)

        except KeyboardInterrupt:
            print("[EventDaemon] Beende Event-Bus...")
            stop_event.set()
            break
        except Exception as e:
            print(f"[EventDaemon] Unerwarteter Fehler im Loop: {e}", file=sys.stderr)
            stop_event.wait(5.0)

    if os.path.exists(PID_FILE):
        try:
            os.remove(PID_FILE)
        except Exception:
            pass

def main():
    parser = argparse.ArgumentParser(description="BalonixOS Proaktiver Event-Daemon")
    parser.add_argument("--daemon", action="store_true", help="Startet den Daemon-Loop")
    parser.add_argument("--handle-action", help="Führt eine Benachrichtigungs-Aktion aus")
    parser.add_argument(
        "--simulate-event",
        choices=["monitor", "audio", "battery", "color_accuracy", "disk_space"],
        help="Simuliert ein Event für Testzwecke",
    )

    args = parser.parse_args()

    if args.handle_action:
        handle_action(args.handle_action)
        return

    if args.simulate_event:
        if args.simulate_event == "monitor":
            send_event_notification(
                "Neuer Monitor erkannt (Simulation)",
                "Display 'DP-2' (4K @ 165Hz) wurde angeschlossen. Bildwiederholrate & Skalierung konfigurieren?",
                "video-display",
                "setup_display",
                "Monitor konfigurieren"
            )
        elif args.simulate_event == "audio":
            send_event_notification(
                "Neues Audiogerät verbunden (Simulation)",
                "USB High Definition Audio DAC aktiv. 3D-Surround / HRTF-Profil einstellen?",
                "audio-headphones",
                "setup_audio",
                "Audio-Profil wählen"
            )
        elif args.simulate_event == "battery":
            send_event_notification(
                "Akkustand niedrig (12%) (Simulation)",
                "Creator-Stromsparmodus aktivieren, um Akkulaufzeit zu verlängern?",
                "battery-low",
                "power_save",
                "Stromsparmodus",
                urgency="critical"
            )
        elif args.simulate_event == "color_accuracy":
            send_event_notification(
                "Farbverbindlicher Modus (Simulation)",
                "Kreativ-Anwendung ist aktiv, aber das Nachtlicht läuft noch. Für echte Farben pausieren?",
                "display-brightness-symbolic",
                "pause_nightlight",
                "Nachtlicht pausieren"
            )
        elif args.simulate_event == "disk_space":
            send_event_notification(
                "Speicherplatz wird knapp (92 % belegt) (Simulation)",
                "Nur noch 14.2 GB frei. Alte NixOS-Generationen in den Einstellungen aufräumen?",
                "drive-harddisk",
                "open_system_generations",
                "Generationen öffnen"
            )
        time.sleep(0.2)
        print(f"Simulationsevent '{args.simulate_event}' gesendet.")
        return

    run_daemon_loop()

if __name__ == "__main__":
    main()
