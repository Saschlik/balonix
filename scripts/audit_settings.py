#!/usr/bin/env python3
"""Audit der Einstellungs-App: gibt es zu jeder Katalog-Aktion einen Backend-Zweig?

Quelle der Wahrheit ist der Katalog (was die Oberfläche anbietet) gegen den
Dispatcher (was das Backend kennt). Eine Aktion ohne Zweig ist ein toter Knopf:
Er sieht bedienbar aus, tut aber nichts und meldet keinen Fehler.
"""
import json
import os
import re
import sys

REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
CATALOG = f"{REPO}/state/generated/catalog.json"
INTERNAL = f"{REPO}/scripts/desktop_apps/settings_backend.py"


def handled_actions():
    """Alle Namen, die das Action-Registry-Modul und internal:*-Zweige kennen."""
    sys.path.insert(0, f"{REPO}/scripts/desktop_apps")
    from settings_modules.actions import list_registered_actions

    names = set(list_registered_actions())
    # Interne Aktionen (internal:update_check …) stehen im Backend selbst.
    backend = open(INTERNAL, encoding="utf-8").read()
    names |= set(re.findall(r'action\s*==\s*"(internal:[a-z0-9_]+)"', backend))
    return names


def load_catalog_entries():
    if os.path.exists(CATALOG):
        with open(CATALOG, encoding="utf-8") as fh:
            return json.load(fh)["entries"]
    settings_dir = os.path.join(REPO, "experience", "settings")
    if settings_dir not in sys.path:
        sys.path.insert(0, settings_dir)
    import catalog as settings_catalog
    return settings_catalog.build()["entries"]


def main():
    entries = load_catalog_entries()
    known = handled_actions()
    # `internal:*` läuft in der App (window.py → backend.update_check), nicht im
    # Dispatcher — das ist kein toter Knopf.
    missing = [e["id"] for e in entries
               if e["id"] not in known and not e["id"].startswith("internal:")]
    print(f"Katalog: {len(entries)} Aktionen · Dispatcher kennt {len(known)}")
    if missing:
        print(f"\nOHNE BACKEND-ZWECK ({len(missing)}) — tote Knöpfe:")
        for action in missing:
            domain = next(e["domain"] for e in entries if e["id"] == action)
            print(f"  ✗ {action:34s} {domain}")
    else:
        print("✓ Jede Katalog-Aktion hat einen Backend-Zweig")
    return 1 if missing else 0


if __name__ == "__main__":
    sys.exit(main())
