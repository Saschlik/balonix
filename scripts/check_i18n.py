#!/usr/bin/env python3
"""
i18n-Parity-Gate für Settings 2.0 (en ↔ de).

Prüft in BEIDE Richtungen (fehlend und überzählig), vergleicht Platzhalter
und warnt bei Längen-Drift. Ein fehlender Key ist ein Fehler, kein stiller
englischer Fallback — genau das war das Problem der alten tr("Open","Öffnen")-
Lösung.

Exit 0 = grün, Exit 1 = Befund.
"""

import json
import re
import sys
from pathlib import Path

I18N = Path(__file__).resolve().parent.parent / "experience" / "settings" / "i18n"
PLACEHOLDER = re.compile(r"\{[a-zA-Z0-9_]+\}")
DRIFT_WARN = 1.45  # Deutsch darf ~30 % länger sein; ab +45 % warnen


def load(code: str) -> dict:
    path = I18N / f"{code}.json"
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except Exception as exc:
        print(f"FAIL  {path}: {exc}")
        sys.exit(1)


def main() -> int:
    en, de = load("en"), load("de")
    problems, warnings = [], []

    for key in sorted(set(en) - set(de)):
        problems.append(f"missing in de: {key}")
    for key in sorted(set(de) - set(en)):
        problems.append(f"extra in de:   {key}")

    for key in sorted(set(en) & set(de)):
        a, b = PLACEHOLDER.findall(en[key]), PLACEHOLDER.findall(de[key])
        if a != b:
            problems.append(f"placeholder mismatch: {key}  en={a} de={b}")
        if len(en[key]) >= 18 and len(de[key]) / max(1, len(en[key])) > DRIFT_WARN:
            warnings.append(f"long (de) {key}: {len(de[key])} vs {len(en[key])}")

    print(f"keys: en={len(en)} de={len(de)}")
    for line in problems:
        print(f"FAIL  {line}")
    for line in warnings:
        print(f"WARN  {line}")

    if problems:
        print(f"\n{len(problems)} problem(s) — Exit 1")
        return 1
    print(f"\nOK — {len(en)} keys, keine Abweichung")
    return 0


if __name__ == "__main__":
    sys.exit(main())
