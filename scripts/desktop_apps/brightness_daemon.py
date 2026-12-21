#!/usr/bin/env python3
"""
BalonixOS Universal Hardware DDC/CI Brightness Daemon
- Bridges hardware monitor brightness to AGS/Astal and Balonix Settings
- Listens on STDIN (for AGS/Astal Process) and UNIX domain socket (/run/user/1000/balonix_brightness.sock)
- Provides 0ms instantaneous state caching at /run/user/1000/balonix_brightness.json
- Runs an asynchronous drop-queue worker so DDC/CI I2C writes never block UI or hotkeys
"""

import sys
import os
import fcntl
import glob
import json
import time
import socket
from concurrent.futures import ThreadPoolExecutor
import signal
import shutil
import threading
import subprocess
from typing import Dict, Any, Optional, List

RUNTIME_DIR = os.environ.get("XDG_RUNTIME_DIR", f"/run/user/{os.getuid()}")
SOCKET_PATH = os.path.join(RUNTIME_DIR, "balonix_brightness.sock")
STATE_FILE = os.path.join(RUNTIME_DIR, "balonix_brightness.json")
LOCK_FILE = os.path.join(RUNTIME_DIR, "balonix_brightness.lock")

_lock_handle: Optional[Any] = None
_active_worker: Optional["DdcWorker"] = None


def acquire_instance_lock(lock_path: str = LOCK_FILE) -> Optional[Any]:
    """Acquires an exclusive non-blocking lock so only one brightness daemon runs."""
    parent = os.path.dirname(lock_path)
    if parent:
        os.makedirs(parent, exist_ok=True)
    handle = open(lock_path, "a+", encoding="utf-8")
    try:
        fcntl.flock(handle.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)
    except OSError:
        handle.close()
        return None

    handle.seek(0)
    handle.truncate()
    handle.write(f"{os.getpid()}\n")
    handle.flush()
    return handle


def _cleanup(signum=None, frame=None):
    if _active_worker is not None:
        _active_worker.stop()
    if _lock_handle is not None and os.path.exists(SOCKET_PATH):
        try:
            os.remove(SOCKET_PATH)
        except Exception:
            pass
    sys.exit(0)


signal.signal(signal.SIGTERM, _cleanup)
signal.signal(signal.SIGINT, _cleanup)


def detect_ddc_mapping() -> Dict[str, Dict[str, Any]]:
    """
    Parses 'ddcutil detect --terse' and maps DRM connectors (e.g. card1-HDMI-A-1 -> HDMI-A-1)
    to display numbers and hardware model names.
    """
    if not shutil.which("ddcutil"):
        return {}

    try:
        proc = subprocess.run(
            ["ddcutil", "detect", "--terse"],
            capture_output=True,
            text=True,
            timeout=8.0
        )
        output = proc.stdout
    except Exception:
        output = ""

    mapping: Dict[str, Dict[str, Any]] = {}
    current_disp: Optional[int] = None
    current_conn: Optional[str] = None
    current_bus: Optional[int] = None
    current_name = "Monitor"

    def _commit_entry():
        if current_disp and current_conn:
            entry: Dict[str, Any] = {
                "display_id": current_disp,
                "name": current_name,
                "target": 50,
                "supported": True,
            }
            if current_bus is not None:
                entry["bus"] = current_bus
            mapping[current_conn] = entry

    for line in output.splitlines():
        line = line.strip()
        if not line:
            continue
        if line.startswith("Display "):
            _commit_entry()
            try:
                current_disp = int(line.split()[1])
            except ValueError:
                current_disp = None
            current_conn = None
            current_bus = None
            current_name = "Monitor"
        elif "I2C bus:" in line:
            raw_bus = line.split(":", 1)[1].strip()
            if "/dev/i2c-" in raw_bus:
                try:
                    current_bus = int(raw_bus.split("/dev/i2c-", 1)[1].strip())
                except ValueError:
                    current_bus = None
        elif "DRM connector:" in line:
            raw_conn = line.split(":", 1)[1].strip()
            if "-" in raw_conn:
                current_conn = raw_conn.split("-", 1)[1]
            else:
                current_conn = raw_conn
        elif "Monitor:" in line:
            raw_mon = line.split(":", 1)[1].strip()
            parts = raw_mon.split(":")
            if len(parts) >= 2 and parts[1].strip():
                current_name = f"{parts[0].strip()} {parts[1].strip()}"
            elif parts[0].strip():
                current_name = parts[0].strip()

    _commit_entry()

    # Query initial brightness for detected monitors (prefer direct --bus for ~4x faster startup)
    for conn, info in mapping.items():
        disp_id = info["display_id"]
        bus_id = info.get("bus")
        selector = ["--bus", str(bus_id)] if bus_id is not None else ["--display", str(disp_id)]
        try:
            res = subprocess.run(
                ["ddcutil", *selector, "getvcp", "10", "--terse"],
                capture_output=True,
                text=True,
                timeout=3.0
            )
            if res.returncode == 0 and res.stdout:
                parts = res.stdout.strip().split()
                if len(parts) >= 5 and parts[0] == "VCP" and parts[1] == "10":
                    info["target"] = int(parts[3])
        except Exception:
            pass

    return mapping


def _detect_internal_drm_connector(drm_root: str = "/sys/class/drm") -> str:
    """Finds the connected internal panel connector (eDP/LVDS/DSI) if present."""
    for status_path in sorted(glob.glob(os.path.join(drm_root, "card*-*", "status"))):
        try:
            with open(status_path, "r", encoding="utf-8") as f:
                if f.read().strip() != "connected":
                    continue
            raw = os.path.basename(os.path.dirname(status_path))
            conn = raw.split("-", 1)[1] if "-" in raw else raw
            if conn.startswith(("eDP-", "LVDS-", "DSI-")):
                return conn
        except Exception:
            pass
    return "eDP-1"


def detect_sysfs_backlight(
    backlight_root: str = "/sys/class/backlight",
    drm_root: str = "/sys/class/drm",
) -> Dict[str, Dict[str, Any]]:
    """Detects laptop internal panel backlight under /sys/class/backlight."""
    if not os.path.isdir(backlight_root):
        return {}

    devices = sorted(
        d for d in os.listdir(backlight_root)
        if os.path.isdir(os.path.join(backlight_root, d))
    )
    if not devices:
        return {}

    connector = _detect_internal_drm_connector(drm_root)
    result: Dict[str, Dict[str, Any]] = {}
    for idx, dev in enumerate(devices):
        dev_dir = os.path.join(backlight_root, dev)
        try:
            with open(os.path.join(dev_dir, "max_brightness"), "r", encoding="utf-8") as f:
                max_b = int(f.read().strip())
            with open(os.path.join(dev_dir, "brightness"), "r", encoding="utf-8") as f:
                cur_b = int(f.read().strip())
            if max_b <= 0:
                continue
            pct = max(0, min(100, round((cur_b / max_b) * 100)))
        except Exception:
            continue

        key = connector if idx == 0 else f"{connector}-{idx + 1}"
        result[key] = {
            "display_id": -(idx + 1),
            "name": f"Built-in Display ({dev})",
            "target": pct,
            "supported": True,
            "backend": "backlight",
            "backlight_device": dev,
            "backlight_path": dev_dir,
            "max_brightness": max_b,
        }
        break  # One primary backlight controller per internal panel

    return result


def apply_backlight_brightness(info: Dict[str, Any], pct: int) -> None:
    """Applies percentage brightness to a laptop backlight via brightnessctl or sysfs."""
    pct = max(0, min(100, int(pct)))
    dev = str(info.get("backlight_device", "")).strip()
    if dev and shutil.which("brightnessctl"):
        try:
            res = subprocess.run(
                ["brightnessctl", "-d", dev, "set", f"{pct}%"],
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
                timeout=3.0,
            )
            if res.returncode == 0:
                return
        except Exception:
            pass

    bl_path = str(info.get("backlight_path", "")).strip()
    max_b = int(info.get("max_brightness", 0) or 0)
    if bl_path and max_b > 0:
        raw_val = max(1 if pct > 0 else 0, round((pct / 100.0) * max_b))
        try:
            with open(os.path.join(bl_path, "brightness"), "w", encoding="utf-8") as f:
                f.write(str(raw_val))
        except Exception:
            pass


def _build_ddc_setvcp_cmd(disp_id: int, info: Dict[str, Any], tgt: int) -> List[str]:
    """Builds a direct I2C `--bus` + `--noverify` ddcutil setvcp command when known."""
    bus_id = info.get("bus")
    selector = ["--bus", str(bus_id)] if bus_id is not None else ["--display", str(disp_id)]
    return ["ddcutil", *selector, "--noverify", "setvcp", "10", str(tgt)]


class DdcWorker:
    """Non-blocking drop-queue worker for DDC/CI and laptop backlight writes."""
    def __init__(self, mapping: Dict[str, Dict[str, Any]]):
        self.mapping = mapping
        self.targets: Dict[int, int] = {}
        self.applied: Dict[int, int] = {}
        self.by_id: Dict[int, Dict[str, Any]] = {}
        self.cond = threading.Condition()
        self.running = True

        for info in mapping.values():
            disp_id = info["display_id"]
            self.targets[disp_id] = info["target"]
            self.applied[disp_id] = info["target"]
            self.by_id[disp_id] = info

        self.thread = threading.Thread(target=self._loop, daemon=True)
        self.thread.start()

    def set_target(self, disp_id: int, val: int):
        val = max(0, min(100, int(val)))
        with self.cond:
            self.targets[disp_id] = val
            self.cond.notify()

    def stop(self):
        with self.cond:
            self.running = False
            self.cond.notify_all()

    def _apply_job(self, d_id: int, tgt: int) -> bool:
        info = self.by_id.get(d_id, {})
        backend = info.get("backend", "ddc")
        if backend == "backlight":
            apply_backlight_brightness(info, tgt)
            return False
        if info.get("supported", False):
            try:
                subprocess.run(
                    _build_ddc_setvcp_cmd(d_id, info, tgt),
                    stdout=subprocess.DEVNULL,
                    stderr=subprocess.DEVNULL,
                    timeout=4.0,
                )
            except Exception:
                pass
            return True
        return False

    def _loop(self):
        while True:
            jobs = []
            with self.cond:
                while self.running:
                    jobs = [
                        (d_id, tgt)
                        for d_id, tgt in self.targets.items()
                        if self.applied.get(d_id) != tgt
                    ]
                    if jobs:
                        break
                    self.cond.wait()
                if not self.running:
                    return

            if len(jobs) == 1:
                used_ddc = self._apply_job(jobs[0][0], jobs[0][1])
            else:
                with ThreadPoolExecutor(max_workers=min(len(jobs), 8)) as pool:
                    used_flags = list(pool.map(lambda job: self._apply_job(job[0], job[1]), jobs))
                used_ddc = any(used_flags)

            with self.cond:
                for d_id, tgt in jobs:
                    self.applied[d_id] = tgt

            if used_ddc:
                time.sleep(0.02)


def save_state(mapping: Dict[str, Any]):
    try:
        tmp_file = STATE_FILE + ".tmp"
        with open(tmp_file, "w", encoding="utf-8") as f:
            json.dump(mapping, f, indent=2)
        os.replace(tmp_file, STATE_FILE)
    except Exception:
        pass


def start_socket_server(mapping: Dict[str, Any], worker: DdcWorker, on_change_callback):
    """Listens on UNIX socket for external control from Balonix Settings or CLI."""
    if os.path.exists(SOCKET_PATH):
        try:
            os.remove(SOCKET_PATH)
        except Exception:
            pass

    server = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    try:
        server.bind(SOCKET_PATH)
        server.listen(5)
    except Exception as e:
        print(f"[ddc-daemon] Could not bind socket {SOCKET_PATH}: {e}", file=sys.stderr)
        return

    def listener():
        while True:
            try:
                conn, _ = server.accept()
                raw_bytes = conn.recv(1024)
                if not raw_bytes:
                    conn.close()
                    continue
                data = raw_bytes.decode("utf-8").strip()
                parts = data.split()
                if not parts:
                    conn.close()
                    continue
                cmd = parts[0].upper()

                if cmd == "GET":
                    conn.sendall(json.dumps(mapping).encode("utf-8") + b"\n")
                elif cmd == "SET" and len(parts) >= 3:
                    port = parts[1]
                    try:
                        val = max(0, min(100, int(parts[2])))
                        if port in mapping:
                            mapping[port]["target"] = val
                            worker.set_target(mapping[port]["display_id"], val)
                        elif port == "all":
                            for p, info in mapping.items():
                                info["target"] = val
                                worker.set_target(info["display_id"], val)
                        save_state(mapping)
                        on_change_callback()
                        conn.sendall(b"OK\n")
                    except ValueError:
                        conn.sendall(b"ERR_INVALID_VALUE\n")
                elif cmd == "STEP" and len(parts) >= 3:
                    port = parts[1]
                    try:
                        delta = int(parts[2])
                        if port in mapping:
                            cur = mapping[port]["target"]
                            new_val = max(0, min(100, cur + delta))
                            mapping[port]["target"] = new_val
                            worker.set_target(mapping[port]["display_id"], new_val)
                        elif port == "all":
                            for p, info in mapping.items():
                                cur = info["target"]
                                new_val = max(0, min(100, cur + delta))
                                info["target"] = new_val
                                worker.set_target(info["display_id"], new_val)
                        save_state(mapping)
                        on_change_callback()
                        conn.sendall(b"OK\n")
                    except ValueError:
                        conn.sendall(b"ERR_INVALID_DELTA\n")
                else:
                    conn.sendall(b"ERR_UNKNOWN_CMD\n")
                conn.close()
            except Exception:
                pass

    t = threading.Thread(target=listener, daemon=True)
    t.start()


def main():
    global _lock_handle, _active_worker
    _lock_handle = acquire_instance_lock()
    if _lock_handle is None:
        return

    mapping = detect_ddc_mapping()
    for conn, info in detect_sysfs_backlight().items():
        if conn not in mapping:
            mapping[conn] = info

    # Fallback to connected outputs if neither DDC nor sysfs backlight detected devices
    if not mapping:
        detected_conns = []
        try:
            for p in sorted(glob.glob("/sys/class/drm/card*-*/status")):
                try:
                    with open(p, "r") as f:
                        if f.read().strip() == "connected":
                            cname = os.path.basename(os.path.dirname(p)).split("-", 1)[1]
                            if cname not in detected_conns:
                                detected_conns.append(cname)
                except Exception:
                    pass
        except Exception:
            pass

        if not detected_conns:
            try:
                res = subprocess.run(["niri", "msg", "-j", "outputs"], capture_output=True, text=True, timeout=1.0)
                if res.returncode == 0:
                    outs = json.loads(res.stdout)
                    detected_conns = list(outs.keys())
            except Exception:
                pass

        if detected_conns:
            mapping = {
                conn: {"display_id": idx + 1, "name": conn, "target": 50, "supported": False}
                for idx, conn in enumerate(detected_conns)
            }
        else:
            mapping = {
                "eDP-1": {"display_id": 1, "name": "Default Display", "target": 50, "supported": False}
            }

    worker = DdcWorker(mapping)
    _active_worker = worker
    save_state(mapping)

    def notify_shell():
        print(json.dumps({"type": "update", "monitors": mapping}), flush=True)

    # Output initial update event to AGS/Astal
    notify_shell()

    # Start socket server for settings app / scripts / Astal
    start_socket_server(mapping, worker, notify_shell)

    # Listen to STDIN in a background thread (for AGS/Astal or pipeline compatibility)
    def _stdin_reader():
        try:
            for line in sys.stdin:
                line = line.strip()
                if not line:
                    continue
                parts = line.split()
                if len(parts) >= 3 and parts[0] == "SET":
                    key = parts[1]
                    try:
                        val = max(0, min(100, int(parts[2])))
                        if key in mapping:
                            mapping[key]["target"] = val
                            worker.set_target(mapping[key]["display_id"], val)
                        elif key == "all":
                            for k, info in mapping.items():
                                info["target"] = val
                                worker.set_target(info["display_id"], val)
                        save_state(mapping)
                        notify_shell()
                    except ValueError:
                        pass
        except Exception:
            pass

    t_stdin = threading.Thread(target=_stdin_reader, daemon=True)
    t_stdin.start()

    # Keep daemon alive to serve the UNIX socket even if STDIN hits EOF (0 wakeups)
    try:
        threading.Event().wait()
    except KeyboardInterrupt:
        _cleanup()


if __name__ == "__main__":
    main()
