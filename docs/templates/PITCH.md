# Pitch-Vorlage — BalonixOS Architektur-Entscheidung

> Kopiere diesen Block in deinen Vorschlag und fülle **alle sieben Felder**.
> Fehlt ein Feld, geht der Pitch ohne Bewertung zurück.
> Prozess: `docs/guidelines/05-agent-collaboration.md` §8 · Entscheider: Weise (`w1:pM`) & Cheff (`w1:pK`)

---

## 1. Problem

Ein Satz. Was ist heute falsch oder fehlt — **ohne** die Lösung zu nennen.

> Beispiel: „Settings 2.0 zeigt `balonix.audio.surround.active` als aktiv, obwohl der Dienst wegen fehlendem HRIR-Pfad beim Start abricht.“

---

## 2. Ebenen

| Level | Betroffen? | Was genau (Dateien, Module, Optionen) |
|---|---|---|
| 0 — Secrets | nein/ja | |
| 1 — Platform | nein/ja | |
| 2 — System | nein/ja | |
| 3 — Experience | nein/ja | |

---

## 3. Optionen (mindestens zwei, jede mit ihrem ehrlichen Nachteil)

| # | Option | Vorteil | Nachteil |
|---|---|---|---|
| A | | | |
| B | | | |

Eine Einzeloption ist kein Pitch. „Es gibt keine Alternative" ist eine Behauptung, die
Evidenz braucht.

---

## 4. Evidenz

Kommandos **mit Ausgabe**, Zahlen, Store-Pfade, Latenzen. Keine Adjektive.

```
$ <kommando>
<ausgabe>
```

Gute Evidenz (aus echten Entscheidungen dieses Projekts):

| Behauptung | Ausreichender Beleg |
|---|---|
| „Der Baum baut" | `nix build … --no-link` → Exit 0, nicht „dry-run succeeded" |
| „Das Gate ist grün" | `Pass: 11  Fail: 0  Warn: 0` mit Datum |
| „Die Funktion schreibt korrekt" | Aufruf mit Eingabe und Ausgabe, plus Dateirechte |
| „Die Regel hält" | Ausbruchsversuch unternommen und abgewiesen |
| „Nur git-verfolgte Dateien landen im Store" | `ls <flake-store-pfad>/state` → fehlt |

Nicht ausreichend: „sollte funktionieren", „laut Doku", „habe ich getestet".

---

## 5. Risiko & Failure-Modes

| Was bricht im schlimmsten Fall | Wie merkt man es | Wie wahrscheinlich |
|---|---|---|
| | | |

---

## 6. Rückweg

- [ ] Datei-Undo (`state.push_undo`, ADR-0011)
- [ ] Generation (`nixos-rebuild --rollback`)
- [ ] keiner — **dann ist der Pitch nicht entscheidbar**

---

## 7. Doku-Bezug

| Dokument | Verhältnis |
|---|---|
| ADR-____ | wird geändert / ergänzt / bleibt unberührt |
| Richtlinie ____ | |
| braucht neues ADR? | ja/nein — Titel: |

---

## Antwort des Entscheiders (nicht selbst ausfüllen)

**Klasse**: ANGENOMMEN · ANGENOMMEN MIT AUFLAGEN · EVIDENZ NACHREICHEN · ZURÜCKGEWIESEN
**Begründung**:
**Auflagen / nächste Messung**:
**Datum**:
