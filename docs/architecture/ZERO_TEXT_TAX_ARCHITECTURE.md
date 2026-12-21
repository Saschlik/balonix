# BalonixOS Architektur-Manifest: Zero-Text-Tax & Vektor-First

> **Leitprinzip:** *Vektorraum für Bedeutung · Diskrete Mathematik (Rust & Nix) für Exaktheit und komplexe Ketten · Sprache (LLM) nur dann, wenn wirklich menschliche Sprache gefragt ist.*

**Stand:** 2026-12-05 · **Geltung:** Querschnitt Ebene 2 & 3 · **Verwandte ADRs:** ADR-0006, ADR-0010, ADR-0014, ADR-0015, ADR-0019, ADR-0020

---

## 1. Das Problem klassischer AI-Desktops: Die „Text-Steuer“

Viele klassische LLM-Agenten bezahlen bei jedem Alltagsbefehl eine massive **Text-Steuer**:

```text
Menschliche Eingabe (Text)
   └─► Sprachmodell erzeugt Text-Tokens / Bash / Python (2.000 – 11.000 ms, GB VRAM)
          └─► Parser zerlegt den Text wieder in Datenstrukturen
                 └─► OS führt aus
```

Für ein *„Timer 10 Minuten“* oder *„linke Monitore auf 10 %“* tausende Matrix-Multiplikationen pro generiertem Antwort-Zeichen zu verbrauchen, ist physikalisch verschwenderisch — und blockiert wertvollen GPU-VRAM für kreative Arbeit (Blender, DaVinci Resolve, Krita, Gaming).

---

## 2. Die zwei Hälften der Mathematik in BalonixOS

Computer brauchen im Kern keine menschliche Prosa zwischen den eigenen Arbeitsschritten. Sie arbeiten am schnellsten und sichersten, wenn beide Zweige der Mathematik jeweils genau ihre Stärke ausspielen:

| Mathematik-Art | Engine in BalonixOS | Stärke | Grenze |
| :--- | :--- | :--- | :--- |
| **Kontinuierliche Mathematik** *(Vektorraum)* | `embeddinggemma-2` (CPU-only, Port `8090`, **0 MB VRAM**) | Menschliche Absicht, Unschärfe, Mischsprache, Bilder & Medien verstehen (`~5–15 ms`) | Probabilistisch: unscharf bei exakten Zahlen, harten Verboten & Transaktionen |
| **Diskrete Mathematik** *(Typen, Graphen, Automaten)* | `balonixos-orchestrator` (Rust) + `SafetyCage` + NixOS | 100 % exakte Parameter, komplexe Multi-Schritt-Ketten, Btrfs-Undo, Sicherheit (`< 0,5 ms`) | Kennt ohne Vektorraum keine Alltagssprache |
| **Sprach-Synthese** *(Autoregressiver Decoder)* | `gemma-4-e2b` (On-Demand GPU, Port `8089`, Finish-to-Standby) | Erklären, Zusammenfassen, offene Planung (`2–11 s`) | Teuer für Routine-Steuerung |

**Kern-Erkenntnis:** Vom Vektorraum direkt an typisierte Rust-Strukturen (`DecisionStep`, `ConnectivityIntent`, `UnitCalcIntent`, …) zu übergeben, kostet **keine** teure Text-Umwandlung — beide leben direkt im Arbeitsspeicher.

---

## 3. Die Single-Pass-Vektor-Garantie (1× Tokenizer, N× Nutzen)

Die Eingabe des Benutzers durchläuft Tokenizer und Embedding-Matrix **genau einmal**:

```text
Eingabe
   │
   ▼
[1× Tokenizer + 1× embeddinggemma-2 (:8090, 0 MB VRAM)]
   │
   └──► 1 fertiger 768-D-Vektor (`query_vec`, gecacht in `layer2_runtime.rs`)
           │
           ├──► Intent-Ranking & Fragen-Weiche (`layer4_intent.rs`)
           ├──► Widerspruchs- & Undo-Gedächtnis (ADR-0019)
           ├──► Decision-First Talent-Pipeline (ADR-0020, Welle 1 & 2)
           ├──► Perzeptuelle Datei- & App-Suche (`apps_desktop.rs`, `search.rs`)
           └──► Multimodaler Bild-Index (`vision.rs` + `mmproj-embeddinggemma-2`)
```

Es gibt **kein zweites Embedding-Modell** und keinen doppelten Tokenizer-Lauf für den Entscheidungspfad.

---

## 4. Der 5-Stufen-Ausbauplan (2026/2027)

1. **Stufe A — Echter Single-Pass-Vektor & Alle Alltags-Talente (✅ Umgesetzt):**
   Bounded Query-Embedding-Cache in `layer2_runtime.rs` + vollständige Anbindung von Welle 1 & Welle 2 in `decision_pipeline/` (Studio/Monitore, Uhr, Szenen, Audio/Bluetooth/WLAN/VPN, Projekt-Zeiterfassung, Einheiten-/Design-Rechner, Kalender-/Notiz-Ansicht).
2. **Stufe B — Mathematischer Aktions-Graph (DAG, Nächste Ausbaustufe):**
   Komplexe mehrstufige Workflows (z. B. *Screenshots skalieren → EXIF strippen → Archiv packen*) als typisierte Knoten-Ketten in Rust (wie ein Node-Editor), ohne eine Zeile LLM-generierten Code.
3. **Stufe C — Kompakter BalonixOS-Decision-Head (~1–2 MB):**
   Eine trainierte Klassifikationsschicht direkt hinter dem *einen* 768-D-Vektor von `embeddinggemma-2`, um indirekte Alltagssprache (*„Es blendet extrem“*, *„Ich bin gleich im Call“*) in `< 1 ms` ohne Gemma 4 aufzulösen.
4. **Stufe D — Gemeinsamer multimodaler Vektorraum + Lernender Closed-Loop:**
   Text, Bilder, Farbpaletten und Niri-Arbeitskontext im selben Raum — und ADR-0019 Phase 2 verschiebt lokale Präferenz-Distanzen automatisch durch Undo/Korrekturen.
5. **Stufe E — Constrained LLM-Fallback & Messbarer Beweis:**
   GBNF-Grammatik-Zwang für `gemma-4-e2b`, optionaler LAN-Home-Server-Offload für Stufe 3 und kontinuierliches Latenz-/Genauigkeits-Scoreboard (`scripts/bench/`).
