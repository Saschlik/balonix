#!/usr/bin/env python3
"""Zeilen-Audit: prüft jede Zeile jeder Seite gegen den echten Backend-Status.

Was geprüft wird:
  * jede Aktion existiert im Backend oder ist app-intern (internal:*)
  * jeder Titel/Untertitel löst auf (kein MISSING KEY)
  * Regler: min < max, step > 0, aktueller Wert im Bereich
  * Auswahl: Optionen vorhanden, aktueller Wert kommt darin vor
  * Schalter: Wert ist boolesch
  * Schlüssel je Seite eindeutig

Aufruf:  python3 scripts/audit_ui.py
"""
import json
import os
import re
import subprocess
import sys

REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
APP = f"{REPO}/experience/settings"
BACKEND = f"{REPO}/scripts/desktop_apps/settings_backend.py"

sys.path.insert(0, APP)

import gi  # noqa: E402

gi.require_version("Gtk", "4.0")
gi.require_version("Adw", "1")
from gi.repository import Adw  # noqa: E402


class Stub:
    def __getattr__(self, name):
        return lambda *args, **kwargs: None


def known_actions():
    desktop_apps = f"{REPO}/scripts/desktop_apps"
    if desktop_apps not in sys.path:
        sys.path.insert(0, desktop_apps)
    from settings_modules.actions import list_registered_actions

    return list_registered_actions()


def resolve(value, status, default=None):
    """Specs dürfen Funktionen enthalten — sie werden erst beim Bau ausgewertet."""
    if callable(value):
        try:
            return value(status)
        except Exception:
            return default
    return value


def _option_value(option):
    """Optionswert vereinheitlichen.

    Die Seiten liefern je nach Stelle Dicts ({value,label}), Tupel
    (value, label) oder nackte Werte. Alle drei Formen sind gültig — der Prüfer
    muss sie verstehen, sonst meldet er Fehler, die keine sind.
    """
    if isinstance(option, dict):
        return option.get("value")
    if isinstance(option, tuple) and option:
        return option[0]
    return option


def check_spec(spec, actions, problems, status):
    kind = spec.get("kind")
    where = f'{kind}:{spec.get("key")}'

    title = spec.get("title")
    if title and str(title).startswith("MISSING KEY"):
        problems.append(f"{where} Titel fehlt ({title})")
    desc = spec.get("description")
    if desc and str(desc).startswith("MISSING KEY"):
        problems.append(f"{where} Untertitel fehlt ({desc})")

    action = spec.get("action")
    if action and not action.startswith("internal:") and action not in actions:
        problems.append(f"{where} Aktion ohne Backend-Zweig ({action})")

    if kind == "slider":
        lo = resolve(spec.get("min"), status)
        hi = resolve(spec.get("max"), status)
        step = resolve(spec.get("step"), status, 1)
        if lo is None or hi is None:
            problems.append(f"{where} min/max fehlt")
        elif lo >= hi:
            problems.append(f"{where} min {lo} >= max {hi}")
        if step is not None and step <= 0:
            problems.append(f"{where} step {step} <= 0")
        value = resolve(spec.get("value"), status)
        if isinstance(value, (int, float)) and lo is not None and hi is not None:
            if not (lo <= value <= hi):
                problems.append(f"{where} Wert {value} außerhalb {lo}..{hi}")

    if kind == "select":
        options = resolve(spec.get("options"), status) or []
        if not options:
            problems.append(f"{where} Auswahl ohne Optionen")
        else:
            values = [_option_value(o) for o in options]
            value = resolve(spec.get("value"), status)
            if value is not None and value not in values:
                problems.append(f"{where} Wert {value!r} nicht in den Optionen")
            if len(set(map(str, values))) != len(values):
                problems.append(f"{where} doppelte Optionswerte")

    if kind == "switch":
        value = resolve(spec.get("value"), status)
        if value is not None and not isinstance(value, bool):
            problems.append(f"{where} Wert {value!r} ist kein Schalter-Wert")


class App(Adw.Application):
    def __init__(self):
        super().__init__(application_id="de.balonix.UiAudit")

    def do_activate(self):
        import pages
        import registry
        import widgets

        records = []
        original = widgets.build_row

        def spy(spec, status, ctx):
            records.append(dict(spec))
            return original(spec, status, ctx)

        widgets.build_row = spy

        proc = subprocess.run([sys.executable, BACKEND, "status"],
                              capture_output=True, text=True, timeout=180)
        status = json.loads(proc.stdout)
        actions = known_actions()

        total_rows, total_problems = 0, 0
        for cat in registry.CATEGORIES:
            records.clear()
            try:
                pages.load(cat, Stub(), status)
            except Exception as exc:  # noqa: BLE001
                print(f"  {cat:14s} ABSTURZ {type(exc).__name__}: {exc}")
                total_problems += 1
                continue
            problems, keys = [], {}
            for spec in records:
                if spec.get("key") in keys:
                    problems.append(f"doppelter Schlüssel {spec.get('key')}")
                keys[spec.get("key")] = True
                check_spec(spec, actions, problems, status)
            total_rows += len(records)
            mark = "✓" if not problems else "✗"
            print(f"  {mark} {cat:14s} {len(records):3d} Zeilen"
                  + (f" · {len(problems)} Problem(e)" if problems else ""))
            for problem in problems[:6]:
                print(f"       · {problem}")
            total_problems += len(problems)

        print(f"\n{total_rows} Zeilen geprüft · {total_problems} Problem(e)")
        self.quit()


App().run([])
