#!/usr/bin/env python3
"""Katalog-Gate — verhindert stilles Veralten des Aktions-Katalogs (ADR-0010).

Prüft in einem Lauf:
  1. Jede Aktion, die eine UI-Zeile aufruft, existiert im Katalog.
  2. Jede Aktion hat talent, domain, tier, zone, phrases.
  3. tier ∈ {live, session, generation} · zone ∈ {green, yellow, red, black}.
  4. Keine Domäne überschreitet die Prompt-Grenze (8 Aktionen).
  5. catalog_meta.json enthält keine Geister-Einträge (Tippfehler, gelöschte Aktionen).

Exit 0 = Katalog ist gültig, Exit 1 = Verstoß (mit Begründung).

Aufruf:
    python3 scripts/check_catalog.py
    python3 scripts/check_catalog.py --quiet     # nur bei Fehler Ausgabe
"""

import argparse
import os
import subprocess
import sys

REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
GENERATOR = os.path.join(REPO, "experience", "settings", "catalog.py")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--quiet", action="store_true")
    args = parser.parse_args()

    if not os.path.exists(GENERATOR):
        print(f"FEHLER: Generator fehlt: {GENERATOR}", file=sys.stderr)
        return 1

    result = subprocess.run(
        [sys.executable, GENERATOR, "--check"],
        capture_output=True, text=True, cwd=REPO,
    )
    output = (result.stdout + result.stderr).strip()

    if result.returncode == 0:
        if not args.quiet:
            print(output)
        return 0

    print("KATALOG-GATE FEHLGESCHLAGEN", file=sys.stderr)
    print(output, file=sys.stderr)
    return 1


if __name__ == "__main__":
    sys.exit(main())
