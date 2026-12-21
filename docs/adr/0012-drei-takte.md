# ADR-0012: Drei Takte — Gefahr und Latenz sind orthogonal

**Status**: ✅ Accepted · **Date**: 2026-11-06 · **Author**: Sascha (with Hermes)
**Löst auf:** fehlende Latenz-Klasse in allen bestehenden Dokumenten

---

## Context

Die Dokumente klassifizieren Einstellungen nach **Gefahr**:

| Zone | Bedeutung | Quelle |
|---|---|---|
| 🟢 Grün | sofort ausführen | `HYBRID_HARNESS_BLUEPRINT.md` §5, `balo-talents…` §4 |
| 🟡 Gelb | Disclaimer + Diff | ebd. |
| 🔴 Rot | explizite Freigabe | ebd. |
| ⚫ Schwarz | im Code blockiert (`level0-secrets/`, `platform/`) | ebd. |

Nirgends steht, **wie lange** eine Änderung bis zur Wirksamkeit braucht. Genau diese Lücke
erzeugt den verbreiteten Eindruck „NixOS ist zu langsam für Einstellungen": Ein Regler wird
wie ein Paket behandelt (oder umgekehrt), und dann wartet man 40 Sekunden auf 5 Prozent
Lautstärke — oder man versucht einen Treiberwechsel per Live-Write.

Gefahr und Latenz sind **unabhängig**. Ein Nachtlicht ist harmlos *und* sofort; ein
Firewall-Port ist riskant *und* langsam. Man braucht beide Achsen.

## Decision

**Jeder Katalog-Eintrag trägt genau einen Takt** (ADR-0010). Die Takt-Klasse wird aus der
Physik abgeleitet, nicht aus Geschmack:

| Takt | Wirksam in | Mechanik | Rückweg (ADR-0011) |
|---|---|---|---|
| **`live`** | ≤ 50 ms | Wert in laufenden Prozess (IPC, Socket) | Wert zurückschreiben |
| **`session`** | 0,2–2 s | Komponente liest Konfiguration neu (`niri load-config-file`, PipeWire-Restart, Matugen) | Reflink + Reload |
| **`generation`** | 20–120 s | `nix build` → Bestätigung → `switch` | `switch` auf vorherige Generation |

**Die Matrix (Auszug, verbindlich für den Katalog):**

| Einstellung | Zone | Takt | Konsequenz |
|---|---|---|---|
| Lautstärke, Helligkeit, DND, Nachtlicht | 🟢 | `live` | sofort, kein Dialog |
| Niri-Gaps, Spaltenbreite, Zentrierung | 🟢 | `session` | sofort, kurzer Reload |
| Keybinds, Fensterregeln | 🟢 | `session` | Diff optional, Reload |
| Audio-Puffer / Latenz | 🟡 | `session` | Disclaimer kurz, PipeWire-Restart |
| Standard-Apps, Pakete | 🟡 | `generation` | Diff + Bestätigung |
| Firewall-Ports, Dienste | 🔴 | `generation` | Disclaimer + Risiko + Bestätigung |
| Kernel, Treiber, Boot, LUKS | 🔴/⚫ | `generation` | nur mit Freigabe; `platform/` bleibt schwarz |
| Secrets (agenix) | ⚫ | `generation` | Balo nennt nur den Pfad, schreibt nie |

**Regeln:**

1. **Ein Slider darf nie `generation` sein.** Wenn eine Einstellung nur deklarativ existiert,
   aber live wirken soll, braucht sie einen Laufzeit-Kanal (IPC/Datei in `state/generated`)
   — oder sie ist ehrlich als „Übernehmen"-Aktion zu zeigen.
2. **`generation` immer mit `build` vor `switch`.** Kein Blindflug, kein kaputtes Booten.
3. **Die UI sagt den Takt an** (dezent, z. B. „wird übernommen…" vs. „~40 s, rückrollbar"),
   damit Wartezeit nicht als Hänger gelesen wird.
4. **Takt 1/2 müssen ohne Rebuild rückgängig sein.** Takt 3 nur über Generation.
5. **Der Takt ist Teil der API**, nicht der Seite: `apply(tier)` entscheidet, ob sofort
   geschrieben oder ein Transaktionsdialog geöffnet wird.

## Consequences

- Die 101 Aktionen bekommen ein `tier`-Feld (Aufwand in ADR-0010).
- Die Einstellungs-App (ADR-0007) gruppiert Aktionen nach Takt: live wirkt beim Ziehen,
  generation zeigt „Übernehmen".
- Der Router kann aus der Absicht direkt die Erwartung ableiten („sofort" vs. „dauert").
- Die Aussage „NixOS ist zu langsam" wird zu einer präzisen Frage: *welcher Takt?*
  Für `live` und `session` gilt sie nicht — dort ist BalonixOS so schnell wie jedes
  imperative System, weil es dieselben Kanäle benutzt.
