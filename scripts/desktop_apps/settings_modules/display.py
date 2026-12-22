#!/usr/bin/env python3
"""
BalonixOS Settings Backend — Display & Monitor Domain.
"""

import sys
import os
import json
import re
import shutil
import subprocess
from .common import (
    BALONIX_DIR, USER_MONITORS_FILE, USER_MONITORS_NIX_FILE, DisplayDomain, run_cmd
)


def update_monitor_kdl(port, key, value):
    """
    Update a property (mode, transform, scale) for output "port" in USER_MONITORS_FILE.
    Preserves comments and structure.
    """
    port = re.sub(r'[^a-zA-Z0-9_\-]', '', str(port))
    if not port:
        return False
    if key == "scale":
        try:
            value = str(round(max(0.5, min(3.0, float(value))), 2))
        except (ValueError, TypeError):
            return False
    elif key == "transform":
        value = re.sub(r'[^a-zA-Z0-9]', '', str(value))
    elif key == "mode":
        value = re.sub(r'[^0-9x@.]', '', str(value))
    target_file = USER_MONITORS_FILE
    if not os.path.exists(target_file):
        return False
    try:
        with open(target_file, "r") as f:
            content = f.read()

        # Locate output "<port>" block
        pattern = rf'(output\s+"{re.escape(port)}"\s*\{{[^}}]*\}})'
        match = re.search(pattern, content)
        if not match:
            new_block = f'\noutput "{port}" {{\n'
            if key == "mode":
                new_block += f'    mode "{value}"\n'
            elif key == "transform":
                if str(value).lower() not in ["normal", "0"]:
                    new_block += f'    transform "{value}"\n'
            elif key == "scale":
                new_block += f'    scale {value}\n'
            new_block += '}\n'
            with open(target_file, "a") as f:
                f.write(new_block)
            return True

        block = match.group(1)
        new_block = block

        if key == "mode":
            if re.search(r'mode\s+"[^"]+"', new_block):
                new_block = re.sub(r'mode\s+"[^"]+"', f'mode "{value}"', new_block)
            else:
                new_block = re.sub(r'(\s*\})$', f'\n    mode "{value}"\\1', new_block)
        elif key == "transform":
            val_str = str(value).strip()
            if val_str.lower() in ["normal", "0"]:
                new_block = re.sub(r'[ \t]*transform\s+"[^"]+"\n?', '', new_block)
            else:
                if re.search(r'transform\s+"[^"]+"', new_block):
                    new_block = re.sub(r'transform\s+"[^"]+"', f'transform "{val_str}"', new_block)
                else:
                    new_block = re.sub(r'(\s*\})$', f'\n    transform "{val_str}"\\1', new_block)
        elif key == "scale":
            try:
                scale_num = float(value)
                scale_str = f"{scale_num:.1f}" if scale_num == int(scale_num) else f"{scale_num:.2f}"
            except ValueError:
                scale_str = str(value)
            if re.search(r'scale\s+[0-9\.]+', new_block):
                new_block = re.sub(r'scale\s+[0-9\.]+', f'scale {scale_str}', new_block)
            else:
                new_block = re.sub(r'(\s*\})$', f'\n    scale {scale_str}\\1', new_block)

        new_content = content[:match.start()] + new_block + content[match.end():]
        with open(target_file, "w") as f:
            f.write(new_content)
        return True
    except Exception as e:
        print(f"Error updating monitor config: {e}", file=sys.stderr)
        return False


def update_monitor_position_kdl(port, x, y):
    """Update (or insert) position x=... y=... for output 'port' in USER_MONITORS_FILE."""
    target_file = USER_MONITORS_FILE
    if not os.path.exists(target_file):
        return False
    try:
        with open(target_file, "r") as f:
            content = f.read()
        pattern = rf'(output\s+"{re.escape(port)}"\s*\{{[^}}]*\}})'
        match = re.search(pattern, content)
        if match:
            block = match.group(1)
            new_block, replaced = re.subn(
                r'position\s+x=[0-9\-]+\s+y=[0-9\-]+', f'position x={x} y={y}', block
            )
            if replaced == 0:
                # Block ohne Positionszeile: anhängen statt still nichts zu tun.
                head = block.rstrip()
                if head.endswith("}"):
                    head = head[:-1].rstrip()
                new_block = f"{head}\n    position x={x} y={y}\n}}"
            new_content = content[:match.start()] + new_block + content[match.end():]
            with open(target_file, "w") as f:
                f.write(new_content)
            return True
    except Exception as e:
        print(f"Error updating monitor position: {e}", file=sys.stderr)
    return False


_ICC_STATE_FILE = os.path.expanduser("~/.local/share/balonix/state/monitor_icc.json")


def list_icc_profiles():
    """Discover available ICC/ICM color profiles across user and system directories."""
    search_dirs = [
        os.path.expanduser("~/.local/share/icc"),
        os.path.expanduser("~/.color/icc"),
        "/run/current-system/sw/share/color/icc",
        "/usr/share/color/icc",
    ]
    seen_real = set()
    profiles = []
    for base in search_dirs:
        if not os.path.isdir(base):
            continue
        for root_dir, _dirs, files in os.walk(base):
            for fname in sorted(files):
                if not fname.lower().endswith((".icc", ".icm")):
                    continue
                full = os.path.join(root_dir, fname)
                real = os.path.realpath(full)
                if real in seen_real:
                    continue
                seen_real.add(real)
                stem = os.path.splitext(fname)[0]
                profiles.append({"path": full, "name": stem})
    profiles.sort(key=lambda p: p["name"].lower())
    return profiles


def _load_icc_map():
    if os.path.isfile(_ICC_STATE_FILE):
        try:
            with open(_ICC_STATE_FILE, "r", encoding="utf-8") as fh:
                data = json.load(fh)
            if isinstance(data, dict):
                return {str(k): str(v) for k, v in data.items()}
        except Exception:
            pass
    return {}


def _save_icc_map(mapping):
    os.makedirs(os.path.dirname(_ICC_STATE_FILE), exist_ok=True)
    tmp = _ICC_STATE_FILE + ".tmp"
    with open(tmp, "w", encoding="utf-8") as fh:
        json.dump(mapping, fh, indent=2, ensure_ascii=False)
    os.replace(tmp, _ICC_STATE_FILE)


def _sync_colord_profile(port, profile_path):
    """Best-effort registration of the chosen ICC profile with colord (`colormgr`)."""
    try:
        subprocess.run(
            ["colormgr", "import-profile", profile_path],
            capture_output=True, text=True, timeout=3,
        )
        prof_out = subprocess.run(
            ["colormgr", "get-profiles"],
            capture_output=True, text=True, timeout=3,
        ).stdout
        profile_id = None
        current_id = None
        real_target = os.path.realpath(profile_path)
        for line in prof_out.splitlines():
            s = line.strip()
            if s.startswith("Profile ID:"):
                current_id = s.split(":", 1)[1].strip()
            elif s.startswith("Filename:") and current_id:
                fname = s.split(":", 1)[1].strip()
                if fname == profile_path or os.path.realpath(fname) == real_target:
                    profile_id = current_id
                    break
        if not profile_id:
            return

        dev_out = subprocess.run(
            ["colormgr", "get-devices"],
            capture_output=True, text=True, timeout=3,
        ).stdout
        device_id = None
        port_low = port.lower()
        for line in dev_out.splitlines():
            s = line.strip()
            if s.startswith("Device ID:"):
                cand = s.split(":", 1)[1].strip()
                if port_low in cand.lower():
                    device_id = cand
                    break
        if device_id:
            subprocess.run(
                ["colormgr", "device-add-profile", device_id, profile_id],
                capture_output=True, text=True, timeout=3,
            )
            subprocess.run(
                ["colormgr", "device-make-profile-default", device_id, profile_id],
                capture_output=True, text=True, timeout=3,
            )
    except Exception:
        pass


def set_monitor_icc_profile(port, profile_path):
    """Assign (or clear) an ICC color profile for a monitor port in state + colord."""
    clean_port = re.sub(r'[^a-zA-Z0-9_\-]', '', str(port))
    if not clean_port:
        return False
    mapping = _load_icc_map()
    choice = str(profile_path or "").strip()
    if not choice or choice == "none":
        mapping.pop(clean_port, None)
        _save_icc_map(mapping)
        return True
    if not os.path.isfile(choice) or not choice.lower().endswith((".icc", ".icm")):
        return False
    mapping[clean_port] = choice
    _save_icc_map(mapping)
    _sync_colord_profile(clean_port, choice)
    return True


def get_first_connected_output():
    """Dynamically determine the first active or connected DRM output."""
    try:
        out = run_cmd("niri msg -j outputs 2>/dev/null")
        if out:
            data = json.loads(out)
            if data:
                return next(iter(data.keys()))
    except Exception:
        pass
    import glob
    for p in sorted(glob.glob("/sys/class/drm/card*-*/status")):
        try:
            with open(p, "r") as f:
                if f.read().strip() == "connected":
                    cname = os.path.basename(os.path.dirname(p)).split("-", 1)[1]
                    return cname
        except Exception:
            pass
    return "eDP-1"


def get_focused_monitor():
    """Retrieve currently focused Niri output connector name."""
    try:
        out = run_cmd("niri msg -j workspaces 2>/dev/null")
        if out:
            ws = json.loads(out)
            for w in ws:
                if w.get("is_focused") and w.get("output"):
                    return w.get("output")
    except Exception:
        pass
    return get_first_connected_output()


def get_monitor_prop(port):
    """Retrieve logical scale and transform for a given output port."""
    try:
        out = run_cmd("niri msg -j outputs 2>/dev/null")
        if out:
            data = json.loads(out)
            mon = data.get(port, {})
            logical = mon.get("logical", {})
            return float(logical.get("scale", 1.0)), str(logical.get("transform", "Normal"))
    except Exception:
        pass
    return 1.0, "Normal"


def display_rotate_active(mode):
    """Rotate the focused monitor (cw, ccw, 180, normal)."""
    if DisplayDomain:
        DisplayDomain.rotate_monitor(mode=mode)
        return

    port = get_focused_monitor()
    _, current_tf = get_monitor_prop(port)
    current_tf = current_tf.capitalize()

    transforms_cw = ["Normal", "90", "180", "270"]
    if current_tf not in transforms_cw:
        current_idx = 0
    else:
        current_idx = transforms_cw.index(current_tf)

    mode_str = str(mode).lower().strip()
    if mode_str in ["normal", "0", "standard"]:
        new_tf = "normal"
    elif mode_str in ["180"]:
        new_tf = "180"
    elif mode_str in ["cw", "+90", "90"]:
        new_tf = transforms_cw[(current_idx + 1) % len(transforms_cw)].lower()
    elif mode_str in ["ccw", "-90"]:
        new_tf = transforms_cw[(current_idx - 1) % len(transforms_cw)].lower()
    else:
        new_tf = mode_str

    update_monitor_kdl(port, "transform", new_tf)
    run_cmd("niri msg action load-config-file")
    run_cmd(f'notify-send -a "Display" "Monitor gedreht ({port})" "Ausrichtung: {new_tf.upper()}"')


def compute_right_shift(outputs, port, new_scale):
    """
    Pure geometry: monitors to the right of `port` that must move when its scale changes.

    `outputs` is the parsed `niri msg -j outputs` map (logical x/y/width/scale).
    Returns a list of (port, new_x, y) tuples. No hardware names, no assumptions.
    """
    changed = (outputs.get(port) or {}).get("logical") or {}
    width = int(changed.get("width") or 0)
    old_scale = float(changed.get("scale") or 1.0)
    try:
        new_scale = float(new_scale)
    except (TypeError, ValueError):
        return []
    if width <= 0 or new_scale <= 0:
        return []
    new_width = int(round(width * old_scale / new_scale))
    delta = new_width - width
    if delta == 0:
        return []
    x = int(changed.get("x", 0))
    right_edge = x + width
    shifts = []
    for name, info in outputs.items():
        if name == port:
            continue
        logical = (info or {}).get("logical") or {}
        other_x = int(logical.get("x", 0))
        if other_x >= right_edge:
            shifts.append((name, other_x + delta, int(logical.get("y", 0))))
    return shifts


def reflow_outputs_right_of(port, new_scale):
    """Shift every monitor right of a rescaled output so the desktop stays seamless."""
    try:
        outs = json.loads(run_cmd("niri msg -j outputs 2>/dev/null") or "{}")
    except Exception:
        return
    if not isinstance(outs, dict):
        return
    for name, new_x, y in compute_right_shift(outs, port, new_scale):
        update_monitor_position_kdl(name, new_x, y)


def display_adjust_scale(val_or_delta):
    """Adjust scale for focused monitor (delta +/-, or explicit float like 1.25)."""
    if DisplayDomain:
        DisplayDomain.adjust_scale(val_or_delta=val_or_delta)
        return

    port = get_focused_monitor()
    current_scale, _ = get_monitor_prop(port)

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

    update_monitor_kdl(port, "scale", new_scale)
    # Alle Monitore rechts vom geänderten Ausgang nachziehen (keine hartkodierten Ports).
    reflow_outputs_right_of(port, new_scale)

    run_cmd("niri msg action load-config-file")
    pct = int(round(new_scale * 100))
    run_cmd(f'notify-send -a "Display" "Skalierung angepasst ({port})" "{pct}%"')


def save_monitors_layout(monitors_data):
    """
    Save an arranged list of monitors to settings/monitors.kdl and settings/monitors.nix.
    monitors_data can be a JSON string or list of dicts.
    """
    if isinstance(monitors_data, str):
        try:
            monitors_data = json.loads(monitors_data)
        except Exception as e:
            print(f"Error parsing monitors_data JSON: {e}", file=sys.stderr)
            return False

    if not isinstance(monitors_data, list) or not monitors_data:
        return False

    # 1. Normalize coordinates so min_x = 0, min_y = 0
    min_x = min(m.get("x", 0) for m in monitors_data)
    min_y = min(m.get("y", 0) for m in monitors_data)

    normalized = []
    for m in monitors_data:
        norm_m = dict(m)
        norm_m["x"] = max(0, int(round(m.get("x", 0) - min_x)))
        norm_m["y"] = max(0, int(round(m.get("y", 0) - min_y)))
        normalized.append(norm_m)

    # Sort left-to-right (by x, then y)
    normalized.sort(key=lambda m: (m.get("x", 0), m.get("y", 0), m.get("port", "")))

    # 2. Build settings/monitors.kdl
    kdl_lines = [
        "// BalonixOS Monitor-Konfiguration",
        "// Automatisch generiert durch Balonix Settings Monitor-Arranger",
        "// Format: output \"<PORT>\" { mode \"...\"; position x=... y=...; }",
        ""
    ]

    for m in normalized:
        port = m.get("port", "")
        if not port:
            continue
        kdl_lines.append(f'output "{port}" {{')
        mode = m.get("mode")
        if mode:
            kdl_lines.append(f'    mode "{mode}"')
        tf = str(m.get("transform", "Normal")).strip()
        if tf.lower() not in ["normal", "0", ""]:
            kdl_lines.append(f'    transform "{tf}"')
        scale = m.get("scale", 1.0)
        try:
            scale_f = float(scale)
            if abs(scale_f - 1.0) > 0.001:
                kdl_lines.append(f'    scale {scale_f}')
        except Exception:
            pass
        x = m.get("x", 0)
        y = m.get("y", 0)
        kdl_lines.append(f'    position x={x} y={y}')
        kdl_lines.append('}\n')

    kdl_content = "\n".join(kdl_lines)
    os.makedirs(os.path.dirname(USER_MONITORS_FILE), exist_ok=True)
    with open(USER_MONITORS_FILE, "w") as f:
        f.write(kdl_content)

    # 3. Ensure Niri source symlink is intact
    niri_source_symlink = os.path.join(BALONIX_DIR, "configs", "niri", "source", "monitors.kdl")
    if not os.path.exists(niri_source_symlink):
        try:
            os.symlink(USER_MONITORS_FILE, niri_source_symlink)
        except Exception:
            pass

    # 4. Generate declarative Nix module settings/monitors.nix
    nix_file = USER_MONITORS_NIX_FILE
    nix_lines = [
        "# BalonixOS Deklarative Monitor-Konfiguration",
        "# Automatisch generiert durch Balonix Settings Monitor-Arranger",
        "# Dieses Modul dient als deklarative Source-of-Truth fuer NixOS.",
        "{ config, lib, ... }:",
        "",
        "{",
        "  # Physisches Monitor-Layout",
        "  balonix.displays = ["
    ]
    for m in normalized:
        port = m.get("port", "")
        model = m.get("model", port)
        mode = m.get("mode", "")
        tf = str(m.get("transform", "Normal"))
        scale = m.get("scale", 1.0)
        x = m.get("x", 0)
        y = m.get("y", 0)
        is_prim = "true" if m.get("is_primary") else "false"
        nix_lines.append("    {")
        nix_lines.append(f'      port = "{port}";')
        nix_lines.append(f'      model = "{model}";')
        if mode:
            nix_lines.append(f'      mode = "{mode}";')
        nix_lines.append(f'      transform = "{tf}";')
        nix_lines.append(f'      scale = {scale};')
        nix_lines.append(f'      x = {x};')
        nix_lines.append(f'      y = {y};')
        nix_lines.append(f'      primary = {is_prim};')
        nix_lines.append("    }")
    nix_lines.append("  ];")
    nix_lines.append("}")
    nix_lines.append("")
    try:
        with open(nix_file, "w") as f:
            f.write("\n".join(nix_lines))
    except Exception as e:
        print(f"Error writing monitors.nix: {e}", file=sys.stderr)

    # 5. Reload Niri live
    run_cmd("niri msg action load-config-file")
    run_cmd(f"notify-send -a 'BalonixOS Systemsteuerung' -i 'video-display-symbolic' 'Monitore aktualisiert' '{len(normalized)} Monitore erfolgreich angeordnet und gespeichert.'")
    return True


def auto_align_monitors_layout():
    """Auto-arrange connected monitors side-by-side from left to right with 0 gaps."""
    status = get_display_status()
    monitors = status.get("monitors", [])
    if not monitors:
        return False
    monitors.sort(key=lambda m: (m.get("x", 0), m.get("y", 0), m.get("port", "")))
    cur_x = 0
    aligned = []
    for m in monitors:
        item = dict(m)
        w = item.get("width", 1920)
        item["x"] = cur_x
        cur_x += w
        aligned.append(item)
    return save_monitors_layout(aligned)


def display_identify_monitors():
    """Show each monitor's own number/ID on that physical screen via AGS4 overlay."""
    status = get_display_status()
    monitors = status.get("monitors", [])
    monitors.sort(key=lambda m: (m.get("x", 0), m.get("y", 0), m.get("port", "")))
    if not monitors:
        return

    payload_items = []
    summary_parts = []
    for idx, m in enumerate(monitors, 1):
        port = m.get("port", "")
        model = m.get("model", port)
        w = m.get("width", 0)
        h = m.get("height", 0)
        tf_disp = m.get("transform_display", "")
        is_primary = bool(m.get("is_primary"))
        payload_items.append({
            "index": idx,
            "port": port,
            "model": model,
            "width": w,
            "height": h,
            "transform_display": tf_disp,
            "is_primary": is_primary,
        })
        star = " ★" if is_primary else ""
        summary_parts.append(f"{idx}: {port}{star} ({w}×{h})")

    astal_bin = shutil.which("astal") or (
        "/run/current-system/sw/bin/astal"
        if os.path.exists("/run/current-system/sw/bin/astal")
        else None
    )
    if astal_bin:
        try:
            res = subprocess.run(
                [astal_bin, "-i", "balonix-shell", "identify-monitors", json.dumps(payload_items)],
                capture_output=True,
                text=True,
                timeout=2,
            )
            if res.returncode == 0:
                return
        except Exception:
            pass

    if shutil.which("notify-send"):
        subprocess.run(
            [
                "notify-send",
                "-a", "BalonixOS Displays",
                "-i", "video-display-symbolic",
                "-t", "4000",
                "Angeschlossene Bildschirme",
                " · ".join(summary_parts),
            ],
            capture_output=True,
            timeout=2,
        )


def idle_toggle():
    """Toggle systemd-inhibit idle lock (Balonix Caffeine / Auto-Lock Pausiert)."""
    if DisplayDomain:
        DisplayDomain.toggle_idle_inhibit()
        return

    pid_file = os.environ.get("BALONIX_CAFFEINE_PID_FILE") or os.path.expanduser("~/.cache/balonix/idle_inhibit.pid")
    is_inhibited = False
    pid = 0
    if os.path.exists(pid_file):
        try:
            with open(pid_file, "r", encoding="utf-8") as f:
                parts = f.readline().strip().split()
            if parts and parts[0].isdigit():
                cand = int(parts[0])
                start_ok = True
                if len(parts) >= 2:
                    if not parts[1].isdigit():
                        start_ok = False
                    else:
                        with open(f"/proc/{cand}/stat", "r", encoding="utf-8") as sf:
                            raw = sf.read()
                        rp = raw.rfind(")")
                        fields = raw[rp + 1:].split() if rp >= 0 else []
                        start_ok = len(fields) > 19 and fields[19] == parts[1]
                with open(f"/proc/{cand}/cmdline", "rb") as cf:
                    args = [p for p in cf.read(4096).split(b"\0") if p][:4]
                cmd_ok = any(
                    os.path.basename(t.decode("utf-8", errors="ignore"))
                    in ("systemd-inhibit", ".systemd-inhibit-wrapped")
                    for t in args
                )
                if start_ok and cmd_ok:
                    os.kill(cand, 0)
                    pid = cand
                    is_inhibited = True
        except (ValueError, OSError):
            is_inhibited = False

    if is_inhibited:
        try:
            os.kill(pid, 15)
        except OSError:
            pass
        if os.path.exists(pid_file):
            try:
                os.remove(pid_file)
            except OSError:
                pass
        run_cmd('notify-send -a "Balonix" "Ruhezustand aktiv" "Automatisches Sperren & Standby aktiviert"')
    else:
        if os.path.exists(pid_file):
            try:
                os.remove(pid_file)
            except OSError:
                pass
        os.makedirs(os.path.dirname(os.path.abspath(pid_file)), exist_ok=True)
        proc = subprocess.Popen(
            ["systemd-inhibit", "--what=idle", "--who=Balonix Radial Menu", "--why=Caffeine Modus", "sleep", "infinity"],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL
        )
        starttime = None
        try:
            with open(f"/proc/{proc.pid}/stat", "r", encoding="utf-8") as sf:
                raw = sf.read()
            rp = raw.rfind(")")
            fields = raw[rp + 1:].split() if rp >= 0 else []
            if len(fields) > 19 and fields[19].isdigit():
                starttime = fields[19]
        except OSError:
            pass
        with open(pid_file, "w", encoding="utf-8") as f:
            f.write(f"{proc.pid} {starttime}\n" if starttime else f"{proc.pid}\n")
        run_cmd('notify-send -a "Balonix" "Caffeine Modus an" "Automatisches Sperren pausiert"')


def _read_nightlight_temp() -> int:
    temp_file = os.path.expanduser("~/.config/balonix/nightlight_temp.txt")
    if os.path.exists(temp_file):
        try:
            with open(temp_file, "r", encoding="utf-8") as f:
                val = int(float(f.read().strip()))
                return max(2500, min(6500, val))
        except Exception:
            pass
    return 4500


def _attach_icc_metadata(st):
    """Attach discovered ICC profiles and per-monitor assignments to a display status dict."""
    icc_profiles = list_icc_profiles()
    icc_map = _load_icc_map()
    st["iccProfiles"] = icc_profiles
    for mon in st.get("monitors") or []:
        p = str(mon.get("port") or "")
        assigned = icc_map.get(p, "none")
        if assigned != "none" and not os.path.isfile(assigned):
            assigned = "none"
        mon["icc_profile"] = assigned
    return st


def get_display_status():
    """Retrieve night light status, global scale, and connected monitors with available modes."""
    nl_temp = _read_nightlight_temp()
    if DisplayDomain:
        st = dict(DisplayDomain.get_status())
        st["nightLightTemp"] = nl_temp
        return _attach_icc_metadata(st)

    night_light = bool(run_cmd("pgrep -x wlsunset 2>/dev/null"))
    
    scale = "100%"
    niri_cfg = os.path.join(BALONIX_DIR, "configs", "niri", "source", "outputs.kdl")
    if not os.path.exists(niri_cfg):
        niri_cfg = os.path.join(BALONIX_DIR, "configs", "niri", "config.kdl")
    if os.path.exists(niri_cfg):
        try:
            with open(niri_cfg, "r") as f:
                for line in f:
                    if "scale " in line:
                        m = re.search(r"scale\s+([0-9\.]+)", line)
                        if m:
                            val = float(m.group(1))
                            scale = f"{int(round(val * 100))}%"
                            break
        except Exception:
            pass

    monitors = []
    try:
        primary_port = get_first_connected_output()
        fallback_nix = os.path.join(BALONIX_DIR, "settings", "monitors.nix")
        nix_file = USER_MONITORS_NIX_FILE if os.path.exists(USER_MONITORS_NIX_FILE) else fallback_nix
        if os.path.exists(nix_file):
            try:
                with open(nix_file, "r") as f:
                    nix_text = f.read()
                blocks = re.findall(r'port\s*=\s*"([^"]+)".*?primary\s*=\s*true', nix_text, re.DOTALL)
                if blocks:
                    primary_port = blocks[0]
            except Exception:
                pass

        raw = run_cmd("niri msg -j outputs 2>/dev/null")
        if raw:
            data = json.loads(raw)
            for port, info in data.items():
                cur_mode_idx = info.get("current_mode", 0)
                raw_modes = info.get("modes", [])

                mode_list = []
                seen_modes = set()
                for m in raw_modes:
                    w = m.get("width", 0)
                    h = m.get("height", 0)
                    rr = m.get("refresh_rate", 0)
                    hz = round(rr / 1000)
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

                # Sort modes: resolution descending, then refresh rate descending
                mode_list.sort(key=lambda x: (x["width"] * x["height"], x["hz"]), reverse=True)

                cur_mode_str = "--"
                cur_mode_label = "--"
                if isinstance(cur_mode_idx, int) and cur_mode_idx < len(raw_modes):
                    cm = raw_modes[cur_mode_idx]
                    w = cm.get("width", 0)
                    h = cm.get("height", 0)
                    rr = cm.get("refresh_rate", 0)
                    hz = round(rr / 1000)
                    cur_mode_str = f"{w}x{h}@{rr/1000:.3f}"
                    cur_mode_label = f"{w}x{h} @ {hz}Hz"
                elif mode_list:
                    cur_mode_str = mode_list[0]["mode_str"]
                    cur_mode_label = mode_list[0]["label"]

                logical = info.get("logical", {})
                tf = logical.get("transform", "Normal")
                if tf == "Normal" or tf == "normal":
                    tf_display = "0° (Normal)"
                elif tf == "90":
                    tf_display = "90° (Rechts)"
                elif tf == "180":
                    tf_display = "180° (Überkopf)"
                elif tf == "270":
                    tf_display = "270° (Links)"
                else:
                    tf_display = str(tf)

                phys_w = 1920
                phys_h = 1080
                if isinstance(cur_mode_idx, int) and cur_mode_idx < len(raw_modes):
                    phys_w = raw_modes[cur_mode_idx].get("width", 1920)
                    phys_h = raw_modes[cur_mode_idx].get("height", 1080)
                elif mode_list:
                    phys_w = mode_list[0].get("width", 1920)
                    phys_h = mode_list[0].get("height", 1080)

                scale_val = float(logical.get("scale", 1.0) or 1.0)
                log_w = logical.get("width")
                log_h = logical.get("height")
                if not log_w or not log_h:
                    if str(tf) in ["90", "270"]:
                        log_w = int(round(phys_h / scale_val))
                        log_h = int(round(phys_w / scale_val))
                    else:
                        log_w = int(round(phys_w / scale_val))
                        log_h = int(round(phys_h / scale_val))

                monitors.append({
                    "port": port,
                    "model": info.get("model", port),
                    "make": info.get("make", ""),
                    "mode": cur_mode_str,
                    "mode_label": cur_mode_label,
                    "modes": mode_list,
                    "scale": scale_val,
                    "transform": tf,
                    "transform_display": tf_display,
                    "x": logical.get("x", 0),
                    "y": logical.get("y", 0),
                    "width": int(log_w),
                    "height": int(log_h),
                    "phys_width": int(phys_w),
                    "phys_height": int(phys_h),
                    "is_primary": (port == primary_port)
                })

            # Sort monitors deterministically by physical layout position (X, Y, then port)
            monitors.sort(key=lambda m: (m.get("x", 0), m.get("y", 0), m.get("port", "")))
    except Exception:
        pass

    return _attach_icc_metadata({
        "nightLight": night_light,
        "nightLightTemp": nl_temp,
        "scale": scale,
        "monitors": monitors
    })
