#!/usr/bin/env python3
"""Ratchet gegen hartkodierte deutsche Nutzertexte in Rust-Quellen.

Zählt String-Literale mit deutschen Sonderzeichen (ä ö ü ß) pro Datei und
vergleicht das mit der Baseline (i18n_baseline.json). Ein Anstieg über die
Baseline ist ein Fehler; ein Rückgang wird als Fortschritt gemeldet - dann
Baseline mit --update senken.

Sprache bleibt Daten: Der Lint kennt keine Wörter, nur Zeichen. Nutzertexte
gehören nach configs/balo/i18n/<sprache>.json und werden über t()/t_args()
aus src/i18n.rs bezogen.

Aufruf:
    python3 scripts/quality/i18n_lint.py            # prüfen (Gate)
    python3 scripts/quality/i18n_lint.py --update   # Baseline neu schreiben
"""

import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SRC = ROOT / "system/llm-agent/orchestrator/src"
BASELINE = Path(__file__).resolve().parent / "i18n_baseline.json"

LITERAL = re.compile(r'"((?:[^"\\]|\\.)*)"')
GERMAN_CHARS = set("äöüßÄÖÜ")


def count_file(path: Path) -> int:
    """Deutsche String-Literale einer Datei (Kommentare werden ignoriert)."""
    count = 0
    for line in path.read_text(errors="replace").splitlines():
        code = line.split("//", 1)[0]
        for match in LITERAL.finditer(code):
            if GERMAN_CHARS & set(match.group(1)):
                count += 1
    return count


def main() -> int:
    update = "--update" in sys.argv

    current: dict[str, int] = {}
    for path in sorted(SRC.rglob("*.rs")):
        count = count_file(path)
        if count:
            current[str(path.relative_to(ROOT))] = count

    if update:
        BASELINE.write_text(json.dumps(current, indent=2, ensure_ascii=False) + "\n")
        print(
            f"i18n-Baseline aktualisiert: {sum(current.values())} Literale "
            f"in {len(current)} Dateien"
        )
        return 0

    baseline = json.loads(BASELINE.read_text()) if BASELINE.exists() else {}

    failures = [
        f"{file}: {count} > Baseline {baseline.get(file, 0)}"
        for file, count in sorted(current.items())
        if count > baseline.get(file, 0)
    ]
    if failures:
        print("i18n-Ratchet: neue hartkodierte deutsche Literale gefunden:")
        for failure in failures:
            print("  ✗", failure)
        print("Texte nach configs/balo/i18n/*.json auslagern und t()/t_args() verwenden.")
        return 1

    total = sum(current.values())
    base_total = sum(baseline.values())
    print(f"i18n-Ratchet ok: {total} deutsche Literale (Baseline {base_total})")
    if total < base_total:
        print("  ↳ Fortschritt! Baseline mit --update senken.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
