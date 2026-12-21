"""Input devices action handlers (mouse, touchpad, keyboard, hot corners, tablet)."""

import os
import re
import shlex

from .. import niri_generated
from .. import state
from ..common import NIRI_INPUT_FILE, SCRIPTS_DIR, USER_INPUT_FILE, run_cmd
from ..input_devices import get_tablet_status, update_tablet_kdl
from .helpers import _toggle_input_flag, _update_tablet_mouse_settings


def _act_input_set_accel_profile(args):
    if args:
        try:
            result = niri_generated.set_field("input", "mouse", "accel-profile", args[0])
            if result.get("ok"):
                run_cmd("niri msg action load-config-file")
            else:
                state.log_error("input_set_accel_profile", result.get("error"))
        except Exception as exc:
            state.log_error("input_set_accel_profile", exc)


def _act_input_set_accel_speed(args):
    if args:
        try:
            result = niri_generated.set_field("input", "mouse", "accel-speed", args[0])
            if result.get("ok"):
                run_cmd("niri msg action load-config-file")
            else:
                state.log_error("input_set_accel_speed", result.get("error"))
        except Exception as exc:
            state.log_error("input_set_accel_speed", exc)


def _act_input_toggle_handedness(_args):
    _toggle_input_flag("input_toggle_handedness")


def _act_input_toggle_natural_scroll(_args):
    _toggle_input_flag("input_toggle_natural_scroll")


def _act_input_toggle_focus_follows_mouse(_args):
    _toggle_input_flag("input_toggle_focus_follows_mouse")


def _act_input_set_xkb_layout(args):
    if args:
        try:
            result = niri_generated.set_path(("input", "keyboard", "xkb"), "layout", args[0])
            if result.get("ok"):
                run_cmd("niri msg action load-config-file")
            else:
                state.log_error("input_set_xkb_layout", result.get("error"))
        except Exception as exc:
            state.log_error("input_set_xkb_layout", exc)


def _act_input_toggle_warp_mouse(_args):
    _toggle_input_flag("input_toggle_warp_mouse")


def _act_input_toggle_touchpad_tap(_args):
    _toggle_input_flag("input_toggle_touchpad_tap")


def _act_input_toggle_touchpad_dwt(_args):
    _toggle_input_flag("input_toggle_touchpad_dwt")


def _act_input_toggle_touchpad_natural_scroll(_args):
    try:
        cur = niri_generated.get_bare("input", "touchpad", "natural-scroll")
        niri_generated.set_bare("input", "touchpad", "natural-scroll", not bool(cur))
        run_cmd("niri msg action load-config-file")
    except Exception as exc:
        state.log_error("input_toggle_touchpad_natural_scroll", exc)


def _act_input_set_repeat_delay(args):
    if args:
        try:
            delay = str(max(150, min(600, int(float(args[0])))))
            res = niri_generated.set_path(("input", "keyboard"), "repeat-delay", delay)
            if res.get("ok"):
                run_cmd("niri msg action load-config-file")
        except Exception as exc:
            state.log_error("input_set_repeat_delay", exc)


def _act_input_set_repeat_rate(args):
    if args:
        try:
            rate = str(max(10, min(60, int(float(args[0])))))
            res = niri_generated.set_path(("input", "keyboard"), "repeat-rate", rate)
            if res.get("ok"):
                run_cmd("niri msg action load-config-file")
        except Exception as exc:
            state.log_error("input_set_repeat_rate", exc)


def _act_input_set_touchpad_profile(args):
    if args and str(args[0]) in ("adaptive", "flat"):
        try:
            res = niri_generated.set_field("input", "touchpad", "accel-profile", str(args[0]))
            if res.get("ok"):
                run_cmd("niri msg action load-config-file")
        except Exception as exc:
            state.log_error("input_set_touchpad_profile", exc)


def _act_input_set_touchpad_speed(args):
    if args:
        try:
            val = str(round(max(-0.6, min(0.8, float(args[0]))), 2))
            res = niri_generated.set_field("input", "touchpad", "accel-speed", val)
            if res.get("ok"):
                run_cmd("niri msg action load-config-file")
        except Exception as exc:
            state.log_error("input_set_touchpad_speed", exc)


def _act_input_toggle_hot_corners(_args):
    try:
        target_file = USER_INPUT_FILE if os.path.exists(USER_INPUT_FILE) else NIRI_INPUT_FILE
        if os.path.exists(target_file):
            with open(target_file, "r", encoding="utf-8") as f:
                c = f.read()
            m_hc = re.search(r"(hot-corners\s*\{)([^}]*)(\})", c, re.DOTALL)
            if m_hc:
                blk = m_hc.group(2)
                is_off = bool(re.search(r"(?:^|\n)\s*off\b", blk))
                new_blk = "\n        top-right\n    " if is_off else "\n        off\n    "
                c = c[:m_hc.start()] + m_hc.group(1) + new_blk + m_hc.group(3) + c[m_hc.end():]
            else:
                c = c.rstrip() + "\n\ngestures {\n    hot-corners {\n        off\n    }\n}\n"
            with open(target_file, "w", encoding="utf-8") as f:
                f.write(c)
            run_cmd("niri msg action load-config-file")
    except Exception as exc:
        state.log_error("input_toggle_hot_corners", exc)


def _act_input_toggle_numlock(_args):
    try:
        cur = niri_generated.get_bare("input", "keyboard", "numlock")
        niri_generated.set_bare("input", "keyboard", "numlock", not bool(cur))
        run_cmd("niri msg action load-config-file")
    except Exception as exc:
        state.log_error("input_toggle_numlock", exc)


def _act_input_set_tablet_button(args):
    if args and str(args[0]) in ("scroll", "right", "middle"):
        _update_tablet_mouse_settings(upper_button=str(args[0]))


def _act_input_set_tablet_output(args):
    if args:
        update_tablet_kdl("map-to-output", args[0])
        run_cmd("niri msg action load-config-file")


def _act_input_toggle_tablet_left_handed(_args):
    current = get_tablet_status().get("tabletLeftHanded", False)
    update_tablet_kdl("left-handed", "false" if current else "true")
    run_cmd("niri msg action load-config-file")


def _act_input_toggle_tablet(_args):
    current = get_tablet_status().get("tabletOff", False)
    update_tablet_kdl("off", "false" if current else "true")
    run_cmd("niri msg action load-config-file")


def _act_input_toggle_tablet_mouse_mode(_args):
    script = os.path.join(SCRIPTS_DIR, "desktop_apps", "tablet_mode.sh")
    run_cmd(f"bash {shlex.quote(script)} toggle")


def _act_input_set_tablet_speed(args):
    if args:
        try:
            speed = max(5, min(200, int(float(args[0]))))
        except (TypeError, ValueError):
            speed = 40
        _update_tablet_mouse_settings(speed=speed)


def _act_input_set_tablet_scroll_step(args):
    if args:
        try:
            step = max(50, min(2000, int(args[0])))
        except (TypeError, ValueError):
            step = 300
        _update_tablet_mouse_settings(scroll_step=step)


def _act_input_toggle_tablet_scroll_invert(_args):
    current = get_tablet_status().get("tabletScrollInvert", False)
    _update_tablet_mouse_settings(scroll_invert=not current)


HANDLERS = {
    "input_set_accel_profile": _act_input_set_accel_profile,
    "input_set_accel_speed": _act_input_set_accel_speed,
    "input_toggle_handedness": _act_input_toggle_handedness,
    "input_toggle_natural_scroll": _act_input_toggle_natural_scroll,
    "input_toggle_focus_follows_mouse": _act_input_toggle_focus_follows_mouse,
    "input_set_xkb_layout": _act_input_set_xkb_layout,
    "input_toggle_warp_mouse": _act_input_toggle_warp_mouse,
    "input_toggle_touchpad_tap": _act_input_toggle_touchpad_tap,
    "input_toggle_touchpad_dwt": _act_input_toggle_touchpad_dwt,
    "input_toggle_touchpad_natural_scroll": _act_input_toggle_touchpad_natural_scroll,
    "input_set_repeat_delay": _act_input_set_repeat_delay,
    "input_set_repeat_rate": _act_input_set_repeat_rate,
    "input_set_touchpad_profile": _act_input_set_touchpad_profile,
    "input_set_touchpad_speed": _act_input_set_touchpad_speed,
    "input_toggle_hot_corners": _act_input_toggle_hot_corners,
    "input_toggle_numlock": _act_input_toggle_numlock,
    "input_set_tablet_button": _act_input_set_tablet_button,
    "input_set_tablet_output": _act_input_set_tablet_output,
    "input_toggle_tablet_left_handed": _act_input_toggle_tablet_left_handed,
    "input_toggle_tablet": _act_input_toggle_tablet,
    "input_toggle_tablet_mouse_mode": _act_input_toggle_tablet_mouse_mode,
    "input_set_tablet_speed": _act_input_set_tablet_speed,
    "input_set_tablet_scroll_step": _act_input_set_tablet_scroll_step,
    "input_toggle_tablet_scroll_invert": _act_input_toggle_tablet_scroll_invert,
}
