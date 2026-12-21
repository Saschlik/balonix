# BalonixOS — Architecture

> **Stack-Hinweis (ADR-0007 / ADR-0009):** Der aktuelle Shell- und UI-Stack ist **AGS4 / Astal (GTK4)** (`configs/astal/`) sowie **GTK4 / Libadwaita** (`experience/settings/`).

> *Single source of truth for how BalonixOS is structured.*

This directory holds the architectural reference for BalonixOS. Read these
documents first if you want to understand *why* the repo looks the way it
does, or if you are an AI agent working in this repo and need to know
where you are allowed to write.

## Documents

| File | Purpose |
|------|---------|
| [`levels.md`](./levels.md) | The four-level model: what lives in Level 0–3 and what is forbidden between them. |
| [`BALONIX_WHITEPAPER_2026.md`](./BALONIX_WHITEPAPER_2026.md) | **Master-Whitepaper & Execution Masterplan (Q4 2026):** Deterministisches, immun-agentisches OS für Creative Professionals. |
| [`BALONIX_BALO_ARCHITECTURE.md`](./BALONIX_BALO_ARCHITECTURE.md) | **NixOS als Herz, Balo als Nervensystem:** Drei Takte, ein Zustand, Intent-Leiter, Transaktionsvertrag. |
| [`balo-engine.md`](./balo-engine.md) | Desktop AI Engine (`balo-engine`), Type-into-Focus, MCP connectors, Zero-VRAM reflex architecture. |
| [`design-whitepaper-motion-shape.md`](./design-whitepaper-motion-shape.md) | Material 3 Expressive Motion & Shape Whitepaper (AGS4/Astal & GTK4) & Niri Blur. |
| [`niri-grid-whitepaper.md`](./niri-grid-whitepaper.md) | **Das Niri-Raster:** Geometrie-Gesetzbuch (G1–G12) — Bühne, Rahmen, sechs Zonen, Soft vs. Hard Fullscreen. |
| [`HYBRID_HARNESS_BLUEPRINT.md`](./HYBRID_HARNESS_BLUEPRINT.md) | **Hybrid Agent Harness System Blueprint:** 8-Layer Neuro-symbolic Architecture & OS-native Talents. |
| [`SECURITY_AND_TESTING_REPORT_2026.md`](./SECURITY_AND_TESTING_REPORT_2026.md) | **Sicherheits- & Test-Architektur-Bericht (Nov 2026):** State-of-the-Art KI-Testing, Invarianten & Kernel-Primitives. |
| [`security-model.md`](./security-model.md) | How secrets, identity, and the agent are kept apart. |
| [`agent-spec.md`](./agent-spec.md) | The contract for the Local Agent: skills, intent format, validation rules. |
| [`../../docs/roadmap/`](../../docs/roadmap/README.md) | Phased plan and milestone status across Levels 0–3. |

## Verbindliche Entscheidungen (ADR 0006–0017)

Wo sich Konzepte aus mehreren Monaten widersprachen, sind die folgenden Architecture Decision Records (ADRs) die verbindliche Lesart:

| ADR | Thema | Kernaussage |
|---|---|---|
| [0006](../adr/0006-routing-terminologie.md) | Routing-Terminologie | Vier Stufen mit festen Namen: `reflex` (≤ 0,1 ms, **kein Modell**) → `match` (≤ 10 ms) → `planner` (≤ 60 ms) → `llm`. „System-1" ist **kein Latenzmaß**. |
| [0007](../adr/0007-oberflaechen-stack.md) | Ein Toolkit | **AGS4 als Shell, GTK4 + Libadwaita für alle Apps.** Tauri/WebKit ist **verworfen** — ein Theme-Kanal, ein Layoutmodell, eine Barrierefreiheit. |
| [0008](../adr/0008-write-fence-state.md) | Write-Fence | `state/` ist die **einzige** Laufzeit- und KDL-Schreibzone; generierte Niri-Konfiguration via `include "../../state/generated/niri.kdl"`. |
| [0009](../adr/0009-stack-und-status.md) | Stack & Status | **AGS/Astal** ist der Shell-Stack (Quickshell = historisch); Status wird als Tabelle geführt, nicht als Adjektiv. |
| [0010](../adr/0010-katalog-und-domain-grenzen.md) | Katalog & Domain-Grenze | Talent → Domain → Action. Eine Domäne = max. 8 Aktionen im Prompt. Katalog wird aus dem UI-Spec-Baum **generiert** (`scripts/check_catalog.py`). |
| [0011](../adr/0011-ein-undo-stapel.md) | Ein Undo-Stapel | Reflink (Datei) und Generation (System) teilen **einen** `Strg+Z`-Verlauf. |
| [0012](../adr/0012-drei-takte.md) | Drei Takte | `live` (≤ 50 ms) / `session` (0,2–2 s) / `generation` (20–120 s). Gefahr und Latenz sind **orthogonal**. |
| [0013](../adr/0013-deklarative-schreibzone.md) | Deklarative Schreibzone | **Ausnahme zu 0008:** `settings/modules/**/*.nix` ist die einzige Fläche, die Takt 3 schreiben darf — weil nur git-verfolgte Dateien im Store-Abbild des Flakes landen. |
| [0014](../adr/0014-app-schutz-ueber-app-id.md) | App-Schutz ohne Wortlisten | Zwei Fragen getrennt: „Was will der Nutzer?" (semantisch) und „Darf dieser Prozess sterben?" (`app_id`, PID-Ownership, deklarative Nix-Liste). |
| [0015](../adr/0015-bedeutung-ist-keine-wortliste.md) | Bedeutung ist keine Wortliste | Offene Klasse wird interpretiert, geschlossene Klasse (Polarität/Frage/Füllwörter) ist Grammatik. **Vollständigkeitsregel:** keine Aktion bei unerklärtem Wort (`docs/benchmarks/intent-accuracy.md`). |
| [0016](../adr/0016-secure-boot-uki-hibernation.md) | Secure Boot UKI & Hibernation | Lanzaboote signierte UKIs, `systemd-pcrlock` dynamische TPM2-Policy, ZRAM-first Hibernation + `balonix-lock-listener`. |
| [0017](../adr/0017-balo-immune-v2.md) | `balo-immune v0 (experimental)` | Synchrones Kernel-`fanotify` (`FAN_OPEN_PERM`) Vault-Gate + Landlock LSM Prozess-Isolation + Nix-Closure-CVE-Scanner lösen pauschales `/proc`-`SIGSTOP` ab. |

**Drei Begriffe, die ab jetzt überall gleich heißen:**

- **Takt** — wie lange eine Änderung bis zur Wirksamkeit braucht (`live`/`session`/`generation`).
- **Zone** — wie gefährlich sie ist (grün/gelb/rot/schwarz).
- **Stufe** — wer sie ausführt (`reflex`/`match`/`planner`/`llm`).

## TL;DR

BalonixOS is a NixOS-based desktop that splits the system into four
strict layers. Each layer only talks to the one below it through a
typed interface. The point is not beauty — it is **safety**: an AI
agent running at Level 3 can never reach Level 0 secrets, can never
break Level 1 boot, and can only modify Level 2 in ways the Rust
validator at the Level 2/3 boundary allows.

```
┌──────────────────────────────────────────────────────┐
│ Level 3 — Experience  (AGS4/Astal, GTK4, Niri KDL)   │  ← what you see
├──────────────────────────────────────────────────────┤
│ Level 2 — System      (NixOS modules, Balo, Immune)  │  ← what runs
├──────────────────────────────────────────────────────┤
│ Level 1 — Platform    (disk, Lanzaboote UKI, kernel) │  ← what boots
├──────────────────────────────────────────────────────┤
│ Level 0 — Secrets     (agenix .age in personal repo) │  ← what's secret
└──────────────────────────────────────────────────────┘
```

See [`levels.md`](./levels.md) for the full definition.
