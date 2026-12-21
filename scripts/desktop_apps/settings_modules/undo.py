#!/usr/bin/env python3
"""Undo-Stapel der Schreibzone (ADR-0011).

Ein Stapel, eine Taste: `Strg+Z` nimmt den letzten Schreibvorgang in `state/`
zurück — unabhängig davon, welche Aktion ihn ausgelöst hat. Die Einträge sind
Dateiinhalte, keine „Rückwärts-Aktionen": nur so ist garantiert, dass eine
Aktion, die zwei Dateien berührt, vollständig zurückgenommen wird.

Aufruf
    python3 scripts/desktop_apps/settings_modules/undo.py --list
    python3 scripts/desktop_apps/settings_modules/undo.py --last
"""

from __future__ import annotations

import os
import sys

if __package__ in (None, ""):
    sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
    from settings_modules import state
else:
    from . import state


def main(argv=None):
    argv = argv if argv is not None else sys.argv[1:]

    if "--list" in argv:
        entries = state.list_undo()
        if not entries:
            print("Undo-Stapel ist leer.")
            return 0
        for index, entry in enumerate(entries, 1):
            print(f"  {index:2d}. {entry['ts']}  {entry['label']:24s} {entry['path']}")
        return 0

    result = state.pop_undo()
    if result is None:
        print("Nichts zurückzunehmen.")
        return 1
    if not result.get("ok"):
        print(f"FEHLER: {result.get('error')}")
        return 1
    print(f"ZURÜCKGENOMMEN: {result['label']} → {result['path']}")
    print(f"  verbleibende Schritte: {result['remaining']}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
