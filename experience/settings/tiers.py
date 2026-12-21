"""Takt je Aktion (ADR-0012) — was sofort gilt, was eine Generation baut.

Warum das in der UI gebraucht wird
    Eine Einstellung, die 20–120 s und einen Neubau kostet, darf nicht wie ein
    Schalter aussehen, der sofort wirkt. Und was die schwarze Zone berührt
    (Secrets), darf die App überhaupt nicht schreiben. Diese Datei liest den
    generierten Katalog und beantwortet beide Fragen — eine Quelle, keine
    zweite Liste, die auseinanderläuft.

    live        ≤ 50 ms          → sofort, ohne Rückfrage
    session     0,2–2 s          → sofort, mit Toast
    generation  20–120 s         → Rückfrage „Übernehmen", dann Neubau
    zone black  Secrets          → verweigert
"""

from __future__ import annotations

import json
import os

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(os.path.dirname(HERE))
CATALOG = os.path.join(REPO, "state", "generated", "catalog.json")

_cache = {"mtime": 0.0, "entries": {}}


def _load():
    """Katalog laden; bei Änderung neu (die App läuft lange)."""
    try:
        mtime = os.path.getmtime(CATALOG)
    except OSError:
        return {}
    if mtime != _cache["mtime"]:
        try:
            with open(CATALOG, encoding="utf-8") as handle:
                data = json.load(handle)
            _cache["entries"] = {entry["id"]: entry for entry in data.get("entries", [])}
            _cache["mtime"] = mtime
        except (OSError, ValueError):
            return {}
    return _cache["entries"]


def describe(action):
    """{tier, zone, title, executor} einer Aktion — oder None, wenn unbekannt."""
    entry = _load().get(action)
    if not entry:
        return None
    return {
        "tier": entry.get("tier", "session"),
        "zone": entry.get("zone", "green"),
        "title": (entry.get("title") or {}).get("de") or action,
        "executor": entry.get("executor", "backend"),
        "warning": entry.get("warning") or {},
    }


def needs_confirmation(action):
    """Rückfrage vor dem Ausführen.

    Zwei Gründe: eine Generation kostet 20–120 s — und alles in der roten Zone
    ist schwer rückholbar (`ledger_rollback` verwirft unversionierte Änderungen,
    `rollback_generation` wechselt die Systemgeneration).
    """
    info = describe(action)
    if not info:
        return False
    return info["tier"] == "generation" or info["zone"] == "red"


def is_forbidden(action):
    """Schwarze Zone: Secrets werden von der App nie geschrieben."""
    info = describe(action)
    return bool(info and info["zone"] == "black")


