#!/usr/bin/env python3
"""
Balonix Uhr — Einstiegspunkt (GTK4 / Libadwaita)

Verwendung:
    balonix-clock [tab]
    balonix-clock --tab=<timer|pomodoro|alarm|stopwatch|world>
"""

import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
if HERE not in sys.path:
    sys.path.insert(0, HERE)

# ── Dynamic Typelib & PyGObject Setup (when invoked via plain system python3) ──
if "GI_TYPELIB_PATH" not in os.environ:
    wrapper_path = "/run/current-system/sw/bin/balonix-settings"
    if os.path.exists(wrapper_path):
        try:
            with open(wrapper_path, "rb") as fh:
                content = fh.read().decode("latin1", errors="ignore")
            typelibs = re.findall(
                r"(/nix/store/[a-z0-9]+-[^:\x00]+/lib/girepository-1\.0)", content
            )
            if typelibs:
                os.environ["GI_TYPELIB_PATH"] = ":".join(typelibs)
            py_paths = re.findall(
                r"(/nix/store/[a-z0-9]+-python3-[^:\x00\"\x27]+/lib/python3\.\d+/site-packages)",
                content,
            )
            for py_path in py_paths:
                if py_path not in sys.path:
                    sys.path.insert(0, py_path)
            m_mod = re.search(r"(/nix/store/[^\x00]+dconf[^\x00]+gio/modules)", content)
            if m_mod:
                os.environ["GIO_EXTRA_MODULES"] = m_mod.group(1)
            m_pix = re.search(r"(/nix/store/[^\x00]+librsvg[^\x00]+loaders\.cache)", content)
            if m_pix:
                os.environ["GDK_PIXBUF_MODULE_FILE"] = m_pix.group(1)
            m_xdg = re.search(
                r"(/nix/store/[^\x00]+gsettings-desktop-schemas[^\x00]+gtk4[^\x00]+)",
                content,
            )
            if m_xdg:
                os.environ["XDG_DATA_DIRS"] = (
                    m_xdg.group(1) + ":" + os.environ.get("XDG_DATA_DIRS", "/usr/share")
                )
        except Exception:
            pass

import gi

gi.require_version("Gtk", "4.0")
gi.require_version("Adw", "1")
from gi.repository import Adw, Gio, GLib

import state as clock_state
import theme
from window import ClockWindow, resolve_tab


class ClockApp(Adw.Application):
    def __init__(self):
        super().__init__(
            application_id="org.balonix.Clock",
            flags=Gio.ApplicationFlags.HANDLES_COMMAND_LINE,
        )
        self._tab = "timer"

    def do_activate(self):
        clock_state.ensure_state_exists()
        window = self.props.active_window
        if window is None:
            theme.apply()
            window = ClockWindow(self, self._tab)
            theme.watch(on_reload=window.on_theme_reloaded)
        else:
            window.select_tab(self._tab)
            window.refresh_from_disk()
        window.present()
        GLib.idle_add(_focus_in_niri)

    def do_command_line(self, command_line):
        args = command_line.get_arguments()[1:]
        tab = None
        for arg in args:
            if arg.startswith("--tab="):
                tab = arg.split("=", 1)[1]
            elif arg.startswith("--page="):
                tab = arg.split("=", 1)[1]
            elif not arg.startswith("-") and tab is None:
                tab = arg
        if tab:
            self._tab = resolve_tab(tab)
        self.activate()
        return 0


def _focus_in_niri():
    try:
        import json
        import subprocess

        out = subprocess.check_output(
            ["niri", "msg", "-j", "windows"], stderr=subprocess.DEVNULL, timeout=3
        )
        for win in json.loads(out):
            if str(win.get("app_id", "")) == "org.balonix.Clock":
                subprocess.run(
                    ["niri", "msg", "action", "focus-window", "--id", str(win["id"])],
                    check=False,
                    stdout=subprocess.DEVNULL,
                    stderr=subprocess.DEVNULL,
                )
                break
    except Exception:
        pass
    return False


def main():
    return ClockApp().run(sys.argv)


if __name__ == "__main__":
    sys.exit(main())
