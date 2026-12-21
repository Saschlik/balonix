# Engineering Rules — der bindende Teil

> **Warum diese Datei existiert.** [`AGENTS.md`](../AGENTS.md) ist der Arbeitsvertrag in Prosa (mit mehreren „NIEMALS“-Regeln).
> Er wird zu Beginn einer Sitzung gelesen und gerät bei langen Läufen leicht aus dem Aufmerksamkeitsfenster.
> Genau deshalb wurden §11.1 und §11.3 in drei Tagen **neunmal** verletzt — nicht aus Böswilligkeit,
> sondern weil eine Regel ohne Prüfung eine Bitte ist.
>
> Hier steht jede Regel **einmal, mit Nummer und mit dem Ding, das sie durchsetzt**. Ein Verstoß ist
> damit zitierbar (`R-04`) und prüfbar (Gate/Metrik), nicht diskutierbar.

## Der Unterschied, auf den es ankommt

| | Prosa-Regel | Mechanische Regel |
|---|---|---|
| Form | „Baue niemals Wortlisten" | `ratchet.py --check` zählt die Listeneinträge |
| Wirkt | wenn gelesen und erinnert | bei **jedem** Commit |
| Verstoß | fällt niemandem auf | Gate ist rot |
| Kosten des falschen Wegs | 30 Sekunden (Wort hinzufügen) | 30 Sekunden + roter Commit + Baseline-Änderung mit Begründung |

**Eine Regel, die man umgehen kann, ohne dass etwas rot wird, wird umgangen.** Nicht aus Absicht —
weil der billige Weg gewinnt, wenn niemand die Rechnung stellt.

---

## Die Regeln

### R-01 — Eine Frage, eine Funktion
**Regel:** Jede Sicherheitsfrage wird an genau einer Stelle beantwortet (`is_protected_app_id`).
Keine parallelen inline-Kopien derselben Prüfung in anderen Zweigen.
**Warum:** Drei Kopien derselben Logik driften auseinander; eine davon wird beim nächsten Fix vergessen.
**Durchgesetzt durch:** Review + `cargo clippy -D warnings`. **Tiefe:** `docs/adr/0014-app-schutz-ueber-app-id.md`

### R-02 — Identität deterministisch, Absicht semantisch
**Regel:** Das Sicherheits-Gate bekommt **keine** Tippfehler-Aliase, keine Slang-Listen, keine
Satzzeichen-Tabellen für Nutzerformulierungen. Unklare Sprache ist Aufgabe von `match`/`planner`/`llm`.
**Warum:** Wortlisten in der Schutzschicht geben *falsche* Sicherheit und wachsen unbegrenzt.
**Durchgesetzt durch:** `R-04`-Metrik + ADR-0014 Review. **Tiefe:** ADR-0014 R2

### R-03 — Schutzliste ist Konfiguration
**Regel:** Eine neue geschützte Anwendung ist eine Nix-Option mit Review, kein Code-Patch.
**Warum:** Eine Code-Änderung wird als „kleiner Fix" durchgewinkt; eine Config-Änderung wird gelesen.
**Durchgesetzt durch:** `ratchet.py` Metrik `protected_app_entries` (darf nicht wachsen).
**Status:** Umgesetzt über `balonix.agent.protectedApps` in `system/llm-agent/runtime.nix` (`/etc/balonixos/protected-apps.json`; `PROTECTED_APPS` bleibt nur Notfall-Fallback).

### R-04 — Keine wachsenden Wortlisten
**Regel:** Die Zahl der String-Literale in `PROTECTED_APPS` und in den `AppVerb`-Alias-Tabellen
darf **nicht steigen**. Jede Erhöhung braucht eine bewusste Baseline-Änderung mit Begründung.
**Warum:** Genau das ist in `F-108`…`F-116` neunmal passiert — je ein Wort pro Vorfall.
**Durchgesetzt durch:** `scripts/quality/ratchet.py` → `protected_app_entries`, `app_verb_alias_literals`.

### R-05 — Tests haben keine Seiteneffekte
**Regel:** Kein Test startet, schließt oder beendet eine echte Anwendung. Prüfbar wird eine
Entscheidung nur über **reine Funktionen** (`AppVerb::parse`, `classify_nightlight`).
**Warum:** `test_f113` rief `execute_app_control("opne ghostty")` und öffnete bei jedem Lauf ein Terminal.
Deshalb war die Suite so gefährlich, dass sie aus dem Gate fliegen musste — und damit auch ihr Schutz.
**Durchgesetzt durch:** Metrik `side_effect_calls_in_tests` (darf nicht wachsen).
**Tiefe:** `scripts/quality/ratchet.py`, `scripts/gate-check.sh` (Kommentar §7)

### R-06 — Ein roter Lauf bleibt rot
**Regel:** Ein fehlgeschlagener Testlauf darf **niemals** als „übersprungen" oder „Warnung" gemeldet werden.
**Warum:** Genau so verschwand ein rotes Rust-Ergebnis in `dev-check.sh` (`⚠ Übersprungen`).
**Durchgesetzt durch:** `scripts/dev/dev-check.sh` + Gate (Fehlschlag = `FAILURES++`).

### R-07 — `#[ignore]` ist eine Schuld, keine Lösung
**Regel:** Die Zahl ignorierter Tests darf nicht steigen. Ein neuer Test wird nicht ignoriert,
sondern entweder rein gemacht oder als manuelles Szenario dokumentiert.
**Warum:** 13 von 141 Tests laufen nie automatisch — das Gate prüft also 9 % der Suite nicht.
**Durchgesetzt durch:** Metrik `ignored_tests`.

### R-08 — Testzahlen werden gezählt, nicht behauptet
**Regel:** Jede Erfolgsmeldung über Tests leitet die Zahl aus der Ausgabe ab
(`grep -oE '[0-9]+ passed'`). Keine handgeschriebenen Zahlen in Skripten.
**Warum:** „13 unit + golden intent tests" stand im Gate, real waren es 141.
**Durchgesetzt durch:** `scripts/gate-check.sh`, `scripts/dev/dev-check.sh`.

### R-09 — Format und Lint sind Pflicht, nicht Geschmack
**Regel:** `cargo fmt --check` und `cargo clippy --all-targets -- -D warnings` müssen grün sein,
bevor committet wird.
**Warum:** 421 Format-Diffs und 34 Lint-Befunde sammelten sich unbemerkt, weil niemand fragte.
**Durchgesetzt durch:** `.git/hooks/pre-commit`, `gate-check.sh`, `scripts/quality/dod.sh`.

### R-10 — Werkzeuge über den DevShell
**Regel:** `cargo`, `rustc`, `statix` liegen **nicht** im PATH. Immer
`nix develop ~/balonixOS --command cargo …`.
**Warum:** Ein nacktes `cargo test` scheitert mit „not found" — und ein Hook, der das als „übersprungen"
wertet, ist ein Loch statt eines Tors (siehe R-06).
**Durchgesetzt durch:** `dod.sh` und Gate kapseln den Aufruf in einer Funktion.

### R-11 — Zahlen, die nur in eine Richtung gehen
**Regel:** Die Ratchet-Metriken dürfen **sinken**, nie steigen. Sinkt eine Metrik, wird die Baseline
im **selben** Commit gesenkt.
**Warum:** Ohne Einbahnstraße ist jede Verbesserung eine Momentaufnahme, die der nächste Agent zurückdreht.
**Durchgesetzt durch:** `ratchet.py --check` (Regression = rot) / `--update` (nur absenken).
Die einzige Ausnahme läuft andersherum: `tests_total` darf nicht **fallen**.

### R-12 — Aufgabenbeschreibung trägt die Invariante
**Regel:** Ein Ticket nennt nicht nur das Symptom, sondern die Bedingung, unter der der Fix **nicht**
gelten darf. Beispiel F-116: „comm-Prüfung reparieren — **ohne** neue Einträge in `PROTECTED_APPS`."
**Warum:** Ein Ticket „mach dass der Test grün ist" erzeugt genau den lokalen Fix, der die Wortliste füttert.
Das war die Ursache der neun Commits, nicht Unachtsamkeit.
**Durchgesetzt durch:** diese Datei + `ratchet.py` (die Invariante ist die Metrik).

---

## Nachschlagen statt merken

```bash
python3 scripts/quality/ratchet.py --status   # alle 9 Metriken gegen Baseline
bash scripts/quality/dod.sh                   # Definition of Done in einem Befehl
bash scripts/gate-check.sh --push-hook        # das volle Tor (12 Prüfungen)
```

Wenn ein Gate rot ist: die Meldung nennt die Regel-ID. Diese Datei erklärt sie, ADRs erklären das Warum,
und `scripts/quality/dod.sh` bzw. `scripts/quality/ratchet.py --status` zeigen den genauen Prüfablauf.
