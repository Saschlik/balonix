# ADR-0009: Stack-Historie und ehrlicher Status

**Status**: ✅ Accepted · **Date**: 2026-11-06 · **Author**: Sascha (with Hermes)
**Löst auf:** Widerspruch W3 (Quickshell vs. AGS) und W4 („Agent layer dormant" vs. laufender Harness)

---

## Context

Die Architektur-Dokumente sind über mehrere Monate gewachsen und tragen zwei Sorten
Veraltung:

1. **Stack:** `HYBRID_HARNESS_BLUEPRINT.md` (Schicht 8), `agent-spec.md`,
   `agentic-os-mcp-strategy.md` (§1, Pfade `configs/quickshell/…`),
   `balo-talents-and-disclaimers.md` („Quickshell Pill"),
   `tauri-and-typesafe-concept.md` und `BALONIX_WHITEPAPER_2026.md` (§2.2) beschreiben
   **Quickshell** als aktuellen Level-3-Stack. Real ist die Shell **AGS/Astal (GTK4/TS)**
   unter `configs/astal/`; Quickshell wurde ersetzt (siehe ADR-0001, das die Migration
   bereits erwähnt).
2. **Status:** `agent-spec.md` sagt „Status: **Planned** (Phase 5) … the agent layer is
   dormant". Gleichzeitig existieren `system/llm-agent/balo_engine/` (v0.2, mit
   `router.py`, `context.py`, `actions.py`, `mcp_hub.py`) und die Harness-Pakete 1–2
   (Job-Runner, Memory, Apply-Guard, Event-Daemon, Bridge).

Beides ist nicht falsch im Sinne von „gelogen", sondern **unaufgelöst**: zwei Generationen
stehen nebeneinander, und jeder Agent, der die Docs liest, baut auf dem falschen Stand auf.

## Decision

**1. AGS/Astal ist der kanonische Shell-Stack.** Quickshell-Referenzen sind *historisch*.
Sie werden nicht gelöscht (sie erklären Designentscheidungen), aber sie bekommen einen
Hinweis am Dokumentkopf und in den betroffenen Abschnitten:

> **Stack-Hinweis (ADR-0009):** Quickshell-Referenzen in diesem Dokument sind historisch.
> Aktuell gilt AGS/Astal (`configs/astal/`). Die beschriebenen Konzepte (Pill, Motion,
> Routing, Fence) sind stack-unabhängig gültig.

**2. Status wird als Tabelle geführt, nicht als Adjektiv.** Am Kopf von `agent-spec.md`
steht künftig:

| Baustein | Stand | Ort |
|---|---|---|
| Balo-Engine (Kontext, Type-into-Focus, MCP-Hub) | **aktiv** | `system/llm-agent/balo_engine/` |
| LLM-Transport (Socket → Modell) | **aktiv**, aber nur Stufe `llm` | `balo_engine/router.py` |
| Intent-Kaskade (`reflex`/`match`/`planner`) | **nicht implementiert** | geplant (ADR-0006) |
| Harness Paket 1–2 (Job-Runner, Memory, AST-Guard, Event-Daemon) | **aktiv** | `system/llm-agent/` |
| Harness Paket 3 (Polkit-Rebuild, LLM-Sockel, Pre-Approved-Scripts) | **vorbereitet, nicht scharf** | – |
| Intent-DSL-Skills v0.1 (`InstallApplications` …) | **spezifiziert, nicht verdrahtet** | `agent-spec.md` |

**3. `balo_engine/router.py` ist kein Router im Sinne von ADR-0006.** Die Datei ist ein
HTTP-über-Unix-Socket-Client für ein Modell — also Stufe `llm`. Sie wird in Doku und
Kommentaren als **LLM-Transport** bezeichnet. Der Name `router.py` bleibt vorerst
(bestehende Importe), der Modul-Docstring stellt es klar.

**4. Pfadangaben in Docs müssen existieren.** Ein Dokument, das auf
`configs/quickshell/…` oder `scripts/ags/brightness_daemon.py` verweist, ist nur dann
zulässig, wenn der Pfad existiert **oder** der Abschnitt als historisch markiert ist.

## Consequences

- Ein neuer Agent kann die Docs wieder als Landkarte lesen; „dormant" behauptet nicht mehr,
  dass nichts läuft, und „Quickshell" schickt ihn nicht in einen toten Ordner.
- Die Shell-Dokumente behalten ihren Wert (Motion-Physik, Pill-Verhalten), ohne zu lügen.
- `balo-talents-and-disclaimers.md` (5 Talente) bleibt inhaltlich gültig; die
  UI-Beispiele werden auf die AGS-Pill umformuliert.
- Offen bleibt bewusst: **Wie** die Kaskade implementiert wird (Rust-Trait vs. Python) —
  das entscheidet ADR-0010 nach der Messung der Stufen.
