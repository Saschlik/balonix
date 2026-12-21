"""Theme, Niri layout/appearance, and Shell action handlers."""

import os
import re
import shlex
import subprocess

from .. import niri_generated
from .. import state
from ..common import BALONIX_DIR, NIRI_SETTINGS_FILE, SCRIPTS_DIR, run_cmd, ThemeDomain
from ..input_devices import get_niri_layout_status, _read_matugen_colors
from .helpers import _restart_shell


def _act_theme_toggle(_args):
    if ThemeDomain:
        ThemeDomain.toggle_mode()
    else:
        run_cmd(f"{SCRIPTS_DIR}/theme_matugen/theme_ctl.sh toggle", timeout=15)


def _act_theme_set_scheme(args):
    if args:
        scheme = args[0]
        if ThemeDomain:
            ThemeDomain.set_scheme(scheme)
        else:
            script = os.path.join(SCRIPTS_DIR, "theme_matugen", "theme_ctl.sh")
            run_cmd(f"{script} set --keep-auto --type {scheme}", timeout=15)


def _act_theme_random(_args):
    if ThemeDomain:
        ThemeDomain.cycle_wallpaper()
    else:
        run_cmd(f"{SCRIPTS_DIR}/theme_matugen/theme_ctl.sh random", timeout=15)


def _act_theme_waypaper(_args):
    subprocess.Popen(
        ["uwsm", "app", "--", "waypaper"],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )


def _act_theme_set_font(args):
    if args:
        font_family = re.sub(r"[^a-zA-Z0-9 _\-]", "", args[0]).strip()
        size = 10
        if len(args) > 1:
            try:
                size = max(9, min(15, int(args[1])))
            except (ValueError, TypeError):
                size = 10
        elif ThemeDomain:
            try:
                size = int(ThemeDomain.get_status().get("fontSize") or 10)
            except (ValueError, TypeError):
                size = 10
        if font_family:
            if ThemeDomain:
                ThemeDomain.set_font(font_family, size)
            else:
                state.dconf_write("/org/gnome/desktop/interface/font-name", f"'{font_family} {size}'")


def _act_theme_set_cursor_size(args):
    if args:
        key = "/org/gnome/desktop/interface/cursor-size"
        try:
            size = str(max(20, min(48, int(args[0]))))
            previous = state.dconf_read(key)
            if previous and previous != size:
                state.push_undo("cursor-size", key, previous, kind="dconf")
            state.dconf_write(key, size)
        except Exception as exc:
            state.log_error("theme_set_cursor_size", exc)


def _act_theme_set_cursor_theme(args):
    if args:
        theme_name = re.sub(r"[^a-zA-Z0-9_\-\.]", "", str(args[0])).strip()
        if theme_name:
            key = "/org/gnome/desktop/interface/cursor-theme"
            try:
                previous = state.dconf_read(key)
                if previous:
                    state.push_undo("cursor-theme", key, previous, kind="dconf")
                state.dconf_write(key, f"'{theme_name}'")
            except Exception as exc:
                state.log_error("theme_set_cursor_theme", exc)


def _act_theme_set_font_size(args):
    if args:
        try:
            size = max(9, min(15, int(float(args[0]))))
            if ThemeDomain:
                cur_font = ThemeDomain.get_status().get("font") or "Geist"
                ThemeDomain.set_font(cur_font, size)
            else:
                key = "/org/gnome/desktop/interface/font-name"
                cur_raw = state.dconf_read(key).strip("'\"") or "Geist 10"
                parts = cur_raw.rsplit(" ", 1)
                family = parts[0] if (len(parts) == 2 and parts[1].isdigit()) else cur_raw
                state.dconf_write(key, f"'{family} {size}'")
        except Exception as exc:
            state.log_error("theme_set_font_size", exc)


def _act_niri_set_gaps(args):
    if args:
        try:
            val = str(max(4, min(32, int(args[0]))))
            result = niri_generated.set_value("layout", "gaps", val)
            if result.get("ok"):
                run_cmd("niri msg action load-config-file")
            else:
                state.log_error("niri_set_gaps", result.get("error"))
        except Exception as exc:
            state.log_error("niri_set_gaps", exc)


def _act_niri_toggle_shadows(_args):
    try:
        result = niri_generated.toggle_flag("layout", "shadow")
        if result.get("ok"):
            run_cmd("niri msg action load-config-file")
        else:
            state.log_error("niri_toggle_shadows", result.get("error"))
    except Exception as exc:
        state.log_error("niri_toggle_shadows", exc)


def _act_niri_toggle_focus_ring(_args):
    try:
        cur = get_niri_layout_status()
        result = niri_generated.toggle_flag("layout", "focus-ring")
        if result.get("enabled"):
            if niri_generated.get_path(("layout", "focus-ring"), "width") is None:
                niri_generated.set_path(("layout", "focus-ring"), "width", str(cur.get("focusRingWidth", 2)))
            if niri_generated.get_path(("layout", "focus-ring"), "active-color") is None:
                niri_generated.set_path(("layout", "focus-ring"), "active-color", str(cur.get("focusRingActiveColor", "#a7d394")))
            if niri_generated.get_path(("layout", "focus-ring"), "inactive-color") is None:
                niri_generated.set_path(("layout", "focus-ring"), "inactive-color", str(cur.get("focusRingInactiveColor", "#43483f")))
        if result.get("ok"):
            run_cmd("niri msg action load-config-file")
        else:
            state.log_error("niri_toggle_focus_ring", result.get("error"))
    except Exception as exc:
        state.log_error("niri_toggle_focus_ring", exc)


def _act_niri_focus_set_width(args):
    if args:
        try:
            w = str(max(1, min(8, int(float(args[0])))))
            res = niri_generated.set_path(("layout", "focus-ring"), "width", w)
            if res.get("ok"):
                run_cmd("niri msg action load-config-file")
        except Exception as exc:
            state.log_error("niri_focus_set_width", exc)


def _act_niri_focus_set_color(args):
    if len(args) >= 2 and args[0] in ("active", "inactive"):
        try:
            raw_hex = str(args[1]).strip()
            if re.match(r"^#[0-9a-fA-F]{6}([0-9a-fA-F]{2})?$", raw_hex):
                key_name = "active-color" if args[0] == "active" else "inactive-color"
                res = niri_generated.set_path(("layout", "focus-ring"), key_name, raw_hex)
                if res.get("ok"):
                    run_cmd("niri msg action load-config-file")
        except Exception as exc:
            state.log_error("niri_focus_set_color", exc)


def _act_niri_focus_toggle_gradient(args):
    try:
        cur = get_niri_layout_status()
        enable_grad = not bool(cur.get("focusRingGradientOn"))
        if args and str(args[0]).lower() in ("true", "false", "1", "0", "on", "off"):
            enable_grad = str(args[0]).lower() in ("true", "1", "on")
        if enable_grad:
            c_from = cur.get("focusRingGradFrom") or cur.get("focusRingActiveColor") or "#80c8ff"
            c_to = cur.get("focusRingGradTo") or "#c7ff7f"
            angle = int(cur.get("focusRingGradAngle") or 45)
            rhs = f'from="{c_from}" to="{c_to}" angle={angle}'
            niri_generated.set_raw_path(("layout", "focus-ring"), "active-gradient", rhs)
        else:
            niri_generated.remove_path_key(("layout", "focus-ring"), "active-gradient")
        run_cmd("niri msg action load-config-file")
    except Exception as exc:
        state.log_error("niri_focus_toggle_gradient", exc)


def _act_niri_focus_set_gradient(args):
    if len(args) >= 2:
        try:
            cur = get_niri_layout_status()
            c_from = str(cur.get("focusRingGradFrom") or "#80c8ff")
            c_to = str(cur.get("focusRingGradTo") or "#c7ff7f")
            angle = int(cur.get("focusRingGradAngle") or 45)
            kind_arg = str(args[0])
            val_arg = str(args[1]).strip()
            if kind_arg == "from" and re.match(r"^#[0-9a-fA-F]{6}([0-9a-fA-F]{2})?$", val_arg):
                c_from = val_arg
            elif kind_arg == "to" and re.match(r"^#[0-9a-fA-F]{6}([0-9a-fA-F]{2})?$", val_arg):
                c_to = val_arg
            elif kind_arg == "angle":
                angle = max(0, min(360, int(float(val_arg))))
            rhs = f'from="{c_from}" to="{c_to}" angle={angle}'
            niri_generated.set_raw_path(("layout", "focus-ring"), "active-gradient", rhs)
            run_cmd("niri msg action load-config-file")
        except Exception as exc:
            state.log_error("niri_focus_set_gradient", exc)


def _act_niri_focus_sync_theme(_args):
    try:
        mc = _read_matugen_colors()
        primary = str(mc.get("primary") or "#a7d394")
        tertiary = str(mc.get("tertiary") or "#a0cfd1")
        outline_var = str(mc.get("outline_variant") or "#43483f")
        cur = get_niri_layout_status()
        niri_generated.set_path(("layout", "focus-ring"), "active-color", primary)
        niri_generated.set_path(("layout", "focus-ring"), "inactive-color", outline_var)
        if cur.get("focusRingGradientOn"):
            angle = int(cur.get("focusRingGradAngle") or 45)
            niri_generated.set_raw_path(
                ("layout", "focus-ring"),
                "active-gradient",
                f'from="{primary}" to="{tertiary}" angle={angle}',
            )
        run_cmd("niri msg action load-config-file")
    except Exception as exc:
        state.log_error("niri_focus_sync_theme", exc)


def _act_niri_toggle_skip_overlay(_args):
    try:
        current = niri_generated.get_shadow_flag("hotkey-overlay", "skip-at-startup")
        if current is None:
            # Noch nicht übernommen → Zustand aus der Nutzerdatei lesen
            raw = state.read_text(NIRI_SETTINGS_FILE, "")
            current = bool(re.search(r"^\s*skip-at-startup", raw, re.M))
        result = niri_generated.set_shadow_flag("hotkey-overlay", "skip-at-startup",
                                                not current)
        if result.get("ok"):
            run_cmd("niri msg action load-config-file")
        else:
            state.log_error("niri_toggle_skip_overlay", result.get("error"))
    except Exception as exc:
        state.log_error("niri_toggle_skip_overlay", exc)


def _act_niri_set_center_focus(args):
    if args:
        try:
            result = niri_generated.set_value("layout", "center-focused-column", args[0])
            if result.get("ok"):
                run_cmd("niri msg action load-config-file")
            else:
                state.log_error("niri_set_center_focus", result.get("error"))
        except Exception as exc:
            state.log_error("niri_set_center_focus", exc)


def _act_niri_set_strut(args):
    if len(args) >= 2:
        side = args[0]
        if side in ("left", "right", "top", "bottom", "sides"):
            try:
                raw_px = max(0, min(96, int(float(args[1]))))
                current = get_niri_layout_status()
                # Top-Reserve (WindowPill/Top-Bar) ist gegen Kaputt-Einstellen geschützt (46..64 px)
                safe_top = max(46, min(64, int(float(current.get("strutTop") or 46))))
                complete = {
                    "left": max(0, min(96, int(float(current.get("strutLeft") or 72)))),
                    "right": max(0, min(96, int(float(current.get("strutRight") or 72)))),
                    "top": safe_top,
                    "bottom": max(0, min(48, int(float(current.get("strutBottom") or 0)))),
                }
                if side == "sides":
                    complete["left"] = raw_px
                    complete["right"] = raw_px
                elif side == "top":
                    complete["top"] = max(46, min(64, raw_px))
                elif side == "bottom":
                    complete["bottom"] = max(0, min(48, raw_px))
                else:
                    complete[side] = raw_px
                for name, value in complete.items():
                    niri_generated.set_path(("layout", "struts"), name, str(value))
                run_cmd("niri msg action load-config-file")
            except Exception as exc:
                state.log_error("niri_set_strut", exc)


def _act_niri_set_col_width(args):
    if args:
        try:
            prop = str(max(0.35, min(1.0, float(args[0]))))
            result = niri_generated.set_path(("layout", "default-column-width"),
                                             "proportion", prop)
            if result.get("ok"):
                run_cmd("niri msg action load-config-file")
            else:
                state.log_error("niri_set_col_width", result.get("error"))
        except Exception as exc:
            state.log_error("niri_set_col_width", exc)


def _act_niri_set_overview_zoom(args):
    if args:
        try:
            zoom_val = str(round(max(0.4, min(0.85, float(args[0]))), 2))
            result = niri_generated.set_value("overview", "zoom", zoom_val)
            if result.get("ok"):
                run_cmd("niri msg action load-config-file")
            else:
                state.log_error("niri_set_overview_zoom", result.get("error"))
        except Exception as exc:
            state.log_error("niri_set_overview_zoom", exc)


def _act_niri_set_shadow(args):
    if len(args) >= 2:
        try:
            sub = str(args[0])
            if sub == "softness":
                val = str(max(0, min(60, int(float(args[1])))))
                niri_generated.set_path(("layout", "shadow"), "softness", val)
            elif sub == "spread":
                val = str(max(0, min(20, int(float(args[1])))))
                niri_generated.set_path(("layout", "shadow"), "spread", val)
            elif sub == "offset_y":
                val = max(0, min(20, int(float(args[1]))))
                niri_generated.set_raw_path(("layout", "shadow"), "offset", f"x=0 y={val}")
            elif sub == "color":
                raw_hex = str(args[1]).strip()
                if re.match(r"^#[0-9a-fA-F]{6}([0-9a-fA-F]{2})?$", raw_hex):
                    niri_generated.set_path(("layout", "shadow"), "color", raw_hex)
            elif sub == "draw_behind":
                en = str(args[1]).lower() in ("true", "1", "on")
                niri_generated.set_raw_path(
                    ("layout", "shadow"),
                    "draw-behind-window",
                    "true" if en else "false",
                )
            run_cmd("niri msg action load-config-file")
        except Exception as exc:
            state.log_error("niri_set_shadow", exc)


def _act_niri_set_corner_radius(args):
    if args:
        try:
            rad = max(0, min(28, int(float(args[0]))))
            rules_file = os.path.join(BALONIX_DIR, "configs", "niri", "source", "window-rules.kdl")
            if os.path.exists(rules_file):
                with open(rules_file, "r", encoding="utf-8") as rf:
                    rc = rf.read()
                rc_new = re.sub(
                    r"(\bgeometry-corner-radius\s+)\d+",
                    rf"\g<1>{rad}",
                    rc,
                    count=1,
                )
                with open(rules_file, "w", encoding="utf-8") as rf:
                    rf.write(rc_new)
                run_cmd("niri msg action load-config-file")
        except Exception as exc:
            state.log_error("niri_set_corner_radius", exc)


def _act_niri_blur_toggle(args):
    try:
        trans_file = os.path.join(BALONIX_DIR, "configs", "niri", "source", "transparency.kdl")
        if os.path.exists(trans_file):
            with open(trans_file, "r", encoding="utf-8") as tf:
                tc = tf.read()
            cur_on = bool(re.search(r"(?:^|\n)\s*blur\s+true\b", tc))
            if args and str(args[0]).lower() in ("true", "false", "1", "0", "on", "off"):
                target_on = str(args[0]).lower() in ("true", "1", "on")
            else:
                target_on = not cur_on
            if target_on:
                tc = re.sub(r"(\bblur\s+)false\b", r"\g<1>true", tc)
                tc = tc.replace("Design Mode - Disabled", "Design Mode - Enabled")
            else:
                tc = re.sub(r"(\bblur\s+)true\b", r"\g<1>false", tc)
                tc = tc.replace("Design Mode - Enabled", "Design Mode - Disabled")
            with open(trans_file, "w", encoding="utf-8") as tf:
                tf.write(tc)
            run_cmd("niri msg action load-config-file")
    except Exception as exc:
        state.log_error("niri_blur_toggle", exc)


def _act_niri_blur_set_opacity(args):
    if args:
        try:
            op = round(max(0.5, min(1.0, float(args[0]))), 2)
            trans_file = os.path.join(BALONIX_DIR, "configs", "niri", "source", "transparency.kdl")
            if os.path.exists(trans_file):
                with open(trans_file, "r", encoding="utf-8") as tf:
                    tc = tf.read()
                tc = re.sub(
                    r"(match\s+is-active=false\s*\n\s*opacity\s+)[0-9\.]+",
                    rf"\g<1>{op:.2f}",
                    tc,
                )
                with open(trans_file, "w", encoding="utf-8") as tf:
                    tf.write(tc)
                run_cmd("niri msg action load-config-file")
        except Exception as exc:
            state.log_error("niri_blur_set_opacity", exc)


def _act_niri_blur_set_param(args):
    if len(args) >= 2 and os.path.exists(NIRI_SETTINGS_FILE):
        try:
            param = str(args[0])
            with open(NIRI_SETTINGS_FILE, "r", encoding="utf-8") as sf:
                sc = sf.read()
            if param == "passes":
                val = str(max(1, min(5, int(float(args[1])))))
                sc = re.sub(r"(\bpasses\s+)\d+", rf"\g<1>{val}", sc)
            elif param == "offset":
                val = f"{max(1.0, min(8.0, float(args[1]))):.1f}"
                sc = re.sub(r"(\boffset\s+)[0-9\.]+", rf"\g<1>{val}", sc)
            elif param == "saturation":
                val = f"{max(0.5, min(2.0, float(args[1]))):.1f}"
                sc = re.sub(r"(\bsaturation\s+)[0-9\.]+", rf"\g<1>{val}", sc)
            with open(NIRI_SETTINGS_FILE, "w", encoding="utf-8") as sf:
                sf.write(sc)
            run_cmd("niri msg action load-config-file")
        except Exception as exc:
            state.log_error("niri_blur_set_param", exc)


def _act_niri_anim_toggle(_args):
    try:
        anim_file = os.path.join(BALONIX_DIR, "configs", "niri", "source", "animations.kdl")
        if os.path.exists(anim_file):
            with open(anim_file, "r", encoding="utf-8") as af:
                ac = af.read()
            m_an = re.search(r"(animations\s*\{\n)", ac)
            if m_an:
                after = ac[m_an.end():]
                if re.match(r"^\s*off\s*\n", after):
                    after = re.sub(r"^\s*off\s*\n", "", after, count=1)
                else:
                    after = "    off\n" + after
                ac = ac[:m_an.end()] + after
                with open(anim_file, "w", encoding="utf-8") as af:
                    af.write(ac)
                run_cmd("niri msg action load-config-file")
    except Exception as exc:
        state.log_error("niri_anim_toggle", exc)


def _act_niri_anim_set_slowdown(args):
    if args:
        try:
            slow = round(max(0.5, min(2.5, float(args[0]))), 2)
            anim_file = os.path.join(BALONIX_DIR, "configs", "niri", "source", "animations.kdl")
            if os.path.exists(anim_file):
                with open(anim_file, "r", encoding="utf-8") as af:
                    ac = af.read()
                ac = re.sub(r"(\bslowdown\s+)[0-9\.]+", rf"\g<1>{slow}", ac, count=1)
                with open(anim_file, "w", encoding="utf-8") as af:
                    af.write(ac)
                run_cmd("niri msg action load-config-file")
        except Exception as exc:
            state.log_error("niri_anim_set_slowdown", exc)


def _act_shell_reload(_args):
    try:
        result = _restart_shell()
        if not result.get("ok"):
            state.log_error("shell_reload", result.get("error"))
    except Exception as exc:
        state.log_error("shell_reload", exc)


def _act_quickshell_reload(_args):
    run_cmd(f"bash {shlex.quote(os.path.join(SCRIPTS_DIR, 'desktop_apps', 'reload_shell.sh'))}")


HANDLERS = {
    "theme_toggle": _act_theme_toggle,
    "theme_set_scheme": _act_theme_set_scheme,
    "theme_random": _act_theme_random,
    "theme_waypaper": _act_theme_waypaper,
    "theme_set_font": _act_theme_set_font,
    "theme_set_cursor_size": _act_theme_set_cursor_size,
    "theme_set_cursor_theme": _act_theme_set_cursor_theme,
    "theme_set_font_size": _act_theme_set_font_size,
    "niri_set_gaps": _act_niri_set_gaps,
    "niri_toggle_shadows": _act_niri_toggle_shadows,
    "niri_toggle_focus_ring": _act_niri_toggle_focus_ring,
    "niri_focus_set_width": _act_niri_focus_set_width,
    "niri_focus_set_color": _act_niri_focus_set_color,
    "niri_focus_toggle_gradient": _act_niri_focus_toggle_gradient,
    "niri_focus_set_gradient": _act_niri_focus_set_gradient,
    "niri_focus_sync_theme": _act_niri_focus_sync_theme,
    "niri_toggle_skip_overlay": _act_niri_toggle_skip_overlay,
    "niri_set_center_focus": _act_niri_set_center_focus,
    "niri_set_strut": _act_niri_set_strut,
    "niri_set_col_width": _act_niri_set_col_width,
    "niri_set_overview_zoom": _act_niri_set_overview_zoom,
    "niri_set_shadow": _act_niri_set_shadow,
    "niri_set_corner_radius": _act_niri_set_corner_radius,
    "niri_blur_toggle": _act_niri_blur_toggle,
    "niri_blur_set_opacity": _act_niri_blur_set_opacity,
    "niri_blur_set_param": _act_niri_blur_set_param,
    "niri_anim_toggle": _act_niri_anim_toggle,
    "niri_anim_set_slowdown": _act_niri_anim_set_slowdown,
    "shell_reload": _act_shell_reload,
    "quickshell_reload": _act_quickshell_reload,
}
