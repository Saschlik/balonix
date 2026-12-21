#!/usr/bin/env python3
"""
BalonixOS Settings Backend — Input Devices & Niri Layout Domain.
"""

import sys
import os
import re
import json
import shlex
from .common import (
    BALONIX_DIR, USER_INPUT_FILE, USER_TABLET_MOUSE_FILE,
    NIRI_INPUT_FILE, NIRI_LAYOUT_FILE, NIRI_SETTINGS_FILE, NIRI_CONFIG_DIR,
    read_matugen_palette, run_cmd
)

TABLET_MOUSE_SETTINGS = USER_TABLET_MOUSE_FILE


def update_input_kdl(section, key, value):
    """Update mouse or touchpad configuration in USER_INPUT_FILE."""
    target_file = USER_INPUT_FILE
    if not os.path.exists(target_file):
        return False
    try:
        with open(target_file, "r") as f:
            content = f.read()

        sec_pattern = rf'({section}\s*\{{[^}}]*\}})'
        match = re.search(sec_pattern, content)
        if not match:
            return False

        block = match.group(1)
        new_block = block

        if key == "accel-profile":
            if re.search(r'accel-profile\s+"[^"]+"', new_block):
                new_block = re.sub(r'accel-profile\s+"[^"]+"', f'accel-profile "{value}"', new_block)
            else:
                new_block = re.sub(r'(\s*\})$', f'\n        accel-profile "{value}"\\1', new_block)
        elif key == "accel-speed":
            speed_val = float(value)
            speed_str = f"{speed_val:.2f}".rstrip('0').rstrip('.') if '.' in f"{speed_val:.2f}" else f"{speed_val:.1f}"
            if re.search(r'(?:^|\n)[ \t]*(?://[ \t]*)?accel-speed\s+[0-9\.\-]+', new_block):
                new_block = re.sub(
                    r'([ \t]*)(?://[ \t]*)?accel-speed\s+[0-9\.\-]+',
                    f'\\1accel-speed {speed_str}',
                    new_block
                )
            else:
                new_block = re.sub(r'(\s*\})$', f'\n        accel-speed {speed_str}\\1', new_block)

        new_content = content[:match.start()] + new_block + content[match.end():]
        with open(target_file, "w") as f:
            f.write(new_content)
        try:
            from . import niri_input
            niri_input.mirror_device_scalars()
        except Exception:
            pass
        return True
    except Exception as e:
        print(f"Error updating input config: {e}", file=sys.stderr)
        return False


def update_tablet_kdl(key, value):
    """Update the `tablet { … }` block in settings/input.kdl.

    Supported keys:
      - map-to-output: output name ("HDMI-A-1"), or "" / "all" to unmap
      - left-handed:   "true" / "false"
      - off:           "true" / "false"
    """
    target_file = USER_INPUT_FILE
    if not os.path.exists(target_file):
        return False
    try:
        with open(target_file, "r", encoding="utf-8") as f:
            content = f.read()

        match = re.search(r"(tablet\s*\{)([^}]*)(\})", content, re.DOTALL)
        if not match:
            return False
        head, block, tail = match.group(1), match.group(2), match.group(3)

        if key == "map-to-output":
            output = str(value).strip()
            if output.lower() in ("", "all", "none", "union", "alle"):
                block = re.sub(
                    r'(?m)^(\s*)map-to-output\s+"[^"]*"',
                    r'\1// map-to-output "..."',
                    block,
                )
            elif re.search(r'(?m)^\s*(?://\s*)?map-to-output\s+"[^"]*"', block):
                block = re.sub(
                    r'(?m)^(\s*)(?://\s*)?map-to-output\s+"[^"]*"',
                    lambda m: f'{m.group(1)}map-to-output "{output}"',
                    block,
                )
            else:
                block = block.rstrip() + f'\n        map-to-output "{output}"\n    '
        elif key in ("left-handed", "off"):
            enabled = str(value).strip().lower() in ("true", "1", "yes", "on")
            pattern = rf"(?m)^\s*(?://\s*)?{re.escape(key)}\b"
            if re.search(pattern, block):
                if enabled:
                    block = re.sub(
                        rf"(?m)^(\s*)(?://\s*)?{re.escape(key)}\b",
                        rf"\1{key}",
                        block,
                    )
                else:
                    block = re.sub(
                        rf"(?m)^(\s*){re.escape(key)}\b",
                        rf"\1// {key}",
                        block,
                    )
            elif enabled:
                block = block.rstrip() + f"\n        {key}\n    "
        else:
            return False

        new_content = content[:match.start()] + head + block + tail + content[match.end():]
        with open(target_file, "w", encoding="utf-8") as f:
            f.write(new_content)
        return True
    except Exception as e:
        print(f"Error updating tablet config: {e}", file=sys.stderr)
        return False


def _read_matugen_colors():
    return read_matugen_palette()


def get_niri_layout_status():
    """Retrieve Niri layout options (gaps, struts, focus-ring, shadows, blur, animations, column width, overview zoom, window rules)."""
    mat_colors = _read_matugen_colors()
    gaps = 12
    center_focused = "never"
    shadow_on = True
    shadow_softness = 20
    shadow_spread = 4
    shadow_offset_y = 4
    shadow_color = "#00000060"
    shadow_draw_behind = True
    focus_ring_on = False
    focus_ring_width = 2
    focus_ring_active_color = str(mat_colors.get("primary") or "#89b4fa")
    focus_ring_inactive_color = str(mat_colors.get("outline_variant") or "#45475a")
    focus_ring_grad_on = False
    focus_ring_grad_from = str(mat_colors.get("primary") or "#80c8ff")
    focus_ring_grad_to = str(mat_colors.get("tertiary") or "#c7ff7f")
    focus_ring_grad_angle = 45
    corner_radius = 18
    blur_enabled = True
    inactive_opacity = 0.85
    blur_passes = 2
    blur_offset = 3.0
    blur_saturation = 1.2
    animations_enabled = True
    animation_slowdown = 1.0
    skip_hotkey_overlay = True
    default_col_prop = 0.5
    strut_left = 72
    strut_right = 72
    strut_top = 46
    strut_bottom = 0
    overview_zoom = 0.5

    target_file = NIRI_LAYOUT_FILE if os.path.exists(NIRI_LAYOUT_FILE) else os.path.join(BALONIX_DIR, "configs", "niri", "config.kdl")
    if os.path.exists(target_file):
        try:
            with open(target_file, "r", encoding="utf-8", errors="ignore") as f:
                content = f.read()
                m_gaps = re.search(r"gaps\s+(\d+)", content)
                if m_gaps:
                    gaps = int(m_gaps.group(1))
                m_cf = re.search(r'center-focused-column\s+"([^"]+)"', content)
                if m_cf:
                    center_focused = m_cf.group(1)
                m_col = re.search(r"default-column-width\s*\{\s*proportion\s+([0-9\.]+)", content)
                if m_col:
                    try:
                        default_col_prop = float(m_col.group(1))
                    except ValueError:
                        pass
                if "focus-ring {" in content:
                    focus_ring_block = content.split("focus-ring {")[1].split("}")[0]
                    focus_ring_on = not bool(re.search(r"(?:^|\n)\s*off\b", focus_ring_block))
                    m_fw = re.search(r"(?:^|\n)\s*width\s+(\d+)", focus_ring_block)
                    if m_fw:
                        focus_ring_width = int(m_fw.group(1))
                    m_fac = re.search(r'(?:^|\n)\s*active-color\s+"([^"]+)"', focus_ring_block)
                    if m_fac:
                        focus_ring_active_color = m_fac.group(1)
                    m_fic = re.search(r'(?:^|\n)\s*inactive-color\s+"([^"]+)"', focus_ring_block)
                    if m_fic:
                        focus_ring_inactive_color = m_fic.group(1)
                    m_fgr = re.search(
                        r'(?:^|\n)\s*active-gradient\s+from="([^"]+)"\s+to="([^"]+)"(?:\s+angle=(\d+))?',
                        focus_ring_block,
                    )
                    if m_fgr:
                        focus_ring_grad_on = True
                        focus_ring_grad_from = m_fgr.group(1)
                        focus_ring_grad_to = m_fgr.group(2)
                        if m_fgr.group(3):
                            focus_ring_grad_angle = int(m_fgr.group(3))
                if "shadow {" in content:
                    shadow_block = content.split("shadow {")[1].split("}")[0]
                    shadow_on = not bool(re.search(r"(?:^|\n)\s*off\b", shadow_block))
                    m_soft = re.search(r"softness\s+(\d+)", shadow_block)
                    if m_soft:
                        shadow_softness = int(m_soft.group(1))
                    m_spr = re.search(r"spread\s+(\d+)", shadow_block)
                    if m_spr:
                        shadow_spread = int(m_spr.group(1))
                    m_off = re.search(r"offset\s+x=[0-9\-]+\s+y=([0-9\-]+)", shadow_block)
                    if m_off:
                        shadow_offset_y = int(m_off.group(1))
                    m_scol = re.search(r'(?:^|\n)\s*color\s+"([^"]+)"', shadow_block)
                    if m_scol:
                        shadow_color = m_scol.group(1)
                    m_dbh = re.search(r"(?:^|\n)\s*draw-behind-window\s+(true|false)", shadow_block)
                    if m_dbh:
                        shadow_draw_behind = (m_dbh.group(1) == "true")
                if "struts {" in content:
                    struts_block = content.split("struts {")[1].split("}")[0]
                    m_l = re.search(r"left\s+(\d+)", struts_block)
                    m_r = re.search(r"right\s+(\d+)", struts_block)
                    m_t = re.search(r"top\s+(\d+)", struts_block)
                    m_b = re.search(r"bottom\s+(\d+)", struts_block)
                    if m_l:
                        strut_left = int(m_l.group(1))
                    if m_r:
                        strut_right = int(m_r.group(1))
                    if m_t:
                        strut_top = int(m_t.group(1))
                    if m_b:
                        strut_bottom = int(m_b.group(1))
                m_zoom = re.search(r"overview\s*\{[^}]*zoom\s+([0-9\.]+)", content, re.DOTALL)
                if m_zoom:
                    try:
                        overview_zoom = float(m_zoom.group(1))
                    except ValueError:
                        pass
        except Exception:
            pass

    if os.path.exists(NIRI_SETTINGS_FILE):
        try:
            with open(NIRI_SETTINGS_FILE, "r", encoding="utf-8", errors="ignore") as f:
                c = f.read()
                skip_hotkey_overlay = "skip-at-startup" in c and not re.search(r"//\s*skip-at-startup", c)
                m_blur = re.search(r"blur\s*\{([^}]*)\}", c, re.DOTALL)
                if m_blur:
                    b_blk = m_blur.group(1)
                    if re.search(r"(?:^|\n)\s*off\b", b_blk):
                        blur_enabled = False
                    m_bp = re.search(r"passes\s+(\d+)", b_blk)
                    if m_bp:
                        blur_passes = int(m_bp.group(1))
                    m_bo = re.search(r"offset\s+([0-9\.]+)", b_blk)
                    if m_bo:
                        blur_offset = float(m_bo.group(1))
                    m_bs = re.search(r"saturation\s+([0-9\.]+)", b_blk)
                    if m_bs:
                        blur_saturation = float(m_bs.group(1))
        except Exception:
            pass

    trans_file = os.path.join(NIRI_CONFIG_DIR, "transparency.kdl")
    if os.path.exists(trans_file):
        try:
            with open(trans_file, "r", encoding="utf-8", errors="ignore") as tf:
                tc = tf.read()
            if "Disabled" in tc or not re.search(r"(?:^|\n)\s*blur\s+true\b", tc):
                blur_enabled = False
            m_iop = re.search(r"match\s+is-active=false[^}]*opacity\s+([0-9\.]+)", tc, re.DOTALL)
            if m_iop:
                inactive_opacity = float(m_iop.group(1))
        except Exception:
            pass

    anim_file = os.path.join(NIRI_CONFIG_DIR, "animations.kdl")
    if os.path.exists(anim_file):
        try:
            with open(anim_file, "r", encoding="utf-8", errors="ignore") as af:
                ac = af.read()
            m_an = re.search(r"animations\s*\{(.*)\}", ac, re.DOTALL)
            if m_an:
                a_blk = m_an.group(1)
                first_lines = "\n".join(a_blk.splitlines()[:6])
                animations_enabled = not bool(re.search(r"(?:^|\n)\s*off\b", first_lines))
                m_slow = re.search(r"(?:^|\n)\s*slowdown\s+([0-9\.]+)", a_blk)
                if m_slow:
                    animation_slowdown = float(m_slow.group(1))
        except Exception:
            pass

    # Parse Window Rules summary + global corner radius
    rules_file = os.path.join(NIRI_CONFIG_DIR, "window-rules.kdl")
    window_rules = []
    if os.path.exists(rules_file):
        try:
            with open(rules_file, "r", encoding="utf-8", errors="ignore") as rf:
                rc = rf.read()
            m_rad = re.search(r"geometry-corner-radius\s+(\d+)", rc)
            if m_rad:
                corner_radius = int(m_rad.group(1))
            blocks = re.findall(r"window-rule\s*\{([^}]*(?:\{[^}]*\}[^}]*)*)\}", rc, re.DOTALL)
            for idx, blk in enumerate(blocks[:25]):
                app_ids = re.findall(r'app-id="([^"]+)"', blk)
                titles = re.findall(r'title="([^"]+)"', blk)
                is_float = "open-floating true" in blk
                is_max = "open-maximized true" in blk
                is_full = "open-fullscreen true" in blk
                m_op = re.search(r"opacity\s+([0-9\.]+)", blk)
                label = ", ".join(app_ids[:3]) if app_ids else (", ".join(titles[:2]) if titles else f"Global Rule #{idx + 1}")
                effect_parts = []
                if is_float:
                    effect_parts.append("Floating")
                if is_max:
                    effect_parts.append("Maximized")
                if is_full:
                    effect_parts.append("Fullscreen")
                if m_op:
                    effect_parts.append(f"Opacity {m_op.group(1)}")
                if not effect_parts:
                    effect_parts.append("Custom Geometry / Style")
                window_rules.append({
                    "target": label,
                    "effect": " • ".join(effect_parts),
                    "floating": is_float,
                })
        except Exception:
            pass

    # ADR-0008: Maßgeblich ist die generierte Schicht (letzter Include gewinnt).
    try:
        from . import niri_generated as _gen

        v = _gen.get_value("layout", "gaps")
        if v is not None:
            gaps = int(float(v))
        v = _gen.get_value("layout", "center-focused-column")
        if v is not None:
            center_focused = v
        v = _gen.get_path(("layout", "default-column-width"), "proportion")
        if v is not None:
            default_col_prop = float(v)
        v = _gen.get_value("overview", "zoom")
        if v is not None:
            overview_zoom = float(v)
        v = _gen.get_path(("layout", "struts"), "left")
        if v is not None:
            strut_left = int(float(v))
        v = _gen.get_path(("layout", "struts"), "right")
        if v is not None:
            strut_right = int(float(v))
        v = _gen.get_path(("layout", "struts"), "top")
        if v is not None:
            strut_top = int(float(v))
        v = _gen.get_path(("layout", "struts"), "bottom")
        if v is not None:
            strut_bottom = int(float(v))
        flag = _gen.get_flag("layout", "shadow")
        if flag is not None:
            shadow_on = flag
        flag = _gen.get_flag("layout", "focus-ring")
        if flag is not None:
            focus_ring_on = flag

        v_fw = _gen.get_path(("layout", "focus-ring"), "width")
        if v_fw is not None:
            focus_ring_width = int(float(v_fw))
        v_fac = _gen.get_path(("layout", "focus-ring"), "active-color")
        if v_fac:
            focus_ring_active_color = v_fac
        v_fic = _gen.get_path(("layout", "focus-ring"), "inactive-color")
        if v_fic:
            focus_ring_inactive_color = v_fic
        v_fgr = _gen.get_path(("layout", "focus-ring"), "active-gradient")
        if v_fgr:
            focus_ring_grad_on = True
            m_fgr = re.search(r'from="([^"]+)"\s+to="([^"]+)"(?:\s+angle=(\d+))?', v_fgr)
            if m_fgr:
                focus_ring_grad_from = m_fgr.group(1)
                focus_ring_grad_to = m_fgr.group(2)
                if m_fgr.group(3):
                    focus_ring_grad_angle = int(m_fgr.group(3))

        v_soft = _gen.get_path(("layout", "shadow"), "softness")
        if v_soft is not None:
            shadow_softness = int(float(v_soft))
        v_spr = _gen.get_path(("layout", "shadow"), "spread")
        if v_spr is not None:
            shadow_spread = int(float(v_spr))
        v_scol = _gen.get_path(("layout", "shadow"), "color")
        if v_scol:
            shadow_color = v_scol
        v_sdbh = _gen.get_path(("layout", "shadow"), "draw-behind-window")
        if v_sdbh is not None:
            shadow_draw_behind = (str(v_sdbh).lower() == "true")
        v_soff = _gen.get_path(("layout", "shadow"), "offset")
        if v_soff:
            m_y = re.search(r"y=([0-9\-]+)", v_soff)
            if m_y:
                shadow_offset_y = int(m_y.group(1))

        flag = _gen.get_shadow_flag("hotkey-overlay", "skip-at-startup")
        if flag is not None:
            skip_hotkey_overlay = flag
    except Exception:
        pass

    return {
        "gaps": gaps,
        "centerFocused": center_focused,
        "defaultColProportion": default_col_prop,
        "cornerRadius": corner_radius,
        "shadowOn": shadow_on,
        "shadowSoftness": shadow_softness,
        "shadowSpread": shadow_spread,
        "shadowOffsetY": shadow_offset_y,
        "shadowColor": shadow_color,
        "shadowDrawBehind": shadow_draw_behind,
        "focusRingOn": focus_ring_on,
        "focusRingWidth": focus_ring_width,
        "focusRingActiveColor": focus_ring_active_color,
        "focusRingInactiveColor": focus_ring_inactive_color,
        "focusRingGradientOn": focus_ring_grad_on,
        "focusRingGradFrom": focus_ring_grad_from,
        "focusRingGradTo": focus_ring_grad_to,
        "focusRingGradAngle": focus_ring_grad_angle,
        "blurEnabled": blur_enabled,
        "inactiveOpacity": inactive_opacity,
        "blurPasses": blur_passes,
        "blurOffset": blur_offset,
        "blurSaturation": blur_saturation,
        "animationsEnabled": animations_enabled,
        "animationSlowdown": animation_slowdown,
        "skipHotkeyOverlay": skip_hotkey_overlay,
        "strutLeft": strut_left,
        "strutRight": strut_right,
        "strutTop": strut_top,
        "strutBottom": strut_bottom,
        "overviewZoom": overview_zoom,
        "windowRules": window_rules,
    }


def _pretty_tablet_name(entry):
    """Turn a /dev/input/by-id name into a readable device label."""
    name = entry
    for prefix in ("usb-", "bluetooth-", "pci-"):
        if name.startswith(prefix):
            name = name[len(prefix):]
            break
    for suffix in (
        "-event-mouse", "-event-kbd", "-event-joystick", "-event",
        "-if01-hidraw", "-if00-hidraw", "-hidraw", "-mouse", "-joystick",
    ):
        if name.endswith(suffix):
            name = name[: -len(suffix)]
            break
    return name.replace("_", " ").strip()


def _tablet_mouse_settings():
    """Liest die Maus-Modus-Einstellungen (settings/tablet_mouse.json)."""
    fallback = os.path.join(BALONIX_DIR, "settings", "tablet_mouse.json")
    for candidate in (TABLET_MOUSE_SETTINGS, fallback):
        try:
            with open(candidate, "r", encoding="utf-8") as f:
                data = json.load(f)
            if isinstance(data, dict):
                return data
        except (OSError, json.JSONDecodeError):
            continue
    return {}


def _tablet_mouse_mode_active():
    """True, wenn der Stylus→Maus-Bridge-Prozess läuft (Maus-Modus)."""
    runtime_dir = os.environ.get("XDG_RUNTIME_DIR", "/tmp")
    pid_file = os.path.join(runtime_dir, "balonix-tablet-mouse.pid")
    try:
        with open(pid_file, "r", encoding="utf-8") as f:
            pid = int(f.read().strip())
    except (OSError, ValueError):
        return False
    try:
        os.kill(pid, 0)
    except OSError:
        return False
    return True


def get_tablet_status():
    """Detect connected graphics tablets and read the Niri tablet mapping.

    Detection is generic: it scans /dev/input/by-id and asks udev for
    ID_INPUT_TABLET, so Wacom, XP-Pen, Huion, Ugee, Gaomon and other
    libinput-compatible tablets are recognised without a hardcoded model list.
    """
    devices = []
    device_paths = []
    by_id_dir = "/dev/input/by-id"
    try:
        entries = sorted(os.listdir(by_id_dir))
    except OSError:
        entries = []

    vendor_hints = ("wacom", "tablet", "stylus", "xp-pen", "huion", "ugee", "gaomon", "veikk")
    for entry in entries:
        path = os.path.join(by_id_dir, entry)
        low = entry.lower()
        is_tablet = any(hint in low for hint in vendor_hints)
        if not is_tablet:
            props = run_cmd(f"udevadm info --query=property --name={shlex.quote(path)} 2>/dev/null")
            is_tablet = "ID_INPUT_TABLET=1" in props
        if is_tablet:
            label = _pretty_tablet_name(entry)
            if label and label not in devices:
                devices.append(label)
                device_paths.append(os.path.realpath(path))

    map_to_output = ""
    left_handed = False
    tablet_off = False
    target_file = USER_INPUT_FILE if os.path.exists(USER_INPUT_FILE) else NIRI_INPUT_FILE
    if os.path.exists(target_file):
        try:
            with open(target_file, "r", encoding="utf-8", errors="ignore") as f:
                content = f.read()
            m = re.search(r"tablet\s*\{([^}]*)\}", content, re.DOTALL)
            if m:
                blk = m.group(1)
                mo = re.search(r'(?m)^\s*map-to-output\s+"([^"]+)"', blk)
                if mo:
                    map_to_output = mo.group(1)
                left_handed = bool(re.search(r"(?m)^\s*left-handed\b", blk))
                tablet_off = bool(re.search(r"(?m)^\s*off\b", blk))
        except Exception:
            pass

    mouse_settings = _tablet_mouse_settings()
    try:
        scroll_step = int(mouse_settings.get("scroll_step", 300))
    except (TypeError, ValueError):
        scroll_step = 300
    try:
        mouse_speed = int(float(mouse_settings.get("speed", 40)))
    except (TypeError, ValueError):
        mouse_speed = 40

    return {
        "tabletConnected": bool(devices),
        "tabletDevices": devices,
        "tabletName": devices[0] if devices else "",
        "tabletDevicePath": device_paths[0] if device_paths else "",
        "tabletMapToOutput": map_to_output,
        "tabletLeftHanded": left_handed,
        "tabletOff": tablet_off,
        "tabletMouseMode": _tablet_mouse_mode_active(),
        "tabletMouseSpeed": mouse_speed,
        "tabletScrollStep": scroll_step,
        "tabletScrollInvert": bool(mouse_settings.get("scroll_invert", False)),
        "tabletUpperButton": mouse_settings.get("upper_button", "scroll"),
    }


def get_input_status():
    """Retrieve mouse, touchpad, keyboard XKB layout, repeat settings, and gestures."""
    try:
        from . import niri_input
        niri_input.sync_if_source_changed(reload_niri=False)
    except Exception:
        pass
    left_handed = False
    natural_scroll = True
    focus_follows_mouse = True
    warp_mouse = True
    accel_profile = "flat"
    accel_speed = 0.0
    xkb_layout = "de"
    repeat_delay = 300
    repeat_rate = 30
    numlock = True
    touchpad_tap = True
    touchpad_dwt = False
    touchpad_natural_scroll = True
    touchpad_accel_profile = "flat"
    touchpad_accel_speed = 0.0
    hot_corners = True

    target_file = USER_INPUT_FILE if os.path.exists(USER_INPUT_FILE) else NIRI_INPUT_FILE
    if os.path.exists(target_file):
        try:
            with open(target_file, "r", encoding="utf-8", errors="ignore") as f:
                content = f.read()
                left_handed = "left-handed" in content and not re.search(r"//\s*left-handed", content)
                natural_scroll = "natural-scroll" in content and not re.search(r"//\s*natural-scroll", content)
                focus_follows_mouse = "focus-follows-mouse" in content and not re.search(r"//\s*focus-follows-mouse", content)
                warp_mouse = "warp-mouse-to-focus" in content and not re.search(r"//\s*warp-mouse-to-focus", content)
                m_accel = re.search(r'accel-profile\s+"([^"]+)"', content)
                if m_accel:
                    accel_profile = m_accel.group(1)
                m_speed = re.search(r'(?:^|\n)[ \t]*(?://[ \t]*)?accel-speed\s+([0-9\.\-]+)', content)
                if m_speed:
                    try:
                        accel_speed = float(m_speed.group(1))
                    except ValueError:
                        accel_speed = 0.0
                m_xkb = re.search(r'layout\s+"([^"]+)"', content)
                if m_xkb:
                    xkb_layout = m_xkb.group(1)
                m_rdelay = re.search(r"repeat-delay\s+(\d+)", content)
                if m_rdelay:
                    repeat_delay = int(m_rdelay.group(1))
                m_rrate = re.search(r"repeat-rate\s+(\d+)", content)
                if m_rrate:
                    repeat_rate = int(m_rrate.group(1))
                if "touchpad {" in content:
                    tp_blk = content.split("touchpad {")[1].split("}")[0]
                    touchpad_tap = bool(re.search(r"(?:^|\n)\s*tap\b", tp_blk))
                    touchpad_dwt = bool(re.search(r"(?:^|\n)\s*dwt\b", tp_blk))
                    touchpad_natural_scroll = bool(re.search(r"(?:^|\n)\s*natural-scroll\b", tp_blk))
                    m_tpa = re.search(r'accel-profile\s+"([^"]+)"', tp_blk)
                    if m_tpa:
                        touchpad_accel_profile = m_tpa.group(1)
                    m_tps = re.search(r'(?:^|\n)[ \t]*accel-speed\s+([0-9\.\-]+)', tp_blk)
                    if m_tps:
                        try:
                            touchpad_accel_speed = float(m_tps.group(1))
                        except ValueError:
                            pass
                hot_corners = "hot-corners" in content and not re.search(r"(?:^|\n)\s*off\b", content.split("hot-corners")[1].split("}")[0])
        except Exception:
            pass

    # ADR-0008: Die generierte Schicht ist für diese Flags maßgeblich — genau wie
    # zur Laufzeit (letzter Include gewinnt). Nach der Migration stehen sie nicht
    # mehr in settings/input.kdl; ohne diesen Blick meldet der Status „aus".
    try:
        from . import niri_generated as _gen

        def _bare(subblock, key):
            return _gen.get_bare("input", subblock, key)

        tap = _bare("touchpad", "tap")
        touchpad_tap = tap
        touchpad_dwt = _bare("touchpad", "dwt")
        touchpad_natural_scroll = _bare("touchpad", "natural-scroll")
        natural_scroll = (_bare("touchpad", "natural-scroll")
                          or _bare("mouse", "natural-scroll")
                          or _bare("trackpoint", "natural-scroll"))
        left_handed = _bare("mouse", "left-handed") or _bare("touchpad", "left-handed")
        focus_follows_mouse = _bare("input", "focus-follows-mouse")
        warp_mouse = _bare("input", "warp-mouse-to-focus")

        # Beschleunigung ist KEIN Flag, sondern ein Wert — und maßgeblich ist die
        # generierte Schicht, nicht die Nutzerdatei. Ohne diesen Blick sprang der
        # Regler nach jeder Änderung auf den alten Wert zurück, obwohl die Datei
        # längst den neuen enthielt.
        generated_profile = _gen.get_field("input", "mouse", "accel-profile")
        if generated_profile:
            accel_profile = generated_profile
        generated_speed = _gen.get_field("input", "mouse", "accel-speed")
        if generated_speed is not None:
            try:
                accel_speed = float(generated_speed)
            except ValueError:
                pass
        tp_gen_profile = _gen.get_field("input", "touchpad", "accel-profile")
        if tp_gen_profile:
            touchpad_accel_profile = tp_gen_profile
        tp_gen_speed = _gen.get_field("input", "touchpad", "accel-speed")
        if tp_gen_speed is not None:
            try:
                touchpad_accel_speed = float(tp_gen_speed)
            except ValueError:
                pass
        gen_rdelay = _gen.get_field("input", "keyboard", "repeat-delay")
        if gen_rdelay is not None:
            try:
                repeat_delay = int(float(gen_rdelay))
            except ValueError:
                pass
        gen_rrate = _gen.get_field("input", "keyboard", "repeat-rate")
        if gen_rrate is not None:
            try:
                repeat_rate = int(float(gen_rrate))
            except ValueError:
                pass
        generated_layout = _gen.get_path(("input", "keyboard", "xkb"), "layout")
        if generated_layout:
            xkb_layout = generated_layout
    except Exception:
        pass

    status = {
        "leftHanded": left_handed,
        "naturalScroll": natural_scroll,
        "focusFollowsMouse": focus_follows_mouse,
        "warpMouse": warp_mouse,
        "accelProfile": accel_profile,
        "accelSpeed": accel_speed,
        "xkbLayout": xkb_layout,
        "repeatDelay": repeat_delay,
        "repeatRate": repeat_rate,
        "numlock": numlock,
        "touchpadTap": touchpad_tap,
        "touchpadDwt": touchpad_dwt,
        "touchpadNaturalScroll": touchpad_natural_scroll,
        "touchpadAccelProfile": touchpad_accel_profile,
        "touchpadAccelSpeed": touchpad_accel_speed,
        "hotCorners": hot_corners,
    }
    status.update(get_tablet_status())
    return status
