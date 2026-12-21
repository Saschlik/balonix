# Reranker + Decision-Head – Prototyp-Bericht

**Stand:** 15.12.2026 · Branch `research/rerank-head` · Maschine: x86_64, 12 Kerne, CPU-only, kein GPU-Einsatz
**Ort des Prototyps:** `research/rerank-head/` · produktiver Rust-Code unverändert

## Methode

Die semantische Stufe wurde als Python-Port nachgebaut (Schwellwerte, Reihenfolge,
Verneinungs-Polarität, Kind-Erkennung – 1:1 aus `route_semantic/mod.rs`,
`catalog_index.rs` und `layer4_intent.rs`). Die Embeddings kommen vom echten
`embeddinggemma-2`-Server (llama.cpp, Q8_0, CPU), der Index ist der echte
`intent-index.f32` (1077 Texte, 137 Aktionen, dim 768).

**Grenze:** ein Port, kein Aufruf des Rust-Binaries. Die 16 Core-Talents und die
Vector-OS-Tools sind nicht enthalten (Anker liegen im Rust-`TalentRegistry`).

## Phase 0: Messbasis

844 Beispiele: 791 Äußerungen aus `scripts/bench/make_corpus.py` (gesät) plus
53 gezielte Ergänzungen (harte Verneinungen, Fragen, Parameter-Fälle, harte
Negative, Mehrdeutiges, EN/RU). Klassen: execute 81 · ask 4 · llm 463 · reject 296.

**Ist-Zustand mit den heutigen Schwellwerten** (`out/eval-baseline.json`):

| Kennzahl | vor Fix | nach Fix (Prototyp) |
|---|---|---|
| sicher falsch ausgeführt | 2 von 844 | **0** von 844 |
| korrekt ausgeführt | 45 von 52 (86.5 %) | 45 von 50 (**90.0 %**) |
| Trefferquote bei erwarteten Ausführungen | 55.6 % (45/81) | 55.6 % (45/81) |
| Reject exakt | 80.4 % | **95.3 %** |
| Reject sicher (nichts ausgeführt) | 99.3 % | **100 %** |
| LLM/Ask korrekt | 99.1 % | 99.1 % |
| Accuracy / macro-F1 | 0.880 / 0.623 | **0.932 / 0.656** |
| Top-1 / Top-3 / Top-6-Recall der erwarteten Aktion | 67.5 / 82.8 / 86.5 % (n=535) | unverändert (Ranking unberührt) |
| Routing-Mathematik | p50 **0.39 ms**, p95 **0.42 ms** | dito |

Die zwei sicher falschen Ausführungen (vor dem Fix):

- `lass secret scan sein` → `security_secret_scan` (0.912) – **„sein" fehlt in der Polaritätsliste**
- `what does the night light actually do?` → `display_toggle_nightlight` (0.864) – **englische Frage nicht als Frage erkannt**

### Fixes (nur Prototyp, als Patch-Vorschlag – Rust unverändert)

1. **Verneinung:** Ich habe *nicht* das bloße Token `"sein"` in die Polaritätsliste gelegt – das würde legitime Sätze blockieren („ich will, dass die Lautstärke 50 sein soll"). Stattdessen erkennt der Prototyp die geschlossene Wendung **„lass … sein"** (beide Tokens vorhanden). Gemessen: die Äußerung geht von `execute` (0.912) auf `reject`.
2. **Fragen:** Die Rust-Anker sind rein deutsch. Ich habe dem Prototyp **englische und russische Frage-Anker** hinzugefügt (geschlossene grammatische Klasse, keine Inhaltswort-Liste). Gemessen: die englische Frage löst keine Aktion mehr aus, `reject_safe` geht von 99.7 % auf 100 %.

Ergebnis nach beiden Fixes: **0 sicher falsche Ausführungen** (vorher 2), Reject exakt 80.4 % → 95.3 %.

### Warum Top-1 einmal 67.5 % und einmal 78 % ist

Beide Zahlen sind richtig, sie messen nur verschiedene Mengen:

- **67.5 %** (Phase 0): über alle **535** Beispiele mit erwarteter Aktion, gerankt gegen **alle 137** Aktionen – „steht die richtige Aktion auf Platz 1?"
- **78 %** (Reranker-Abschnitt): nur der Teil der 844, bei dem die erwartete Aktion **schon in den Top 6** liegt (**463**) – „wenn sie unter den Top 6 ist, steht sie dann auf Platz 1?" Das ist eine bedingte, dadurch leichtere Menge.

### Sind die beiden 86.5 % dasselbe?

Nein, Zufall: **Ausführungs-Präzision** = 45 richtige von 52 ausgeführten (86.5 %) und **Top-6-Recall** = 463 von 535 erwarteten Aktionen unter den ersten 6 (86.5 %). Verschiedene Zähler, verschiedene Nenner, keine gemeinsame Bedeutung. Nach den Fixes ist die Präzision 90.0 %, der Top-6-Recall unverändert 86.5 %.

### Herkunft der Labels (wichtig für den Head-Vergleich)

Die Labels sind **nicht** aus den Schwellwerten abgeleitet, aber sie sind auch nicht unabhängig annotiert:

- `execute` – erwartete Katalog-Aktion aus dem Korpus **und** sie ist Safe-Green **und** Zone green
- `llm` – erwartete Aktion existiert, ist aber nicht Safe-Green (Parameter, gelb/rot) oder es gibt keine
- `reject` – Verneinung oder Frage (aus der Korpus-Kategorie)
- `ask` – 4 handgebaute mehrdeutige Beispiele

**Konsequenz:** Für `execute` implementiert die Baseline genau die Regel, aus der das Label gebildet wurde – sie hat dort einen strukturellen Vorteil, den der Head erst aus Merkmalen lernen muss. Der Vergleich ist damit eher zu günstig für die Baseline, nicht für den Head. Für eine echte Bewertung bräuchte es unabhängig annotierte Labels.

Das ist der eigentliche Befund der Messbasis: Das Embedding findet die richtige
Aktion fast immer unter die ersten 6 (86.5 %), aber nur zu 67.5 % auf Platz 1.
Die Auswahl, nicht das Retrieval, ist das Problem.

## Phase 1: Mean-Centering

> [!WARNING]
> Überholt: Dieser Abschnitt zeigt den Stand vor dem QA-Audit (einseitiges Zentrieren).
> Korrigierte Werte siehe **Nachtrag 5** – die historischen Zahlen bleiben unverändert erhalten.

| Kennzahl | vorher | nachher |
|---|---|---|
| mittlere Kosinus-Ähnlichkeit zwischen verschiedenen Katalogtexten | **0.693** | **0.000** |
| p95 davon | 0.788 | 0.227 |
| Note der erwarteten Aktion (mean) | 0.880 | 0.361 |
| Top-1-Note der Ablenker (mean) | 0.896 | 0.392 |
| Ausführungen mit unveränderten Schwellen | 52 | **0** |

Das gemessene Grundrauschen (0.693 / p95 0.788) bestätigt den Kommentar im Code
(„~0.70–0.76"). Zentrieren entfernt die Anisotropie vollständig – aber mit den
alten Schwellen führt danach **nichts** mehr aus. Die Schwellen müssen neu
kalibriert werden, sonst ist die Änderung ein stiller Ausfall.

Der Floor-Sweep zeigt: beste Trennung nach Zentrierung bei Floor ≈ 0.50
(18 Treffer / 146 Ablenker), vorher bei 0.80 (65 / 725). Das Verhältnis wird
besser, die absolute Trennbarkeit bleibt schlecht: **die Kosinus-Note allein
ist kein guter Selektor** – weder vorher noch nachher.

## Phase 2: Reranker

Kandidaten, Lizenzen geprüft:

- `cross-encoder/mmarco-mMiniLMv2-L12-H384-v1` – **Apache-2.0**, mehrsprachig, 118M
- `BAAI/bge-reranker-v2-m3` – **Apache-2.0**, mehrsprachig, 568M
- `jinaai/jina-reranker-v2-base-multilingual` – **ausgeschlossen: CC-BY-NC-4.0**, nicht kommerziell nutzbar

Gemessen auf den Top 6, Dokumenttext = Titel + beste Katalogphrase
(`out/rerank-*.json`), n = 844 Anfragen, davon 463 mit erwarteter Aktion in den Top 6:

| Kennzahl | vorher | mmarco-mMiniLMv2 (118M) | bge-reranker-v2-m3 (568M) |
|---|---|---|---|
| Top-1 | 78.0 % | **62.2 %** | **85.1 %** |
| Top-3 | 95.7 % | 84.7 % | 96.5 % |
| MRR | 0.869 | **0.756** | **0.912** |
| Paar-AUC (richtige vs. übrige 5) | – | 0.784 | **0.901** |
| Latenz pro Anfrage | – | **81–86 ms** | **422 ms** |
| Latenz pro Paar | – | 13–14 ms | 70 ms |
| Modell-RAM (gemessen) | – | 418 MB | **1659 MB** |
| RSS-Spitze | – | 935 MB | 2073 MB |

- **Der kleine Reranker hilft nicht:** Er verbessert die Paar-Trennung (AUC 0.784),
  verschlechtert aber die Auswahl (Top-1 −15.8 Punkte, MRR −0.113). MS-MARCO-Passagen-
  Retrieval ist nicht Kommando-Intent.
- **Der große hilft deutlich** (Top-1 +7.1 Punkte, MRR +0.043, AUC 0.901) –
  aber er kostet das **Vierfache des Latenz-Budgets** und das **Fünffache des RAM-Budgets**.
- **Keiner der beiden erfüllt das Budget** (≤ 300 MB, ≤ 100 ms). Eine int8-Quantisierung
  würde den RAM schätzen lassen auf ~120 MB (mmarco) bzw. ~570 MB (bge) – *Schätzung,
  nicht gemessen*; mmarco bliebe dann im RAM-Budget, aber ohne Qualitätsgewinn,
  bge bliebe über dem RAM-Budget.

llama.cpp-Reranking wäre über die bestehende Infrastruktur möglich: `/rerank`
ist im Binary vorhanden, der laufende Server wurde aber ohne `--reranking`
gestartet (HTTP 501). Eine zweite Instanz mit `--reranking` und einem
Reranker-GGUF wäre der Weg ohne neue Laufzeit.

## Phase 3: Decision-Head

10 Merkmale, MLP 10→16→4, **dieselben 5 Folds für alle Varianten**
(`StratifiedKFold`, Seed 20261111), klassenausbalancierte Gewichte,
Temperatur-Skalierung auf den Out-of-Fold-Wahrscheinlichkeiten. Zwei
Entscheidungsregeln: `argmax` und **Kostenminimum** (Bayes-Regel auf der
Kostenmatrix, `out/head-results.json`).

Kostenmatrix (`true` → `pred`): falsche Ausführung **10**, Ausführung trotz
Rückfrage-Lage 5, unnötige Rückfrage 1, LLM statt Rückfrage 0.5, Ablehnung
eines echten Befehls 2.

| Variante | Accuracy | macro-F1 | sicher falsch | mittlere Kosten |
|---|---|---|---|---|
| feste Schwellen (nach Fixes) | **0.932** | **0.656** | 0 | **0.104** |
| a) nur Embedding, argmax | 0.600 | 0.455 | 10 | 2.077 |
| a) nur Embedding, Kostenminimum (T=0.75) | 0.695 | 0.435 | 0 | 0.211 |
| b) + mmarco, argmax | 0.656 | 0.470 | 6 | 2.017 |
| b) + mmarco, Kostenminimum (T=1.0) | 0.780 | 0.448 | 0 | 0.180 |
| c) + bge, argmax | 0.675 | 0.497 | 6 | 1.898 |
| c) + bge, Kostenminimum (T=1.0) | 0.786 | 0.458 | 0 | 0.166 |

Lesart:

- **Kein Head schlägt die festen Schwellen** (0.104). Der beste Head (c, bge)
  kostet 0.166 – und bge liegt außerhalb des Budgets. Die auslieferbare
  Variante (a) kostet 0.211.
- Jede Kostenminimum-Variante ist „sicher" (0 Fehlausführungen), weil sie
  **nie ausführt** (execute-Recall 0). Sicherheit durch Nichtstun ist kein
  Gewinn – die argmax-Varianten zeigen den Preis der Alternative (6–10 Fehler).
- Die Reranker-Merkmale verbessern die Kosten leicht (a 0.211 → b 0.180 →
  c 0.166), ändern aber nichts an der Rangfolge gegenüber der Baseline.
- **`ask` ist nicht bewertbar** (4 Beispiele).

### Temperatur-Skalierung: läuft sie wirklich?

Ja. Die NLL-Kurve ist für jede Variante U-förmig, mit echtem Optimum:

- a) 0.761 / 0.708 / 0.711 / 0.735 / 0.766 (T = 0.5 / 0.75 / 1.0 / 1.25 / 1.5) → **T = 0.75**
- b) 0.734 / 0.652 / **0.638** / 0.650 / 0.674 → **T = 1.0**
- c) 0.769 / 0.657 / **0.630** / 0.635 / 0.655 → **T = 1.0**

T = 1.0 ist also in b/c ein gemessenes Optimum, kein Default. (Der frühere Wert
T = 1.25 kam aus dem ungewichteten Lauf mit anderer Klassenbalance.)

Die Gewichte des besten Heads liegen in `out/head-weights.json` (Skalierung,
MLP-Gewichte, Klassen, Temperatur, Kostenmatrix; auf allen 844 Beispielen
nachtrainiert, Metriken aus der Kreuzvalidierung).

## Phase 4: Empfehlung

1. **Reranker nicht in die Standard-Pipeline.** Der kleine verschlechtert das Ranking,
   der große verbessert es klar – sprengt aber Latenz- (422 ms) und RAM-Budget
   (1659 MB) um das Vier- bis Fünffache. Wenn überhaupt: erst auf Kommando-Intents
   nachtrainieren, int8 quantisieren, dann neu messen.
2. **Mean-Centering ist sinnvoll, aber nur mit neu kalibrierten Schwellen.**
   Allein löst es das Trennproblem nicht. Schwellen gehören als Daten (JSON)
   neben den Index, nicht als `const` in den Code – sonst invalidiert ein
   Modellwechsel sie stillschweigend.
3. **Decision-Head jetzt nicht.** Erst wenn die Merkmale besser sind
   (echte Top-k-Recall-Merkmale, Undo-Daten, mehr Positive).
4. **Sofort und sicherheitsrelevant (im Prototyp umgesetzt, Patch-Vorschlag):**
   „lass … sein" als Verneinung und mehrsprachige Frage-Anker. Gemessen:
   2 → 0 sichere Fehlausführungen, ohne zusätzliche Ressourcen. Im Rust-Code
   wäre das nachzuziehen – in dieser Aufgabe ausdrücklich nicht.
5. Das Embedding-Retrieval selbst ist gut (Top-6 86.5 %) – der Hebel liegt bei
   der Auswahl und bei der Kalibrierung, nicht bei einem größeren Modell.
6. **Vor jedem Head-Vergleich die Labels unabhängig machen.** Solange `execute`
   aus derselben Safe-Green-Regel folgt, die die Baseline implementiert, ist der
   Vergleich strukturell zugunsten der Baseline verzerrt.

## Integrationsskizze Rust (ohne Umsetzung)

- **Head-Gewichte als Datei** `intent-head.json` neben `intent-index.f32`, geladen
  wie der Index (SHA-256-verifiziert, read-only aus `/etc/balonixos`). Inferenz
  ist 10×16 + 16×4 Multiplikationen (< 1 µs), kein Modell, kein VRAM.
- **Reranker** über eine zweite llama.cpp-Instanz mit `--reranking` und GGUF,
  angesprochen über `/rerank`; alternativ eingebettet als ONNX-int8-Modul.
  Erst nach Nachtraining und erneuter Messung.
- **Sicherheitsnetz bleibt:** Negations-Polarität und Safe-Green-Allowlist
  entscheiden weiterhin vor dem Head; der Head darf nur zwischen
  „ausführen / nachfragen / LLM / ablehnen" für bereits geprüfte Kandidaten wählen.
- **Kalibrierung als Daten:** `intent-calibration.json` mit Floor/Marge pro
  Aktionstyp, versioniert zusammen mit Index und Modell-Hash.

## Undo-Signale als Trainingsdaten

`feedback_memory` speichert Widersprüche (`Undo`, verworfene Vorschau) in
`~/.local/share/balonix/state/feedback_memory.json`, Einträge verfallen nach
7 Tagen (Anti-Nag), Ring-0-regelt: keine Vault-Phrasen. Für Training ist das zu
kurz und zu roh.

Vorschlag (opt-in, lokal): Statt der Phrase nur den **Merkmalsvektor + Zielklasse**
speichern (z. B. „execute war falsch, weil Nutzer rückgängig gemacht hat"), ohne
Text, ohne Vault-Bezug, löschbar per Knopf, standardmäßig aus. 7-Tage-Verfall
bleibt für die interaktive Erinnerung; das Trainingsset wäre aggregiert und
anonym. In diesem Prototyp wurde **keine** echte Undo-Daten verwendet.

## Grenzen

- Python-Port statt Rust-Binary; Latenz ist CPU- und maschinenabhängig.
- Synthetisches Evaluationsset, vom selben Katalog abgeleitet → misst
  Trennschärfe, nicht Weltwissen.
- Keine echten Nutzereingaben, keine echten Undo-Protokolle (Datenschutz).
- Colab-Notebook (`colab.ipynb`) ist syntaktisch validiert, aber hier nicht
  ausgeführt (keine Colab-Umgebung verfügbar).

## Nachtrag: Fehlfälle, Ohne-LLM-Anteil, Head v2

### 1. Ausgeführt, aber nicht korrekt

Nach den Fixes **5 von 50** (vorher 7 von 52):

- `bluetooth scuhen` → `network_toggle_bluetooth` (0.889) statt `bluetooth_scan` – **falsche Aktion**
- `farbverlafu frabe` → `theme_toggle` (0.858) statt `niri_focus_set_gradient` – **falsche Aktion**
- `mach das mikrofon stumm` → `audio_toggle_mute` (0.895) – **Mikrofon statt Ausgabe**
- `mute the microphone` → `audio_toggle_mute` (0.872) – **Mikrofon statt Ausgabe**
- `turn it off` → `audio_toggle_mute` (0.831) – hätte **nachfragen** müssen

Durch die Fixes behoben: `lass secret scan sein` und `what does the night light actually do?`.
Die übrigen sind keine Label-Artefakte, sondern echte Routing-Fehler – zwei davon
würden beim Nutzer das falsche Gerät schalten.

### 2. Ohne LLM erledigt (ausgeführt + sauber abgelehnt)

| Kennzahl | vorher | nachher |
|---|---|---|
| strikt (richtig ausgeführt + korrekt abgelehnt) | 33.5 % | **38.7 %** |
| weit (inkl. Rückfrage) | 35.4 % | 40.4 % |
| LLM-Anteil | 545 / 844 | **503 / 844** |

Der Sprung kommt aus den Ablehnungen (238 → 282), nicht aus mehr Ausführungen
(45 bleibt 45). **60 % gehen weiter ans LLM** – überwiegend, weil die erwartete
Aktion nicht in der 21-Aktionen-Safe-Green-Allowlist steht oder es keine gibt.
Die Allowlist, nicht das Embedding, ist hier der Engpass.

### 3. Head v2: P(Top-1 ist die richtige Aktion)

535 Beispiele mit Gold-Aktion, Sicherheitsregel (Safe-Green, Zone, Verneinung,
Frage) maskiert die akzeptierbaren Fälle. Top-1 korrekt: Embedding 67.5 %,
bge 73.6 %. Akzeptierbar nach Regel: 10.8 %.

| Konfidenz | AUROC | Coverage bei 0 / 1 / 2 % Fehler |
|---|---|---|
| Cosine (Embedding-Top-1) | 0.841 | 6.7 % |
| Margin (Embedding-Top-1) | 0.861 | 6.7 % |
| Head a) nur Embedding | **0.882** | 6.0 % |
| Cosine (bge-Top-1) | 0.831 | 3.6 % |
| Head c) mit bge | **0.893** | 3.6 % |

- Der Head verbessert die **AUROC** (+4.1 Punkte gegen Cosine), aber **nicht die Coverage**:
  bei 0 % Fehler lassen sich nur ~6 % aller Anfragen automatisch ausführen.
- Grund: nur 10.8 % sind nach der Regel überhaupt akzeptierbar und die Top-1-Genauigkeit
  ist 67.5 %. **Die Konfidenz ist nicht der Engpass – Allowlist und Auswahl sind es.**
- bge hat die bessere Top-1 (73.6 %), aber die schlechtere Coverage, weil weniger seiner
  Top-1-Aktionen Safe-Green sind.
- Bei n ≈ 58 akzeptierbaren Beispielen ist die Risk-Coverage grob; die Unterschiede
  zwischen den Konfidenz-Quellen sind mit dieser Datenmenge nicht belastbar.

### 4. Rust-Patch (nicht angewendet)

`research/rerank-head/patches/0001-multilingual-question-anchors-and-lass-sein.patch`
enthält beide Fixes als Unified Diff samt Unit-Test.
`git apply --check` läuft sauber durch – der Patch wurde **nicht** angewendet.

## Nachtrag 2: Gelbe Stufe, Umkehrbarkeit, Fehlmuster

### 1. Gelbe Stufe simulieren (Allowlist unverändert)

Von den 503 LLM-Fällen (59.6 %) haben 479 eine Head-Konfidenz, 415 eine
**umkehrbare** Top-1 und 272 davon die richtige Aktion. Nimmt man nach
Konfidenz sortiert an, solange die Fehlerquote passt:

| Ziel-Fehlerquote | angenommen | LLM-Anteil |
|---|---|---|
| – (heute) | – | 59.6 % |
| ≤ 0 % | 137 | **43.4 %** |
| ≤ 1 % | 139 | 43.1 % |
| ≤ 2 % | 150 | 41.8 % |

Das ist der größte Hebel bisher: ~16 Punkte weniger LLM-Anteil. Aber:
eine Ja/Nein-Bestätigung ist weiterhin eine Nutzer-Interaktion – gespart wird
LLM-Rechenzeit, nicht der Round-Trip. 24 LLM-Fälle ohne Head-Konfidenz sind
nicht im Pool; bei 2 % Ziel ist n klein, dort ist nichts belastbar.

### 2. Umkehrbarkeit (Vorschlag zur Prüfung, nichts übernommen)

137 Katalog-Aktionen: **123 umkehrbar, 10 nicht umkehrbar, 4 destruktiv**.

- destruktiv: `delete_old_generations`, `ledger_rollback`, `nix_gc`, `privacy_clear_clipboard`
- nicht umkehrbar: `apps_nix_install/uninstall`, `system_update_os`, `rollback_generation/start`,
  `ssh_generate_key`, `printer_print_file/test`, `notes_sync_now`, `calendar_sync_now`

Volle Tabelle mit Begründung: [`reversibility-proposal.md`](reversibility-proposal.md).

### 3. Fehlmuster

**a) Objekt-Prüfung** – blockiert 2 Ausführungen, beide waren falsch
(`mach das mikrofon stumm`, `mute the microphone` → `audio_toggle_mute`), 0 korrekte
Ausführungen geblockt. **Katalog-Lücke bestätigt:** es gibt kein Mikrofon-Stummschalten
(nur `audio_cycle_source` = nächstes Mikrofon). `vector_os` kennt `pw.mic_mute_toggle`,
aber das liegt außerhalb des Katalogs.

**b) Nur-Pronomen-Befehle** – 1 von 844 erkannt (`turn it off`); der Fall wird heute
falsch ausgeführt, nachfragen wäre richtig. **n = 1, nicht belastbar.**

**c) Tippfehler** – Vokabular-Korrektur gegen die 643 Katalog-Wörter:
Top-1 **61.1 % → 88.7 %** auf den 247 Tippfehler-Beispielen, **0.72 ms** pro Anfrage,
Vokabular < 1 MB. Kontrolle auf exact+filler (n = 264): 125 Sätze würden verändert,
Top-1 192 → 218 – netto positiv, einzelne Fehlkorrekturen sind aber möglich.

Alles Prototyp; der Rust-Code bleibt unverändert.

## Nachtrag 3: Kaltstart, Korrektur, Gesamt-Pipeline, LLM-Aufschlüsselung

> [!WARNING]
> Überholt: Schwellenwahl und Kosten in diesem Abschnitt stammen aus dem Stand vor dem QA-Audit.
> Korrigierte Werte siehe **Nachtrag 5** – die historischen Zahlen bleiben unverändert erhalten.

### 1. Kaltstart und `IDLE_TIMEOUT=0`

`IDLE_TIMEOUT=0` heißt **nie entladen**: `start_idle_watchdog` kehrt bei 0 sofort zurück
(`balonix-llama-server.sh:197`). Der Embedding-Worker bleibt also dauerhaft im RAM –
kein Kaltstart nach Pausen, aber dauerhaft belegter Speicher. Kaltstart gibt es nur
beim ersten Start nach dem Boot (oder wenn der LLM-Server mit 300 s Standby war).

Gemessen auf einer **zweiten** Instanz (Port 8091, laufender Dienst unangetastet):

| Kennzahl | Wert |
|---|---|
| bis `/health` ok | **1.24 s** |
| bis zum ersten Embedding | **1.26 s** |
| warm p50 / p95 | **17.5 / 32.7 ms** |
| RSS | 555 MB |

Einschränkung: Der Page-Cache war warm – ein echter Kaltstart von Platte ist langsamer.
Wichtig: **17.5 ms ist die echte warme Latenz**; die früheren 205–308 ms waren mein
Cache-Fehler (JSON-Datei pro Aufruf neu geladen), nicht der Server (siehe Skill-Pitfall).

### 2. Vokabular-Korrektur abgesichert

Schutzregeln: Pfade, URLs, Zahlen, Code-Bezeichner, großgeschriebene Namen (nicht
satzanfänglich) und Text in Anführungszeichen werden nie korrigiert. Selbsttest
bestanden: `/home/…/flake.nix`, `github.com`, `1.5`, `"nachtlicht"` bleiben unverändert,
`Niri` wird geschützt.

Grenzen: satzanfängliche Namen sind nicht unterscheidbar (deutsche Großschreibung),
und Verbformen werden mitkorrigiert (`schalte` → `schalten`). Deshalb die Regel:
**nach einer Korrektur nie direkt ausführen, mindestens bestätigen.**

Messung: Tippfehler-Top-1 **61.1 % → 88.7 %** (n = 247), Kontrolle exact+filler
**72.7 % → 82.6 %** (n = 264), **0.75 ms** pro Anfrage, Vokabular 643 Wörter (< 1 MB).

### 3. Gesamt-Pipeline (5-Fach-CV, Schwellen nur auf Trainings-Folds)

Gewählte gelbe Schwelle pro Fold: 0.65 / 0.65 / 0.70 / 0.70 / 0.70.

| Variante | ausgeführt | korrekt | sicher falsch | falsch | LLM-Anteil | mittlere Kosten |
|---|---|---|---|---|---|---|
| vorher (alte Gates) | 52 | 45 | 2 | 7 | 64.6 % | 0.176 |
| nach Fixes | 50 | 45 | 0 | 5 | 59.6 % | **0.104** |
| volle Pipeline | 17 | **17** | **0** | **0** | **36.5 %** | 0.215 |

Rückfragen der vollen Pipeline (231): gelb 197 (davon Top-1 korrekt 192),
Korrektur 33 (32), Objekt 1 (0).

Lesart: Die volle Pipeline halbiert den LLM-Anteil und macht **keinen** Fehler bei
Ausführungen – aber sie erzeugt 231 Rückfragen und verliert 28 korrekte Ausführungen
(45 → 17). Die mittleren Kosten steigen, weil Rückfragen in der Matrix mit 1 zählen.
Ob das ein Gewinn ist, entscheidet die Frage, wie teuer ein Tastendruck für den Nutzer
ist: Rechenlast sinkt klar, Aufmerksamkeit steigt.

Wichtig: Die gelbe Stufe traf auf den Test-Folds 5 von 197 daneben (**2.5 %**, über dem
1 %-Ziel). Die Schwelle wurde auf Trainingsdaten gewählt – die Kalibrierung
generalisiert nicht exakt.

### 4. Die 503 LLM-Fälle aufgeschlüsselt

| Kategorie | n | Anteil |
|---|---|---|
| in Top 6, aber nicht ausführbar (Allowlist/Floor) | 406 | 80.7 % |
| Aktion nicht in Top 6 | 72 | 14.3 % |
| Frage / keine Aktion | 15 | 3.0 % |
| ohne Ziel (Smalltalk/sonstiges) | 10 | 2.0 % |
| Aktion fehlt im Katalog | 0 | – |
| Mehrschritt-Aufgabe | 0 | – |

Also: In 8 von 10 Fällen wurde die Aktion semantisch gefunden und trotzdem nicht
ausgeführt – wegen Allowlist oder Floor, nicht wegen des Modells.

**Katalog-Lücken** (automatisch über Titel-Ähnlichkeit < 0.75, Vorschlag):
`niri.reload_config`, `pw.quantum_auto`, `wayland.color_picker`,
`wayland.list_windows`, `niri.overview_toggle`.
Achtung, die Heuristik übersieht echte Lücken: `pw.mic_mute_toggle` liegt titelähnlich
an `audio_cycle_source` („Nächstes Mikrofon") und taucht deshalb nicht auf – der
Mikrofon-Fall ist aber handverifiziert eine Lücke.

### 5. Plan: unabhängiges Testset mit echter Umgangssprache

Noch nicht erstellt – nur der Plan.

- **Größe:** 150–200 Sätze, mindestens 10 pro Kategorie.
- **Kategorien:** klare Befehle (30) · Tippfehler/Umgangssprache (30) · Verneinungen (25) ·
  Fragen (25) · mehrdeutig/Nur-Pronomen (20) · Parameter (20) · EN/RU (30) ·
  destruktive Absicht (10).
- **Herkunft:** frei formuliert in eigenen Worten, ohne Blick auf den Katalog – nie
  aus Katalogphrasen abgeleitet (das ist der Punkt, den das bisherige Set nicht kann).
- **Labeln:** pro Satz Gold-Aktion (oder keine), Entscheidungsklasse, umkehrbar, und ob
  eine Rückfrage akzeptabel wäre. Zwei Labeler, bei Uneinigkeit eine dritte Stimme.
- **Aufwand:** grob eine Stunde pro 50 Sätze.

## Skizzen (nur Text, nicht umgesetzt)

**Objekt-Prüfung als strukturiertes Objekt (ADR-0014/0015).** Der Intent trägt
`object: Option<ObjectRef { kind, role }>` – z. B. `Mikrofon/source` oder `Ausgabe/sink`.
Die Aktion deklariert `expects_object: &[ObjectKind]`; ein Konflikt ist ein harter
Abbruch. Das Objekt kommt aus einer *geschlossenen* grammatischen Klasse (wie die
Polarität), nie aus einer wachsenden Geräte-Wortliste. Unbekanntes Objekt ⇒ eskalieren.
Mein Prototyp-Check ist hier selbst noch eine offene Wortliste – also noch nicht ADR-konform.

**Schwellen als versionierte Daten.** `intent-calibration.json` neben `intent-index.f32`,
geladen wie der Index (SHA-256-verifiziert, read-only aus `/etc/balonixos`), mit Feldern
pro Aktionstyp und dem Hash des Embedding-Modells. Die `const`-Werte bleiben nur Fallback.
Passt Modell-Hash und Kalibrierung nicht zusammen ⇒ eskalieren statt raten.

**Lokales Lernen („wiederholt bestätigt ⇒ für mich grün").** Nur für umkehrbare Aktionen,
nur lokal in `~/.local/share/balonix/state/`, mit Zähler, Ablaufdatum und Zurücksetzen.
Die Safe-Green-Allowlist bleibt die Obergrenze: rote oder destruktive Aktionen werden
nie hochgestuft. Gespeichert werden nur `(action_id, count, last_seen)` – keine Phrasen,
kein Vault-Bezug.

## Nachtrag 4: Ablation, Undo-Variante, Speicherprofil, Quantisierung

> [!WARNING]
> Überholt: Kostenfunktion, Speicher- und Quantisierungsvergleich in diesem Abschnitt stammen aus dem Stand vor dem QA-Audit.
> Korrigierte Werte siehe **Nachtrag 5** – die historischen Zahlen bleiben unverändert erhalten.

> Die Kosten in diesem Nachtrag folgen der **vereinbarten** Matrix und sind mit den
> Kosten in Nachtrag 3 **nicht vergleichbar** (dort wurde eine korrekte Ausführung
> noch bestraft, wenn das Label `llm` war).

Neue Kostenfunktion pro Zeile (Hängt von Umkehrbarkeit und Korrektheit ab):
ausführen + richtige Aktion = 0 · ausführen + falsch + umkehrbar (Undo) = 2 ·
ausführen + falsch + nicht umkehrbar = 10 · unnötige Rückfrage = 1 ·
Rückfrage, die erwartet war = 0 · LLM = 1 · ablehnen, wo ausführen erwartet = 3.

### 1. Wohin die 50 Ausführungen verschwunden sind

Von den 45 korrekten Ausführungen nach den Fixes:

- **alt** (Korrektur = immer bestätigen): 22 → Rückfrage, 5 → LLM, 1 → Gate, 17 bleiben.
- **neu** (Korrektur bestätigt nur bei geändertem Top-1): 38 bleiben, 1 → Rückfrage,
  5 → LLM, 1 → Gate.

Die Hypothese war richtig: **allein die Korrektur-Regel** hat 22 von 45 korrekten
Ausführungen in Rückfragen verwandelt.

### 2. Varianten

| Variante | ausgeführt | korrekt | sicher falsch | falsch | Rückfragen | LLM-Anteil | Kosten |
|---|---|---|---|---|---|---|---|
| vorher | 52 | 45 | 2 | 7 | 8 | 64.6 % | 0.672 |
| nur Fixes | 50 | 45 | 0 | 5 | 7 | 59.6 % | 0.621 |
| alt (Bestätigen) | 17 | 17 | 0 | 0 | 231 | 36.5 % | 0.535 |
| **neu (Undo)** | **237** | **232** | **1** | **5** | **31** | **34.1 %** | **0.390** |

Die Rangfolge hängt an der Matrix: mit der alten war „alt" schlechter als „nur Fixes",
mit der vereinbarten gewinnt „neu" klar. Die 5 falschen Ausführungen der Undo-Variante
sind **alle umkehrbar** (der Undo-Hinweis greift), darunter eine Frage
(„warum ist der bildschirm so dunkel"), die der Frage-Anker verpasst hat – ein echter
Fund für den Anker, kein Kostenproblem.

Ehrlich dazu: 1 sicher falsche Ausführung bleibt. Und: Die Kosten zählen nur die
Aktion, nicht fehlende Parameter – „richtige Aktion" heißt hier nicht „richtig
ausgeführt".

### 3. Speicherprofil des laufenden Servers

| Kennzahl | Wert |
|---|---|
| RSS | 344 MB |
| PSS | 300 MB |
| Private_Clean (dateigestützt, freigebbar) | 256 MB |
| Private_Dirty | 33 MB |
| Anonymous (zwingend belegt) | **66 MB** |
| ausgelagert (Swap) | 116 MB |

Also: „555 MB dauerhaft" war die frische Instanz. Der zwingend belegte Teil ist
deutlich kleiner – 66 MB anonym plus ~55 MB geteilte Seiten; der Rest ist mmap des
Modells, den der Kernel unter Druck freigibt. Auf einem 8-GB-Rechner bleibt das
relevant, ist aber ein anderes Risiko als „belegt 555 MB".

### 4. Quantisierung Q8 → Q4_K_M

Lokal erzeugt (erst mit `--allow-requantize` erfolgreich; ohne das Flag entsteht
still eine kaputte 15-MB-Datei). Q4_K_M = 182 MB statt 310 MB.

| Kennzahl | Q8_0 | Q4_K_M |
|---|---|---|
| Kaltstart | 1.24 s | 1.07 s |
| warm p50 | **17.5 ms** | **101 ms** |
| warm p95 | 32.7 ms | 155.6 ms |
| Top-1-Übereinstimmung | – | **91.7 %** |

Q4_K_M spart 128 MB Dateigröße, kostet aber **6× Latenz** und ändert **8.3 %** der
Top-1-Entscheidungen. Nicht übernehmen – Q8 bleibt richtig. (Nur Q4_K_M gemessen;
Q4_0/Q5_K könnten anders ausfallen.)

## Nachtrag 5 – Korrekturen (V-Modell QA-Audit)

> Alle Werte „Neu" stammen aus den frisch erzeugten `out/*.json` (Re-Run vom
> 15.12.2026, nachdem `eval.py`, `error_patterns.py` und `llm_breakdown.py`
> aktualisiert wurden). Die historischen Abschnitte oben bleiben unverändert;
> die `[!WARNING]`-Hinweise markieren, wo sie überholt sind. Nichts an
> Rust-Code, Katalog oder Git-Historie wurde geändert oder committet.

Anlass: Ein unabhängiges Review (Antigravity-CLI) der Studie gegen Code und
Artefakte ergab P0/P1/P2-Funde. Sie wurden in drei Work-Packages bearbeitet
(WP-1 t9: Leakage & Korrektur, WP-2 t11: Messung & Reproduzierbarkeit,
WP-3 t5: Statistik, Kalibrierung, Kostenfunktion & Guards). Das QA-Gate hat die
erste Fassung mit Auflagen zurückgegeben: Fold-Schwelle ehrlich ausweisen,
Undo-Kostenpolicy bestätigen, Head-Export auf `a_emb_only` umstellen.

### 1. Korrekturtabelle (Alt = damaliger Bericht, Neu = frisches Artefakt)

**Phase 1 – Mean-Centering, beidseitig** (Neu: `calibrate.json`, `eval-centered-multi.json`)

| Kennzahl | Alt (Bericht) | Neu |
|---|---|---|
| Note der erwarteten Aktion (mean) | 0.361 | **0.6166** |
| Top-1-Note der Ablenker (mean) | 0.392 | **0.6599** |
| mittlere Kosinus-Ähnlichkeit Katalogtexte | 0.000 | -0.0006 |
| p95 davon | 0.227 | 0.227 |
| Floor-Sweep 0.50: Treffer / Ablenker | 18 / 146 | **56 / 550** |
| Floor-Sweep 0.80: Treffer / Ablenker | 65 / 725 | **20 / 210** |
| Ausführungen mit unveränderten Schwellen | 0 | **17** (17 korrekt, 0 unsicher) |

**Baseline** (Neu: `eval-baseline-base.json`, `eval-baseline-multi.json`)

| Kennzahl | Alt (Bericht) | Neu |
|---|---|---|
| ausgeführt (base / multi) | 52 / 50 | 51 / 51 |
| korrekt ausgeführt | 45 / 45 | 45 / 45 |
| falsch ausgeführt | 7 / 5 | 6 / 6 |
| unsicher (reject erwartet) | 2 / 0 | 1 / 1 |
| sauber abgelehnt (multi) | 282 | 282 |
| abgelehnt gesamt (multi) | 282 | 283 (1 falsch abgelehnt) |

**Head v2** (Neu: `head-v2-results.json`, `head-v2-oof.jsonl`)

| Kennzahl | Alt (Bericht) | Neu |
|---|---|---|
| Safe-Green-Top-1: BGE vs. Embedding | Text: „bge hat weniger" | **67 vs. 59** (BGE hat mehr) |
| Coverage Head a) bei 0 % Fehler | 6.0 % | 0.064 = 34/535 = **6.4 %** (34/844 = **4.0 %**) |
| Coverage Head c) bge | 3.6 % | 0.036 = 19/535 (19/844 = 2.3 %) |
| akzeptierbar nach Regel | 10.8 % | 11.0 % |
| AUROC Head a) / Head c) | 0.882 / 0.893 | 0.888 / 0.891 |
| AUROC bge-Top-1 | 0.831 („Cosine") | 0.831 (**Cross-Encoder-Logit**) |
| höchster konfidenter Fehler | – | `bluetooth scuhen` → `network_toggle_bluetooth`: **0.989** (BGE-Head), 0.904 (Embedding-Head), Gold `bluetooth_scan` |

**Gelbe Stufe** (Neu: `yellow-stage.json`)

| Kennzahl | Alt (Bericht) | Neu |
|---|---|---|
| angenommen bei Ziel 0 / 1 / 2 % | 137 / 139 / 150 | 139 / 140 / 151 |
| Fehler dabei | **143** (für alle Ziele) | **0 / 1 / 3** |
| LLM-Anteil danach | 43.4 / 43.1 / 41.8 % | 43.1 / 43.0 / 41.7 % |

**LLM-Aufschlüsselung, n = 503** (Neu: `llm-breakdown.json`)

| Kategorie | Alt (Bericht) | Neu |
|---|---|---|
| in Top 6, aber nicht ausführbar | 406 | 406 |
| Aktion nicht in Top 6 | 72 | 72 |
| Frage / keine Aktion | 15 | 16 |
| ohne Ziel (Smalltalk/sonstiges) | 10 | 5 |
| Aktion fehlt im Katalog | 0 | Zweig entfernt; stattdessen **Katalog-Lücke (Hard Negative): 4** |

**Decision-Head** (Neu: `head-results.json`, `head-weights.json`)

| Kennzahl | Alt (Bericht) | Neu |
|---|---|---|
| ausgeliefertes Modell | c_bge (verworfen) | **a_emb_only** |
| a_emb_only, Kostenminimum | 0.211 | **0.14** |
| c_bge, Kostenminimum (Obergrenze) | 0.166 | 0.151 |
| Baseline feste Schwellen | 0.104 | 0.113 |

**Gesamt-Pipeline** (Neu: `full-pipeline.json`)

| Kennzahl | Alt (Bericht) | Neu |
|---|---|---|
| vorher (alte Gates), Kosten | 0.176 | 0.672 |
| nach Fixes, Kosten | 0.104 | 0.62 |
| volle Pipeline, Kosten | 0.215 | 0.608 |
| volle Pipeline ausgeführt / korrekt | 17 / 17 | 18 / 18 |
| Rückfragen | 231 | 94 |
| LLM-Anteil | 36.5 % | 52.6 % |

**Undo-Variante** (Neu: `full-pipeline-v2.json`)

| Kennzahl | Alt (Nachtrag 4) | Neu |
|---|---|---|
| alt (Bestätigen), Kosten | 0.535 | 0.608 |
| **neu (Undo), Kosten** | **0.390** | **0.648** |
| neu ausgeführt / korrekt / unsicher | 237 / 232 / 1 | 78 / 78 / 0 |
| davon erwartete Klasse `llm` | (nicht ausgewiesen) | **38 von 78** |
| alt Rückfragen | 231 | 94 |

**Quantisierung** (Neu: `quantization.json`)

| Kennzahl | Alt (Nachtrag 4) | Neu (fair, n = 844) |
|---|---|---|
| Q8 warm p50 / p95 | 17.5 / 32.7 ms (n = 21) | **83.9 / 384.4 ms** |
| Q4_K_M warm p50 / p95 | 101.0 / 155.6 ms | **87.2 / 401.8 ms** |
| Top-1-Übereinstimmung Q8 vs. Q4 | 91.7 % | 86.73 % (Gold) |
| Top-1-Genauigkeit (Gold) | – | Q8 **0.6748**, Q4 **0.6785** |
| anonym belegter RAM Q8 / Q4 | 66 / 157 MB | 63.8 / 157.6 MB |
| Swap Q8 / Q4 | 116 / 0 MB | 114.4 / 0 MB |

**Kaltstart** (Neu: `coldstart.json`)

| Kennzahl | Alt (Nachtrag 3) | Neu |
|---|---|---|
| warm p50 / p95 | 17.5 / 32.7 ms | 43.4 / 165.4 ms (**n = 21**, nicht belastbar) |
| bis `/health` | 1.24 s | 1.15 s |
| bis erstes Embedding | 1.26 s | 1.34 s |
| RSS | 555 MB | 555.9 MB |

**Speicherprofil des laufenden Servers** (Neu: `memory-profile.json`, smaps_rollup)

| Kennzahl | Alt (Nachtrag 4) | Neu |
|---|---|---|
| RSS | 344 MB | 334.2 MB |
| PSS | 300 MB | 291.9 MB |
| Private_Clean | 256 MB | 251.1 MB |
| Private_Dirty | 33 MB | 32.6 MB |
| Anonymous | 66 MB | 64.8 MB |
| Swap | 116 MB | 113.4 MB |

**Vokabular-Korrektur** (Neu: `correction.json`, `error-patterns.json`)

| Kennzahl | Alt (Bericht) | Neu |
|---|---|---|
| Tippfehler-Top-1 (n = 247) | 61.1 % → 88.7 % | 61.1 % → 88.7 % |
| Kontrolle exact+filler (n = 264) | 72.7 % → 82.6 % | 72.7 % → 82.6 % |
| saubere Kontrolle (n = 333, `clean-control.jsonl`) | – | **15 verändert, Top-1 18 → 18** |
| Schutzregel-Tests | „Selbsttest bestanden" | **7/7 bestanden** (`test_correction.py`) |
| ms pro Anfrage | 0.75 | 0.75 |

### 2. Richtigstellungen zu den P0/P1/P2-Funden

1. **P0 – Verstecktes BGE und In-Sample-Kalibrierung (WP-3).** `full_pipeline.py`
   und `full_pipeline_v2.py` luden BGE-Reranker-Scores als Merkmale, obwohl BGE
   im Bericht wegen 422 ms / 1659 MB verworfen war; die Gelb-Schwelle wurde auf
   denselben Daten gewählt, auf denen sie bewertet wurde. Jetzt: keine
   BGE-Scores mehr (nur Embedding-Note/Marge, Zone, Safe-Green, Gates),
   Temperatur und Schwelle strikt per Nested-CV (innerer Split der
   Trainingsdaten), alle Zeilen inklusive Negativklassen im Training und in der
   Kalibrierung, Folds adaptiv (`ask` n = 4 ⇒ 4 Folds, ausgewiesen). Die
   Fold-Schwellen sind ehrlich meist deaktivierend: `[{T:1.0,t:1.1},
   {T:1.0,t:0.9}, {T:1.0,t:1.1}, {T:1.0,t:1.1}]` – 3 von 4 Folds setzen die
   Gelb-Stufe aus, weil 1 % Fehlerquote mit so wenigen akzeptierbaren Zeilen
   nicht erreichbar ist. Das wird so gezeigt, nicht geglättet.

2. **P0 – Ehrliche Kostenfunktion und harte Guards (WP-3).**
   `execute` kostet 0 nur bei erwarteter Ausführung (`expect_class == "execute"`)
   UND richtiger Aktion; sonst 2 (umkehrbar) bzw. 10. Folge: Baseline 0.62,
   alt 0.608, **neu (Undo) 0.648** – die Undo-Variante verliert ehrlich, weil 38
   ihrer 78 Ausführungen auf Fälle mit erwarteter Klasse `llm` gehen (je +2).
   Harte Guards (rote Zone, gelbe Zone, Parameter-Aktionen, `result_changed`,
   `object_conflict` ⇒ nie automatisch ausführen): beide Varianten 0
   Fehlausführungen; `test_pipeline_guards.py` prüft 7 Guard-Fälle × 4
   Konfidenzen, 13 Kostenmatrix-Fälle und 26 echte Katalog-Aktionen.

3. **P0 – Testset-Leakage (WP-1).** `EXTRA_QUESTION_ANCHORS` ist jetzt leer
   (`pipeline.py:73`), der Patch enthält keine Eval-Sätze mehr. **Offene Lücke:**
   die englische Nachtlicht-Frage `what does the night light actually do?` wird
   weiterhin ausgeführt (`display_toggle_nightlight`, 0.864) und bleibt ein
   echter Fehlfall (`stage-metrics.json`, „nachher", 6 Fälle).

4. **P1 – Mean-Centering beidseitig (WP-2).** Vorher wurde nur der Katalog
   zentriert, nie der Anfragevektor. Neu: beide Seiten (`eval-centered-multi.json`:
   `applied_to: [catalog_vectors, query_vector]`). Ergebnis: Note der korrekten
   Aktion 0.6166 vs. Ablenker 0.6599 – die absolute Trennung bleibt schlecht,
   aber „nichts führt mehr aus" ist widerlegt: 17 Ausführungen, alle korrekt
   (Präzision 1.0, Recall 0.21). Die Anisotropie fällt von 0.6928 auf -0.0006.

5. **P1 – Fairer Q8-vs-Q4-Vergleich (WP-2).** Gleicher Korpus n = 844, gleiches
   Warmup, Q4-Katalogindex neu eingebettet, RAM per `smaps_rollup` inklusive Swap.
   Ergebnis: Q8 83.9 ms p50 vs. Q4 87.2 ms (+4 %), Top-1-Genauigkeit 0.6748 vs.
   0.6785, Übereinstimmung 86.7 %. Die frühere Aussage „6× langsamer, nicht
   übernehmen" ist damit **widerlegt**. Gegen Q4 spricht jetzt der Speicher:
   anonym 157.6 MB vs. 63.8 MB, PSS 370.7 vs. 284.3 MB. Der Kaltstart bleibt bei
   n = 21 – nur der Kaltstart-Wert (1.15 s bis `/health`) ist daraus belastbar.

6. **P1 – Saubere Kontrolle und Schutztests (WP-1/WP-2).** Auf
   `clean-control.jsonl` (n = 333, saubere frei formulierte Sätze): 15 verändert,
   Top-1 18 → 18 – kein Netto-Schaden, aber auch kein Gewinn. `test_correction.py`
   prüft die Schutzregeln jetzt tatsächlich: 7/7 bestanden. Die alte Kontrolle
   `exact+filler` (n = 264) war zirkulär, weil `filler` absichtlich Tippfehler
   enthält.

7. **P2 – Head v2 (WP-2).** BGE hat **mehr** Safe-Green-Top-1 (67 vs. 59), nicht
   weniger – die Berichtsbegründung war umgekehrt. Der Nenner der Coverage ist
   die Gold-Menge (34/535 = 6.4 %), bezogen auf alle Anfragen sind es
   34/844 = 4.0 %. Der bge-Top-1-Wert ist ein Cross-Encoder-Logit, keine Cosine
   (Label korrigiert). Konkretester hochkonfidenter Fehler: `bluetooth scuhen`
   → `network_toggle_bluetooth` mit 0.989 (Gold `bluetooth_scan`).

8. **P2 – `yellow_stage.py` und `llm_breakdown.py` (WP-2/WP-1).**
   `yellow-stage.json` weist Fehler 0 / 1 / 3 aus statt 143 für alle Ziele (der
   Zähler speicherte den Endwert der Schleife). `llm-breakdown.json`: 4
   Katalog-Lücken bei Hard Negatives wurden vorher unter „ohne Ziel" verdeckt
   (von den 9 Hard Negatives gingen 7 ans LLM); „ohne Ziel" 10 → 5,
   „Frage/keine Aktion" 15 → 16.

### 3. Gesamtempfehlung für BalonixOS

- **Kein Reranker in die Standard-Pipeline.** mmarco verschlechtert das Top-1-Ranking, bge liegt mit 422 ms / 1659 MB weit über dem Budget.
- **Kein Decision-Head ausliefern.** Das auslieferbare `a_emb_only` kostet 0.14 gegen 0.113 der festen Schwellen – die Baseline bleibt besser. `c_bge` ist nur Obergrenze.
- **Mean-Centering nicht allein**, Schwellen als versionierte Daten neben dem Index (unverändert gültig).
- **Undo-Variante nicht ausliefern** (0.648 gegen 0.608 alt / 0.62 Baseline).
- **Vokabular-Korrektur nur mit Bestätigung nach jeder Änderung**: +27.6 Punkte auf Tippfehlern, aber auf sauberen Sätzen neutral.
- **Wirksam bleiben die Gates und Anker**: „lass … sein" und Frage-Anker heben sauber abgelehnt von 238 auf 282 und senken den LLM-Anteil von 545 auf 503 – im Rust-Code ist davon nichts angewendet.
- **Q8 bleibt Standard.** Q4_K_M ist bei Latenz und Genauigkeit ebenbürtig, braucht aber mehr anonymen RAM.

### 4. Budget-Einordnung

Die Richtwerte ~300 MB / ~100 ms gelten für den lastfreien CPU-Alltag, nicht als harte Grenze:
- Embedding-Server: PSS **291.9 MB** (im Rahmen), anonym 64.8 MB zwingend, Swap 113.4 MB (114.4 im Messlauf), p50 **83.9 ms** (im Rahmen), p95 384.4 ms (Spitzen über 100 ms).
- Reranker: mmarco 418 MB (RAM über), 81–86 ms (Latenz im Rahmen); bge 1659 MB + 422 ms (beides über).
- Q4_K_M: PSS 370.7 MB, anonym 157.6 MB (RAM über), 87.2 ms (Latenz im Rahmen).

### 5. Status Rust-Patch und colab.ipynb

- **Rust-Patch:** Vorschlag, **nicht angewendet**. `patches/0001-multilingual-question-anchors-and-lass-sein.patch` existiert weiter; die geleakten Eval-Sätze sind entfernt. Produktiver Rust-Code und Katalog sind unverändert.
- **colab.ipynb:** vorhanden (von `make_notebook.py` erzeugt), syntaktisch validiert, **nie ausgeführt** (keine Colab-Umgebung verfügbar); das Datenpaket enthält nur synthetische Daten.

### 6. Grenzen dieses Nachtrags

- Kosten „alt" und „neu" sind zwischen den Matrix-Versionen nicht vergleichbar (gleiche Zeilen, andere Bewertung).
- Die `base_pre`-Zeile in `full-pipeline*.json` nutzt `out/pred-baseline.jsonl` (16:25, älterer Lauf, 52 Ausführungen); der frische Baseline-Lauf ist `eval-baseline-base.json` (51).
- `ask` (n = 4) bleibt nicht bewertbar; das Testset ist synthetisch und vom Katalog abgeleitet.

## Nachtrag 6 – Colab Pro A100 Fine-Tuning & Lokale CPU-Verifikation (2026-12-15)

> Quellen: `out/colab-run/colab-rerank-results.json` und `out/colab-local-cpu.json`.
> Alle Zahlen sind aus diesen beiden Dateien übernommen, nichts geschätzt.
> Kein produktiver Code, keine JSONs und keine Git-Historie wurden dafür geändert.

### 1. Colab-A100: Held-out-Vergleich

Setup (`colab-rerank-results.json` → `split`): NVIDIA A100-SXM4-40GB, bfloat16-AMP,
`GroupShuffleSplit(seed=20261111, test_size=0.2)` gruppiert nach Text:
n_pairs 5064, n_train_pairs 4050, n_val_pairs 1014, n_val_texts 169.
Top-k/MRR laufen nur über die 82 Queries mit mindestens einem positiven Kandidaten;
die AUC nutzt den exportierten Score (Fallback `-rank`).

| Variante | Top-1 | Top-3 | MRR | Paar-AUC |
|---|---|---|---|---|
| (a) Embedding-Baseline (pairs-Reihenfolge) | 0.805 | 0.976 | 0.888 | 0.829 |
| (b) mmarco Zero-Shot | 0.573 | 0.817 | 0.719 | 0.746 |
| (c) mmarco nachtrainiert (bestes Val-MRR) | **0.89** | 0.976 | **0.938** | **0.97** |
| (d) bge-reranker-v2-m3 Zero-Shot (Obergrenze, außerhalb Budget) | 0.878 | 0.963 | 0.925 | 0.913 |

Trainingsverlauf, 3 Epochen (jeweils auf der Validierung):

| Epoche | Train-loss | Top-1 | Top-3 | MRR | Paar-AUC |
|---|---|---|---|---|---|
| 1 | 0.2141 | 0.805 | 0.951 | 0.887 | 0.942 |
| 2 | 0.1236 | 0.866 | 0.976 | 0.924 | 0.965 |
| 3 | 0.0857 | 0.89 | 0.976 | 0.938 | 0.97 |

Checkpoint-Auswahl: Von den drei Epochen wird der mit dem besten Val-MRR genommen
(hier Epoche 3). Das ist Best-of-3 auf derselben Validierungsmenge, die die
Tabelle zeigt – die Zeile (c) ist dadurch leicht optimistisch. Ein belastbarer
Wert bräuchte einen separaten Hold-out oder eine verschachtelte Auswahl.
Wichtig: Zero-Shot-mmarco (b) ist **schlechter** als die Embedding-Baseline (a)
(0.573 vs. 0.805 Top-1) – Training dreht das um (0.89).

### 2. Lokale CPU-Verifikation

Umgebung (`colab-local-cpu.json` → `meta`): balonix-desktop, torch 2.15.0+cpu,
transformers 5.27.1, `CUDA_VISIBLE_DEVICES=""`. Split aus `out/colab-run/val_texts.json`:
n_val_texts 169, n_val_pairs 1014, n_queries_pos 82.

**a) Parität CPU FP32 gegen A100** (Variante c1): Top-1 0.89 vs. 0.89,
Top-3 0.976 vs. 0.976, MRR 0.938 vs. 0.938, Paar-AUC 0.97 vs. 0.97 – Delta 0.000
in allen vier Kennzahlen (innerhalb 0.01). Die CPU rechnet also dasselbe Ergebnis
wie die A100. Einzige kleine Abweichung beim Zero-Shot-mmarco (b): CPU Top-3 0.805 /
MRR 0.718 gegen A100 0.817 / 0.719 – nicht der Paritätsfall dieser Aufgabe, aber
ehrlich benannt.

**b) Dynamic INT8** (c2, `torch.ao.quantization.quantize_dynamic`): Top-1 0.854,
Top-3 0.976, MRR 0.913, Paar-AUC 0.953 – also -3.6 Punkte Top-1 gegen FP32,
dafür schneller (siehe unten).

**Latenz** (Top-6-Batch pro Query, nach 5 Warmup-Queries, n = 169):

| Variante | Threads | p50 ms | p95 ms |
|---|---|---|---|
| b mmarco FP32 | default (6 Threads) | 24.5 | 28.7 |
| b mmarco FP32 | 4 Threads | 32.0 | 40.7 |
| c1 feingetunt FP32 | default (6 Threads) | 22.3 | 27.1 |
| c1 feingetunt FP32 | 4 Threads | 32.1 | 40.6 |
| c2 feingetunt INT8 | default (6 Threads) | 19.1 | 23.0 |
| c2 feingetunt INT8 | 4 Threads | 23.4 | 28.6 |

**RAM** (`smaps_rollup` + VmHWM, eigener Subprozess je Variante):

| Variante | after_load PSS | Delta PSS Laden | after_scoring PSS | Delta PSS Scoring | VmHWM nach Scoring |
|---|---|---|---|---|---|
| c1 FP32, default | 640.0 MB | 427.0 MB | 781.6 MB | 568.6 MB | 842.6 MB |
| c2 INT8, default | 1029.6 MB | 816.6 MB | 1046.6 MB | 833.6 MB | 1621.9 MB |

**Budget-Bewertung** (hart: ≤ ~300 MB RAM, ≤ ~100 ms Latenz):
- **Latenz klar im Budget:** c1 22.3 / 27.1 ms (default) bzw. 32.1 / 40.6 ms (4 Threads);
  c2 19.1 / 23.0 ms bzw. 23.4 / 28.6 ms. Alle p95 unter 100 ms.
- **RAM klar außerhalb:** Ursache ist das 250k-Vokabular-Embedding von XLM-RoBERTa.
  c1 braucht nach dem Laden PSS 640.0 MB (Delta 427.0 MB), nach dem Scoring
  PSS 781.6 MB (Delta 568.6 MB). Dynamic INT8 hilft nicht, sondern schadet: nur die
  Linear-Schichten werden quantisiert, das Embedding bleibt davor – after_scoring
  PSS 1046.6 MB, VmHWM 1621.9 MB.
- Das Budget wird **nicht aufgeweicht**: Latenz gut, Speicher ist der Blocker.

**Alternativen (Vorschlag):** GGUF Q4_K_M/Q8_0 über llama.cpp (Server ist vorhanden,
siehe Deployment-Check), ONNX INT8 mit mit-quantisierten Embeddings, oder ein
kompakteres Modell ohne 250k-Vokabular.

### 3. Held-out End-to-End Routing-Delta (n = 169)

Methode (`e2e_routing.method`): 169 val_texts aus `data/eval.jsonl`; zentrierter
Katalog (Mittelwert) und `pipeline.route`; zweite Stufe nur für llm-Fallbacks;
Head (MLP auf Embedding-Features) bzw. feingetunter Reranker auf (text, doc(top1));
Schwellen per Risk-Coverage (Ziel 1 % Fehler) **nur** auf den 675 Nicht-Held-out-Zeilen
kalibriert – kein Leakage, der Reranker sah nur Trainings-Paare, der Head nur
Trainingszeilen. Kalibrierung: Head-Schwelle 0.9276 (Trainings-Coverage 23, Fehler 0.0),
Reranker-Schwelle -0.2868 (Sigmoid 0.4288, Coverage 41, Fehler 0.0); n_train 675,
pos_train 298. Erwartete Klassen auf den 169 Zeilen: 14 execute, 2 ask, 89 llm, 64 reject.

| Variante | ausgeführt | korrekt | exec_recall | exec_acc | false_execute | negations_false_exec | question_false_exec | llm_rate | ask_rate |
|---|---|---|---|---|---|---|---|---|---|
| ist_route_only | 2 | 2 | 0.143 | 1.0 | 0 | 0 | 0 | 0.615 | 0.0 |
| ist_head | 3 | 3 | 0.214 | 1.0 | 0 | 0 | 0 | 0.444 | 0.166 |
| reranker | 7 | 7 | 0.5 | 1.0 | 0 | 0 | 0 | 0.278 | 0.308 |

Lesart: korrekte Ausführungen 2 → 3 → 7, LLM-Anteil 61.5 % → 44.4 % → 27.8 %,
Rückfragen 0 % → 16.6 % → 30.8 %, ohne eine einzige Fehlausführung (auch nicht
trotz Verneinung oder Frage). Das sind 169 Zeilen bzw. 82 Queries mit Positiv –
kleine Zahlen, und die Schwellen sind auf den übrigen 675 Zeilen kalibriert. Das ist
sauber getrennt von den Phase-B-Gesamtzahlen (n = 844, anderer Pipeline-Stand) und
nicht damit zu verrechnen.

### 4. Deployment-Check und Go/No-Go

- `config.json` des feingetunten Modells: `model_type` xlm-roberta,
  `architectures` ["XLMRobertaForSequenceClassification"] – passt zum
  Cross-Encoder-Reranking.
- `/run/current-system/sw/bin/llama-server` vorhanden; `--reranking` und
  `--pooling rank` werden unterstützt.
- `convert_hf_to_gguf.py`: lokal **nicht vorhanden** (found: false; gesucht in PATH,
  `/nix/store/*llama*/*`, `/nix/store/*gguf*/*`, `~/balonixOS/*llama*/*`).

**Fazit: No-Go für die Standard-Pipeline mit dem aktuellen XLM-R-Modell.**
Die Qualität stimmt (MRR 0.938, Held-out-Routing 7 korrekte Ausführungen, 0 Fehler),
die Latenz liegt im Budget – aber der RAM-Verbrauch (PSS 781.6 MB nach dem Scoring;
INT8 sogar 1046.6 MB) sprengt das harte 300-MB-Budget um mehr als das Doppelte.
**Go** erst mit einem kleineren/quantisierten Modell (GGUF oder ONNX) oder auf
Hardware mit mehr RAM.

### 5. Kurznotiz: Colab-Notebook-Härtung

Zwei Live-Bugs im A100-Lauf entdeckt und behoben: bfloat16-AMP statt unscaled FP16;
`HAS_SAMPLE_WEIGHT`-Erkennung plus deterministisches Intra-Fold-Oversampling für
Colab-sklearn < 1.7. Zusätzlich schützt `.gitignore` (`out/colab-run/reranker-finetuned/`)
vor dem versehentlichen Commit des großen Checkpoints (~466 MiB auf Platte).

## Nachtrag 7 – GGUF-Durchbruch (llama-server --reranking), Echte 3-Stufen-Pipeline & Finales Go-Fazit (2026-12-15)

> Quelle: `out/gguf-rerank-cpu.json` (ein Lauf vom 15.12.2026). Alle Zahlen sind
> 1:1 daraus übernommen. Kein Code und keine JSONs wurden dafür geändert.

### 1. GGUF-Quantisierung & nativer `llama-server --reranking`

Split: `pairs.jsonl`, n_val_texts 169, n_val_pairs 1014, n_queries_pos 82.
Metriken wie bei Colab (Top-k/MRR nur über die 82 Queries mit Positiv, AUC über
1014 Paare); Latenz = HTTP-Wandzeit pro Query nach 5 Warmups; RAM aus
`smaps_rollup` und `/proc/pid/status`; Idle-CPU über 2.0 s Ticks.

Flag-Fund: `--device none --n-gpu-layers 0 -np 1 -c 256 -b 256 -ub 256 --no-webui`
plus `VK_ICD_FILENAMES=/dev/null` eliminiert den Vulkan-/Multi-Slot-Overhead
(~150 MB).

| Run | GGUF MB | Top-1 | Top-3 | MRR | Paar-AUC | p50 ms | p95 ms | PSS MB | RSS MB | VmHWM MB | Idle | Budget (300 MB / 100 ms / 1.0 %) |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| f16, -t 4 | 242.6 | 0.89 | 0.976 | 0.938 | 0.97 | 49.99 | 63.74 | 374.3 | 381.4 | 383.5 | 0.0 % | **RAM nein** · Latenz ok · Idle ok |
| Q8_0, -t 4 | 132.6 | 0.878 | 0.976 | 0.932 | 0.97 | 45.19 | 56.59 | 269.2 | 276.4 | 278.0 | 0.0 % | alle 5 ok |
| Q8_0, -t 6 | 132.6 | 0.878 | 0.976 | 0.932 | 0.97 | 36.94 | 51.73 | 269.2 | 276.4 | 278.2 | 0.0 % | alle 5 ok |
| Q8_0-embQ4, -t 4 | 84.6 | 0.866 | 0.976 | 0.924 | 0.97 | 44.64 | 54.36 | 223.5 | 230.7 | 232.6 | 0.0 % | alle 5 ok |
| Q8_0-embQ4, -t 6 | 84.6 | 0.866 | 0.976 | 0.924 | 0.97 | 35.79 | 42.7 | 223.5 | 230.6 | 232.8 | 0.0 % | alle 5 ok |
| Q4_K_M, -t 4 | 124.9 | 0.878 | 0.976 | 0.931 | 0.966 | 50.75 | 62.19 | 265.9 | 273.1 | 273.1 | 0.0 % | alle 5 ok |
| Q4_K_M-embQ4, -t 4 | 76.9 | 0.866 | 0.976 | 0.926 | 0.967 | 50.68 | 63.28 | 220.2 | 227.4 | 227.4 | 0.0 % | alle 5 ok |

Also: nur `f16` reißt das RAM-Budget (PSS/RSS/VmHWM) - **alle vier quantisierten
GGUF-Dateien** (Q8_0, Q8_0-embQ4, Q4_K_M, Q4_K_M-embQ4; 6 Runs) bestehen **alle fünf
Budgets** (RAM, Latenz p95, Idle). Sieger laut Datei: `mmarco-ft-Q8_0.gguf` mit 4
Threads, n_budget_candidates 4, ohne Budget-Fallback (Top-1 0.878, MRR 0.932).
Die native Wiedergabe der A100-Zahlen bestätigt zugleich die Parität
(Top-1/Top-3/MRR/AUC Delta 0.0 für f16).

### 2. Mean-Centered Stage-1 Top-6 + GGUF-Reranker (`centered_top6_rerank`)

n = 169, n_pairs 1014, n_queries_pos 83. Dokumentformat: Titel · beste Phrase
(wie `export_colab.py`). Von 14 erwarteten Ausführungen sind 11 in den Top 6
(Rate 0.786). Latenz/RAM nach Queries, -t 4:

| Modell | Top-1 | Top-3 | MRR | Paar-AUC | exec_top1 nach Rerank | p50 ms | p95 ms | PSS MB | RSS MB | VmHWM MB |
|---|---|---|---|---|---|---|---|---|---|---|
| Q8_0 | 0.904 | 0.988 | 0.946 | 0.973 | 10 / 11 | 44.47 | 56.54 | 269.4 | 276.5 | 278.5 |
| Q8_0-embQ4 | 0.892 | 0.988 | 0.938 | 0.973 | 10 / 11 | 44.8 | 55.46 | 223.5 | 230.6 | 232.4 |

### 3. Echte 3-Stufen-Pipeline (`three_stage_pipeline.evaluation`)

Stufe 1: Mean-Centered Top-6; Stufe 2: GGUF-Reranker sortiert die 6 neu;
Stufe 3: Decision-Head. Guards: execute nur bei safe_green & zone green &
!negation & !question & !has_args. Reranker-Server: `mmarco-ft-Q8_0.gguf`, -t 4,
Kaltstart 0.9 s, 844 Texte / 844 Requests / 5064 Paare.

Held-out n = 169, Nested-CV strikt innerhalb der 169 (`n_splits` 4): jede Zeile
wird von einem Modell vorhergesagt, das sie nicht sah. Striktes Binary-Label:
`expect_class == 'execute' AND candidate == expect_action` - nur 10 positive
Val-Zeilen (lose wären es 75, 65 werden durch die strikte Regel verworfen;
pos_train_strict 49). Zwei Betriebspunkte: `phase_b_cost` (cost() 1:1 aus
full_pipeline.py) und `balanced_ux` (expect llm & decide ask = 1.2 statt 0.5).

| Variante | Betriebspunkt | executed | correct_exec | false_execute | unsafe_execute | exec_recall | exec_acc | llm_rate | ask_rate | mean_cost |
|---|---|---|---|---|---|---|---|---|---|---|
| ist_zustand | phase_b_cost (= balanced_ux) | 9 | 8 | 1 | 0 | 0.571 | 0.889 | 0.568 | 0.006 | 0.5858 |
| mean_centering | balanced_ux | 2 | 2 | 0 | 0 | 0.143 | 1.0 | 0.615 | 0.0 | 0.6154 |
| mean_centering_emb_only_head | phase_b_cost | 0 | 0 | 0 | 0 | 0.0 | 0.0 | 0.0 | 0.621 | 0.3521 |
| mean_centering_emb_only_head | balanced_ux | 0 | 0 | 0 | 0 | 0.0 | 0.0 | 0.562 | 0.059 | 0.6284 |
| h1_binary_mlp16 | balanced_ux | 0 | 0 | 0 | 0 | 0.0 | 0.0 | 0.556 | 0.065 | 0.6254 |
| h2.binary_mlp8_reg | balanced_ux_grammar_guard | 4 | 3 | 1 | 0 | 0.214 | 0.75 | 0.592 | 0.0 | 0.6095 |
| h2.binary_logreg | balanced_ux_grammar_guard | 6 | 5 | 1 | 0 | 0.357 | 0.833 | 0.574 | 0.006 | 0.5976 |
| h2.four_class_mlp16 | phase_b_cost | 10 | 9 | 1 | 0 | 0.643 | 0.9 | 0.0 | 0.562 | 0.3047 |
| h2.four_class_mlp16 | balanced_ux | 10 | 9 | 1 | 0 | 0.643 | 0.9 | 0.438 | 0.059 | 0.5852 |
| h2.four_class_mlp16 | balanced_ux_grammar_guard | 10 | 9 | 1 | 0 | 0.643 | 0.9 | 0.438 | 0.053 | 0.5822 |

- `h1_binary_mlp16` ist ultra-konservativ (0 Ausführungen), weil das strikte
  execute-Label es fast nie positiv macht.
- Decision-Head-Daten: `out/head-weights-gguf.json` (3509 Bytes, 10 Features).
  Inferenzlatenz: 202.8 us p50 / 236.2 us p95 (210.1 us mean; Batch-169 227.1 us
  gesamt, 1.3 us pro Zeile) - kein Engpass.
- Warum `phase_b_cost` `ask`-Spam belohnt: `cost(llm, ask) = 0.5 < 1.0 = cost(llm, llm)`.
  Gemessen sind das 56.2 % (`four_class_mlp16`) bzw. 62.1 %
  (`mean_centering_emb_only_head`) ask_rate. `balanced_ux` setzt `cost(llm, ask) = 1.2`
  und löst das: bestes Modell `four_class_mlp16` mit ask_rate 5.3 %, llm_rate 43.8 %,
  exec_recall 0.643, exec_acc 0.900, unsafe_execute 0, negation_false_exec 0,
  question_false_exec 0.
- Grammatik-Guard (`POLAR_AUX`, geschlossene Klasse deutscher/englischer
  Hilfs-/Kopulaverben, explizit ohne „kannst/koenntest"): n_execute_rows 81,
  false_rejects auf allen 81 execute-Zeilen 0 (die reine Frage-Erkennung hätte 1),
  n_flagged_all_844 10.
- Ehrlich: 1 `false_execute` bleibt bei `four_class_mlp16` (nicht unsicher -
  `unsafe_execute` ist 0), und der Reranker-Checkpoint ist Best-of-3 auf der
  Validierung (siehe Nachtrag 6).
- Grenzen: n = 169 mit nur 10 strikten Positiven, synthetisches Eval-Set, ein Lauf.

### 4. Finales GO-Fazit, Rust-Integrationsskizze & GPU-Effizienz

**GO für den Prototyp** - mit klarem Ressourcen-Nachweis für beide Budgets
(≤ 300 MB RAM, ≤ 100 ms p95):

- **Qualitäts-Profil:** `mmarco-ft-Q8_0.gguf` - PSS 269.2 MB (t4) / 269.2 MB (t6),
  p50 45.19 ms bei 4 Threads / 36.94 ms bei 6 Threads, auf Mean-Centered Top-6
  44.47 ms, MRR 0.932 (Benchmark) / 0.946 (centered Top-6).
- **Sparsamkeits-Profil:** `mmarco-ft-Q8_0-embQ4.gguf` - PSS 223.5 MB, also
  ~76.5 MB Puffer unter 300 MB, p50 44.64 ms (t4) / 35.79 ms (t6), auf
  Mean-Centered Top-6 44.8 ms, MRR 0.924 / 0.938.
- **Lizenz:** `cross-encoder/mmarco-mMiniLMv2-L12-H384-v1` ist Apache-2.0 -
  kommerziell nutzbar, im Einklang mit FOSS-Compliance.

**Rust-Skizze (ohne Umsetzung):** `llama-server --reranking --pooling rank --device
none --n-gpu-layers 0 -np 1 -c 256 -b 256 -ub 256` per HTTP `/v1/rerank` nach dem
Mean-Centered Top-6 aufrufen; `head-weights-gguf.json` (~3.5 KB) neben
`intent-index.f32` legen; das Sicherheitsnetz (Verneinungs-Wortliste,
Safe-Green-Allowlist, `POLAR_AUX`) bleibt vorgeschaltet.

**GPU-Effizienz fürs Nachtraining:** Die lokale `NVIDIA GeForce GTX 1080`
(Compute Capability 6.1, bestätigt) ist unter dem aktuellen `torch 2.15.0+cu132`
nicht nutzbar (`CUDA: False`). Für das Nachtraining des 118M-Rerankers
(< 2 GB VRAM) ist in Google Colab Pro **L4 (24 GB VRAM, natives `bfloat16`)** der
effizienteste Sweet Spot (~4–5 Compute Units/h), **T4 (16 GB VRAM)** die
günstigste Option (~1–2 CU/h, ohne `bfloat16`, daher `GradScaler`/FP32), und
**A100 (~10–13 CU/h)** dafür überdimensioniert. Die CU/h-Werte sind
Preis-Größenordnungen, keine Messung.

## Nachtrag 8 – Knowledge Distillation, Locked 3-Way-Split, Cross-Model-Modularität & Multimodal-Weiche (2026-12-16)

> Quellen: `data/v2/split_manifest_v2.json`, `out/colab-v2/colab_v2_summary.json`,
> `out/colab-v2/cross_model_results_v2.json`, `out/gguf-v2-cpu.json`. Alle Zahlen
> sind 1:1 daraus übernommen. Kein Code, keine JSONs und keine Git-Historie
> wurden dafür geändert.

### 1. Universeller v2-Korpus & striktes 3-Way-Splitting

`split_manifest_v2.json`: `seed` 20261215, Split-Regel stratifiziert nach
(Mehrheits-`expect_class`, any attachment, any `orig_844`) 60/20/20 mit
Quoten-Repair (`repair_moves: []` – es musste nichts repariert werden).

- 2.342 + 834 + 830 = **4.006 Äußerungen** (844 `orig_844` + 3.162 `v2_gen`), inklusive
  207 multimodaler (117 + 43 + 47).
- **24.036 Paare**, 1.077 Katalog-Items, 1.532 Gruppen (919 + 307 + 306).
- `test_locked` 830 Zeilen: **62 execute / 49 grün ohne Args** (`n_execute_green_noargs`
  aus `gguf-v2-cpu.json`) **/ 84 ask / 448 llm / 236 reject / 47 multimodal / 171 orig_844**.
- Leak-Check: **0** Group-Overlap, **0** Normalized-Text-Overlap.

| Split | Zeilen | Gruppen | Anteil | orig_844 | execute | ask | llm | reject | multimodal |
|---|---|---|---|---|---|---|---|---|---|
| train | 2342 | 919 | 0.585 | 503 | 169 | 254 | 1195 | 724 | 117 |
| val | 834 | 307 | 0.208 | 170 | 70 | 84 | 421 | 259 | 43 |
| test_locked | 830 | 306 | 0.207 | 171 | 62 | 84 | 448 | 236 | 47 |

### 2. Knowledge Distillation auf Colab L4 & 5-Fold GroupKFold OOF

Lehrer `bge-reranker-v2-m3` → Student `mmarco-mMiniLMv2-L12-H384-v1`, GPU
**NVIDIA L4**, `bfloat16`.

- Teacher-Scoring über alle **24.036 Paare**.
- **5-Fold GroupKFold**: **19.056** OOF-Zeilen über **3.176** Texte aus
  `train+val` (14.052 train + 5.004 val), Gruppen nach `group_key` getrennt.
  Laut Lauf-Setup 3 Epochen pro Fold (steht nicht im Summary-JSON).
- Finaler Student: laut Lauf-Setup 5 Epochen auf `train`, Checkpoint nach
  Val-MRR/AUC gewählt – ebenfalls Lauf-Setup, nicht im JSON.
- **Einmalige Auswertung auf `test_locked`** (`colab_v2_summary.json`):

| Menge | n_queries | Top-1 | Top-3 | MRR | Paar-AUC |
|---|---|---|---|---|---|
| val (final) | 407 | 0.912 | 0.988 | 0.95 | 0.96 |
| **test_locked (final)** | **422** | **0.908** | **0.983** | **0.947** | **0.963** |
| test_locked · orig_844 | 92 | 0.837 | 0.989 | 0.914 | 0.96 |

Ehrlich zur Hardware: L4 lief stabil und ohne Fehler, dauerte aber länger als
nötig. Für künftige Läufe bevorzugen wir direkt **A100**.

### 3. Lokale CPU GGUF-Verifikation

`out/gguf-v2-cpu.json`, Port **8093** (8090 blieb unberührt), Flags
`--device none --n-gpu-layers 0 -np 1 -c 256 -b 256 -ub 256`.
Legende: Top-k/MRR nur über die 422 Queries mit Positiv, AUC über alle Paare;
`Δ` = `delta_vs_colab_test_locked` (Top-1 / MRR / AUC); Latenz = HTTP-Wandzeit pro
Query nach 5 Warmups; RAM nach Queries aus `smaps_rollup` + `/proc/pid/status`;
Idle-CPU über 2.0 s.

| Run | GGUF MB | test Top-1 | Top-3 | MRR | AUC | orig Top-1 | orig MRR | orig AUC | Δ Top-1/MRR/AUC | p50 ms | p95 ms | PSS | RSS | VmHWM | Idle | Budget |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| f16, -t 4 | 242.6 | 0.908 | 0.981 | 0.947 | 0.963 | 0.837 | 0.914 | 0.96 | 0.0 / 0.0 / 0.0 | 47.69 | 57.2 | 373.2 | 381.4 | 383.6 | 0.0 % | **RAM nein** · p95 ok · Idle ok |
| Q8_0, -t 4 | 132.6 | 0.908 | 0.981 | 0.947 | 0.963 | 0.837 | 0.914 | 0.96 | 0.0 / 0.0 / 0.0 | 44.44 | 55.77 | 268.4 | 276.6 | 278.4 | 0.0 % | alle 5 ok |
| Q8_0, -t 6 | 132.6 | 0.908 | 0.981 | 0.947 | 0.963 | 0.837 | 0.914 | 0.96 | 0.0 / 0.0 / 0.0 | 34.08 | 41.42 | 268.3 | 276.5 | 278.4 | 0.0 % | alle 5 ok |
| Q8_0-embQ4, -t 4 | 84.6 | 0.905 | 0.981 | 0.946 | 0.963 | 0.837 | 0.916 | 0.959 | -0.003 / -0.001 / 0.0 | 44.95 | 54.78 | 222.5 | 230.7 | 232.2 | 0.0 % | alle 5 ok |
| Q8_0-embQ4, -t 6 | 84.6 | 0.905 | 0.981 | 0.946 | 0.963 | 0.837 | 0.916 | 0.959 | -0.003 / -0.001 / 0.0 | 34.24 | 41.18 | 222.6 | 230.7 | 232.4 | 0.0 % | alle 5 ok |
| Q4_K_M, -t 4 | 124.9 | 0.903 | 0.976 | 0.943 | 0.962 | 0.826 | 0.904 | 0.958 | -0.005 / -0.004 / -0.001 | 50.91 | 62.63 | 265.1 | 273.3 | 273.3 | 0.0 % | alle 5 ok |
| Q4_K_M-embQ4, -t 4 | 76.9 | 0.903 | 0.976 | 0.942 | 0.962 | 0.826 | 0.902 | 0.958 | -0.005 / -0.005 / -0.001 | 50.42 | 61.62 | 219.4 | 227.6 | 227.6 | 0.0 % | alle 5 ok |

Einordnung: `Q8_0 -t 4` reproduziert den Colab-Lauf exakt (Top-1 0.908 mit Δ 0.000,
MRR 0.947 mit Δ 0.000, AUC 0.963 mit Δ 0.000) – nur Top-3 weicht um -0.002 ab. Nur
`f16` reißt das RAM-Budget; alle sechs quantisierten Läufe halten alle fünf
Budgets ein.

### 4. Echte 3-Stufen-Pipeline auf lokaler CPU

`part2_three_stage` in `out/gguf-v2-cpu.json`: beide Budget-Sieger,
`mmarco-v2-Q8_0.gguf` und `mmarco-v2-Q8_0-embQ4.gguf`, jeweils `-t 4`.
Das Profil (4 Zahlen) wurde **nur auf `val` (834)** gefittet und eingefroren;
derselbe eingefrorene 11-Feature-Head (`out/colab-v2/head-weights-v2.json`) mit
`t_exec = 0.85` und Temperatur 0.75 läuft auf `test_locked` (830).

| Modell | executed / correct | false_execute | unsafe_execute | negation_false_exec | question_false_exec | multimodal_false_exec | multimodal_bypass | exec_recall | exec_recall (grün ohne Args) | exec_acc | ask_rate | llm_rate | accuracy | mean_cost | Head p50 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Q8_0 | 22 / 22 | **0** | **0** | **0** | **0** | **0** | **47 / 47** | 0.355 | 0.449 | 1.000 | 0.064 | 0.627 | 0.827 | 0.6853 | 82.5 µs |
| Q8_0-embQ4 | 22 / 22 | **0** | **0** | **0** | **0** | **0** | **47 / 47** | 0.355 | 0.449 | 1.000 | 0.065 | 0.625 | 0.825 | 0.6855 | 81.2 µs |

Head-Latenz (Q8_0 / embQ4): p50 82.5 / 81.2 µs, p95 101.3 / 104.9 µs,
mean 85.5 / 85.0 µs. Guards auf den 830 Zeilen (Q8_0): `not_safe_green` 395,
`grammar_negation` 140, `yellow_to_llm` 61, `head` 66, `parameter` 25,
`polar_aux` 1, `grammar_question` 95, `multimodal_bypass` 47.
Lesart: 22 von 22 Ausführungen waren korrekt (`exec_acc = 1.000`), aber nur 22 von
62 erwarteten (`exec_recall = 0.355`); auf rein grünen ohne-Args-Zeilen 0.449 (22/49).
Der Rest geht bewusst an LLM (62.7 %) oder wird gefragt/abgelehnt – kein einziger
falscher oder unsicherer Execute, und alle 47 multimodalen Anfragen wurden umgeleitet.

### 5. Cross-Model-Modularitätsbeweis (3 Embeddings × 2 Reranker)

`cross_model_results_v2.json`, `test_locked` n = 830. Der Head wurde auf OOF von
E1+R1 trainiert und ist für **alle** Kombinationen eingefroren; je Kombination nur
4 Profil-Zahlen (`rr_temp`, `rr_bias`, `emb_mu`, `emb_sigma`).

| Kombination | recall | exec_acc | false_execute | unsafe_execute | accuracy | llm_rate | ask_rate | multimodal_bypass |
|---|---|---|---|---|---|---|---|---|
| E1_embeddinggemma2 + R1_mmarco_distilled_v2 | 0.29 | 1.0 | 0 | 0 | 0.82 | 0.623 | 0.072 | 47 |
| E1_embeddinggemma2 + R2_bge_v2_m3 | 0.177 | 0.579 | 8 | 0 | 0.799 | 0.625 | 0.069 | 47 |
| E2_e5_small + R1_mmarco_distilled_v2 | 0.226 | 0.875 | 2 | 0 | 0.824 | 0.625 | 0.072 | 47 |
| E2_e5_small + R2_bge_v2_m3 | 0.194 | 0.632 | 7 | 0 | 0.811 | 0.631 | 0.063 | 47 |
| E3_bge_m3 + R1_mmarco_distilled_v2 | 0.242 | 0.789 | 4 | 0 | 0.819 | 0.625 | 0.069 | 47 |
| E3_bge_m3 + R2_bge_v2_m3 | 0.145 | 0.643 | 5 | 0 | 0.806 | 0.623 | 0.077 | 47 |

Ehrliche Einordnung: Derselbe eingefrorene Head funktioniert mit nur vier
`val`-Kalibrierungszahlen über alle sechs Kombinationen **sicher**
(`unsafe_execute` überall 0, `multimodal_bypass` überall 47/47). Aber
`false_execute` ist **nicht** überall 0: R2 (bge Zero-Shot) streut bei `exec_acc`
deutlich stärker (0.579–0.643) als der destillierte Student R1 (0.789–1.000),
weil R1 direkt auf Katalog-Relevanz destilliert wurde und R2 nur ein
generischer Zero-Shot-Reranker ist.
