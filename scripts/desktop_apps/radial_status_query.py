#!/usr/bin/env python3
"""
BalonixOS RadialMenu Status Query Helper.
Gathers Wi-Fi, Bluetooth, VPN, monitor, audio, theme, Niri effects, ClickClick,
and tablet mouse state in parallel for the Astal RadialMenu widget.
"""

from concurrent.futures import ThreadPoolExecutor
import json
import os
import re
import subprocess
import sys


def _run(cmd, timeout=0.8):
    try:
        res = subprocess.run(cmd, capture_output=True, text=True, timeout=timeout)
        return res.stdout.strip()
    except Exception:
        return ""


def _pid_alive(pid_path):
    """Checks '<pid> <starttime>' (or legacy bare '<pid>') against systemd-inhibit identity."""
    try:
        with open(pid_path, "r", encoding="utf-8") as fh:
            parts = fh.readline().strip().split()
        if not parts or not parts[0].isdigit():
            return False
        pid = int(parts[0])
        if len(parts) >= 2:
            if not parts[1].isdigit():
                return False
            with open(f"/proc/{pid}/stat", "r", encoding="utf-8") as sf:
                raw = sf.read()
            rparen = raw.rfind(")")
            fields = raw[rparen + 1:].split() if rparen >= 0 else []
            if len(fields) <= 19 or fields[19] != parts[1]:
                return False
        with open(f"/proc/{pid}/cmdline", "rb") as cf:
            args = [p for p in cf.read(4096).split(b"\0") if p][:4]
        if not any(
            os.path.basename(t.decode("utf-8", errors="ignore"))
            in ("systemd-inhibit", ".systemd-inhibit-wrapped")
            for t in args
        ):
            return False
        os.kill(pid, 0)
        return True
    except Exception:
        return False


def _scan_running_comms():
    comms = set()
    try:
        for entry in os.listdir("/proc"):
            if entry.isdigit():
                try:
                    with open(f"/proc/{entry}/comm", "r", encoding="utf-8", errors="ignore") as fh:
                        comms.add(fh.read().strip())
                except OSError:
                    pass
    except OSError:
        pass
    return comms


def clean_audio_desc(raw, fallback):
    """Shorten PipeWire/WirePlumber node descriptions for RadialMenu tiles."""
    if not raw:
        return fallback
    val = re.sub(r"\s*\((?:Analog|Digital|IEC958|Pro|Mono|Stereo)[^)]*\)", "", raw)
    val = re.sub(r"\b(?:Analog Stereo|Digital Stereo|Built-in Audio|Pro Audio|Mono)\b", "", val)
    val = re.sub(r"\s+", " ", val).strip(" -·")
    return (val[:28] + "…") if len(val) > 29 else (val or fallback)


def _wpctl_desc(target, fallback):
    out = _run(["wpctl", "inspect", target])
    for line in out.splitlines():
        if "node.description" in line or "media.name" in line:
            parts = line.split('"')
            if len(parts) >= 2 and parts[1].strip():
                return clean_audio_desc(parts[1].strip(), fallback)
    return fallback


def _q_wifi():
    wifi_enabled = _run(["nmcli", "radio", "wifi"]) == "enabled"
    wifi_status = "Aus"
    if wifi_enabled:
        ssid_out = _run(["nmcli", "-t", "-f", "active,ssid", "dev", "wifi", "list", "--rescan", "no"])
        ssid = next((ln.split(":", 1)[1] for ln in ssid_out.splitlines() if ln.startswith("yes:") and ":" in ln), "")
        wifi_status = ssid or "Verbunden"
    return wifi_enabled, wifi_status


def _bt_battery(mac):
    info = _run(["bluetoothctl", "info", mac])
    for ln in info.splitlines():
        if "Battery Percentage:" in ln and "(" in ln and ")" in ln:
            try:
                pct = ln.rsplit("(", 1)[1].split(")", 1)[0].strip()
                if pct.isdigit():
                    return int(pct)
            except Exception:
                pass
    return None


def _q_bt():
    bt_show = _run(["bluetoothctl", "show"])
    bt_enabled = "Powered: yes" in bt_show
    bt_status = "Aus"
    if bt_enabled:
        bt_devs = _run(["bluetoothctl", "devices", "Connected"])
        labels = []
        for ln in bt_devs.splitlines():
            parts = ln.split(None, 2)
            if ln.startswith("Device ") and len(parts) >= 3:
                mac, name = parts[1].strip(), parts[2].strip()
                bat = _bt_battery(mac)
                labels.append(f"{name} ({bat}%)" if bat is not None else name)
        bt_status = ", ".join(labels[:2]) if labels else "Aktiv"
    return bt_enabled, bt_status


def _q_vpn():
    try:
        for iface in os.listdir("/sys/class/net"):
            if iface.startswith(("wg", "tun", "nordlynx")):
                return True
            uev = f"/sys/class/net/{iface}/uevent"
            if os.path.isfile(uev):
                with open(uev, "r", encoding="utf-8", errors="ignore") as fh:
                    if "DEVTYPE=wireguard" in fh.read():
                        return True
    except OSError:
        pass
    try:
        return subprocess.run(["systemctl", "is-active", "--quiet", "openvpn-nordvpn.service"], timeout=0.5).returncode == 0
    except Exception:
        return False


def _q_mon():
    mon_scale = 1.0
    mon_transform = "Normal"
    try:
        foc_raw = _run(["niri", "msg", "-j", "focused-output"])
        if foc_raw:
            logical = json.loads(foc_raw).get("logical") or {}
            if logical.get("scale") is not None:
                mon_scale = float(logical["scale"])
            if logical.get("transform"):
                mon_transform = str(logical["transform"])
    except Exception:
        pass
    return mon_scale, mon_transform


def _kdl_subblock_flag(text, parent, child):
    m_p = re.search(rf"(?:^|\n)\s*{re.escape(parent)}\s*\{{", text)
    if not m_p:
        return None
    sub = text[m_p.end():]
    m_c = re.search(rf"(?:^|\n)\s*{re.escape(child)}\s*\{{([^}}]*)\}}", sub, re.DOTALL)
    if not m_c:
        return None
    for ln in m_c.group(1).splitlines():
        tok = ln.strip().lower()
        if tok in ("on", "off"):
            return tok == "on"
    return None


def query_status(repo_dir, configs_dir):
    """Collect full RadialMenu status payload."""
    home = os.path.expanduser("~")
    runtime = os.environ.get("XDG_RUNTIME_DIR") or "/tmp"

    with ThreadPoolExecutor(max_workers=6) as pool:
        f_wifi = pool.submit(_q_wifi)
        f_bt = pool.submit(_q_bt)
        f_vpn = pool.submit(_q_vpn)
        f_mon = pool.submit(_q_mon)
        f_aout = pool.submit(_wpctl_desc, "@DEFAULT_AUDIO_SINK@", "Ausgang")
        f_ain = pool.submit(_wpctl_desc, "@DEFAULT_AUDIO_SOURCE@", "Mikrofon")

        comms = _scan_running_comms()
        nl_active = ("wlsunset" in comms) or ("gammastep" in comms)
        nl_temp = 4500
        try:
            with open(os.path.join(home, ".config", "balonix", "nightlight_temp.txt"), "r", encoding="utf-8") as fh:
                nl_temp = max(2500, min(6500, int(float(fh.read().strip()))))
        except Exception:
            pass

        caffeine = _pid_alive(os.path.join(home, ".cache", "balonix", "idle_inhibit.pid"))

        theme_mode = "dark"
        matugen_scheme = "scheme-tonal-spot"
        theme_dir = os.path.join(home, ".config", "balonix", "settings", "balo_theme")
        state_conf = os.path.join(theme_dir, "state.conf")
        if os.path.isfile(state_conf):
            try:
                with open(state_conf, "r", encoding="utf-8") as fh:
                    for ln in fh:
                        ln = ln.strip()
                        if ln.startswith("THEME_MODE="):
                            theme_mode = ln.split("=", 1)[1].strip().strip("\"'").lower() or "dark"
                        elif ln.startswith("MATUGEN_TYPE="):
                            matugen_scheme = ln.split("=", 1)[1].strip().strip("\"'") or "scheme-tonal-spot"
            except Exception:
                pass
        else:
            try:
                with open(os.path.join(theme_dir, "state"), "r", encoding="utf-8") as fh:
                    if fh.read().strip() == "1":
                        theme_mode = "light"
            except Exception:
                pass

        shadows_on = True
        focus_ring_on = False
        layout_path = os.path.join(configs_dir, "niri", "source", "layout.kdl")
        if os.path.isfile(layout_path):
            try:
                with open(layout_path, "r", encoding="utf-8", errors="ignore") as fh:
                    lt = fh.read()
                v = _kdl_subblock_flag(lt, "layout", "shadow")
                if v is not None:
                    shadows_on = v
                v = _kdl_subblock_flag(lt, "layout", "focus-ring")
                if v is not None:
                    focus_ring_on = v
            except Exception:
                pass

        gen_niri = os.path.join(repo_dir, "state", "generated", "niri.kdl")
        if os.path.isfile(gen_niri):
            try:
                with open(gen_niri, "r", encoding="utf-8", errors="ignore") as fh:
                    gt = fh.read()
                v = _kdl_subblock_flag(gt, "layout", "shadow")
                if v is not None:
                    shadows_on = v
                v = _kdl_subblock_flag(gt, "layout", "focus-ring")
                if v is not None:
                    focus_ring_on = v
            except Exception:
                pass

        blur_enabled = True
        trans_path = os.path.join(configs_dir, "niri", "source", "transparency.kdl")
        if os.path.isfile(trans_path):
            try:
                with open(trans_path, "r", encoding="utf-8", errors="ignore") as fh:
                    tc = fh.read()
                if "Disabled" in tc or not re.search(r"(?:^|\n)\s*blur\s+true\b", tc):
                    blur_enabled = False
            except Exception:
                pass

        anim_enabled = True
        anim_path = os.path.join(configs_dir, "niri", "source", "animations.kdl")
        if os.path.isfile(anim_path):
            try:
                with open(anim_path, "r", encoding="utf-8", errors="ignore") as fh:
                    ac = fh.read()
                m_an = re.search(r"animations\s*\{(.*)\}", ac, re.DOTALL)
                if m_an:
                    first_lines = "\n".join(m_an.group(1).splitlines()[:6])
                    anim_enabled = not bool(re.search(r"(?:^|\n)\s*off\b", first_lines))
            except Exception:
                pass

        cc_dir = os.path.join(home, ".config", "clickclick")
        cc_daemon_alive = _pid_alive(os.path.join(cc_dir, "daemon.pid")) or any(
            c in comms for c in ("clickclickd", ".clickclickd-wr", "clickclick_rs")
        )
        cc_enabled_path = os.path.join(cc_dir, "enabled.txt")
        if os.path.isfile(cc_enabled_path):
            try:
                with open(cc_enabled_path, "r", encoding="utf-8") as fh:
                    cc_input_enabled = fh.read().strip().lower() in ("true", "1", "on", "yes")
            except Exception:
                cc_input_enabled = cc_daemon_alive
        else:
            cc_input_enabled = cc_daemon_alive
        cc_active = cc_daemon_alive and cc_input_enabled
        cc_events_path = os.path.join(cc_dir, "enable_events.txt")
        if os.path.isfile(cc_events_path):
            try:
                with open(cc_events_path, "r", encoding="utf-8") as fh:
                    cc_events_flag = fh.read().strip().lower() in ("true", "1", "on", "yes")
            except Exception:
                cc_events_flag = True
        else:
            cc_events_flag = True
        cc_events = cc_daemon_alive and cc_events_flag
        cc_preset = "balonix_cream"
        try:
            with open(os.path.join(cc_dir, "active_preset.txt"), "r", encoding="utf-8") as fh:
                cc_preset = fh.read().strip() or "balonix_cream"
        except Exception:
            pass
        cc_mice = True
        for mfile in ("enable_mice.txt", "mice.txt"):
            mp = os.path.join(cc_dir, mfile)
            if os.path.isfile(mp):
                try:
                    with open(mp, "r", encoding="utf-8") as fh:
                        cc_mice = fh.read().strip().lower() in ("true", "1", "on", "yes")
                    break
                except Exception:
                    pass

        tablet_mouse = _pid_alive(os.path.join(runtime, "balonix-tablet-mouse.pid"))

        wifi_enabled, wifi_status = f_wifi.result()
        bt_enabled, bt_status = f_bt.result()
        vpn_active = f_vpn.result()
        mon_scale, mon_transform = f_mon.result()
        audio_out = f_aout.result()
        audio_in = f_ain.result()

    return {
        "wifi": wifi_status,
        "wifiEnabled": wifi_enabled,
        "bluetooth": bt_status,
        "bluetoothEnabled": bt_enabled,
        "vpnActive": vpn_active,
        "nightlight": nl_active,
        "nightlightTemp": nl_temp,
        "caffeine": caffeine,
        "theme": theme_mode,
        "scheme": matugen_scheme,
        "scale": mon_scale,
        "transform": mon_transform,
        "blurEnabled": blur_enabled,
        "shadowsEnabled": shadows_on,
        "animEnabled": anim_enabled,
        "focusRingEnabled": focus_ring_on,
        "audioOut": audio_out,
        "audioIn": audio_in,
        "clickclickActive": cc_active,
        "clickclickPreset": cc_preset,
        "clickclickMice": cc_mice,
        "clickclickEvents": cc_events,
        "tabletMouseMode": tablet_mouse,
    }


def main():
    if len(sys.argv) < 3:
        print(json.dumps({"error": "Usage: radial_status_query.py <repo_dir> <configs_dir>"}))
        sys.exit(1)
    print(json.dumps(query_status(sys.argv[1], sys.argv[2])))


if __name__ == "__main__":
    main()
