# BalonixOS — Technical Whitepaper & Execution Masterplan (Q4 2026)
**Das deterministische, immun-agentische Betriebssystem für Creative Professionals**

> *„Erschaffe dein Lebenswerk auf einer Maschine, die dir zu 100 % gehört, die niemals deine Daten verrät und deren Schutzwall so lautlos und perfekt funktioniert, dass du nur reine Kreativität spürst.“*  
> — **Das BalonixOS-Leitmotiv für souveräne Produktion**

* **Lead Architect & Creator:** Aleksander Sebalo (`@Saschlik` — [github.com/Saschlik](https://github.com/Saschlik))
* **System-Entität (OS):** BalonixOS (`Balo-Nix`, NixOS-Derivat auf Basis von Wayland/Niri, AGS4/Astal GTK4 & Rust)
* **Agenten-Entität (Daemon):** `balo` (Balo Rust-Orchestrator + `embeddinggemma-2` + `gemma-4-e2b` + Kontext + Talente)
* **Status:** Q4 2026 Active Architecture (Zwei-Repo-Split, ADR-0006–0017 umgesetzt)

---

## 1. Executive Summary & Ursprungsthese (2025 $\rightarrow$ 2026)

BalonixOS wurde von Aleksander Sebalo (`@Saschlik`) mit einer fundamentalen Sicherheits- und Architektur-Prämisse ins Leben gerufen: **In einer Ära der Patch-Apokalypse und polymorpher KI-Würmer versagen statische Verteidigungsmechanismen.** 

$$\Delta t_{\text{Exploit (KI-Wurm)}} \ll \Delta t_{\text{Menschlicher Patch-Zyklus}}$$

Wenn Angriffe durch KI adaptiv und in Millisekunden mutieren, kann nur ein **lokal im Systemkern verankerter, deterministisch eingesperrter Verteidigungs- und Orchestrierungs-Agent (`balo`)** den Nutzer schützen. BalonixOS kehrt die fehlerhafte Industrie-Formel moderner „Agentic OS“-Ansätze (Cloud-Zwang + Pixel-Screenshots + unkontrollierte Bash-Mutationen) nach First Principles um:

$$\text{BalonixOS} := \underbrace{\text{NixOS + Rust}}_{\text{Immutables Rückgrat}} \oplus \underbrace{\text{Niri + AGS4/Astal}}_{\text{Zero-VRAM Spatial UI}} \oplus \underbrace{\text{Balo Agent}}_{\text{Multimodales Gedächtnis \& Immunsystem}}$$

> **Strategisches Leitprinzip („EU-First & Open-Source-Strict“):** BalonixOS priorisiert konsequent europäische Technologie-Ökosysteme und digitale Souveränität (NixOS, europäische Partner wie Mistral AI, deutsche/europäische Hosting- & Förderstrukturen). Wo Komponenten nicht aus der EU stammen, gilt eine strikte **Open-Source-Pflicht** (`GPL-3.0`, `MPL-2.0`, `MIT`, `LGPL`) ohne proprietären Cloud- oder Plattform-Lock-in.

---

## 2. Die 4 Architektur-Schichten & Der Stack-Beweis

### 2.1 Das 4-Level-Schichtenmodell
* **Level 0 (Secrets & Identity):** `~/balonix-personal/level0-secrets/agenix/*.age` — verschlüsselte Secrets im privaten Host-Repo, Entschlüsselung nur flüchtig nach `/run/agenix/`. Grundregel #3 (`secret_scan.sh`) blockiert Klartext-Credentials atomar.
* **Level 1 (Platform & Immutability):** Lanzaboote Signierte UKIs, `systemd-pcrlock` dynamische TPM2-Policy, LUKS2, Disko/ZRAM-first Hibernation (ADR-0016) und schreibgeschützter `/nix/store`.
* **Level 2 (System, Agent & Immune Core):**
  * **Balo Rust-Orchestrator (`balonixos-orchestrator`):** Prüft und übersetzt jede Agenten-Absicht gegen eine 4-stufige Intent-Kaskade (`reflex` → `match` → `planner` → `llm`, ADR-0006) sowie das `SafetyCage`-Post-LLM-Gate.
  * **Inferenz (`llama-server`, On-Demand, `ProtectHome=tmpfs`):** `gemma-4-e2b` (:8089) und `embeddinggemma-2` (:8090) laufen strikt lokal bei 0 MB VRAM im Ruhezustand; `balonix_job_runner.py` prüft `niri validate` und `nix flake check` vor jeder Übernahme.
  * **Immunsystem (`balo-immune v0 (experimental)`, ADR-0017):** Synchrones Kernel-`fanotify`-Gate (`FAN_OPEN_PERM`) vor Tresor-Zugriffen, Landlock LSM Prozess-Isolation und deklarativer Closure-CVE-Scanner.
  * **Multimodales Gedächtnis (`balo-indexer`):** Lokale SQLite-Datenbank (`index.sqlite` im WAL-Modus) mit `sqlite-vec` und `FTS5` für Bilder, PDFs, Code, Sprache (`whisper-cpp`) und Audio.
* **Level 3 (Experience & Spatial Workflow):**
  * **Niri (Scrollable Tiling Wayland Compositor in Memory-Safe Rust):** Liefert exakte topologische Fenster- und Prozess-Metadaten über `niri msg --json`.
  * **AGS4 / Astal (GTK4/TypeScript) & Settings 2.0 (GTK4/Libadwaita):** Ein konsistenter GTK4-UI-Kanal ohne Borders (`border: none`), gekoppelt an Standalone-Werkzeuge (`clickclick`, `niri_idle`, `theme_ctl`).

### 2.2 Warum NixOS + Niri + AGS4/Astal + Rust alternativlos sind
* **Niri (Rust/`smithay`) statt Hyprland (C++):** Speicher-Sicherheit im Compositor verhindert Buffer-Overflows; das 1D/2D-Spaltenband verhindert überlappendes Fenster-Chaos und ermöglicht deterministische Multi-Dokument-Anordnungen.
* **Kein Chromium im UI-Pfad (ADR-0007):** Einheitlicher **GTK4 / Libadwaita + AGS4/Astal**-Stack statt Electron/Chromium oder Tauri/WebKit — spart hunderte MB RAM und garantiert konsistentes Matugen-Theming ohne `Border`-Ballast.
* **Zero-VRAM Introspection statt Pixel-Scraping:** Bevor `balo` ein Vision-Modell bemüht, liest er über Niri-IPC + `/proc/<pid>/cwd` + aktive Fenster-Metadaten den exakten Arbeitskontext mit $0\text{ MB}$ VRAM aus (Clipboard/Primary-Selection nur explizit/tainted).

---

## 3. Unified Stream Architecture (Ein Eingang, alle Modalitäten)

Es existiert **kein** künstlicher Umschalter zwischen „System-Admin“ und „Dateisuche“. Alle Anfragen an `balo` (`Mod+Space`) laufen durch denselben semantischen Router in `balonixos-orchestrator`:

1. **System-Mutation & Diagnose:** *"Richte mir das Video-Setup ein"*, *"Warum hat PipeWire Dropouts?"* $\rightarrow$ Kaskade (`reflex` → `match` → `planner` → `llm`, `nix_package_resolver.py`) + Polkit `balonix-rebuild` + Compiler-Safetynet.
2. **Multimodale Erinnerung (Deep Memory Retrieval):**
   * **Akustische & Sprach-Suche:** *"Ich brauche die Datei mit dem Katzenmiauen von 2024"* $\rightarrow$ Kombination aus `mtime_year = 2024`, Audio-Tagging/Transkript und `sqlite-vec` liefert den exakten Treffer inkl. Sekundensprung (`mpv --start=14.2`).
   * **Multi-Dokument-Gruppierung:** *"In einer PDF wurde von Vorauszahlungen gesprochen"* $\rightarrow$ `GROUP BY file_id`-Aggregation liefert **alle relevanten PDFs** als strukturierte `artifacts`-Liste mit ihren jeweiligen Seitenzahlen (`zathura --page=X`).
3. **Künstliches Immunsystem (`balo-immune v0 (experimental)`, ADR-0017):**
   * Schützt Vault-Pfade (`~/.ssh`, `~/.gnupg`, `/run/agenix`, Browser-Tresore, Wallets) **synchron im Kernel** über `fanotify` (`FAN_OPEN_PERM` → `FAN_DENY` in ~150 µs für unbefugte Binaries).
   * Ergänzt durch **Landlock LSM** Prozess-Sandboxing, einen periodischen **Closure-CVE-Scanner** und Wayland-immunes Mitigation-Handling.

---

## 4. Zwei-Repo-Topologie & Write-Fence-Architektur (ADR-0005 / ADR-0008 / ADR-0013)

BalonixOS trennt sauber zwischen der allgemeinen OS-Distribution (`~/balonixOS`) und der persönlichen Workstation-Instanz (`~/balonix-personal`):

- **Takt 1/2 Laufzeit- & KDL-Zone (ADR-0008):** `state/` (gitignored; u. a. `state/generated/niri.kdl`, über `include` eingebunden).
- **Takt 3 Deklarative Schreibzone (ADR-0013):** `~/balonix-personal/settings/modules/**/*.nix` für reproduzierbare Pakete und Systemoptionen via `nix build`.

```text
~/balonixOS/                        # Generische OS-Distribution (Public Flake)
├── flake.nix                       # Upstream-Inputs (nixpkgs, niri, ags, astal, agenix, lanzaboote)
├── platform/                       # [LEVEL 1 - IMMUTABLE] Boot (Lanzaboote UKI), LUKS2, TPM2, Hibernation
├── pkgs/                           # [LEVEL 2] Eigene Derivations: balo-immune, balonix-shell, clickclick
├── system/                         # [LEVEL 2] NixOS-Module (audio, niri, security, services, llm-agent)
├── profiles/ & hosts/example/      # [LEVEL 2] Rollen-Profile & generischer CI-Host
├── experience/settings/            # [LEVEL 3] Settings 2.0 (GTK4 / Libadwaita)
├── configs/                        # [LEVEL 3] AGS4/Astal, Niri KDL, Matugen, Ghostty
└── state/                          # [WRITE-FENCE TAKT 1/2] Laufzeit-State, Undo & generiertes KDL

~/balonix-personal/                 # Private Host-Instanz (konsumiert ~/balonixOS?ref=alpha)
├── level0-secrets/agenix/          # [LEVEL 0] Verschlüsselte .age-Dateien & secrets.nix
├── hosts/desktop/                  # [LEVEL 2] Reale Hardware-Definition
└── settings/modules/**/*.nix       # [WRITE-FENCE TAKT 3] Deklarative Pakete & System-Overrides
```

---

## 5. Durchführungsplan bis Jahresende (Oktober – Dezember 2026)

| Zeitraum | Phase & Fokus | Konkrete Deliverables |
| :--- | :--- | :--- |
| **Woche 42–44** *(Okt 2026)* | **Phase 1: Unified Memory & Multi-Artifact Core** | • Abschluss von `balo_indexer.py` (Audio/Video-Timestamps, `mtime_year`, `GROUP BY file_id` für Multi-PDF-Treffer).<br>• Nahtlose Integration des `artifacts`-JSON-Contracts in `balonix_harness_bridge.py` (`analyze`).<br>• Live-Verifikation mit `jina-clip-v1` (INT8 CPU) + `nvidia-smi` GTX 1080 Guard. |
| **Woche 45–48** *(Nov 2026)* | **Phase 2: Zwei-Repo-Split, Settings 2.0 & `balo-immune v0 (experimental)` (Rust)** | • Umstellung auf `~/balonixOS` vs. `~/balonix-personal` mit `state/`- & `settings/modules/`-Write-Fence (ADR-0008 / ADR-0013).<br>• Implementierung von `balo-immune v0 (experimental)` (ADR-0017): synchrones Kernel-`fanotify` (`FAN_OPEN_PERM`), Landlock LSM, Closure-CVE-Scanner.<br>• Lanzaboote Secure Boot UKI + `systemd-pcrlock` + ZRAM-first Hibernation (ADR-0016). |
| **Woche 49–52** *(Dez 2026)* | **Phase 3: Autonomie-Level 3 & v1.0 Freeze** | • Kopplung von `timeline_daemon.py` mit dem Datei-Index für proaktives Workspace-Staging in Niri.<br>• End-to-End-Härtung (Grundregel #3 Secret-Gates, Socket-Isolation `0600`).<br>• Release-Tag **BalonixOS v1.0** durch Aleksander Sebalo (`@Saschlik`). |
