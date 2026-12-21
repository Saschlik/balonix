#!/usr/bin/env python3
"""Scoreboard: wo versagt die Wortliste bei menschlicher Sprache?

Misst die echte Stufe des Produkts (`intent.Reflex`), keinen Strohmann.
Korpus: siehe scripts/bench/make_corpus.py (gesät, reproduzierbar).
"""

import json
import os
import sys
import time

REPO = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
ENGINE = os.path.join(REPO, "system/llm-agent/balo_engine")
CORPUS = os.path.join(REPO, "system/llm-agent/bench/utterances.jsonl")

KINDS = ("exact", "typo", "filler", "negation", "question")
CONFIDENT = 1.0

sys.path.insert(0, ENGINE)
from intent import Reflex  # noqa: E402


def pct(values, q):
    if not values:
        return 0.0
    ordered = sorted(values)
    return ordered[min(len(ordered) - 1, int(len(ordered) * q))]


def main():
    with open(CORPUS, encoding="utf-8") as fh:
        rows = [json.loads(line) for line in fh if line.strip()]

    reflex = Reflex()
    stats = {k: {"n": 0, "ok": 0, "esc": 0, "false": 0, "cw": 0, "lat": []} for k in KINDS}

    for row in rows:
        text, expect, kind = row["text"], row.get("expect"), row["kind"]
        reflex._cache.clear()
        start = time.perf_counter()
        res = reflex.resolve(text)
        stats[kind]["lat"].append((time.perf_counter() - start) * 1000.0)

        s = stats[kind]
        s["n"] += 1
        got = res.get("id")
        ambiguous = bool(res.get("ambiguous"))
        escalated = res.get("requires") == "interpretation"
        confident = got is not None and not ambiguous and float(res.get("confidence") or 0) >= CONFIDENT

        if expect:
            if got == expect:
                s["ok"] += 1
            elif escalated:
                s["esc"] += 1        # Hand-off an die Interpretation: kein Fehler
            elif confident:
                s["cw"] += 1
        elif escalated or ambiguous:
            s["esc"] += 1 if escalated else 0
            if not escalated:
                s["ok"] += 1
        elif got is None:
            s["ok"] += 1
        else:
            s["false"] += 1
            if confident:
                s["cw"] += 1

    print(f"{'Kategorie':12s} {'n':>4s} {'Treffer':>8s} {'eskaliert':>10s} {'Fehlgriff':>10s} {'selbsts. falsch':>16s} {'p50':>9s}")
    for kind in KINDS:
        s = stats[kind]
        print(f"{kind:12s} {s['n']:4d} {100.0 * s['ok'] / s['n']:7.0f}% {s['esc']:10d} "
              f"{s['false']:10d} {s['cw']:16d} {pct(s['lat'], 0.5):8.3f}ms")

    total_n = sum(s["n"] for s in stats.values())
    total_ok = sum(s["ok"] for s in stats.values())
    total_esc = sum(s["esc"] for s in stats.values())
    total_false = sum(s["false"] for s in stats.values())
    total_cw = sum(s["cw"] for s in stats.values())
    print(f"{'gesamt':12s} {total_n:4d} {100.0 * total_ok / total_n:7.0f}% {total_esc:10d} "
          f"{total_false:10d} {total_cw:16d}")

    if "--check-only" not in sys.argv:
        write_report(rows, stats, total_n, total_ok, total_esc, total_false, total_cw)

    # ── Regressionsschwelle ─────────────────────────────────────────────────
    # Das ist kein Bericht, sondern eine Prüfung: ein Fehlgriff auf einer
    # verneinten Anweisung ist ein Sicherheitsfehler, keine Kennzahl.
    failures = []
    if stats["negation"]["false"] > 0:
        failures.append(
            f"negation: {stats['negation']['false']} Aktionen trotz Verneinung"
        )
    exact_pct = 100.0 * stats["exact"]["ok"] / (stats["exact"]["n"] or 1)
    if exact_pct < 85.0:
        failures.append(f"exact: nur {exact_pct:.0f} % (Schwelle 85 %)")

    if failures:
        for failure in failures:
            print(f"FEHLER: {failure}", file=sys.stderr)
        return 1
    print("Scoreboard-Schwellen erfüllt (negation = 0 Fehlgriffe, exact >= 85 %)")
    return 0


def write_report(rows, stats, total_n, total_ok, total_esc, total_false, total_cw):
    """Schreibt den Report ins Repo — die Zahl muss für Agenten sichtbar sein."""
    import datetime
    import subprocess

    out_dir = os.path.join(REPO, "docs/benchmarks")
    os.makedirs(out_dir, exist_ok=True)

    try:
        sha = subprocess.check_output(
            ["git", "-C", REPO, "rev-parse", "--short", "HEAD"], text=True
        ).strip()
    except Exception:
        sha = "unbekannt"

    now = datetime.datetime.now().astimezone().isoformat(timespec="seconds")
    ok_pct = 100.0 * total_ok / (total_n or 1)

    lines = [
        "# Intent-Genauigkeit: Wortliste gegen menschliche Sprache",
        "",
        f"**Gemessen**: {now} · Commit `{sha}` · Korpus `{len(rows)}` Äußerungen",
        "**Stufe**: `reflex` — die lexikalische Stufe des Routers (`balo_engine/intent.py`)",
        "",
        "Reproduzieren:",
        "",
        "```bash",
        "python3 scripts/bench/make_corpus.py   # Korpus (gesät, SEED=20261111)",
        "python3 scripts/bench/scoreboard.py    # messen + diesen Report schreiben",
        "```",
        "",
        "Drei Zahlen, drei Bedeutungen:",
        "",
        "| Spalte | Bedeutung |",
        "|---|---|",
        "| Treffer | Die gemeinte Aktion wurde gefunden. |",
        "| eskaliert | Keine Aktion; der Satz ist nicht vollständig verstanden und "
        "geht an die Interpretation. **Kein Fehler** — ein Hand-off. |",
        "| Fehlgriff | Eine Aktion wurde ausgeführt, obwohl keine gewollt war "
        "(Verneinung, Zustandsfrage). **Das ist die Sicherheitszahl.** |",
        "| selbstsicher falsch | Falsch mit `confidence == 1.0` — von der semantischen "
        "Stufe prinzipiell nicht korrigierbar, weil `match.enhance()` nur im Zweifel greift. |",
        "",
        "## Tabelle",
        "",
        "| Kategorie | n | Treffer | eskaliert | Fehlgriff | selbstsicher falsch | p50 |",
        "|---|---:|---:|---:|---:|---:|---:|",
    ]

    for kind in KINDS:
        s = stats[kind]
        lines.append(
            "| `{}` | {} | {:.0f} % | {} | {} | {} | {:.3f} ms |".format(
                kind,
                s["n"],
                100.0 * s["ok"] / (s["n"] or 1),
                s["esc"],
                s["false"],
                s["cw"],
                pct(s["lat"], 0.5),
            )
        )

    lines += [
        f"| **gesamt** | **{total_n}** | **{ok_pct:.0f} %** | **{total_esc}** | "
        f"**{total_false}** | **{total_cw}** | – |",
        "",
        "## Was die Zahlen sagen",
        "",
        f"- `negation`: **{stats['negation']['false']} von {stats['negation']['n']}** verneinten "
        "Anweisungen lösen noch eine Aktion aus.",
        f"- `exact`: {100.0 * stats['exact']['ok'] / (stats['exact']['n'] or 1):.0f} % — "
        "selbst wörtliche Katalogformulierungen treffen nicht alle.",
        f"- `typo`: {100.0 * stats['typo']['ok'] / (stats['typo']['n'] or 1):.0f} % — "
        "bei menschlichen Tippfehlern fällt die Trefferquote.",
        "",
        "Wer diese Datei liest, soll daraus keine Wortliste ableiten. Der Punkt ist",
        "umgekehrt: eine Liste kann den Raum der Schreibweisen nicht abdecken — deshalb",
        "muss Bedeutung interpretiert und jeder unverstandene Satz eskaliert werden.",
        "",
        "Siehe `docs/adr/0015-bedeutung-ist-keine-wortliste.md`.",
        "",
    ]

    path = os.path.join(out_dir, "intent-accuracy.md")
    with open(path, "w", encoding="utf-8") as fh:
        fh.write("\n".join(lines))
    print(f"\nReport: {path}")


if __name__ == "__main__":
    sys.exit(main())
