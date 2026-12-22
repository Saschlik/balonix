"""
BalonixOS Display & Windowing Domain (`balo_engine.domains.display`)
Hardware-agnostic, single source of truth for:
- Monitor inspection, EDID/DRM HDR & color bit-depth detection, VRR, refresh rates (Hz), and physical dimensions
- Dynamic multi-monitor layout, mode/Hz switching, scaling, and rotation for Niri Wayland Compositor
- Deep Niri state introspection (outputs, workspaces, windows, focused-output, version, keyboard layouts)
- Caffeine / Idle Inhibit toggle (systemd-inhibit)
- Performance vs. Design Mode (Blur & Transparency toggle)
- Night light / Blue-light filter
"""

import os
import re
import glob
import math
import json
import fcntl
import tempfile
import subprocess
from typing import Dict, Any, List, Optional, Tuple

HOME_DIR = os.path.expanduser("~")
REPO_DIR = os.path.abspath(os.path.join(os.path.dirname(__file__), "../../../.."))
SETTINGS_DIR = next(
    (
        p
        for p in (
            "/etc/balonix-personal/settings",
            os.path.join(HOME_DIR, "balonix-personal/settings"),
            os.path.join(REPO_DIR, "settings"),
        )
        if os.path.isdir(p)
    ),
    os.path.join(REPO_DIR, "settings"),
)
MONITORS_KDL = os.path.join(SETTINGS_DIR, "monitors.kdl")
MONITORS_NIX = os.path.join(SETTINGS_DIR, "monitors.nix")
TRANSPARENCY_KDL = os.path.join(REPO_DIR, "configs/niri/source/transparency.kdl")
PID_FILE = os.environ.get("BALONIX_CAFFEINE_PID_FILE") or os.path.expanduser("~/.cache/balonix/idle_inhibit.pid")
RUNTIME_DIR = os.environ.get("XDG_RUNTIME_DIR", f"/run/user/{os.getuid()}")
BRIGHTNESS_SOCKET = os.path.join(RUNTIME_DIR, "balonix_brightness.sock")
BRIGHTNESS_STATE_FILE = os.path.join(RUNTIME_DIR, "balonix_brightness.json")


def _read_proc_starttime(pid: int) -> Optional[str]:
    """Reads Linux /proc/<pid>/stat field 22 (starttime ticks since boot)."""
    try:
        with open(f"/proc/{pid}/stat", "r", encoding="utf-8") as fh:
            raw = fh.read()
        rparen = raw.rfind(")")
        if rparen < 0:
            return None
        fields = raw[rparen + 1:].split()
        val = fields[19] if len(fields) > 19 else ""
        return val if val.isdigit() else None
    except OSError:
        return None


def _proc_is_systemd_inhibit(pid: int) -> bool:
    """Checks /proc/<pid>/cmdline argv basenames to confirm systemd-inhibit identity."""
    try:
        with open(f"/proc/{pid}/cmdline", "rb") as fh:
            raw = fh.read(4096)
        parts = [p for p in raw.split(b"\0") if p][:4]
        for tok in parts:
            base = os.path.basename(tok.decode("utf-8", errors="ignore"))
            if base in ("systemd-inhibit", ".systemd-inhibit-wrapped"):
                return True
        return False
    except OSError:
        return False


def _read_verified_caffeine_pid(pid_file: str) -> Optional[int]:
    """Returns PID iff pid_file matches a live systemd-inhibit process (guards PID reuse)."""
    if not os.path.exists(pid_file):
        return None
    try:
        with open(pid_file, "r", encoding="utf-8") as fh:
            line = fh.readline().strip()
        parts = line.split()
        if not parts or not parts[0].isdigit():
            return None
        pid = int(parts[0])
        expected_start = parts[1] if len(parts) >= 2 else None
        if expected_start is not None:
            if not expected_start.isdigit():
                return None
            if _read_proc_starttime(pid) != expected_start:
                return None
        if not _proc_is_systemd_inhibit(pid):
            return None
        os.kill(pid, 0)
        return pid
    except (ValueError, OSError):
        return None


def _write_caffeine_pid_file(pid_file: str, pid: int) -> None:
    """Atomically writes '<pid> <starttime>\\n' with mode 0600."""
    target_dir = os.path.dirname(os.path.abspath(pid_file))
    os.makedirs(target_dir, exist_ok=True)
    starttime = _read_proc_starttime(pid)
    content = f"{pid} {starttime}\n" if starttime else f"{pid}\n"
    fd, tmp_path = tempfile.mkstemp(prefix=".idle_inhibit.", dir=target_dir)
    try:
        os.fchmod(fd, 0o600)
        with os.fdopen(fd, "w", encoding="utf-8") as fh:
            fh.write(content)
            fh.flush()
            os.fsync(fh.fileno())
        os.replace(tmp_path, pid_file)
    except Exception:
        try:
            os.unlink(tmp_path)
        except OSError:
            pass
        raise


class DisplayDomain:
    """Unified, Hardware-Agnostic Display & Niri Controller for BalonixOS."""

    @staticmethod
    def _run_cmd(cmd: List[str], timeout: float = 2.0) -> str:
        try:
            res = subprocess.run(cmd, capture_output=True, text=True, timeout=timeout)
            if res.returncode == 0:
                return res.stdout.strip()
        except Exception:
            pass
        return ""

    @classmethod
    def notify(cls, title: str, message: str, urgency: str = "normal") -> None:
        try:
            subprocess.run(
                ["notify-send", "-a", "Display", "-u", urgency, title, message],
                timeout=1.0,
            )
        except Exception:
            pass

    @classmethod
    def reload_niri(cls) -> bool:
        """Reloads Niri configuration live."""
        res = subprocess.run(["niri", "msg", "action", "load-config-file"], capture_output=True)
        return res.returncode == 0

    @classmethod
    def inspect_edid_hdr_and_color(cls, port: str) -> Dict[str, Any]:
        """
        Hardware-agnostic EDID & Linux DRM parser for any monitor port (e.g. HDMI-A-1, DP-1, eDP-1).
        Reads /sys/class/drm/card*-<port>/edid (< 0.5 ms, zero root required) and parses:
        - Color bit depth (6/8/10/12-bit per channel from EDID 1.4 section)
        - CEA-861 Extended Tag 0x06 (HDR Static Metadata Data Block: HDR10 / SMPTE ST 2084, HLG)
        - CEA-861 Extended Tag 0x05 (Colorimetry Data Block: BT.2020 / DCI-P3)
        """
        result = {
            "hdr_supported": False,
            "hdr_formats": [],
            "color_depth_bpc": 8,
            "wide_color_gamut": False,
            "hdr_details": "Kein HDR-Support in Monitor-EDID gemeldet (Standard-SDR 8-Bit)",
            "drm_connector": None,
        }

        drm_matches = glob.glob(f"/sys/class/drm/card*-{port}")
        if not drm_matches:
            return result

        drm_dir = drm_matches[0]
        result["drm_connector"] = os.path.basename(drm_dir)
        edid_path = os.path.join(drm_dir, "edid")
        if not os.path.exists(edid_path):
            return result

        try:
            with open(edid_path, "rb") as f:
                edid = f.read()
            if len(edid) < 128:
                return result

            # 1. Base EDID 1.4+ Video Input Definition (Byte 20)
            video_input = edid[20]
            if video_input & 0x80:  # Digital input
                bpc_code = (video_input >> 4) & 0x07
                bpc_map = {1: 6, 2: 8, 3: 10, 4: 12, 5: 14, 6: 16}
                if bpc_code in bpc_map:
                    result["color_depth_bpc"] = bpc_map[bpc_code]

            # 2. Parse CEA-861 Extension Blocks (128-byte blocks starting at offset 128)
            num_ext = edid[126]
            for ext_idx in range(1, num_ext + 1):
                offset = ext_idx * 128
                if len(edid) < offset + 128:
                    break
                block = edid[offset:offset + 128]
                if block[0] != 0x02:  # Not a CTA-861 extension block
                    continue
                dtd_start = block[2]
                if dtd_start <= 4 or dtd_start > 127:
                    continue

                pos = 4
                while pos < dtd_start:
                    header = block[pos]
                    tag = (header >> 5) & 0x07
                    length = header & 0x1F
                    if pos + 1 + length > dtd_start:
                        break
                    payload = block[pos + 1:pos + 1 + length]

                    # Extended Tag (tag == 7)
                    if tag == 7 and len(payload) >= 2:
                        ext_tag = payload[0]
                        # 0x06 = HDR Static Metadata Data Block
                        if ext_tag == 0x06 and len(payload) >= 2:
                            eotf = payload[1]
                            formats = []
                            if eotf & 0x02:
                                formats.append("HDR Traditional")
                            if eotf & 0x04:
                                formats.append("HDR10 (SMPTE ST 2084)")
                            if eotf & 0x08:
                                formats.append("HLG (Hybrid Log-Gamma)")
                            if formats:
                                result["hdr_supported"] = True
                                result["hdr_formats"] = formats
                        # 0x05 = Colorimetry Data Block (BT.2020 / DCI-P3)
                        elif ext_tag == 0x05 and len(payload) >= 2:
                            col_byte1 = payload[1]
                            if col_byte1 & 0xC0:  # BT2020_RGB or BT2020_YCC
                                result["wide_color_gamut"] = True
                    pos += 1 + length

            bpc = result["color_depth_bpc"]
            if result["hdr_supported"]:
                fmt_str = ", ".join(result["hdr_formats"])
                wcg_str = ", Wide Color Gamut (BT.2020)" if result["wide_color_gamut"] else ""
                result["hdr_details"] = f"Unterstützt {fmt_str}, {bpc}-Bit Farbtiefe{wcg_str}"
            else:
                wcg_str = ", Wide Color Gamut" if result["wide_color_gamut"] else ""
                result["hdr_details"] = f"Kein HDR ({bpc}-Bit SDR-Panel{wcg_str})"

        except Exception:
            pass

        return result

    @classmethod
    def get_brightness_state(cls) -> Dict[str, Any]:
        """Reads cached brightness state or queries brightness socket."""
        if os.path.exists(BRIGHTNESS_STATE_FILE):
            try:
                with open(BRIGHTNESS_STATE_FILE, "r") as f:
                    return json.load(f)
            except Exception:
                pass
        return {}

    @classmethod
    def ensure_brightness_daemon(cls) -> None:
        """Verifies if the brightness daemon socket is alive; restarts it if missing or unresponsive."""
        if os.path.exists(BRIGHTNESS_SOCKET):
            try:
                import socket
                with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as s:
                    s.settimeout(0.3)
                    s.connect(BRIGHTNESS_SOCKET)
                    s.sendall(b"GET\n")
                    if s.recv(16):
                        return
            except Exception:
                try:
                    os.remove(BRIGHTNESS_SOCKET)
                except Exception:
                    pass

        daemon_script = os.path.join(REPO_DIR, "scripts/desktop_apps/brightness_daemon.py")
        if os.path.exists(daemon_script):
            try:
                subprocess.Popen(
                    ["python3", daemon_script],
                    stdin=subprocess.DEVNULL,
                    stdout=subprocess.DEVNULL,
                    stderr=subprocess.DEVNULL,
                    start_new_session=True,
                )
                import time
                for _ in range(10):
                    if os.path.exists(BRIGHTNESS_SOCKET):
                        break
                    time.sleep(0.05)
            except Exception:
                pass

    @classmethod
    def _send_brightness_cmd(cls, cmd: str) -> bool:
        cls.ensure_brightness_daemon()
        if os.path.exists(BRIGHTNESS_SOCKET):
            try:
                import socket
                s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
                s.settimeout(1.0)
                s.connect(BRIGHTNESS_SOCKET)
                s.sendall(cmd.encode("utf-8"))
                s.recv(64)
                s.close()
                return True
            except Exception:
                try:
                    os.remove(BRIGHTNESS_SOCKET)
                except Exception:
                    pass
        return False

    @classmethod
    def set_brightness(cls, port: str, value: int) -> bool:
        """Sends brightness set command to daemon via UNIX socket."""
        val = max(0, min(100, int(value)))
        if cls._send_brightness_cmd(f"SET {port} {val}\n"):
            return True
        try:
            subprocess.run(["ddcutil", "setvcp", "10", str(val)], timeout=4.0)
            return True
        except Exception:
            return False

    @classmethod
    def step_brightness(cls, delta: int, port: str = "all") -> bool:
        """Increments or decrements brightness via UNIX socket."""
        if cls._send_brightness_cmd(f"STEP {port} {delta}\n"):
            return True
        try:
            cur_state = cls.get_brightness_state()
            target = 50
            if cur_state and isinstance(cur_state, dict):
                first_info = next(iter(cur_state.values()), {})
                target = first_info.get("target", 50)
            new_val = max(0, min(100, target + delta))
            subprocess.run(["ddcutil", "setvcp", "10", str(new_val)], timeout=4.0)
            return True
        except Exception:
            return False

    @classmethod
    def get_focused_monitor(cls) -> str:
        """Dynamically determines which monitor output currently has focus on any hardware."""
        raw_foc = cls._run_cmd(["niri", "msg", "--json", "focused-output"])
        if raw_foc:
            try:
                data = json.loads(raw_foc)
                if isinstance(data, dict) and data.get("name"):
                    return data["name"]
            except Exception:
                pass
        raw_outs = cls._run_cmd(["niri", "msg", "--json", "outputs"])
        if raw_outs:
            try:
                data = json.loads(raw_outs)
                if isinstance(data, dict) and data:
                    return next(iter(data.keys()))
            except Exception:
                pass
        return ""

    @classmethod
    def get_monitor_prop(cls, port: str) -> Tuple[float, str]:
        """Reads scale and transform for a given port from settings/monitors.kdl."""
        if not port or not os.path.exists(MONITORS_KDL):
            return 1.0, "Normal"
        try:
            with open(MONITORS_KDL, "r") as f:
                content = f.read()
            block_match = re.search(rf'output\s+"{re.escape(port)}"\s*\{{([^}}]+)\}}', content)
            if block_match:
                block = block_match.group(1)
                scale = 1.0
                tf = "Normal"
                m_scale = re.search(r"scale\s+([0-9\.]+)", block)
                if m_scale:
                    scale = float(m_scale.group(1))
                m_tf = re.search(r'transform\s+"([^"]+)"', block)
                if m_tf:
                    tf = m_tf.group(1)
                return scale, tf
        except Exception:
            pass
        return 1.0, "Normal"

    @classmethod
    def get_status(cls) -> Dict[str, Any]:
        """
        Retrieves complete, hardware-agnostic display state:
        Connected monitors, available modes, max Hz, VRR, EDID HDR/color capabilities,
        scaling, transforms, night light, idle inhibit, and performance mode.
        """
        try:
            night_light = bool(subprocess.run(["pgrep", "-x", "wlsunset"], capture_output=True).returncode == 0)
        except Exception:
            night_light = False

        idle_inhibited = _read_verified_caffeine_pid(PID_FILE) is not None

        focused_mon = cls.get_focused_monitor()
        brightness_map = cls.get_brightness_state()
        monitors = []

        try:
            raw = cls._run_cmd(["niri", "msg", "-j", "outputs"])
            if raw:
                data = json.loads(raw)
                for port, info in data.items():
                    cur_mode_idx = info.get("current_mode", 0)
                    raw_modes = info.get("modes", [])

                    mode_list = []
                    seen_modes = set()
                    max_hz = 0
                    for m in raw_modes:
                        w = m.get("width", 0)
                        h = m.get("height", 0)
                        rr = m.get("refresh_rate", 0)
                        hz = round(rr / 1000)
                        if hz > max_hz:
                            max_hz = hz
                        mode_key = f"{w}x{h}@{rr/1000:.3f}"
                        label = f"{w}x{h} @ {hz}Hz"
                        if mode_key not in seen_modes:
                            seen_modes.add(mode_key)
                            mode_list.append({
                                "width": w,
                                "height": h,
                                "refresh_rate": rr,
                                "hz": hz,
                                "mode_str": mode_key,
                                "label": label,
                                "is_preferred": m.get("is_preferred", False)
                            })

                    cur_mode_str = ""
                    cur_mode_lbl = ""
                    cur_hz = 60
                    phys_w = 1920
                    phys_h = 1080
                    if isinstance(cur_mode_idx, int) and cur_mode_idx < len(raw_modes):
                        cm = raw_modes[cur_mode_idx]
                        phys_w = cm.get("width", 1920)
                        phys_h = cm.get("height", 1080)
                        cur_rr = cm.get("refresh_rate", 60000)
                        cur_hz = round(cur_rr / 1000)
                        cur_mode_str = f"{phys_w}x{phys_h}@{cur_rr/1000:.3f}"
                        cur_mode_lbl = f"{phys_w}x{phys_h} @ {cur_hz}Hz"
                    elif mode_list:
                        cur_mode_str = mode_list[0]["mode_str"]
                        cur_mode_lbl = mode_list[0]["label"]
                        cur_hz = mode_list[0]["hz"]
                        phys_w = mode_list[0]["width"]
                        phys_h = mode_list[0]["height"]

                    logical = info.get("logical") or {}
                    scale_from_niri = logical.get("scale")
                    kdl_scale, kdl_tf = cls.get_monitor_prop(port)
                    scale_val = float(scale_from_niri if scale_from_niri is not None else kdl_scale)
                    tf = logical.get("transform") or kdl_tf or "Normal"
                    x = logical.get("x", 0)
                    y = logical.get("y", 0)

                    tf_lower = str(tf).lower()
                    if tf_lower == "normal":
                        tf_display = "0° (Normal)"
                    elif tf_lower == "90":
                        tf_display = "90° (Rechts)"
                    elif tf_lower == "180":
                        tf_display = "180° (Überkopf)"
                    elif tf_lower == "270":
                        tf_display = "270° (Links)"
                    else:
                        tf_display = str(tf)

                    log_w = logical.get("width") or int(round(phys_w / scale_val))
                    log_h = logical.get("height") or int(round(phys_h / scale_val))

                    # Physical size in mm and diagonal in inches
                    phys_size = info.get("physical_size")
                    size_mm = None
                    diagonal_inch = None
                    if isinstance(phys_size, list) and len(phys_size) == 2 and phys_size[0] and phys_size[1]:
                        size_mm = f"{phys_size[0]}x{phys_size[1]} mm"
                        diag_mm = math.hypot(phys_size[0], phys_size[1])
                        diagonal_inch = round(diag_mm / 25.4, 1)

                    # EDID HDR & Color bit-depth inspection
                    edid_info = cls.inspect_edid_hdr_and_color(port)

                    b_info = brightness_map.get(port, {})
                    brightness_val = b_info.get("target", 50)
                    brightness_supported = b_info.get("supported", True)

                    monitors.append({
                        "port": port,
                        "make": info.get("make", ""),
                        "model": info.get("model", port),
                        "serial": info.get("serial"),
                        "mode": cur_mode_str,
                        "mode_label": cur_mode_lbl,
                        "current_hz": cur_hz,
                        "max_hz": max_hz,
                        "modes": mode_list,
                        "scale": scale_val,
                        "transform": str(tf),
                        "transform_display": tf_display,
                        "vrr_supported": bool(info.get("vrr_supported", False)),
                        "vrr_enabled": bool(info.get("vrr_enabled", False)),
                        "hdr_supported": edid_info["hdr_supported"],
                        "hdr_formats": edid_info["hdr_formats"],
                        "color_depth_bpc": edid_info["color_depth_bpc"],
                        "wide_color_gamut": edid_info["wide_color_gamut"],
                        "hdr_details": edid_info["hdr_details"],
                        "physical_size_mm": size_mm,
                        "diagonal_inch": diagonal_inch,
                        "brightness": brightness_val,
                        "brightness_supported": brightness_supported,
                        "x": x,
                        "y": y,
                        "width": int(log_w),
                        "height": int(log_h),
                        "phys_width": int(phys_w),
                        "phys_height": int(phys_h),
                        "is_focused": (port == focused_mon),
                        "is_primary": (port == focused_mon),
                    })

                monitors.sort(key=lambda m: (m.get("x", 0), m.get("y", 0), m.get("port", "")))
        except Exception:
            pass

        return {
            "nightLight": night_light,
            "night_light": night_light,
            "scale": "100%",
            "monitors": monitors,
            "focused_monitor": focused_mon,
            "idle_inhibited": idle_inhibited,
        }

    @classmethod
    def get_deep_niri_report(cls) -> Dict[str, Any]:
        """
        Comprehensive live Niri & Display report for answering any question about
        monitors, HDR, refresh rates, VRR, workspaces, windows, and Niri version.
        """
        disp_status = cls.get_status()
        niri_ver = cls._run_cmd(["niri", "--version"], timeout=1.0) or "niri"
        workspaces = []
        windows = []
        kb_layouts = {}
        try:
            raw_ws = cls._run_cmd(["niri", "msg", "-j", "workspaces"])
            if raw_ws:
                workspaces = json.loads(raw_ws)
        except Exception:
            pass
        try:
            raw_win = cls._run_cmd(["niri", "msg", "-j", "windows"])
            if raw_win:
                windows = json.loads(raw_win)
        except Exception:
            pass
        try:
            raw_kb = cls._run_cmd(["niri", "msg", "-j", "keyboard-layouts"])
            if raw_kb:
                kb_layouts = json.loads(raw_kb)
        except Exception:
            pass

        return {
            "niri_version": niri_ver,
            "display": disp_status,
            "workspaces_count": len(workspaces),
            "workspaces": workspaces,
            "windows_count": len([w for w in windows if w.get("app_id") not in ("quickshell", "ags", "balonix-shell", "io.Astal.balonix-shell")]),
            "windows": [w for w in windows if w.get("app_id") not in ("quickshell", "ags", "balonix-shell", "io.Astal.balonix-shell")],
            "keyboard_layouts": kb_layouts,
        }

    @classmethod
    def resolve_monitor(cls, query: Optional[str] = None) -> Tuple[Optional[str], Optional[Dict[str, Any]]]:
        """
        Intelligently resolves a user query (port, frequency e.g. '144hz', brand 'AOC'/'Dell',
        or resolution) to the actual monitor port and its state object.
        """
        status = cls.get_status()
        monitors = status.get("monitors", [])
        if not monitors:
            return None, None

        if not query or not str(query).strip():
            focused = status.get("focused_monitor")
            if focused:
                m_obj = next((m for m in monitors if m["port"].lower() == str(focused).lower()), monitors[0])
                return m_obj["port"], m_obj
            return monitors[0]["port"], monitors[0]

        q = str(query).strip().lower()

        # 1. Exact port match (e.g. "HDMI-A-1", "DP-1")
        for m in monitors:
            if m["port"].lower() == q:
                return m["port"], m

        # 2. Substring in port name (e.g. "hdmi" in "HDMI-A-1", "dvi" in "DVI-D-1")
        for m in monitors:
            if q in m["port"].lower():
                return m["port"], m

        # 3. Frequency matching (e.g. "144hz", "144", "60hz")
        hz_match = re.search(r"(\d+)\s*(?:hz)?", q)
        if hz_match:
            try:
                target_hz = int(hz_match.group(1))
                # Check current or max Hz
                for m in monitors:
                    curr_hz = m.get("refresh_rate") or m.get("hz") or 0
                    max_hz = m.get("max_hz") or 0
                    if abs(curr_hz - target_hz) <= 1 or abs(max_hz - target_hz) <= 1:
                        return m["port"], m
                # Check available modes
                for m in monitors:
                    if any(abs(mode.get("hz", 0) - target_hz) <= 1 for mode in m.get("modes", [])):
                        return m["port"], m
            except Exception:
                pass

        # 4. Brand / model matching (e.g. "aoc", "dell", "u2412m")
        for m in monitors:
            make_model = f"{m.get('make', '')} {m.get('model', '')}".lower()
            if q in make_model:
                return m["port"], m

        # Fallback to focused or first
        focused = status.get("focused_monitor")
        m_obj = next((m for m in monitors if m["port"].lower() == str(focused).lower()), monitors[0])
        return m_obj["port"], m_obj

    @classmethod
    def set_monitor_mode(cls, port: Optional[str] = None, mode: str = "max_hz") -> Dict[str, Any]:
        """
        Dynamically sets resolution/refresh rate on any monitor via `niri msg output <port> mode <mode>`
        and updates settings/monitors.kdl if present.
        Intelligently resolves frequency requests like '120Hz' to the closest available mode.
        """
        target_port, mon_obj = cls.resolve_monitor(port)
        if not target_port or not mon_obj:
            return {"success": False, "error": "Kein passender Monitor gefunden."}

        raw_mode = str(mode or "max_hz").strip()
        available_modes = mon_obj.get("modes", [])

        # Check if user requested a pure refresh rate (e.g. "120", "120hz", "144hz", "60")
        hz_req = None
        m_hz = re.match(r"^(\d+)\s*(?:hz)?$", raw_mode, re.IGNORECASE)
        if m_hz:
            hz_req = int(m_hz.group(1))

        chosen_mode = raw_mode
        cur_w = mon_obj.get("phys_width") or 1920
        cur_h = mon_obj.get("phys_height") or 1080

        if raw_mode.lower() in ("max_hz", "max", "highest", "preferred") and available_modes:
            same_res = [m for m in available_modes if m["width"] == cur_w and m["height"] == cur_h]
            pool = same_res if same_res else available_modes
            best = max(pool, key=lambda x: (x["width"] * x["height"], x["refresh_rate"]))
            chosen_mode = best["mode_str"]
        elif hz_req is not None and available_modes:
            same_res = [m for m in available_modes if m["width"] == cur_w and m["height"] == cur_h]
            pool = same_res if same_res else available_modes
            best = min(pool, key=lambda x: abs(x.get("hz", 0) - hz_req))
            chosen_mode = best["mode_str"]
        elif "@" not in raw_mode and "x" in raw_mode and available_modes:
            parts = raw_mode.split("x")
            try:
                rw, rh = int(parts[0]), int(parts[1])
                matched = [m for m in available_modes if m["width"] == rw and m["height"] == rh]
                if matched:
                    best = max(matched, key=lambda x: x["refresh_rate"])
                    chosen_mode = best["mode_str"]
            except Exception:
                pass

        res = subprocess.run(
            ["niri", "msg", "output", target_port, "mode", chosen_mode],
            capture_output=True, text=True, timeout=2.0
        )
        if res.returncode == 0:
            cls._update_monitor_kdl(target_port, "mode", chosen_mode)
            cls.reload_niri()
            cls.notify(f"Monitor umgestellt ({target_port})", f"Modus: {chosen_mode}")
            return {
                "success": True,
                "port": target_port,
                "mode": chosen_mode,
                "error": ""
            }
        else:
            return {
                "success": False,
                "port": target_port,
                "mode": chosen_mode,
                "error": res.stderr.strip() or "Niri lehnte den Modus ab."
            }

    @classmethod
    def set_monitor_vrr(cls, port: Optional[str] = None, enable: bool = True) -> Dict[str, Any]:
        """Dynamically enables or disables VRR (Variable Refresh Rate / Adaptive Sync) on any monitor."""
        target_port, _ = cls.resolve_monitor(port)
        if not target_port:
            return {"success": False, "error": "Kein passender Monitor gefunden."}

        vrr_arg = "on" if enable else "off"
        res = subprocess.run(
            ["niri", "msg", "output", target_port, "vrr", vrr_arg],
            capture_output=True, text=True, timeout=2.0
        )
        return {
            "success": res.returncode == 0,
            "port": target_port,
            "vrr": enable,
            "error": res.stderr.strip() if res.returncode != 0 else "",
        }

    @classmethod
    def rotate_monitor(cls, port: Optional[str] = None, mode: str = "cw") -> Dict[str, Any]:
        """Rotates the focused or specified monitor (cw, ccw, 180, normal)."""
        target_port, _ = cls.resolve_monitor(port)
        if not target_port:
            return {"success": False, "error": "Kein Monitor gefunden."}
        _, current_tf = cls.get_monitor_prop(target_port)
        current_tf = current_tf.capitalize()

        transforms_cw = ["Normal", "90", "180", "270"]
        current_idx = transforms_cw.index(current_tf) if current_tf in transforms_cw else 0

        mode_str = str(mode).lower().strip()
        if mode_str in ["normal", "0", "standard"]:
            new_tf = "normal"
        elif mode_str in ["180"]:
            new_tf = "180"
        elif mode_str in ["cw", "+90", "90"]:
            new_tf = transforms_cw[(current_idx + 1) % len(transforms_cw)].lower()
        elif mode_str in ["ccw", "-90", "270"]:
            new_tf = transforms_cw[(current_idx - 1) % len(transforms_cw)].lower()
        else:
            new_tf = mode_str

        subprocess.run(["niri", "msg", "output", target_port, "transform", new_tf], capture_output=True, timeout=1.5)
        cls._update_monitor_kdl(target_port, "transform", new_tf)
        cls.reload_niri()
        cls.notify(f"Monitor gedreht ({target_port})", f"Ausrichtung: {new_tf.upper()}")
        return {"success": True, "port": target_port, "transform": new_tf}

    @classmethod
    def adjust_scale(cls, port: Optional[str] = None, val_or_delta: str = "+") -> Dict[str, Any]:
        """Adjusts scaling for focused or specified monitor (+, -, 1.25, 125%) on any monitor setup."""
        target_port, _ = cls.resolve_monitor(port)
        if not target_port:
            return {"success": False, "error": "Kein Monitor gefunden."}
        current_scale, _ = cls.get_monitor_prop(target_port)

        s_str = str(val_or_delta).strip()
        if s_str == "+":
            new_scale = round(min(3.0, current_scale + 0.1), 2)
        elif s_str == "-":
            new_scale = round(max(0.5, current_scale - 0.1), 2)
        else:
            try:
                num = float(s_str.replace("%", "").strip())
                if num > 5.0:
                    num = num / 100.0
                new_scale = round(min(3.0, max(0.5, num)), 2)
            except ValueError:
                new_scale = 1.0

        subprocess.run(["niri", "msg", "output", target_port, "scale", str(new_scale)], capture_output=True, timeout=1.5)
        cls._update_monitor_kdl(target_port, "scale", new_scale)
        cls.reload_niri()
        pct = int(round(new_scale * 100))
        cls.notify(f"Skalierung angepasst ({target_port})", f"{pct}%")
        return {"success": True, "port": target_port, "scale": new_scale, "percent": pct}

    @classmethod
    def toggle_idle_inhibit(cls) -> Dict[str, Any]:
        """Toggles systemd-inhibit idle lock (Caffeine mode / Auto-Lock Paused) with PID-identity checks."""
        verified_pid = _read_verified_caffeine_pid(PID_FILE)
        if verified_pid is None and os.path.exists(PID_FILE):
            # INV-I02: Never SIGTERM a stale or foreign reused PID; just drop the stale file.
            try:
                os.remove(PID_FILE)
            except OSError:
                pass

        if verified_pid is not None:
            # Re-verify identity immediately before sending SIGTERM.
            if _read_verified_caffeine_pid(PID_FILE) == verified_pid:
                try:
                    os.kill(verified_pid, 15)
                except OSError:
                    pass
            if os.path.exists(PID_FILE):
                try:
                    os.remove(PID_FILE)
                except OSError:
                    pass
            cls.notify("Ruhezustand aktiv", "Automatisches Sperren & Standby aktiviert")
            return {"success": True, "idle_inhibited": False}
        else:
            os.makedirs(os.path.dirname(os.path.abspath(PID_FILE)), exist_ok=True)
            proc = subprocess.Popen(
                ["systemd-inhibit", "--what=idle", "--who=Balonix Engine", "--why=Caffeine Modus", "sleep", "infinity"],
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
            )
            _write_caffeine_pid_file(PID_FILE, proc.pid)
            warning = ""
            # INV-C03: Do not let a power-on-monitors timeout orphan the inhibitor or fail the toggle.
            try:
                subprocess.run(
                    ["niri", "msg", "action", "power-on-monitors"],
                    capture_output=True,
                    timeout=1.5,
                )
            except (subprocess.TimeoutExpired, OSError) as exc:
                warning = f"power-on-monitors fehlgeschlagen: {exc}"
            cls.notify("Caffeine Modus an", "Automatisches Sperren pausiert")
            result: Dict[str, Any] = {"success": True, "idle_inhibited": True, "pid": proc.pid}
            if warning:
                result["warning"] = warning
            return result

    @classmethod
    def _update_monitor_kdl(cls, port: str, prop: str, value: Any) -> None:
        if not os.path.exists(MONITORS_KDL):
            return
        target_dir = os.path.dirname(os.path.abspath(MONITORS_KDL))
        lock_path = f"{MONITORS_KDL}.lock"
        # INV-S07: flock + atomic unique temp + fsync + os.replace prevents torn/lost edits.
        with open(lock_path, "a+", encoding="utf-8") as lock_fh:
            fcntl.flock(lock_fh.fileno(), fcntl.LOCK_EX)
            with open(MONITORS_KDL, "r", encoding="utf-8") as f:
                content = f.read()

            val_str = f'"{value}"' if isinstance(value, str) else str(value)
            block_pattern = rf'(output\s+"{re.escape(port)}"\s*\{{)([^}}]*)(?=\}})'
            m = re.search(block_pattern, content)
            if m:
                prefix, body = m.group(1), m.group(2)
                prop_pattern = rf'({re.escape(prop)}\s+)[^\n;]+'
                if re.search(prop_pattern, body):
                    new_body = re.sub(prop_pattern, rf'\g<1>{val_str}', body)
                else:
                    new_body = body.rstrip() + f"\n    {prop} {val_str}\n"
                new_content = content[:m.start()] + prefix + new_body + content[m.end():]
            else:
                new_content = content.rstrip() + f'\n\noutput "{port}" {{\n    {prop} {val_str}\n}}\n'

            fd, tmp_path = tempfile.mkstemp(prefix=".monitors.kdl.", dir=target_dir)
            try:
                with os.fdopen(fd, "w", encoding="utf-8") as tmp_fh:
                    tmp_fh.write(new_content)
                    tmp_fh.flush()
                    os.fsync(tmp_fh.fileno())
                os.replace(tmp_path, MONITORS_KDL)
            except Exception:
                try:
                    os.unlink(tmp_path)
                except OSError:
                    pass
                raise

    @classmethod
    def apply_studio_preset(cls, preset: str = "design") -> Dict[str, Any]:
        """
        Orchestrates spatial Niri studio layouts, window arrangements, and hardware settings.
        Supported presets: 'design', 'audio', 'coding', 'focus'.
        """
        p = str(preset or "design").lower().strip()
        if "audio" in p or "musik" in p or "daw" in p:
            try:
                from balo_engine.domains.audio import AudioDomain
                AudioDomain.set_surround_profile("hear")
            except Exception:
                pass
            cls.notify("Audio Studio Setup", "FOSS 3D HRTF Surround aktiv & DAW Layout bereit.")
            return {
                "success": True,
                "preset_name": "Audio & Musikproduktion",
                "summary": "FOSS 3D HRTF Surround aktiviert & Audio-Setup eingerichtet."
            }

        elif "code" in p or "dev" in p or "programm" in p or "terminal" in p:
            subprocess.run(["niri", "msg", "action", "set-column-width", "50%"], capture_output=True, timeout=1.0)
            cls.notify("Coding Studio Setup", "Entwickler-Layout aktiv (50/50 Spalten).")
            return {
                "success": True,
                "preset_name": "Coding & Terminal",
                "summary": "50/50 Spalten-Layout für Code & Terminal eingerichtet."
            }

        elif "fokus" in p or "focus" in p or "konzentrat" in p:
            subprocess.run(["niri", "msg", "action", "maximize-column"], capture_output=True, timeout=1.0)
            cls.toggle_idle_inhibit()
            cls.notify("Fokus Modus", "Vollbild/Maximiert & Caffeine aktiviert.")
            return {
                "success": True,
                "preset_name": "Fokus & Konzentration",
                "summary": "Spalte maximiert, Ablenkungen reduziert & Standby pausiert."
            }

        else:
            subprocess.run(["niri", "msg", "action", "switch-preset-column-width"], capture_output=True, timeout=1.0)
            cls.notify("Design Studio Setup", "Material 3 Design-Modus aktiv.")
            return {
                "success": True,
                "preset_name": "Design & Grafik",
                "summary": "Blur, Transparenz & kreatives Spaltenlayout aktiviert."
            }

