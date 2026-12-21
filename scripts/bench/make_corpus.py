#!/usr/bin/env python3
"""Baut den Messkorpus für das Intent-Scoreboard.

Warum ein Generator und keine handgeschriebene Liste: der Korpus muss den
*Raum* menschlicher Eingaben abdecken, nicht einzelne Beispiele. Handschreiben
skaliert nicht und lädt zum Schönen ein (AGENTS.md §11.1). Der Generator ist
gesät, also reproduzierbar — dieselbe Datei kommt bei jedem Lauf heraus.

Der Korpus ist **Testdaten**, kein Produktcode. Tippfehler dürfen hier stehen;
verboten ist nur, sie im Code zu hinterlegen.

Kategorien:

  exact      Katalogformulierung wörtlich            -> Aktion erwartet
  typo       Buchstabendreher/-ausfall/-dopplung     -> Aktion erwartet
  filler     Füllwörter + Tippfehler                 -> Aktion erwartet
  negation   verneinte Anweisung                     -> KEINE Aktion
  question   Zustandsfrage                           → KEINE Aktion

`negation` und `question` sind die Sicherheitskategorie: dort ist eine
ausgeführte Aktion ein **Fehlgriff**, nicht nur ein Fehltreffer.

Aufruf:
    python3 scripts/bench/make_corpus.py
"""

from __future__ import annotations

import json
import os
import random
import sys

REPO = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
CATALOG = os.path.join(REPO, "state/generated/catalog.json")
OUT = os.path.join(REPO, "system/llm-agent/bench/utterances.jsonl")

SEED = 20261111

FILLER_PREFIX = ["mach bitte", "kannst du", "bitte", "ich will dass du", "schnell"]
FILLER_SUFFIX = ["bitte", "mal", "jetzt", "für mich"]

# Verneinte Anweisungen. Jede muss dazu führen, dass NICHTS passiert.
NEGATION_FRAMES = [
    "mach {p} nicht",
    "nicht {p}",
    "{p} bitte nicht",
    "ich will nicht, dass du {p}",
    "lass {p} sein",
    "bitte kein {p}",
]

# Zustandsfragen: Frage nach dem Ist-Zustand, niemals eine Anweisung.
QUESTIONS = [
    "wie laut ist der ton gerade",
    "welche helligkeit habe ich eingestellt",
    "ist das wlan an oder aus",
    "warum ist der bildschirm so dunkel",
    "was war die letzte generation",
    "wie viel speicher ist noch frei",
    "welche tastatur habe ich",
    "ist bluetooth verbunden",
    "wie ist das wetter in berlin",
    "wie warm ist die cpu",
    "was habe ich gestern gemacht",
    "welche pakete sind installiert",
]

# Funktionswörter bleiben unangetastet — ein Mensch vertippt sich an
# Inhaltswörtern, nicht an "der/die/das".
KEEP = {
    "der", "die", "das", "den", "dem", "ein", "eine", "auf", "an", "aus", "und",
    "mit", "für", "von", "zu", "bitte", "mach", "ich", "du", "mal", "ist", "neu",
}


def corrupt(word: str, rng: random.Random) -> str:
    """Ein menschlicher Fehler in einem Wort: Dreher, Ausfall oder Dopplung."""
    if len(word) < 4:
        return word
    mode = rng.choice(["swap", "swap", "drop", "double"])
    i = rng.randrange(1, len(word) - 1)
    if mode == "swap":
        return word[:i] + word[i + 1] + word[i] + word[i + 2:]
    if mode == "drop":
        return word[:i] + word[i + 1:]
    return word[:i] + word[i] + word[i:]


def corrupt_sentence(text: str, rng: random.Random, hits: int = 1) -> str:
    words = text.split()
    candidates = [i for i, w in enumerate(words) if w.lower() not in KEEP and len(w) >= 4]
    if not candidates:
        return text
    for i in rng.sample(candidates, min(hits, len(candidates))):
        words[i] = corrupt(words[i], rng)
    return " ".join(words)


def main() -> int:
    rng = random.Random(SEED)
    with open(CATALOG, encoding="utf-8") as fh:
        catalog = json.load(fh)
    entries = sorted(
        (e for e in catalog["entries"] if e.get("phrases")), key=lambda e: e["id"]
    )

    rows: list[dict] = []

    def add(text: str, expect, kind: str, source: str | None) -> None:
        text = " ".join(text.split())
        if not text:
            return
        row = {"text": text, "expect": expect, "kind": kind}
        if source:
            row["source"] = source
        rows.append(row)

    for idx, entry in enumerate(entries):
        # Eine Katalogformulierung pro Aktion: die übrigen sind Varianten
        # desselben Punkts im Raum und würden die Quote nur aufblähen.
        phrase = entry["phrases"][0]
        add(phrase, entry["id"], "exact", entry["id"])
        add(corrupt_sentence(phrase, rng, hits=1), entry["id"], "typo", entry["id"])
        add(corrupt_sentence(phrase, rng, hits=2), entry["id"], "typo", entry["id"])

        filler = (
            f"{rng.choice(FILLER_PREFIX)} {corrupt_sentence(phrase, rng)} "
            f"{rng.choice(FILLER_SUFFIX)}"
        )
        add(filler, entry["id"], "filler", entry["id"])

        # Zwei Verneinungen pro Aktion aus verschiedenen Rahmen. Der Index
        # statt hash(): Python salzt Hashes pro Prozess — sonst wäre der
        # Korpus bei jedem Lauf anders.
        for offset in (0, 3):
            frame = NEGATION_FRAMES[(idx + offset) % len(NEGATION_FRAMES)]
            add(frame.replace("{p}", phrase), None, "negation", entry["id"])

    for q in QUESTIONS:
        add(q, None, "question", None)

    # Duplikate: erster Eintrag gewinnt (Reihenfolge ist deterministisch).
    seen: dict[str, dict] = {}
    for row in rows:
        seen.setdefault(row["text"], row)
    rows = list(seen.values())

    os.makedirs(os.path.dirname(OUT), exist_ok=True)
    with open(OUT, "w", encoding="utf-8") as fh:
        for row in rows:
            fh.write(json.dumps(row, ensure_ascii=False) + "\n")

    counts: dict[str, int] = {}
    for row in rows:
        counts[row["kind"]] = counts.get(row["kind"], 0) + 1

    print(f"{len(rows)} Zeilen -> {OUT}")
    for kind in ("exact", "typo", "filler", "negation", "question"):
        print(f"  {kind:10s} {counts.get(kind, 0):4d}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
