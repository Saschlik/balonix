#!/usr/bin/env python3
"""
BalonixOS First-Boot Onboarding — Entrypoint (GTK4 / Libadwaita)

Verwendung:
    balonix-onboarding
    balonix-onboarding --first-boot
    balonix-onboarding --reset
    balonix-onboarding --step=<1..5>
"""

import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
if HERE not in sys.path:
    sys.path.insert(0, HERE)

import state as onb_state

# Fast-path exit on normal desktop logins after onboarding has been completed
if "--first-boot" in sys.argv[1:] and "--reset" not in sys.argv[1:]:
    if onb_state.is_completed():
        sys.exit(0)

if "--reset" in sys.argv[1:]:
    onb_state.reset_completed()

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

import theme
from window import OnboardingWindow


class OnboardingApp(Adw.Application):
    def __init__(self):
        super().__init__(
            application_id="org.balonix.Onboarding",
            flags=Gio.ApplicationFlags.HANDLES_COMMAND_LINE,
        )
        self._initial_step = 0

    def do_activate(self):
        window = self.props.active_window
        if window is None:
            theme.apply()
            window = OnboardingWindow(self, initial_step=self._initial_step)
            theme.watch(on_reload=window.on_theme_reloaded)
        else:
            window.go_to_step(self._initial_step)
        window.present()
        GLib.idle_add(_focus_in_niri)

    def do_command_line(self, command_line):
        args = command_line.get_arguments()[1:]
        for arg in args:
            if arg.startswith("--step="):
                try:
                    self._initial_step = max(0, int(arg.split("=", 1)[1]) - 1)
                except ValueError:
                    pass
            elif arg == "--reset":
                onb_state.reset_completed()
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
            if str(win.get("app_id", "")) == "org.balonix.Onboarding":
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
    return OnboardingApp().run(sys.argv)


if __name__ == "__main__":
    sys.exit(main())
