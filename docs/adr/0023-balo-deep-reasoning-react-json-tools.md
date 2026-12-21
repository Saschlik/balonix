# ADR-0023: Balo Deep-Reasoning Engine — Strukturierter JSON-Vertrag, Read-Then-Act & Komponierbarer Kontext

**Status:** Accepted · **Datum:** 2026-12-14 · **Autor:** Mediengestalter Balo & BalonixOS Engineering  
**Verbindet:** ADR-0010 (Domänen-Grenzen), ADR-0014 (Strukturierte Intents), ADR-0015 (Bedeutung ist keine Wortliste), ADR-0020 (Decision-First 3-Ebenen-Vertrag), ADR-0022 (Plan-9-Daemons)

---

## 1. Kontext & Beobachteter Engpass

Während deterministische Alltags- und Mehrteilsatz-Befehle (z. B. *„mache beide linken monitore auf 10% und die beiden rechten monitore auf 80% helligkeit und die lautstärke auf 20%“*) über `decision_pipeline` (Ebene A/B, ADR-0020) bereits in `< 20 ms` ohne LLM-Tokens ausgeführt werden, stieß Stufe 3 (`gemma-4-e2b` in `route_llm.rs`) bei offenen, mehrstufigen Aufgaben an drei Grenzen:

1. **Einmaliger Blindflug statt Beobachten → Handeln:** Eine mehrstufige Schleife existierte bislang nur für Wikipedia (`tool_loop.rs`). Bei Datei-, Design-, System- oder Venti-Ketten musste das 2B-Modell blind in einem Durchgang raten, ohne Ergebnisse eines Lese-Werkzeugs zuvor inspizieren zu können.
2. **Freitext-Syntaxfehler bei `[ACTION:...]`:** Über 25 verschiedene Kommando-Syntaxen im freien Text überforderten das kleine 2B-Modell gelegentlich.
3. **Isolierte Tool-Ergebnisse & zu enge Vorfilterung:** Ergebnisse waren reine Fließtext-Antworten ohne strukturierte Weiterverwendung für den nächsten Schritt, und die Top-4-Vorwahl konnte bei domänenübergreifenden Anfragen wichtige Brücken-Talente (Suche, Dokumente, Venti) ausblenden.

---

## 2. Entscheidung: Drei Säulen für komplexe Zuverlässigkeit

### 2.1 Strukturierter JSON-Schema-Vertrag (`structured_tools.rs`)
- Stufe 3 nutzt `ComputeRuntimeManager::invoke_on_demand_llm_with_schema` (`response_format: json_schema`, `strict: true`) mit einem kompakten, eindeutigen Objektschema:
  - `origin`: `"user" | "worm"` (M2.3 Prompt-Injection-Unterscheidung bleibt im selben Durchlauf erhalten)
  - `mode`: `"observe" | "act" | "answer" | "clarify" | "block"`
  - `reply`: kurze Erklärung in der Sprache des Nutzers
  - `calls`: bis zu 4 strukturierte `{ tool, args }`-Aufrufe
- Ein toleranter Fallback-Parser (`parse_structured_turn`) fängt sowohl JSON-Fences als auch klassische `[ACTION:...]`-Tags ab, falls ein Worker-Endpoint kein `json_schema` unterstützt.

### 2.2 Universelle Read-Then-Act-Schleife (`react_loop.rs`)
- Verallgemeinert das Prinzip *„Erst lesen, dann handeln“* auf **alle** lesenden OS-Talente (`search`, `file read`, `design contrast/exif`, `pdf info/ocr`, `hardware`, `doctor`, `storage`, `venti status/list/search/diff/verify`, `plumber preview`, `factotum status/list/audit/verify`, `wiki`, `calendar`, `note`).
- **Harte Invarianten:**
  - Maximal `3` Beobachtungsrunden (`MAX_OBSERVE_ROUNDS = 3`), maximal `4` Aufrufe pro Runde.
  - Duplikat-Schutz (`seen_cmds`) verhindert Endlosschleifen.
  - Beobachtungen werden über `SafetyCage::sanitize_untrusted_ambient` bereinigt und als `<tool_observations>` (explizit als nicht-vertrauenswürdige Daten markiert) an die nächste Runde übergeben.
  - Schlägt ein Lese-Aufruf fehl, sieht das Modell die Diagnose im Ledger und kann sich in der nächsten Runde selbst korrigieren.
  - In `ReadOnlyCognitive`-, Frage- oder Verneinungs-Kontexten werden mutierende `act`-Aufrufe strikt verweigert.

### 2.3 Komponierbares Observation-Ledger & 5-Domänen-Scoping
- `ObservationLedger` extrahiert aus jeder Lese-Antwort und ihren Artefakten strukturierte Anker (`paths`, `ids`, `colors`, `numbers`) — unter strikter Filterung geschützter `BlackForbidden`-Pfade.
- Nachfolgende Tool-Aufrufe können Platzhalter wie `{{last_path}}`, `{{obs.0.path}}`, `{{last_id}}`, `{{last_color}}` verwenden; der Rust-Kern ersetzt diese deterministisch durch die verifizierten Werte.
- `render_deep_scoped_catalog` erweitert das Scoping auf **bis zu 6** semantische Kandidaten in 5 klaren Domänen und stellt bei Mehrfach-Anfragen (`und`, `dann`, `danach`, `,`) sicher, dass Beobachtungs-/Brücken-Talente (`perceptual_search`, `document_clipboard`, `plan9_venti`) stets verfügbar bleiben.

---

## 3. Abgrenzung zur Schnellebene (Ebene A/B bleibt unverändert stark)

Präzise Mehrfach-Befehle ohne Lese-Unbekannte (z. B. Multi-Monitor-Helligkeit + Lautstärke + Timer + Szenen) laufen weiterhin **vor** Stufe 3 in `decision_pipeline` (`< 20 ms`, 0 LLM-Tokens). Die neue Engine stärkt gezielt alle Aufgaben, die echtes Nachschauen, Kombinieren oder Nachdenken erfordern.
