#!/usr/bin/env python3
"""
BalonixOS Settings 1.0 — Einstiegspunkt

CLI-Vertrag bleibt zum alten Programm kompatibel:
    balonix-settings [page]              → Positional = Route
    balonix-settings --page=<route>
    balonix-settings --connect           (Kalender/Notizen-Dialog, später)
    BALONIX_SETTINGS_PAGE / BALONIX_SETTINGS_SUB als Umgebung

Alte Routen (`niri`, `input`, `display`, `printers`, `vpn`, `notifications`,
`shortcuts`, `hardware`) werden in `registry.ALIASES` aufgelöst.
"""

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
if HERE not in sys.path:
    sys.path.insert(0, HERE)

import gi

gi.require_version("Gtk", "4.0")
gi.require_version("Adw", "1")
from gi.repository import Adw, Gio, GLib

import registry
import theme
import live
from i18n import get_lang, set_lang
from window import SettingsWindow


class SettingsApp(Adw.Application):
    def __init__(self):
        super().__init__(
            application_id="org.balonix.Settings2",
            flags=Gio.ApplicationFlags.HANDLES_COMMAND_LINE,
        )
        self._route = "home"

        action = Gio.SimpleAction.new_stateful(
            "lang", GLib.VariantType.new("s"), GLib.Variant.new_string(get_lang())
        )
        action.connect("activate", self._on_lang)
        self.add_action(action)

    def _on_lang(self, action, param):
        action.set_state(param)
        set_lang(param.get_string())

    def do_activate(self):
        window = self.props.active_window
        print(f"[settings] activate route={self._route!r} existing_window={window is not None}")
        if window is None:
            theme.apply()
            theme.watch()
            window = SettingsWindow(self, self._route)
            # Live-Werte (Lautstärke, Temperatur, Belegung, Netz) takten ab jetzt.
            live.start(window)
        else:
            window.navigate(self._route)
        window.present()
        GLib.idle_add(_focus_in_niri)

    def do_command_line(self, command_line):
        args = command_line.get_arguments()[1:]
        route = None
        for arg in args:
            if arg.startswith("--page="):
                route = arg.split("=", 1)[1]
            elif not arg.startswith("-") and route is None:
                route = arg
        env_route = command_line.getenv("BALONIX_SETTINGS_PAGE")
        self._route = registry.resolve(route or env_route or self._route)
        print(f"[settings] command_line args={args} route={self._route!r}")
        self.activate()
        return 0


def _focus_in_niri():
    """Fenster in Niri nach vorn holen (gleiches Muster wie die alte App)."""
    try:
        import json
        import subprocess

        out = subprocess.check_output(
            ["niri", "msg", "-j", "windows"], stderr=subprocess.DEVNULL, timeout=3
        )
        for win in json.loads(out):
            if str(win.get("app_id", "")).startswith("org.balonix.Settings"):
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
    if "--connect" in sys.argv:
        os.environ["BALONIX_SETTINGS_CONNECT"] = "1"
    positionals = [a for a in sys.argv[1:] if not a.startswith("-")]
    if positionals:
        os.environ.setdefault("BALONIX_SETTINGS_PAGE", positionals[0])
    return SettingsApp().run(sys.argv)


if __name__ == "__main__":
    sys.exit(main())
