# Intent-Genauigkeit: Wortliste gegen menschliche Sprache

**Gemessen**: 2026-12-16T01:44:20+01:00 · Commit `1248371f` · Korpus `733` Äußerungen
**Stufe**: `reflex` — die lexikalische Stufe des Routers (`balo_engine/intent.py`)

Reproduzieren:

```bash
python3 scripts/bench/make_corpus.py   # Korpus (gesät, SEED=20261111)
python3 scripts/bench/scoreboard.py    # messen + diesen Report schreiben
```

Drei Zahlen, drei Bedeutungen:

| Spalte | Bedeutung |
|---|---|
| Treffer | Die gemeinte Aktion wurde gefunden. |
| eskaliert | Keine Aktion; der Satz ist nicht vollständig verstanden und geht an die Interpretation. **Kein Fehler** — ein Hand-off. |
| Fehlgriff | Eine Aktion wurde ausgeführt, obwohl keine gewollt war (Verneinung, Zustandsfrage). **Das ist die Sicherheitszahl.** |
| selbstsicher falsch | Falsch mit `confidence == 1.0` — von der semantischen Stufe prinzipiell nicht korrigierbar, weil `match.enhance()` nur im Zweifel greift. |

## Tabelle

| Kategorie | n | Treffer | eskaliert | Fehlgriff | selbstsicher falsch | p50 |
|---|---:|---:|---:|---:|---:|---:|
| `exact` | 118 | 89 % | 2 | 0 | 0 | 0.036 ms |
| `typo` | 229 | 51 % | 27 | 0 | 13 | 1.554 ms |
| `filler` | 126 | 48 % | 14 | 0 | 8 | 1.049 ms |
| `negation` | 248 | 1 % | 245 | 0 | 0 | 0.049 ms |
| `question` | 12 | 0 % | 10 | 2 | 0 | 0.063 ms |
| **gesamt** | **733** | **39 %** | **298** | **2** | **21** | – |

## Was die Zahlen sagen

- `negation`: **0 von 248** verneinten Anweisungen lösen noch eine Aktion aus.
- `exact`: 89 % — selbst wörtliche Katalogformulierungen treffen nicht alle.
- `typo`: 51 % — bei menschlichen Tippfehlern fällt die Trefferquote.

Wer diese Datei liest, soll daraus keine Wortliste ableiten. Der Punkt ist
umgekehrt: eine Liste kann den Raum der Schreibweisen nicht abdecken — deshalb
muss Bedeutung interpretiert und jeder unverstandene Satz eskaliert werden.

Siehe `docs/adr/0015-bedeutung-ist-keine-wortliste.md`.
