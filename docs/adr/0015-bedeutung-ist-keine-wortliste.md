# ADR-0015: Bedeutung ist keine Wortliste — Vollständigkeitsregel statt Stichwörter

**Status**: ✅ Accepted (Regel R1–R5 umgesetzt in `c986b47`…diesem Commit) · **Date**: 2026-11-11 · **Author**: Sascha (with Hermes)
**Löst auf:** Widerspruch zwischen `AGENTS.md` §11.3 („niemals Wortlisten") und dem realen Router, der
Verneinungen ausführte, weil Stichwörter keine Polarität kennen.

---

## Context

### Das gemessene Problem

Der Korpus `system/llm-agent/bench/utterances.jsonl` (507 gesäte Äußerungen, `SEED = 20261111`,
Kategorien `exact`/`typo`/`filler`/`negation`/`question`) wurde gegen die **echte** lexikalische Stufe
(`balo_engine/intent.py`) gemessen. Vorher:

| Kategorie | n | Treffer | Fehlgriff |
|---|---:|---:|---:|
| `exact` (Katalogwortlaut) | 83 | 94 % | 0 |
| `typo` (ein Buchstabendreher) | 157 | 61 % | 0 |
| `filler` (Füllwörter + Tippfehler) | 85 | 62 % | 0 |
| **`negation`** | **170** | **6 %** | **160** |
| `question` | 12 | 42 % | 7 |

**160 von 170 verneinten Anweisungen lösten eine Aktion aus** — zum Beispiel:

```
"mach ordner überwachen nicht"        → ai_add_index_folder   (conf 0.989)
"ich will nicht, dass du ordner überwachen" → ai_add_index_folder
"ordner entfernen bitte nicht"        → ai_remove_index_folder (conf 0.986)
```

Der Mensch verbietet etwas, der Router tut es. Das ist kein Genauigkeitsproblem, das ist ein
Kategorienfehler.

### Warum es passiert (vier Ursachen, alle strukturell)

1. **Teilmenge statt Ganzes.** `_rank` prüft `count >= len(phrase_words)` — nur ob die Wörter der
   *Phrase* im Satz vorkommen. Zusätzliche Wörter („nicht") sind unsichtbar. **Stichwörter sind eine
   Tasche, Sprache ist Komposition.**
2. **Keine Ablehnungsklasse.** Der Router kann „keine Aktion" nur sagen, wenn *gar keine* Phrase
   passt. Es gibt kein „verstanden, aber es ist keine Anweisung". Also bildet jede Eingabe auf die
   nächstliegende Aktion ab.
3. **Schiedsrichter ohne Veto.** `match.enhance()` greift nur „im Zweifel" (`match.py:201`). Ein
   selbstsicheres Stichwort (conf 1.0) wird nie hinterfragt — und der Fehlgriff ist immer selbstsicher.
   Eine zusätzliche semantische Stufe rettet das **prinzipiell** nicht.
4. **Gebrochene Normalisierung.** `normalize()` faltet NFKD (`ü→u`), die Tabellen waren aber mit
   `ue`/`oe`/`ae` *und* mit Umlaut geschrieben. **Beide** Schreibweisen trafen nie zu: `fur` blieb 20×
   unerkannt. Das ist die Ironie der Wortliste — sie scheitert schon an sich selbst.

Zusätzlich: `normalize()` **löschte das Fragezeichen** und warf „was"/„wie" als Füllwörter weg. Damit
wurde aus „wie laut ist der ton" ein Befehl.

---

## Decision

**Fünf Regeln. Keine davon ist eine Liste von Schreibweisen.**

### R1 — Offene Klasse wird interpretiert, nie gelistet

Inhaltswörter, Tippfehler, Slang, Mischsprache: unendlich viele Schreibweisen. Sie gehören **nicht**
in den Code. Bei 26⁴ = 456.976 Strings für ein vierbuchstabiges Wort ist das Aufzählen von Varianten
kein Weg, sondern eine Illusion. Interpretation passiert in `match`/`planner`/`llm`.

### R2 — Geschlossene Klasse ist Grammatik, nicht Vokabular

Polarität (`nicht`, `kein`, `ohne`), Fragewörter (`was`, `wie`, `warum` …), Füllwörter und
Konjunktionen sind eine **endliche, sprachlich begründete Klasse**. Sie zu benennen ist Grammatik,
nicht Raten. Sie wächst nicht mit dem Fehlerraum, und sie wird nirgends für Schreibweisen-Varianten
aufgebohrt.

### R3 — Vollständigkeitsregel

> **Eine Aktion darf nur ausgeführt werden, wenn jedes Wort des Satzes erklärt ist:**
> im Treffer, im Vokabular des Katalogs für diese Aktion, neutral (Füllwort/Generikum/Zahl)
> oder erkennbar verschrieben.

Ist ein Wort unerklärt, wird **nicht** gehandelt: `id = null`, `requires = "interpretation"`, der
Kandidat bleibt als `hint` erhalten. Die Entscheidung geht an die Interpretation. Unbekannt ⇒
eskalieren, **niemals raten**.

Diese Regel fängt Verneinung, Bedingungen und fremde Nebensätze, ohne einen davon aufzuzählen — sie
kann also nicht mit dem Fehlerraum wachsen.

### R4 — Eine Faltung, eine Wahrheit

Texte und Worttabellen werden mit **derselben** Funktion gefaltet (`_fold_word`). Eine Tabelle darf
schreiben, was sie will; verglichen wird immer die kanonische Form. Damit kann der Fehler aus
Ursache 4 nicht wiederkommen.

### R5 — Die semantische Stufe entscheidet keine eskalierte Anfrage

`match.enhance()` prüft `requires`. Eine eskalierte Anfrage darf angereichert, aber **nicht** in eine
Aktion verwandelt werden. Sonst würde die Semantik aus einer Verneinung wieder den verbotenen Befehl
machen (die Kandidaten sind ja Aktionen).

---

## Consequences

**Gemessen nach der Umstellung** (`docs/benchmarks/intent-accuracy.md`):

| Kategorie | n | Treffer | eskaliert | Fehlgriff |
|---|---:|---:|---:|---:|
| `exact` | 83 | 93 % | 2 | 0 |
| `typo` | 157 | 58 % | 13 | 0 |
| `filler` | 85 | 61 % | 5 | 0 |
| **`negation`** | **170** | 1 % | **168** | **0** |
| `question` | 12 | 0 % | 10 | 2 |

- **Verneinung: 160 → 0 Fehlgriffe.** Der Rest eskaliert.
- **Saubere Eingabe bleibt schnell**: von 83 wörtlichen Katalogformulierungen eskalieren 2; p50 ≈ 0,04 ms.
- Der Router-eigene Fixture-Bench stieg von 28/43 auf **34/43** Treffer@1 (Treffer@3 unverändert 43/43).
- **Preis, ehrlich:** 198 von 507 Äußerungen (39 %) gehen an die Interpretation. Der Korpus ist
  absichtlich adversarial (Tippfehler, Verneinung, Fragen) — im Alltag sind es 2 von 83.
- **Eskalation ist kein Fehler**, sondern ein Hand-off. Sie kostet Latenz, nicht Korrektheit — und
  laut ADR-0006 ist die semantische Stufe bei p50 ≈ 14 ms weit unter der Wahrnehmungsschwelle.

### Bekannte Grenzen (nicht versteckt)

1. **Umgestellte Fragen** („ist das wlan an oder aus") werden nicht erkannt: kein `?`, kein Fragewort.
   Eine Fragewort-Heuristik greift hier nicht — dafür bräuchte es echte Syntax. *Folge:* 2 Fehlgriffe
   in `question`. Bekannt, nicht behoben.
2. **Polarität in Eigennamen**: „mach **nicht stören** nicht" ist für ein Stichwort-plus-Grammatik-System
   nicht auflösbar. Eskaliert korrekt.
3. **Die Modellspalte des Scoreboards ist ungemessen** (kein Endpunkt aktiv). Der Report schreibt das
   ausdrücklich hin; die Zeile wird gefüllt, sobald `BALONIX_EMBED_URL` erreichbar ist.

---

## Migrationsplan

1. [x] **Vollständigkeitsregel + Grammatikklassen** in `balo_engine/intent.py` (R2, R3).
2. [x] **Faltung vereinheitlicht** (`_fold_word`, R4).
3. [x] **`enhance()` respektiert Eskalation** (`match.py`, R5).
4. [x] **Scoreboard + Korpus + Report** (`scripts/bench/`, `docs/benchmarks/intent-accuracy.md`).
5. [ ] **Typgrenze in Rust.** Talente nehmen `AppIntent` statt `&str` (`execute_app_control(args: &str)`
   → `execute_app_control(intent: &AppIntent)`). Solange Sprache als `&str` in die Talente fließt, wird
   jeder neue Agent wieder parsen und wieder listen — dann ist die nächste Wortliste nur eine Frage der
   Zeit. Siehe ADR-0014.
6. [ ] **`route.rs`** ruft `classify_nightlight` statt eigener Nachtlicht-Wortliste (Duplikat).
7. [ ] **Modellzeile messen** und in den Report schreiben.

## Was wir ausdrücklich nicht tun

- Keine Tippfehler-Aliase im Router oder im Sicherheits-Gate.
- Keine neue Formulierungsliste, wenn ein Fehlgriff auftaucht — erst prüfen, ob R3 ihn strukturell fängt.
- Keine Aktion ohne vollständig erklärten Satz.
