# ADR-0011: Ein Undo-Stapel für Datei und System

**Status**: ✅ Accepted · **Date**: 2026-11-06 · **Author**: Sascha (with Hermes)
**Löst auf:** zwei getrennte Rückwege (Btrfs-Reflink vs. Nix-Generation)

---

## Context

`HYBRID_HARNESS_BLUEPRINT.md` §5 fordert „Zero-Cost Undo (`Strg+Z` für das OS)": vor jeder
schreibenden Aktion ein 0-Byte-Btrfs-Reflink-Clone (`FICLONE`) oder Git-Snapshot.
`BALONIX_WHITEPAPER_2026.md` §4 liefert den zweiten Rückweg: atomare Generationen, im
Bootloader auswählbar.

Damit existieren **zwei** Undo-Systeme mit unterschiedlicher Semantik:

| System | Rückweg | Zeit | Reichweite |
|---|---|---|---|
| Reflink/Snapshot | Datei zurückspielen | ms | eine Datei |
| Generation | `switch` auf N | 20–120 s (Rebuild) | ganzes System |

Für den Nutzer ist das ein Bedienfehler: er drückt `Strg+Z` und muss wissen, *welches* Undo
gemeint ist. In der Praxis wird deshalb eines von beiden nie benutzt.

## Decision

**Ein Stapel, zwei Mechaniken.** Der Nutzer sieht einen Verlauf; die Mechanik dahinter
entscheidet sich nach der Takt-Klasse (ADR-0012).

```
state/undo/stack.json
[
  { "id": "u-0042", "ts": "2026-11-06T20:14:03",
    "label": {"de": "Gaps 12 → 20 px", "en": "Gaps 12 → 20 px"},
    "kind": "reflink",   "paths": ["state/generated/niri.kdl"],
    "restore": "state/undo/u-0042/" },
  { "id": "u-0043", "ts": "2026-11-06T20:16:41",
    "label": {"de": "qbittorrent installiert", "en": "installed qbittorrent"},
    "kind": "generation", "generation": 294, "restore_generation": 293 }
]
```

**Regeln:**

1. **Keine Mutation ohne Eintrag.** Jede Action liefert ein `undo_id`; fehlt es, gilt die
   Aktion als nicht ausgeführt (Vertrag aus §4.4 des Architektur-Konzepts).
2. **LIFO.** `Strg+Z` nimmt immer den obersten Eintrag — unabhängig davon, ob er eine Datei
   oder eine Generation betrifft.
3. **`kind` entscheidet den Weg:** `reflink` = Datei zurückkopieren + Reload (Takt 1/2).
   `generation` = `switch` auf `restore_generation` (Takt 3) — **nie** ein inkrementeller
   Rückbau von Hand.
4. **Gemischte Aktionen** (Datei + Paket) werden als **eine** Transaktion mit zwei
   Rückweg-Schritten gespeichert (erst Datei, dann Generation), damit ein einziger
   `Strg+Z` beide erledigt.
5. **Sichtbarkeit:** Die UI zeigt das Label im Toast bzw. in der Disclaimer-Card
   („Rückgängig: Gaps 12 → 20 px"). Takt-3-Undos sagen die Dauer an („~40 s").
6. **Aufräumen:** `state/undo/` behält 50 Einträge bzw. 7 Tage (was zuerst greift);
   Generationen bleiben davon unberührt (die verwaltet Nix).

## Consequences

- Ein Bedienmuster statt zwei; `Strg+Z` ist immer richtig.
- Der Reflink-Punkt ist billig (0 Byte), also darf er bei **jeder** Takt-1/2-Aktion
  entstehen — auch bei Slider-Bewegungen (dort aber nur einmal pro 220-ms-Debounce).
- Takt-3-Undo bleibt langsam; das ist Physik und wird angesagt, nicht versteckt.
- Das Undo-Log ist die natürliche Datenquelle für „Was hat sich geändert?" (Ledger) und für
  Balos Erklärungen — ein Ort, zwei Nutznießer.
