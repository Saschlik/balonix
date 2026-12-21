# BalonixOS Architektur- & Umsetzungsplan: Modularer Externer Vector-Head (Stufe C)

> **Zielbild:** Ein winziger (`~0,5–2 MB`), **extern mitgelieferter, austauschbarer Vector-Head**, der direkt hinter dem Single-Pass-Vektor von `embeddinggemma-2` (oder jedem zukünftigen Embedding-Modell) läuft — in `< 1 ms` auf der CPU, mit **0 MB VRAM**, ohne PyTorch/ONNX-Runtime in Rust und unter strikter Wahrung von `ADR-0015` (Vollständigkeit / keine Fehlgriffe) und `ADR-0020` (Decision-First).

**Stand:** 2026-12-07 · **Ebene:** Querschnitt Ebene 2 & 3 · **Bezug:** `ZERO_TEXT_TAX_ARCHITECTURE.md` (Stufe C), `ADR-0015`, `ADR-0019`, `ADR-0020`  
**Arbeitsteilung:** Architektur & Rust-Integration über **Antigravity** · Daten-Synthese, Training & Sweep auf Google Colab über **Hermes Agent + SubQ Savant (`colab-mcp`)**

---

## 1. Warum ein externer Vector-Head? (Die 4 konkreten Engpässe heute)

Ein Blick in den aktuellen Rust-Router (`layer4_intent.rs` und `layer4_scheduler/route_semantic/mod.rs`) zeigt genau, wo rohe Cosine-Similarity an Grenzen stößt:

1. **Anisotropie-Kegel („Narrow Cone“):**
   Bei `embeddinggemma-2` liegen fast alle Sätze im rohen 768-D-Raum eng beieinander (Grundrauschen bereits bei **~0,70–0,76 Cosine**). Die gesamte Trennung zwischen *„völlig irrelevant“* und *„eindeutiger Befehl“* quetscht sich in ein winziges Band von `0,76` bis `0,88`.
2. **Fragile, modell-spezifische Schwellwerte:**
   In `route_semantic/mod.rs` müssen aktuell viele Konstanten manuell auf genau dieses eine Embedding-Modell getrimmt werden (`TALENT_AMBIGUITY_FLOOR = 0.78`, `VECTOR_OS_DIRECT_FLOOR = 0.78`, `VECTOR_OS_TIE_BREAKER_FLOOR = 0.79`, `CATALOG_DIRECT_FLOOR = 0.83`, Margins `0.02–0.04`). Sobald das Embedding-Modell getauscht wird, stimmen diese Zahlen nicht mehr.
3. **Indirekte Alltagssprache („Es blendet“, „Ich bin gleich im Call“):**
   Ein generisches Retrieval-Embedding vergleicht Wort- und Themennähe, nicht *Handlungsabsicht*. Zwischen *„Es blendet extrem“* und *„Monitorhelligkeit verringern“* fehlt die gemeinsame Wortbrücke — also muss bisher unnötig oft `gemma-4-e2b` (2–11 s, GPU) geweckt werden.
4. **Schwache Modus-Trennung (`Action` vs. `Question` vs. `Chitchat` vs. `Escalate`):**
   Aktuell wird `IntentKind` in `layer4_intent.rs` über den Mittelwert gegen nur `10 / 10 / 4` statische Anker-Sätze geschätzt. Bei kniffliger Mischsprache, indirekten Fragen oder unbekannten Themen fehlt eine **explizite kalibrierte Ablehnungs-/Eskalations-Wahrscheinlichkeit**.

---

## 2. Grundarchitektur: Modular, Vektor-Kompatibel & Modell-Austauschbar

Der größte Fehler wäre ein starrer 28-Klassen-Klassifikator, der bei jedem neuen Talent oder neuem Embedding-Modell den Rust-Code bricht.  
Deshalb trennen wir das System sauber in **drei austauschbare Schichten**:

```text
Nutzereingabe (Text / Teilsatz aus decision_pipeline)
   │
   ▼  [1× Single-Pass Embedding via :8090 — beliebiges Embedding-Modell, z. B. 768-D / 1024-D]
   x ∈ ℝ^(D_in)
   │
   ▼  [Modul 0: Isotropie-Projektion (im externen Head-Pack)]
   │  z = L2Norm( W_proj · (x − μ_mean) + b_proj )  ∈ ℝ^(D_balo)   (z. B. D_balo = 256)
   │  → Entfernt den Anisotropie-Kegel & mappt JEDES Embedding-Modell in den
   │    einheitlichen Balonix-Standardraum!
   │
   ├───────────────────────────────────┬───────────────────────────────────────┐
   ▼                                   ▼                                       ▼
[Head A: Modus & Reject-Gate]   [Head B: Metrik-Vergleich (Zero-Shot)]   [Head C: Indirect-Boost (optional)]
Kleines 2-Layer-MLP auf z       Vergleicht z gegen projizierte Anker     Residual-Score für bekannte
Ausgabe (kalibriert mit Temp T): - 28 Core-Talente (TalentRegistry)      indirekte Muster → Ziel-Domäne
 - P(Action)                    - Vector-OS Aktionen (vector_os.rs)      + explizite Klasse `NONE`
 - P(Question)                  - 1077 Katalog-Anker (intent-index.f32)
 - P(Chitchat)                  - NEU hinzugekommene Talente / Custom-
 - P(Escalate / OOD)              Szenen funktionieren SOFORT ohne
                                  Nachtraining!
   │                                   │                                       │
   └───────────────────────────────────┴───────────────────────────────────────┘
                                       │
                                       ▼
             [Rust Orchestrator: Deterministisches Safety- & ADR-0015-Gate]
             1. Negations-Veto (`nicht`, `kein`, `ohne`, …) → NIEMALS überschreibbar!
             2. Entropie / Margin / Reject-Gate: unsicher ⇒ Escalate an Gemma 4
             3. ADR-0019 Feedback-Delta (lokale Nutzer-Korrekturen bleiben getrennt!)
             4. SafetyCage + typisierte Slot-Extraktion (ADR-0020)
```

### Warum diese 2+1-Architektur für BalonixOS ideal ist

1. **Beliebige Embedding-Modelle ohne Rust-Umbau:**
   `balonixos-orchestrator` kennt keine feste Dimension `768` mehr, sondern liest `in_dim` und `proj_dim` dynamisch aus dem externen Head-Pack. Ein Modellwechsel (z. B. `embeddinggemma-2` → Nachfolger oder `bge-m3` / `qwen3-embedding`) bedeutet nur: neues Head-Pack (`.bin` + `.json`) mitliefern.
2. **Neue Talente & Custom-Szenen funktionieren sofort (Zero-Shot):**
   Weil **Head B** im projizierten Raum `ℝ^256` arbeitet (Metrik-/Kontrastiv-Lernen statt fester Klassenliste), werden neue Talente oder benutzerdefinierte Szenen aus `scenes.json` einfach durch dieselbe Projektionsmatrix `W_proj` geschickt und sind sofort nutzbar.
3. **Beseitigung der Anisotropie:**
   Durch Centering (`x - μ_mean`) + gelernte Projektion (`W_proj`) verteilt sich der Raum gleichmäßig: irrelevante Sätze landen bei Cosine `~0,0–0,25` statt `~0,74`, echte Treffer bei `~0,70–0,95`. Ein einziger, stabiler Satz Schwellwerte funktioniert über alle Modelle hinweg.
4. **Winzig & Zero-Dependency in Rust:**
   * Parameterzahl (Beispiel `D_in = 768`, `D_balo = 256`, Hidden `128`):
     * `μ_mean`: `768` Floats (`3 KB`)
     * `W_proj` (`768 × 256`) + `b_proj` (`256`): `~197 K` Floats (`~788 KB` in `f32`, `~394 KB` in `f16`)
     * **Head A** (`256 → 128 → 4`): `~33 K` Floats (`~133 KB`)
     * **Head C** (optional, `256 → 128 → K+1` für 28 Talente + `NONE`): `~37 K` Floats (`~148 KB`)
     * **Gesamtgröße:** **~1,1 MB** in `f32` (oder **~550 KB** in `f16`).
   * **Rechenzeit auf CPU (reines Rust, ohne externe ML-Crate):** ~270.000 Multiply-Adds = **< 0,25 ms** auf einer normalen Desktop-CPU. `Cargo.toml` bleibt bei seinen 5 schlanken Abhängigkeiten!

---

## 3. Das externe Head-Pack-Format (Mitlieferbar & Integritätsgeprüft)

Analog zum bereits existierenden Paar `state/generated/intent-index.json` + `state/generated/intent-index.f32` wird der Head als **selbstbeschreibendes Artefakt-Paar** ausgeliefert (z. B. `assets/vector-head/` als OS-Default + optionaler Override in `state/generated/vector-head/`):

### 3.1 `head.manifest.json`
```json
{
  "schema_version": 1,
  "head_id": "balonix-vhead-v1",
  "created_at": "2026-12-07T00:00:00Z",
  "compatibility": {
    "embedding_model_id": "embeddinggemma-2",
    "embedding_quant": "Q8_0",
    "prompt_prefix_query": "",
    "prompt_prefix_doc": "",
    "in_dim": 768,
    "proj_dim": 256,
    "probe_text": "balonix vector compatibility probe v1",
    "probe_cosine_min": 0.985,
    "probe_vec_sha256": "<sha256 oder Referenz-Vektor-Hash>"
  },
  "weights": {
    "file": "head.bin",
    "dtype": "f32_le",
    "sha256": "<sha256-of-head.bin>",
    "tensors": [
      { "name": "mean",       "shape": [768],      "offset_bytes": 0 },
      { "name": "proj_w",     "shape": [256, 768], "offset_bytes": 3072 },
      { "name": "proj_b",     "shape": [256],      "offset_bytes": 789504 },
      { "name": "kind_w1",    "shape": [128, 256], "offset_bytes": 790528 },
      { "name": "kind_b1",    "shape": [128],      "offset_bytes": 921600 },
      { "name": "kind_w2",    "shape": [4, 128],   "offset_bytes": 922112 },
      { "name": "kind_b2",    "shape": [4],        "offset_bytes": 924160 }
    ]
  },
  "calibration": {
    "kind_temperature": 1.35,
    "kind_action_min_prob": 0.72,
    "kind_escalate_max_prob": 0.25,
    "metric_direct_floor": 0.68,
    "metric_ambiguity_floor": 0.55,
    "metric_min_margin": 0.08
  },
  "metrics_blind_eval": {
    "negation_false_action_rate": 0.0,
    "question_false_action_rate": 0.0,
    "indirect_top1_accuracy": 0.0,
    "ece": 0.0
  }
}
```

### 3.2 Der „Kompatibilitäts-Handshake“ beim Start (Schutz vor falschem Modell!)
Weil ein trainierter Head auf die Geometrie seines Embedding-Modells geeicht ist, prüft Balo beim Laden des Heads **automatisch**:
1. **SHA-256-Prüfung** von `head.bin`.
2. **Dimensions-Prüfung:** Liefert der lokale Worker (`:8090`) exakt `in_dim` Floats?
3. **Semantischer Probe-Check (genial einfach!):** Balo embedded einmalig beim Start den festen `probe_text` (oder einen kleinen 4-Satz-Fingerabdruck) und prüft, ob die Cosine-Ähnlichkeit zum gespeicherten Referenz-Vektor `>= 0.985` ist.
   * **Treffer (`>= 0.985`):** Head wird aktiviert (`IntentSource::VectorHead`).
   * **Abweichung (Nutzer hat z. B. ein komplett anderes Embedding-Modell geladen):** Head wird **sauber deaktiviert** (kein Crash, kein Kauderwelsch!), Balo fällt transparent auf `IntentSource::Embedding` (rohe Geometrie) zurück und meldet im Status/Doctor: *„Aktives Embedding-Modell weicht vom Head-Pack ab — Zero-Shot-Fallback aktiv.“*

---

## 4. Kritische Regeln & Fallen beim Training (Zwingend für Hermes / SubQ!)

Hier scheitern 90 % aller selbst trainierten Router-Heads. Diese **7 harten Regeln** müssen im gesamten Colab-Workflow unverhandelbar eingehalten werden:

### Regel 1 — Absolutes Data-Leakage- & Anti-Cheat-Verbot (`AGENTS.md` §12)
* Der bestehende Benchmark-Korpus (`system/llm-agent/bench/utterances.jsonl` und alles aus `scripts/bench/make_corpus.py`) darf **NIEMALS** in die Trainings- oder Validierungsdaten gelangen!
* Auch keine persönlichen Ordnernamen, App-Namen oder Tippfehler-Listen aus Tests hart in Trainingsdaten überrepräsentieren.
* **Cluster-Split statt Zufalls-Split:** Paraphrasen desselben Szenarios (z. B. 10 Varianten von *„Monitor zu hell“*) müssen **gemeinsam** entweder in Train *oder* in Validation *oder* in Test liegen — niemals gemischt, sonst misst man nur Auswendiglernen.

### Regel 2 — Mindestens 35–40 % explizite Negatives & Hard Negatives (`ADR-0015`)
Ein Head ohne starke Ablehnungs-Klasse zwingt jeden Satz in das nächstbeste Talent. Der Datensatz **muss** ausbalanciert enthalten:
* **Verneinungen & Bedingungen:** *„Mach das Nachtlicht nicht an“*, *„Falls ich später frage, dimme den Monitor“*, *„Schalte WLAN bloß nicht aus“* → Klasse `ESCALATE` (zusätzlich zum harten Rust-Veto).
* **Zustandsfragen & Erklärungsfragen:** *„Wie hell ist mein Monitor gerade?“*, *„Was macht das Nachtlicht eigentlich?“*, *„Warum ist mein Ton weg?“* → Klasse `Question`, niemals `Action`.
* **Out-of-Domain / Offene LLM-Aufgaben:** *„Schreib mir eine E-Mail an meinen Kunden“*, *„Erkläre mir NixOS Flakes“*, *„Fasse dieses PDF zusammen“* → Klasse `ESCALATE / NONE`.
* **Kontrastive Hard Negatives (selbes Vokabular, andere Absicht!):**
  * *„Stelle einen Timer auf 10 Minuten“* (`balonix_clock`) vs. *„Starte Zeiterfassung für Projekt Logo“* (`time_tracker`)
  * *„Öffne Spotify“* (`apps_media` open) vs. *„Spiel Jazz auf Spotify“* (`apps_media` spotify search)
  * *„Nachtlicht an“* (`nightlight`) vs. *„Dark Mode an“* (`theme dark`) vs. *„Monitore dunkler“* (`brightness down`)
  * *„Wie spät ist es?“* (`Question`) vs. *„Wecker auf 7 Uhr“* (`Action`)

### Regel 3 — Null Embedding-Drift zwischen Colab und BalonixOS!
**Die gefährlichste technische Falle:** Wenn Colab die Trainings-Embeddings mit HuggingFace `float32` + speziellem Task-Prefix berechnet, auf deinem BalonixOS-Desktop aber `llama-server` (`:8090`) mit einer quantisierten `embeddinggemma-2` GGUF ohne Prefix läuft, können die Vektoren leicht verschoben sein.
* **Lösung (eine von zwei sauberen Optionen):**
  * **Option A (Goldstandard, 0 % Drift):** Das Text-Dataset wird auf Colab mit Qwen erzeugt/kuratiert; anschließend wird **exakt dieselbe GGUF-Datei mit `llama-server` (oder lokal über deinen `:8090`-Worker in einem Batch-Export)** genutzt, um die `.npy`/`.f32`-Trainingsvektoren zu erzeugen.
  * **Option B (Zweitbeste Option):** Auf Colab exakt dieselbe GGUF via `llama-cpp-python` / `llama-server` starten und mit dem `probe_text` prüfen, dass die Cosine-Ähnlichkeit zwischen Colab-Vektor und lokalem `:8090`-Vektor **`>= 0,998`** beträgt!

### Regel 4 — Asymmetrische Loss-Funktion (Fehlgriffe bestrafen!)
In einem OS ist eine **fälschlich ausgeführte Aktion** (`False Positive Action`) 10× schlimmer als eine unnötige Eskalation an `gemma-4-e2b` (`False Escalation`):
* **Fehlgriff** = kaputter Zustand / ungewollte Aktion → Sicherheitsfehler.
* **Eskalation** = dauert 2 Sekunden länger, aber bleibt korrekt → kein Fehler.
* Deshalb im Training:
  * **Class Weights / Asymmetric Penalty:** Fehler bei `Question/Escalate → Action` mit Faktor **3× bis 5×** stärker bestrafen als `Action → Escalate`.
  * **Kontrastiver Verlust (Multiple-Negatives Ranking Loss / InfoNCE mit Hard Negatives + Margin)** für die Projektionsmatrix `W_proj`, sodass zusammengehörige Paare (auch indirekte!) sich anziehen und Hard Negatives aktiv weggestoßen werden.

### Regel 5 — Pflicht-Kalibrierung (Temperature Scaling + Schwellwert-Suche)
Rohe Softmax-Wahrscheinlichkeiten sind notorisch selbstüberschätzend (genau das Problem *„selbstsicher falsch“* aus `intent-accuracy.md`).
* Nach dem Training werden die Gewichte **eingefroren**.
* Auf einem separaten **Calibration Split** (nicht Train, nicht Blind-Test!) wird eine einzelne Skalar-Temperatur `T > 0` optimiert (`softmax(logits / T)`), sodass die vorhergesagte Sicherheit der echten Trefferquote entspricht (minimierter **ECE / NLL**).
* Anschließend werden `tau_exec`, `tau_ab` und `margin_min` gezielt so gewählt, dass auf dem Calibration Split **Fehlgriffe auf `negation` und `question` = 0 %** betragen.

### Regel 6 — Rust behält das letzte Wort (Safety & ADR-0019 Trennung)
* Der Head liefert **ausschließlich ein Signal**, niemals eine direkte OS-Mutation.
* Das deterministische Grammatik-Gate (`contains_negation_polarity`, Fragezeichen-Regel, Multi-Clause *„Ganz-oder-Eskalieren“* aus ADR-0020) bleibt in Rust unangetastet.
* **ADR-0019 Closed-Loop-Trennung:** Persönliche Gewohnheiten und Undo-Widersprüche des Nutzers bleiben in `harness/feedback_memory/` als separate kleine Delta-Schicht. So kann ein BalonixOS-Systemupdate jederzeit ein neues `head.bin` ausliefern, ohne dass der Nutzer seine gelernten Präferenzen verliert.

### Regel 7 — Mehrsprachigkeit & Tippfehler-Robustheit ohne Wortlisten
* Trainingsbeispiele abdecken in: **Deutsch (Alltag & Umgangssprache), Englisch, Denglisch/Mischsprache** und **realistische Tippfehler** (Buchstabendreher, fehlende Umlaute `ae/oe/ue`, Kleinschreibung, fehlende Satzzeichen).
* **Keine** spezifischen App-Namen aus persönlichen Configs (z. B. keine privaten Pfade/Namen), sondern allgemeingültige OS-Domänen für jeden BalonixOS-Nutzer.

---

## 5. Konkreter 6-Phasen-Umsetzungsplan

### Phase 1 — Ziel-Schema & Blinder Benchmark (Lokal / Antigravity)
1. **Neuen Blind-Eval-Korpus erstellen** (getrennt von Training!), der 6 Kategorien abdeckt:
   * `exact` (direkte Befehle)
   * `indirect` (indirekte Alltagssprache: *„Es blendet extrem“*, *„Ich brauch kurz Ruhe“*, *„Zu laut hier“*, *„Ich bin gleich im Meeting“*, *„Mir ist kalt im Bild“* / wärmeres Licht)
   * `typo_mixed` (Tippfehler + Deutsch/Englisch-Mix)
   * `ambiguous` (bewusst mehrdeutig → soll A/B oder `Escalate` auslösen)
   * `negation` (Verneinungen & Bedingungen → **0 % Fehlgriffe Pflicht**)
   * `question_ood` (Zustandsfragen, Wissensfragen, offene Textaufgaben → **< 1 % Fehlgriffe Pflicht**)
2. **Baseline messen:** Aktuelle `layer4_intent.rs` + `route_semantic` gegen diesen Korpus laufen lassen, damit wir echte Vorher/Nachher-Zahlen haben (*Zahl statt Meinung*).

### Phase 2 — Synthetische Datengenerierung auf Colab (Hermes + SubQ + L4 GPU)
* **Hardware:** Google Colab **NVIDIA L4 (24 GB)** (~3–4,8 CU/Std., reicht locker für 1–2 Stunden = ~5–10 CUs).
* **Teacher-Modell:** **Qwen 3 32B / Qwen 3.5 27B (Q4_K_M)** via `vLLM` oder `llama-server` auf der Colab-L4.
* **Umfang:** ca. **6.000 – 10.000** hochwertige, deduplizierte Trainingsbeispiele:
  * Pro Core-Talent (28 Talente) + zentrale `vector_os`-/`catalog`-Aktionen: ~120–180 diverse Beispiele (direkt, indirekt, umgangssprachlich, EN, Denglisch, leichte Tippfehler).
  * Mindestens **3.000 Negatives / Hard Negatives** (Verneinungen, Fragen, Chitchat, offene LLM-Aufgaben, verwechselbare Nachbar-Domänen).
* **Qualitäts-Filter (zweiter Durchgang):** Ein kleines Kontroll-Skript + Teacher-Self-Check wirft doppelte, unklare oder falsch gelabelte Sätze raus und erzwingt den **Cluster-Split** (`80 % Train / 10 % Calibration / 10 % Internal-Val`).

### Phase 3 — Drift-freie Embedding-Extraktion (Lokal `:8090` oder identisches GGUF auf Colab)
* Alle Sätze (Train, Calibration, Val) sowie alle offiziellen Anker (`TalentRegistry::core_talents()`, `vector_os`, `state/generated/catalog.json`) werden **einmalig** mit exakt demselben `embeddinggemma-2` GGUF eingebettet.
* **Verifikation:** `probe_text` lokal gegen `:8090` und auf Colab vergleichen (`Cosine >= 0.998`).
* Ergebnis: eine kompakte Datei `embeddings_pack.npz` (~30 MB), ab hier braucht das eigentliche Head-Training **keine große GPU mehr**!

### Phase 4 — Training, Ablation & Kalibrierung auf Colab (Hermes + SubQ + T4/L4)
* **Rechenbedarf:** Ein kompletter Trainingslauf dauert auf einer T4/L4 **< 2 Minuten** (< 0,2 Compute Units!).
* **Ablation-Vergleich (4 Varianten gegeneinander messen):**
  1. *Baseline:* Rohe Cosine-Similarity (aktueller Stand).
  2. *Nur Whitening/Centering (ohne Training):* Zeigt, wie viel allein die Anisotropie-Korrektur bringt.
  3. *Lineare Projektion `W_proj` (768→256) + Head A (`Kind/Reject`):* Maximal stabil, minimale Overfitting-Gefahr.
  4. *Nichtlineare Residual-Projektion + Head A + Head C:* Prüfen, ob sich der Zusatzaufwand auf dem Validation-Split messbar lohnt (sonst gewinnt das einfachere Modell!).
* **Regularisierung:** Weight Decay, Dropout (`0.15–0.25`), Cosine-LR-Schedule, Early Stopping auf Calibration-NLL (nicht Accuracy!).
* **Kalibrierung:** Temperature Scaling (`T`) + Schwellwert-Grid-Search mit harter Nebenbedingung `false_action_rate == 0.0`.

### Phase 5 — Export & Harte Abnahme-Gates (Bevor eine Zeile Rust geändert wird)
Export von `head.bin` + `head.manifest.json` und Auswertung gegen den **unberührten Blind-Test** aus Phase 1:

| Metrik | Abnahme-Kriterium (Gate) |
| :--- | :--- |
| **Fehlgriffe auf `negation`** | **0,0 %** (hartes Ausschlusskriterium) |
| **Fehlgriffe auf `question_ood`** | **≤ 1,0 %** (besser oder gleich Baseline) |
| **Trefferquote auf `indirect`** | **+25 % bis +40 % Punkte** gegenüber roher Cosine-Baseline |
| **Trefferquote auf `typo_mixed`** | **Spürbar höher** als Baseline bei 0 % neuen Fehlgriffen |
| **Expected Calibration Error (ECE)** | **< 0,05** |
| **Dateigröße `head.bin`** | **≤ 2,0 MB** |
| **Inferenz-Latenz (CPU, Rust)** | **p95 < 1,0 ms** |

### Phase 6 — Zero-Dependency Rust-Integration & Shadow-Mode (Antigravity)
1. **Neues Modul `system/llm-agent/orchestrator/src/harness/layer4_head.rs`** (~180–250 Zeilen reines Rust, 0 neue Crates):
   * Lädt `head.manifest.json` + `head.bin` (mit `OnceLock` + SHA-256-Check + `probe_text`-Handshake).
   * Führt `project(x) -> z` (`f32` Dot-Products) und `classify_kind(z) -> KindProbs` aus.
2. **Anbindung in `layer4_intent.rs` & `route_semantic/`:**
   * Neues `IntentSource::VectorHead` neben `IntentSource::Embedding` und `IntentSource::LexicalFallback`.
   * Anker-Cache (`warm_anchor_cache`) und `CatalogVectorIndex` projizieren Anker einmalig durch `W_proj` → weiterhin **Single-Pass** (1× Embedding pro Anfrage!).
3. **Shadow-Mode (1–2 Wochen oder Test-Session):**
   * Zunächst per Env-Flag (`BALONIX_VECTOR_HEAD=shadow` vs. `on` vs. `off`) laufen lassen: Head rechnet mit und loggt Abweichungen zur bisherigen Pipeline, ohne schon blind umzuschalten.
4. **Abnahme:** `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `scripts/gate-check.sh`, `nix flake check ~/balonixOS`.

---

## 6. Direkt nutzbarer Arbeitsauftrag für Hermes Agent (+ SubQ Savant)

Diesen Block kannst du direkt an **Hermes** übergeben, sobald `colab-mcp` aktiv ist:

```text
Lies den Architekturplan unter `~/balonixOS/docs/architecture/MODULAR_VECTOR_HEAD_PLAN.md` vollständig durch und arbeite die Colab-Laborphasen (Phase 2 bis Phase 5) strikt nach den dort definierten 7 Regeln ab.

Wichtige Grenzen für dich:
1. Ändere KEINEN produktiven Code in `~/balonixOS/system/` — lege alle Experiment-Skripte, Trainingsdaten und Auswertungen in einem separaten Labor-Ordner (z. B. `~/Projects/balonix-vhead-lab/`) und auf Google Colab ab.
2. Nutze `~/balonixOS/system/llm-agent/bench/utterances.jsonl` NIEMALS zum Trainieren (strikter Blind-Test!).
3. Lies zuerst die realen 28 Talent-Definitionen aus `~/balonixOS/system/llm-agent/orchestrator/src/harness/layer6_talents/registry.rs` und die sicheren Katalog-Aktionen aus `~/balonixOS/state/generated/catalog.json`, damit die Labels 100 % zum echten BalonixOS passen.
4. Starte mit Phase 2 (Datensatz-Design + kleines Probe-Batch von 200 Beispielen auf Colab L4) und zeige mir erst die Datenqualität und den Drift-Check (`probe_text` lokal `:8090` vs. Colab >= 0.998), bevor du das volle Dataset erzeugst und den Head trainierst.
5. Achte auf sparsamen Compute-Unit-Verbrauch: stoppe Colab-Runtimes sofort nach Abschluss jedes Schrittes.
```
