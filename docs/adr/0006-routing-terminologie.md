# ADR-0006: Routing-Terminologie und Latenz-Budgets

**Status**: ✅ Accepted · **Date**: 2026-11-06 · **Author**: Sascha (with Hermes)
**Löst auf:** Widerspruch W1 (`System-1` mit drei verschiedenen Latenzen: 0,01 ms / 8 ms / 50 ms)

---

## Context

Drei Dokumente beschreiben denselben Begriff mit drei Zahlen:

| Quelle | Aussage |
|---|---|
| `agentic-os-mcp-strategy.md` | „TypeSafe.ai System-1 Pre-Router (< 0,01 ms Latenz)" |
| `tauri-and-typesafe-concept.md` | „Fast-Router … antwortet in unter 50 Millisekunden" |
| `HYBRID_HARNESS_BLUEPRINT.md` §4 | „Rust-Reflex (< 0,2 ms) → Embedding-Match (~8 ms) → ConceptPlanner DAG (~50 ms) → LLM" |

Alle drei meinen „schnell", aber es sind **physikalisch verschiedene Dinge**. 0,01 ms ist
ausschließlich mit deterministischem Code erreichbar (Hash, Regex, DSL-Vergleich) — kein
Modell, kein Embedding, kein Allokieren. Ein Mikro-Modell bei 50 ms ist etwas völlig
anderes als ein Tabellenzugriff bei 10 µs; wer beides „System-1" nennt, baut am Ende ein
Modell, wo ein `if` gereicht hätte (und zahlt Wärme, RAM und Vorhersagbarkeit dafür).

## Decision

Vier Stufen, vier feste Namen, vier Budgets. Diese Namen sind ab jetzt in Code, Doku,
Messung und UI verbindlich:

| Stufe | Name | Budget | Verfahren | Darf ein Modell? |
|---|---|---|---:|---|
| 1 | **`reflex`** | ≤ 0,1 ms (p50) · ≤ 0,5 ms (p95, Tippfehler-Pfad) | Alias-Tabelle, Normalisierung, invertierter Phrasen-Index, IDF, Regex-Slots | **nein** |
| 2 | **`match`** | ≤ 10 ms | Embedding-kNN (`embeddinggemma-2`), BM25, A/B-Dissoziation | ja (nur Vektorvergleich) |
| 3 | **`planner`** | ≤ 60 ms | Constrained-Grammar-DAG (`ConceptPlanner`), State-Machine-Decoding | ja (erzwungene Grammatik) |
| 4 | **`llm`** | Sekunden | Freitext-Generierung (System 2) | ja |

**Regeln:**

1. **„System-1" ist keine Latenzangabe.** Der Begriff darf als Sammelname für
   `reflex` + `match` verwendet werden, nie mit einer Zahl dahinter.
2. **Zahlen müssen gemessen sein.** Ein Budget ohne Messung im Repo ist eine Behauptung.
   Messwerte gehören in `state/telemetry/` und in den Kopf des jeweiligen Moduls.
3. **Jede Stufe liefert `{tier, candidate, confidence, context_bonus}`.** Die Kette stoppt
   bei ausreichender Konfidenz; die UI kann im Debug-Modus zeigen, welche Stufe geantwortet
   hat.
4. **Kein Modell in `reflex`.** Diese Stufe muss auch dann funktionieren, wenn kein
   Modell geladen ist (Kaltstart, Energiesparmodus, VRAM belegt).

## Consequences

- `agentic-os-mcp-strategy.md`: „System-1 Pre-Router (< 0,01 ms)" wird zu **`reflex`**;
  die Zahl bleibt, aber nur für den deterministischen Teil.
- `tauri-and-typesafe-concept.md`: „Fast-Router < 50 ms" wird zu **`planner`** (Mikro-Modell mit
  erzwungener Grammatik).
- `HYBRID_HARNESS_BLUEPRINT.md` §4: Kaskade bleibt inhaltlich, bekommt die neuen Namen.
- Der Router in `balo_engine/router.py` ist **kein Router** in diesem Sinn, sondern
  Transport für Stufe 4 → wird in ADR-0009 als `llm`-Transport eingeordnet.
- Neue Messtests können pro Stufe ein Budget prüfen (`p95`), statt eine Gesamtaussage zu
  glauben.

## Nachtrag (07.11.2026): Stufe `match` gebaut und gemessen

`reflex` (lexikalisch) und `match` (Embeddings) stehen jetzt als zwei Stufen in
`balo_engine/intent.py` und `balo_engine/match.py`.

**Aufbau:** Der Index wird aus `state/generated/catalog.json` abgeleitet (560 Texte aus
59 Fähigkeiten: Titel DE/EN, Domäne, jede Phrase einzeln), als float32-Matrix abgelegt
(`state/generated/intent-index.f32`, 1,6 MiB) und beim Laden zeilenweise normiert — dann
ist Ähnlichkeit ein Skalarprodukt. Das Modell läuft als eigener Dienst
(`balonix-embed-server`, Port 8090, `embeddinggemma-2-Q8_0`), gestartet über dasselbe
Skript wie der Chat-Server mit `BALONIX_LLAMA_EMBEDDINGS=1`.

**Rollenverteilung:** `match` ist Schiedsrichter, nicht Diktator. Ein sicherer
lexikalischer Treffer (Abstand ≥ 0,02 zum Zweiten) wird nicht angefasst; semantisch
nachgefragt wird nur bei Unentschieden oder knapper Spitze — und dann ausschließlich
unter den Kandidaten, die `reflex` schon gefunden hat.

**Messung (43 Fixtures, dieselben wie zuvor):**

| Stufe | Treffer @1 | Unentschieden |
| :--- | :--- | :--- |
| `reflex` allein | 41/43 (95 %) | 2 |
| `reflex` + `match` | **42/43 (98 %)** | 1 |
| `match` allein | 39/43 (91 %) | — |

**Budget:** `match`-Pfad warm p50 ≈ 14 ms, kalt ≈ 34 ms, p95 ≤ 35 ms. Wird nur
aufgerufen, wenn `reflex` unsicher ist — im Normalfall kostet die Stufe 0 ms
(`"match": "übersprungen"`).

**Wichtiger Befund — kein geschöntes Ergebnis:** Zwei Gleichstände von `reflex` sehen
zunächst wie lösbar aus. Einer ist es (`"dokumente neu einleesen"` → `ai_reindex_now`,
Abstand 0,119). Der andere nicht: `"linkshänder modus"` liegt bei
`input_toggle_handedness` und `input_toggle_tablet_left_handed` semantisch **0,000043**
auseinander. Ein `max()` hätte hier gewürfelt und 43/43 gemeldet. Deshalb: Abstand unter
0,01 ⇒ `ambiguous: true`, `choices` mit beiden, Agent fragt nach. Ehrlich 42/43 statt
gelogen 43/43.

**Betriebsfehler dabei gefunden und behoben:** `stop_server` benutzte
`pkill -f "llama-server"` als Rückfall und tötete damit **jede** Instanz — beim Neustart
des Chat-Servers starb der Embedding-Server mit. Jetzt wird ausschließlich die eigene
PID beendet, im Rückfall nur die eigene Port-Instanz (`pgrep -f -- "--port $PORT"`).
Nachgewiesen: `stop` auf 8091 lässt 8090 unberührt.
