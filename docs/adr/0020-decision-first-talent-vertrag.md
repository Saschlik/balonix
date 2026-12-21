# ADR-0020: Decision-First 3-Ebenen-Talent-Vertrag (Rust + Decision-Vektor + LLM)

**Status:** Accepted (Fundament, Welle 1 & Welle 2 umgesetzt in `layer4_scheduler/decision_pipeline/` + Single-Pass-Cache in `layer2_runtime.rs`) · **Datum:** 2026-12-05 · **Autor:** Mediengestalter Balo (Vision & Latenz-Anspruch)  
**Verbindet:** ADR-0006 (Routing-Kaskade), ADR-0010 (Domänen-Grenzen), ADR-0014 (Strukturierte Intents statt `&str`), ADR-0015 (Bedeutung ist keine Wortliste), ADR-0019 (Geschlossenes Nervensystem)

---

## 1. Kontext & Beobachteter Engpass

Mit dem dauerhaft residenten CPU-Embedding-Worker (`balonix-embed-server`, `embeddinggemma-2`, **0 MB VRAM**, `BALONIX_IDLE_TIMEOUT = "0"`) und den direkten Vektor-OS-Aktionen (`vector_os.rs`) verfügt BalonixOS faktisch über **drei kognitive Ebenen**:

| Ebene | Komponente | Latenz | Aufgabe |
| :--- | :--- | ---: | :--- |
| **Ebene A — Struktur & Deterministik** | Rust-Kern (`decision_pipeline`, `route_stage0`, `SafetyCage`) | `< 0,5 ms` | Sicherheit, Grammatik-Polarität (ADR-0015), Satz-Zerlegung (`und`/`,`), typisierte Slots (Zahlen, %, Dauer, Uhrzeit, Monitor-Ziele) |
| **Ebene B — Decision-Modell** | `embeddinggemma-2` (CPU-only, 0 MB VRAM, dauerhaft wach) | `~5–15 ms` | Semantische Talent- & Aktions-Vorwahl anhand kurzer funktionaler Anker (mehrsprachig, tippfehlertolerant, 0 Text-Tokens) |
| **Ebene C — Reasoning-LLM** | `gemma-4-e2b` (On-Demand GPU, Finish-to-Standby) | `2–11 s` | Freies Denken, Erklären, Zusammenfassen, komplexe offene Planung |

In der Praxis bremsten jedoch **zwei strukturelle Brüche** das System unnötig aus:
1. **Pauschaler `"und"`-Blocker:** Zusammengesetzte Alltagsbefehle wie *„mache beide linken Monitore auf 10 % und beide anderen auf 100 % Helligkeit“* wurden wegen `"und"` komplett an Ebene C (Gemma 4, ~11 s) geschickt — und verloren beim Tool-Call sogar ihre Monitor-Ziele (`[ACTION:brightness set 10]` → alle Monitore).
2. **Drei inkompatible Talent-Generationen:** Alte String-Reflexe (`studio`), 0-Parameter-Vektor-Schalter (`vector_os`) und reine LLM-Talente (`clock_app`, `scenes`, `connectivity`, …) standen unverbunden nebeneinander. Selbst *„Timer 10 Minuten“* oder *„Fokus-Szene an“* weckte jedes Mal das 2B-Sprachmodell.

---

## 2. Entscheidung: Ein einheitlicher 3-Ebenen-Vertrag für Talente

Jedes BalonixOS-Talent mit klar strukturierbaren Parametern folgt künftig derselben 3-Ebenen-Pipeline (`decision_pipeline.rs`), **ohne** wachsende Tippfehler-Wortlisten:

```text
Eingabe ──▶ 1. Grammatik-Gate (Verneinung / Frage / Read-Only → kein Auto-Dispatch)
               │
               ▼
            2. Clause-Zerleger ("und" / ";" / ",") + Kontext-Vererbung
               (Domänen-Kontext & Monitor-Komplement „beide anderen / übrigen“)
               │
               ▼
            3. Decision-Modell (`embeddinggemma-2`, ~5 ms) + Typisierte Slot-Extraktion (~0,2 ms)
               │
        ┌──────┴──────┐
        ▼             ▼
  Alle Teilsätze    Mindestens 1 Teilsatz offen / komplex?
  vollständig?      JA → Saubere Eskalation an Ebene C (Gemma 4)
  JA → Direkt       mit typisierten Tool-Signaturen (z. B. `left:2`, `right:2`)
  ausführen
  (~10–180 ms, 0 LLM-Tokens!)
```

### Verbindliche Regeln

1. **Ganz-oder-Eskalieren-Invariante (Multi-Clause):**  
   Ein zusammengesetzter Satz (`A und B`) wird nur dann direkt in Ebene A/B ausgeführt, wenn **jeder einzelne Teilsatz** vollständig und eindeutig in einen typisierten `DecisionStep` aufgelöst wird. Ist auch nur ein Teilsatz semantisch offen (z. B. *„… und fasse mir das PDF zusammen“*), wird **nichts halb ausgeführt**, sondern der gesamte Satz sauber an Ebene C (Gemma 4) übergeben.
2. **Komplement- & Domänen-Vererbung zwischen Teilsätzen:**  
   Bezieht sich ein Folge-Teilsatz pronominal auf die verbleibenden Elemente (*„die anderen“*, *„beide anderen“*, *„übrigen“*, *„restliche“* — geschlossene grammatikalische Klasse nach ADR-0015 R2), berechnet die Pipeline deterministisch das **Komplement** der im vorherigen Schritt gewählten Live-Monitore (`previously_selected`). Ebenso wird eine eindeutig genannte Domäne (z. B. *Helligkeit*) auf den gekoppelten Teilsatz vererbt.
3. **Eine einzige Ziel-Auflösung (R-01):**  
   `studio::pick_monitor_targets_with_context` ist die einzige Funktion für Monitor-Ziele — genutzt von Stufe-1-Reflex, Decision-Pipeline **und** LLM-Fallback (`[ACTION:brightness left:2 set 10]`, `[ACTION:brightness right:2 set 100]`).
4. **0 % Wortlisten-Wachstum (R-02 / R-04 / ADR-0015):**  
   Keine neuen Tippfehler- oder Slang-Listen. Offene Formulierungen werden über `embeddinggemma-2`-Vektoren (Ebene B) oder Gemma 4 (Ebene C) interpretiert; Ebene A extrahiert ausschließlich strukturierte Typen (Prozent, Dauer, Uhrzeit `HH:MM`, Live-Connectors, Szenen-IDs aus `builtin_scenes()` + `scenes.json`).

---

## 3. Migrationsplan in zwei Wellen

### Welle 1 — Fundament & Alltags-Hotpath *(umgesetzt)*
- **Fundament:** `layer4_scheduler/decision_pipeline/mod.rs` & `wave1_slots.rs` (Clause-Splitter, Domänen-Vererbung, typisierte Slots, Ganz-oder-Eskalieren-Planer).
- **Studio & Multi-Monitor (`studio/mod.rs`, `studio/brightness.rs`):** Komplement-Auswahl (`beide anderen` / `übrigen`), strukturierte LLM-Zieltokens (`left:N`, `right:N`), Multi-Clause-Helligkeit & Studio-Kombis in ~15–180 ms.
- **Balonix Uhr (`clock_app.rs`):** Timer starten (`10m`, `25 minuten`, `1h 30m` + optionaler Titel), Wecker stellen (`07:30`), Timer abbrechen & Status direkt in Ebene A/B (~5–15 ms, 0 LLM-Tokens).
- **Arbeits-Szenen (`scenes.rs`):** Eingebaute und benutzerdefinierte Szenen (`Design`, `Fokus`, `Feierabend`, `Meeting`, `Normal`, Custom `scenes.json`) direkt in Ebene A/B — auch kombiniert (z. B. *„Fokus-Szene an und Timer auf 25 Minuten“*).

### Welle 2 — Single-Pass-Vektor-Garantie & Erweiterte Talente *(umgesetzt)*
- **Single-Pass-Vektor-Cache (`layer2_runtime.rs`):** Begrenzter Cache (64 Einträge, TTL 300 s, pro Port) verhindert doppelte Tokenizer-/Embedding-Läufe innerhalb und zwischen Routing, Gedächtnis und Suche.
- **Erweiterte typisierte Slots (`decision_pipeline/wave2_slots.rs`):**
  - `connectivity_power`: WLAN, Bluetooth, VPN, Audio-Ausgang wechseln/auflisten, Mikrofon-Mute sowie sicheres Sperren/Standby (`reboot`/`poweroff` bleiben strikt gesperrt bzw. eskalieren zur Bestätigung).
  - `time_tracker`: Projekt-Zeiterfassung (`start`/`stop`/`status`/`report`) sauber getrennt von `clock_app`-Timern.
  - `unit_calc`: Reine Mathematik-Ausdrücke (`1920 * 1080`, kein Datum wie `2026-12-05`), DPI-Umrechnung, MwSt, Seitenverhältnis und Bitrate direkt in `< 1 ms`.
  - `calendar_notes_web`: Read-Only-Fast-Paths für `termine heute/morgen` und `notizen anzeigen`.
- **Nächster Schritt (Stufe B):** Mathematischer Aktions-Graph (DAG) für verkettete Kreativ- & Datei-Pipelines (`media_tools`, `storage_detective`, `pdf_studio`, `design_inspector`); reine Sprach-/Analyse-Talente (`vision`, PDF-Fragen, Zusammenfassungen) verbleiben auf Ebene C (`gemma-4-e2b`).

---

## 4. Abnahme-Gates (Welle 1)

1. `cargo fmt --check` und `cargo clippy --all-targets -- -D warnings` fehlerfrei.
2. Reine, seiteneffektfreie Unit- & Integrations-Tests (`R-05`, ohne `#[ignore]`):
   - *„mache beide linken monitore auf 10% und beide anderen auf 100% helligkeit“* → 2 Schritte: `["DP-1", "DVI-D-1"] @ 10 %` + `["HDMI-A-1", "DP-2"] @ 100 %` (0 LLM-Tokens).
   - *„Fokus-Szene an und stelle einen Timer auf 25 Minuten“* → 2 typisierte Schritte (`Scene::Run("focus")` + `Clock::StartTimer(1500s)`).
   - Gemischter Satz mit offenem LLM-Anteil (*„Timer 5 min und erkläre mir NixOS“*) → `plan_decision_pipeline` liefert `None` (saubere Eskalation, keine Teilausführung).
   - Verneinung (*„mache beide linken monitore nicht auf 10%“*) → `None` (ADR-0015 gewahrt).
   - LLM-Fallback-Signatur `brightness left:2 set 10` & `brightness right:2 set 100` korrekt aufgelöst.
3. `python3 scripts/quality/ratchet.py --status` ohne neue Regressionen (`route.rs` & `studio/mod.rs` < 1000 Zeilen).
4. `nix flake check ~/balonixOS` grün.
