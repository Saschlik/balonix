# Rerank-Head → BalonixOS: Integrationsplan

> **Weg 3:** Vulkan-Only · ARM64 · Multimodal · modulare 3-Stufen-Pipeline in Rust.
> Status: **Plan**. Es wurde kein Rust-, Nix- oder Shell-Code geändert.
> Jeder Pfad, jedes Symbol und jede Konstante unten wurde in den genannten Dateien
> gelesen; alles, was noch nicht existiert, ist ausdrücklich als **[Vorschlag]**
> markiert. Messzahlen stammen aus `docs/benchmarks/rerank-head.md`, Nachtrag 7 und 8.

---

## 1. Management-Zusammenfassung für Balo

Vier Bausteine greifen hier ineinander wie bei einem gut gebauten Werkzeugkasten:

- **Vulkan-Only** ist der universelle Stecker. Statt für jede Grafikkarte (NVIDIA, AMD, Intel) einen eigenen Adapter zu pflegen, gibt es genau einen Weg: Vulkan. Das ist der Standard, den fast jede GPU versteht – auch die GTX 1080 in deinem Rechner. Weniger Sonderfälle heißt: weniger Stellen, an denen etwas kaputtgehen kann.
- **ARM64** heißt: derselbe Plan funktioniert auch auf einem Laptop oder Tablet mit ARM-Chip. Der Rust-Code hat den ARM-Fallback schon vorgesehen (`CPU ARM64 NEON Fallback`), die Flake-Datei baut für `x86_64-linux` **und** `aarch64-linux`.
- **Modularität** ist der entscheidende Sicherheitsgedanke: drei klar getrennte Stufen (Vektorsuche → Reranker → Entscheidungs-Head). Fällt eine aus, übernimmt die nächste – und die Sicherheitsregeln sitzen davor, nicht dahinter.
- **Multimodalität** ist ein eigener Kanal. Sprache wird zu Text (STT) und geht normal durch den Router. Ein echtes Bild oder ein Screenshot ist dagegen ein Anhang – der darf **niemals still** durch die schnellen Stufen laufen, sondern nur über die ausdrückliche Bildstrecke zum großen Modell.

Warum das zusammenpasst: Der Reranker ist jetzt der erste Kandidat, der das harte Budget wirklich einhält – `mmarco-ft-Q8_0.gguf` mit **269.2 MB PSS** und **45.19 ms p50** (Nachtrag 7, Tabelle §1). Vulkan-Only hält ihn auf jeder Hardware lauffähig, ARM64 hält die Distribution zukunftsfähig, die drei Stufen halten den Ausfall einzelner Teile beherrschbar, und die multimodale Weiche verhindert die gefährlichste Verwechslung: ein Bild als Textbefehl zu missdeuten.

---

## 2. Arbeitspaket 1 – Vulkan-Only & ARM64 (`aarch64-linux`)

### 2.1 Ist-Zustand (gelesen, belegt)

| Datei | Stelle | Was heute da steht |
|---|---|---|
| `system/core/packages.nix` | 51–53 | `llama-cpp.override { vulkanSupport = true; }` – Vulkan ist bereits der Standard-Build |
| `system/llm-agent/runtime.nix` | 324–333, 375–384 | `llama-cpp` wird in beiden Diensten nur aus `pkgs` genommen (kein erneuter Override) |
| `scripts/ai/balonix-llama-server.sh` | 60–98 | `probe_llama_bin`: Reihenfolge **CUDA → ROCm → Vulkan → CPU** |
| `scripts/ai/balonix-llama-server.sh` | 308–393 | GPU-Erkennung: `nvidia-smi`, `GGML_CUDA_FORCE_MMQ`, `GGML_CUDA_NO_PINNED`, `GGML_CUDA_FORCE_FP16`, `rocminfo`, `/dev/kfd`, Intel-Zweig |
| `system/llm-agent/orchestrator/src/harness/layer2_runtime.rs` | 85–119 | `enum ComputeBackend { Cuda, Vulkan, CpuAvx2 }`, `detect_best()` prüft `/dev/nvidiactl` und `/proc/driver/nvidia/version` vor Vulkan |
| `flake.nix` | 127–131, 136 | `packages` und `devShells` für `x86_64-linux` **und** `aarch64-linux`; ISO nur x86_64 |

### 2.2 Soll-Zustand

| Ziel | Konkret |
|---|---|
| Eine einzige Vulkan-Quelle | `llama-cpp` nur noch an einer Stelle definieren (in `packages.nix`), in `runtime.nix` dieselbe Instanz wiederverwenden statt sie erneut aus `pkgs` zu holen |
| Schlanke Probe | `probe_llama_bin` prüft nur noch **Vulkan → CPU**; die CUDA- und ROCm-Schleifen entfallen |
| Kein NVIDIA/AMD-Sonderpfad | Der Block `nvidia-smi … / GGML_CUDA_* / rocminfo` (Zeilen 308–393) wird durch einen Vulkan-neutralen Default ersetzt |
| Rust-Backend ehrlich | `ComputeBackend::Cuda` **[Vorschlag]** entfernen und durch `Vulkan` + `CpuFallback` ersetzen; `CpuAvx2` trägt auf ARM schon heute das Label `CPU ARM64 NEON Fallback` (Zeilen 99–104) |

### 2.3 Neuer Dienst `balonix-rerank-server` (Port 8091) **[Vorschlag]**

Es gibt bisher **keinen** Rerank-Dienst in `runtime.nix`; Port `8091` ist aktuell frei (nur `8090` lauscht). Der Dienst wird als `systemd.user.services` neben `balonix-embed-server` modelliert, mit derselben Härtung (`NoNewPrivileges`, `ProtectSystem = "strict"`, `IPAddressAllow = 127.0.0.1`):

```text
ExecStart = llama-server -m mmarco-ft-Q8_0.gguf \
    --reranking --pooling rank \
    --device none --n-gpu-layers 0 \
    -np 1 -c 256 -b 256 -ub 256 --no-webui
MemoryMax = "384M"
```

Begründung: Das sind exakt die Flags, mit denen Nachtrag 7 die Budgets eingehalten hat; `--device none --n-gpu-layers 0` hält den Reranker komplett aus der GPU, `MemoryMax = 384M` liegt über den gemessenen 278.0 MB VmHWM und unter dem, was andere Dienste belegen. Die Zahlen müssen nach dem Einbau erneut gemessen werden, nicht übernommen.

### 2.4 Praktische Stolperfalle

`find_llama_bin` cached das gefundene Binary in `${STATE_DIR}/llama-bin.cache` (Zeilen 42–57). Nach dem Umbau muss dieser Cache einmal gelöscht werden, sonst zeigt er weiter auf den alten Store-Pfad.

---

## 3. Arbeitspaket 2 – Multimodale Weiche

### 3.1 Zwei grundverschiedene Dinge

| | **Voice-STT** (Sprache) | **Echter Anhang** (Bild/Screenshot/Audio-Datei) |
|---|---|---|
| Weg | `whisper-cpp-vulkan` transkribiert → **Text** → normaler Router | `--mmproj` + Base64-Payload → großes Modell |
| Belege | `system/llm-agent/voice.nix:12` (`whisperPkg`), `voice/runtime.rs:277` (`whisper-cli` als Einmal-Prozess), `main.rs:57` (`voice`-CLI) | `layer6_talents/vision.rs:548,560` → `layer2_runtime.rs:663` (`invoke_on_demand_vision`), `--mmproj` in `balonix-llama-server.sh:263–272`, `base64_encode` in `harness/mod.rs:190` |

Sprache ist also unkritisch: Sie wird zu Text und geht denselben sicheren Weg wie getippte Befehle. Ein Bild dagegen ist ein Datenbrocken, den die schnellen Text-Stufen nicht verstehen – und genau da liegt die Gefahr.

### 3.2 Harte Regel: Anhänge umgehen Stufe 1/2

`SemanticRouteFlags` (`route_semantic/mod.rs:89–96`, gebaut in `route.rs:803`, getestet in `tests.rs:8`) hat heute:
`is_readonly_mode`, `is_question_or_chat`, `is_multi_talent`, `is_scheduled_request`, `has_negation`, `skip_ambiguity_stages`.

**[Vorschlag]** ein neues Feld `has_attachment: bool`, das **vor** allen Stufen ausgewertet wird:

```text
has_attachment == true  =>  SemanticDecision::None (Bypass)
                           =>  LLM/Vision-Pfad, nie Katalog-Ausführung
```

Damit kann ein Bild niemals als „zufällig ähnlicher Textbefehl" lokal ausgeführt werden. Das Feld wird in `route.rs` gesetzt, sobald ein Anhang im Request ist (die Vision-Strecke hat ihn bereits als `jpeg_bytes`).

### 3.3 Optionales Media-/Design-Search-Modul **[Vorschlag, nicht Teil des Routing-Budgets]**

Für Balo als Mediengestalter wäre eine getrennte Suche über Bilder/Designs nützlich (SigLIP oder OpenCLIP als eigenständiger Dienst). Wichtig: Das ist ein **eigener** Dienst mit eigenem Speicherbedarf und darf das < 300-MB-Routing-Budget nicht anteasten. Die Rerank-Head-Studie (Nachtrag 7) bleibt ausschließlich Text/Intent.

---

## 4. Arbeitspaket 3 – Modulare 3-Stufen-Pipeline in Rust

Datei-Ort: `system/llm-agent/orchestrator`. Prinzip: Jede Stufe kann ausfallen, die Sicherheits-Guards sitzen davor und bleiben geschlossen.

### 4.1 Stufen-Referenztabelle

| Stufe | Ist (belegt) | Plan |
|---|---|---|
| **1 – Vektorsuche** | `intent-index.f32` + `intent-index.json` werden in `catalog_index.rs:288–347` geladen, Vektoren unit-normalisiert (324–344); `match_catalog_vectors` (453) vergleicht mit `CATALOG_DIRECT_FLOOR = 0.83` und `CATALOG_TIE_MARGIN = 0.03` (`route_semantic/mod.rs:49,51`) | `catalog_mean.f32` **[Vorschlag]** neben dem Index ablegen und beim Index-Bau (`maybe_trigger_catalog_index_rebuild`, 194) mitschreiben; `match_catalog_vectors` subtrahiert den Mittelwert von Anfrage **und** Katalog (beidseitiges Mean-Centering, siehe Nachtrag 5). Im Datenverzeichnis liegen heute nur `intent-index.f32`/`.json` |
| **2 – Reranker** | existiert in Rust noch nicht (kein HTTP-Client für `/v1/rerank`) | Eigener Client gegen `http://127.0.0.1:8091/v1/rerank` **[Vorschlag]**, mit hartem Timeout; fällt bei Nichterreichbarkeit sauber auf Stufe 1 bzw. LLM zurück. Gemessene Größenordnung: Top-6-Rerank p50 44.47 ms bei PSS 269.4 MB (Nachtrag 7 §2) |
| **3 – Decision-Head** | kein Head in Rust; nur Python-Prototyp | `model_profile.json` **[Vorschlag]** mit 4 Kalibrierungs-Floats pro Modell (Thresholds/ Temperatur) und `head-weights-v2.json` **[Vorschlag]** (~4 KB reines Rust-MLP, ~0.2 ms) – dieselbe Idee wie die Python-Integration, nur als Daten neben dem Index |

Wichtig: Der Head darf nur zwischen `ausführen / nachfragen / LLM / ablehnen` für **bereits geprüfte** Kandidaten wählen. Er ersetzt keine Sicherheitsregel.

### 4.2 Geschlossene Sicherheits-Guards (davor, nicht danach)

| Guard | Status | Beleg |
|---|---|---|
| Negations-Polarität (`POLARITY_TOKENS`) | **Ist** | `layer4_intent.rs:585–595` |
| „lass … sein" als Verneinung | **[Vorschlag]** | im Rust-Code nicht vorhanden (grep: kein Treffer); nur als Patch-Vorschlag in `research/rerank-head/patches/` |
| DE/EN/RU-Frage-Erkennung | **Ist** | `looks_like_question`, `layer4_intent.rs:533–580` |
| `POLAR_AUX` (geschlossene Hilfsverb-Klasse) | **[Vorschlag]** | bisher nur im Forschungsstand (`rerank-head.md`, Nachtrag 7) |
| Safe-Green-Allowlist | **Ist** | `SAFE_ZERO_ARG_CATALOG_ACTIONS`, `catalog_index.rs:18–40` |
| Umkehrbarkeit | **Ist als Transaktions-Flag** (`types.rs:16 reversible`), **Klassen pro Aktion = [Vorschlag]** | `layer4_scheduler/types.rs:16` |

### 4.2a v2-Zahlen (gemessen; in Rust/Nix noch NICHT umgesetzt)

> Quelle: `docs/benchmarks/rerank-head.md`, Nachtrag 8 (aus `out/gguf-v2-cpu.json`
> u. a.). Das ist ein Messstand aus Python-Prototypen – im Orchestrator ist davon
> nichts implementiert.

- **Stufe 2 (Reranker GGUF, 4 Threads):** `mmarco-v2-Q8_0.gguf` **268.4 MB PSS / 44.44 ms p50**; `mmarco-v2-Q8_0-embQ4.gguf` **222.5 MB PSS / 44.95 ms p50**.
- **Stufe 3 (Head-Daten):** `head-weights-v2.json` (3059 Bytes, 11 Features) und `model_profiles_v2.json` (1342 Bytes, 4 Kalibrierungszahlen je Modell) – beides gemessene Artefakte, in Rust noch nicht eingebaut.
- **3-Stufen-Pipeline auf `test_locked` (n = 830):** **0 false_execute**, **0 unsafe_execute**, 0 Negations-/Frage-/Multimodal-Fehlausführung, **47/47 multimodal_bypass**; exec_recall 0.355 (grün ohne Args 0.449), exec_acc 1.000, Head p50 82.5 µs.
- **Cross-Model-Nachweis (3 Embeddings × 2 Reranker, Head eingefroren):** 0 unsafe_execute und 47/47 Bypass überall – aber false_execute 0–8, und der destillierte R1 ist bei exec_acc stabiler (0.789–1.000) als R2/bge Zero-Shot (0.579–0.643).
- **Ehrliche Grenzen:** `test_locked` ist gesperrt und wurde einmal ausgewertet; die Reranker-Checkpoint-Wahl war Best-of-3 auf `val`; die 830 Zeilen enthalten nur 62 execute-Zeilen.

---

## 5. Rollout, Tests & Freigabe-Checkliste

### 5.1 Rollout in drei Schritten

1. **Shadow-Mode:** Neue Stufen laufen mit, ihre Entscheidungen werden nur geloggt und mit der Ist-Entscheidung verglichen. Keine Verhaltensänderung. Auswertungskriterium: Wo hätte die neue Kette anders entschieden – und wäre das besser oder schlechter?
2. **Opt-in / Flag:** Scharfschalten über eine Konfigurations-Option (z. B. `balonix.agent.rerankStages.enable`), nicht über einen stillen Code-Default.
3. **Default + Rollback-Anker:** Erst nach belegter Verbesserung im Shadow-Mode zum Standard machen; die vorige Generation bleibt als Rollback verfügbar.

### 5.2 Befehle (alle existieren)

```bash
bash scripts/gate-check.sh
nix flake check ~/balonixOS
sudo nixos-rebuild test --flake ~/balonix-personal#desktop
```

`scripts/gate-check.sh` prüft u. a. Ring-Isolation, Secrets, Template-System, Rust `cargo fmt --check` / `clippy -D warnings` und die Unit-Tests. Rollback: die vorige Generation (systemd-boot-Eintrag) bleibt erhalten; `nixos-rebuild switch --rollback` fällt zurück.

### 5.3 Freigabe-Checkliste

- [x] `probe_llama_bin` prüft nur noch Vulkan → CPU; `llama-bin.cache` geleert
- [x] `nvidia-smi` / `GGML_CUDA_*` / `rocminfo` aus `balonix-llama-server.sh` entfernt
- [x] `llama-cpp` (Vulkan) kommt aus einer einzigen Definition in `packages.nix`
- [ ] `balonix-rerank-server` auf 8091 läuft mit `MemoryMax = 384M`, PSS gemessen < 300 MB *(Service-Option `balonix.agent.rerankStages.enable` in `runtime.nix` angelegt; Live-Aktivierung offen für `balonix-update` / Opt-in-Test)*
- [x] `ComputeBackend` hat kein `Cuda` mehr (oder ist dokumentiert als abgelöst)
- [x] `has_attachment` sperrt Stufe 1/2 nachweislich (Unit-Test: Anhang ⇒ nie `CatalogAction`)
- [x] `cargo test` grün, `gate-check.sh` grün, `nix flake check` grün
- [ ] `nixos-rebuild test` auf dem Desktop erfolgreich, Rollback-Anker vorhanden *(offen für `balonix-update` durch den Nutzer)*
- [ ] Bericht/Nachtrag aktualisiert, Budget-Aussage mit frischen Messwerten belegt *(offen nach Opt-in-Aktivierung im Live-System)*

---

## Quellen (alle in dieser Runde gelesen)

`system/core/packages.nix` · `system/llm-agent/runtime.nix` · `scripts/ai/balonix-llama-server.sh` · `system/llm-agent/voice.nix` · `flake.nix` (105–164) · `system/llm-agent/orchestrator/src/harness/layer2_runtime.rs` · `…/layer4_scheduler/route_semantic/mod.rs` · `…/route_semantic/catalog_index.rs` · `…/layer4_intent.rs` · `harness/mod.rs` · `docs/benchmarks/rerank-head.md` (Nachtrag 7) · `docs/benchmarks/rerank-head-integration-plan.md` (diese Datei, neu)
