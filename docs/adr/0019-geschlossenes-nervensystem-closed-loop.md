# ADR-0019: Geschlossenes Nervensystem (Closed-Loop-Rückkopplung für Balo)

**Status:** Accepted (Phase 1 umgesetzt in `harness/feedback_memory.rs`, `layer8_ipc.rs`, `route.rs`, `WindowPill.tsx`; Phase 2 umgesetzt in `harness/post_verify.rs`, `studio/mod.rs`, `connectivity.rs`, `tests/post_verify_tests.rs`; Phasen 3–4 geplant) · **Datum:** 2026-11-27 · **Autor:** Mediengestalter Balo (Vision & Spezifikation)  
**Verbindet:** ADR-0006 (Routing-Kaskade), ADR-0008 (`state/`-Write-Fence), ADR-0011 (Ein Undo-Stapel), ADR-0012 (Drei Takte), ADR-0015 (Bedeutung ist keine Wortliste), ADR-0017 (`balo-immune v0 (experimental)`), ADR-0018 (4-Ring-Vertrauensmodell)

---

## 1. Kontext & Problemstellung

BalonixOS verfügt über deterministische Sinnesorgane (`layer3_perception`, `balonix_event_daemon.py`, `timeline_daemon.py`), eine semantische Vektor-Weiche (`embeddinggemma-2` + `/etc/balonixos/intent-index.f32`) sowie typsichere Talente mit 0-Byte-Btrfs-Undo (ADR-0011).

Dennoch arbeitet das Nervensystem bislang weitgehend **offen (Open-Loop)**:

```text
Open-Loop (Ist-Stand):
Nutzer-Wunsch ──▶ Reflex / Vektor / LLM ──▶ Talent feuert einmal ──▶ „✓ Erledigt“
                                                                      (keine Rückkopplung)
```

Das führt zu drei spürbaren Lücken im Alltag:
1. **Stumme Korrekturen gehen verloren:** Wenn der Nutzer eine Aktion unmittelbar per `Strg+Z` / `Undo` zurücksetzt oder eine gelbe Vorschau-Karte verwirft, vergisst Balo diesen Widerspruch sofort. Beim nächsten ähnlichen Wunsch führt er denselben Fehler kommentarlos erneut aus.
2. **Kein Nachfühlen nach der Ausführung:** Schreibende Talente prüfen noch nicht, ob der reale Sensorzustand (Monitor-Helligkeit, aktiver PipeWire-Ausgang, Niri-Fokus, Nachtlicht) tatsächlich dem Zielzustand entspricht.
3. **Getrennte Sinnesbahnen:** Ereignisse aus `balonix_event_daemon.py` (Monitor-/Audio-Hotplug, Kreativ-App bei aktivem Nachtlicht, Speicherwarnung), `flow_protection.rs` (Render-Erkennung) und dem Schmerzgedächtnis (`PainMemoryEvent`) melden sich nicht über einen einheitlichen Rückkanal an Balo und die Dynamic Island (Pill).

---

## 2. Entscheidung: Vier geschlossene Regelkreise (0 % Dauer-LLM)

BalonixOS erweitert Balo schrittweise von einem Einbahnstraßen-Router zu einem **geschlossenen Nervensystem (Closed-Loop)** — streng unter dem **0-MB-VRAM-Standby-Axiom** (alle Hintergrund-Sensoren und Rückmelde-Prüfungen laufen deterministisch in Rust bzw. über vorhandene On-Demand-Vektoren, **niemals** über ein dauerhaft laufendes Sprachmodell).

```text
Closed-Loop (Zielbild):
Signal / Wunsch ──▶ Reflex / Vektor ──▶ Widerspruchs-Check ──▶ Aktion
       ▲                                                          │
       └──── Lernen & ehrliche Rückmeldung ◀── Nachfühlen/Undo ◀──┘
```

### Kreis 1 — Widerspruchs- & Undo-Gedächtnis mit ehrlicher Rückmeldung *(Phase 1 — verbindlich umgesetzt)*

- **Speicherort (Write-Fence nach ADR-0008):** `~/.local/share/balonix/state/feedback_memory.json` (Dateirechte `0600`) plus flüchtiger Kurzzeit-Anker `last_executed_action.json`. Das Git-Repo `~/balonixOS` bleibt sauber.
- **Auslöser (Widerspruchs-Signale):**
  1. **`Undone`:** Jede Rücknahme über `balo-harness undo` (Pill-Button / Settings) oder den Chat-Befehl `undo` / `rückgängig` / `strg+z`.
  2. **`Discarded`:** Jedes bewusste Verwerfen einer gelben Transaktions-Vorschau in der Pill (`balo-harness record-discard`).
- **Wiedererkennung (eine Entscheidungsfunktion nach R-01, keine Wortlisten):**
  `FeedbackMemory::match_contradiction` erkennt bei einer späteren schreibenden Anfrage denselben oder einen sehr ähnlichen Wunsch über drei transparente Verfahren:
  1. **Exakte normalisierte Formulierung** (`score = 1.0`),
  2. **Semantische Vektor-Nähe** über `embeddinggemma-2` (Cosinus-Ähnlichkeit `≥ 0.82`, erkennt auch Umformulierungen und Mischsprache ohne extra LLM-Aufruf),
  3. **Normalisierte Inhalts-Token-Überlappung** (Jaccard `≥ 0.70`, mindestens 2 aussagekräftige Tokens — funktioniert auch im 0-MB-VRAM-Standby ohne laufenden Embedding-Worker).
- **Ehrliche Kommunikation statt heimlicher Umleitung:**
  Bei einem aktiven Treffer hält Balo vor der automatischen Ausführung inne und meldet dem Nutzer klar, dass eine solche oder sehr ähnliche Aktion zuvor schon einmal ausgeführt und zurückgesetzt (bzw. verworfen) wurde — mit Zeitangabe und Zähler sowie direkter **A/B-Auswahl** (`ab_choices` in `WindowPill.tsx`):
  - **`[A]` Trotzdem jetzt ausführen** (`feedback_confirm:<id>`): Bestätigt den Wunsch, beruhigt die Warnung (`confirmed_override_count += 1`, Cooldown) und führt die Anfrage ohne erneute Rückfrage aus.
  - **`[B]` Abbrechen / etwas anderes gemeint** (`feedback_cancel:<id>`): Führt nichts aus (0 LLM-Tokens) und hält die Warnung aktiv.
- **Anti-Nerv- & Privatsphäre-Invarianten:**
  - **Ring-0-Schutz (ADR-0018):** Eingaben oder Zusammenfassungen mit sensiblen Tresorpfaden (`SafetyCage::is_sensitive_user_path` / `BlackForbidden`) werden **niemals** im Rückmelde-Gedächtnis gespeichert.
  - **Kein Endlos-Nerven:** Ein einmaliger Widerspruch verfällt nach **7 Tagen** automatisch und beruhigt sich sofort, sobald `confirmed_override_count >= revert_count`. Wird dieselbe Aktion erneut zurückgesetzt, steigt `revert_count` und die Warnung erwacht wieder.
  - **Volle Transparenz & Amnesie:** Alle Einträge sind über `balo-harness feedback-list` und `balo-harness status` einsehbar, per `balo-harness feedback-delete <id>` einzeln löschbar und werden bei `balo-harness memory-clear` (1-Klick-Amnesie) restlos mitgelöscht.

### Kreis 2 — Propriozeption / Post-Action-Verify *(Phase 2 — verbindlich umgesetzt)*

- Schreibende Takt-1/2-Talente (`studio/mod.rs`, `connectivity.rs`) prüfen ~150 ms nach der Ausführung in [`harness/post_verify.rs`](../../system/llm-agent/orchestrator/src/harness/post_verify.rs) über dieselben deterministischen Sensoren (`wpctl get-volume`, `wpctl status`, `balonix_brightness.json`, `pgrep -x wlsunset`) nach.
- Weicht der gemessene Ist-Zustand vom Zielzustand ab, stuft `format_verified_action` das führende `✓` automatisch auf `⚠` herunter und meldet die Abweichung ehrlich (z. B. *„Ziel 80 % erwartet, PipeWire meldet 35 %“*). Ist ein Sensor nicht erreichbar (`Unavailable`), bleibt die Meldung ohne Fehlalarm erhalten.

### Kreis 3 — Deterministische Rückenmarks-Reflexe *(Phase 3 — geplant)*

- Einheitlicher Event-Bus zwischen `balonix_event_daemon.py` (Monitor-/Audio-Hotplug, farbverbindliche Kreativ-App ↔ Nachtlicht, PipeWire-XRuns, knapper Speicher), `flow_protection.rs` (Render-Schutz) und dem Rust-Orchestrator — streng bei 0 % GPU-Last und 0 % Dauer-LLM.
- Jede autonome Reflex-Aktion (z. B. automatisches Nachtlicht-Pausieren bei aktiver Grafik-App) bleibt in Zone Grün und erzeugt einen sofort rückgängig machbaren Eintrag.

### Kreis 4 — Spürbares Körper-Feedback in der Dynamic Island *(Phase 4 — geplant)*

- Die AGS4/Astal-Pill (`configs/astal/`) zeigt aktive Körperzustände (Flow-Schutz, Schmerzgedächtnis-Chip, Verifikations-Warnung, `balo-immune`-Blockade) dezent ohne Rahmen (`border: none`) mit 1-Klick-Detailansicht und 1-Klick-Undo an.

---

## 3. Bewusste Grenzen & Nicht-Ziele

1. **Kein 24/7-Hintergrund-LLM:** Große Sprachmodelle laufen weiterhin streng on-demand (Finish-to-Standby, 0 MB VRAM im Leerlauf).
2. **Kein Online-Gewichts-Training:** Das Lernen erfolgt ausschließlich über transparente, einsehbare und löschbare Datenstrukturen unter `~/.local/share/balonix/state/` — niemals durch unkontrollierbare Modell-Mutationen.
3. **Kein Pixel-Scraping fremder Apps:** Rückkopplung nutzt deterministische OS-Schnittstellen (Niri-IPC, PipeWire, Systemd, Nix, MCP) statt kontinuierlicher Screenshots.

---

## 4. Abnahme-Gates (Phase 1)

1. `nix develop ~/balonixOS --command cargo fmt --check`
2. `nix develop ~/balonixOS --command cargo clippy --all-targets -- -D warnings`
3. `nix develop ~/balonixOS --command cargo test` (neue reine Unit- & Integrations-Tests für Exakt-, Token-, Vektor-Matching, Cooldown/Bestätigung, Wieder-Auslösen nach erneutem Undo, Privacy-Filter, `memory-clear` — ohne Seiteneffekte nach R-05, ohne `#[ignore]` nach R-07).
4. `python3 scripts/quality/ratchet.py --check` (keine neuen Dateien > 1000 Zeilen, keine neuen Wortlisten, keine `TODO`/`FIXME`).
5. `bash scripts/gate-check.sh` und `nix flake check ~/balonixOS`.
