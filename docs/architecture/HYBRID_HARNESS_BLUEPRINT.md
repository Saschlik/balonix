# BalonixOS Hybrid Agent Harness — System Blueprint

> **Stack-Hinweis (ADR-0009 / ADR-0017):** Der aktuelle UI-Stack ist **AGS4 / Astal (GTK4)** (`configs/astal/`) + **Settings 2.0 (GTK4 / Libadwaita)**; das Immunsystem arbeitet nach **ADR-0017 (`balo-immune v0 (experimental)`)** mit Kernel-`fanotify` (`FAN_OPEN_PERM`), Landlock LSM und Closure-CVE-Scanner.

> **Status:** Produktiv umgesetzt (`system/llm-agent/orchestrator/`, ADR-0006–0017)  
> **Sprache:** Rust (Memory-Safe, Zero-Cost Abstractions, No-GC)  
> **Ziel:** Natives, neuro-symbolisches OS-Harness für einen Linux-Desktop (BalonixOS).

---

## 1. Das Zerlegungs-Raster (Die 8 Kern-Bestandteile)

Ein vollständiges, OS-natives hybrides Harness besteht aus acht hierarchisch aufeinander aufbauenden Schichten:

```
┌────────────────────────────────────────────────────────────────────────┐
│ 8. Experience & Interaction Layer (AGS/Astal GTK4, Dynamic Island)     │
├────────────────────────────────────────────────────────────────────────┤
│ 7. Memory & Continuity Store (SQLite-vec, Btrfs State, Hierarchisch)   │
├────────────────────────────────────────────────────────────────────────┤
│ 6. OS Tool-Execution & IPC (Niri Wayland, PipeWire, Nix CLI, Systemd) │
├────────────────────────────────────────────────────────────────────────┤
│ 5. Neuro-Symbolic Safety Cage (Nix AST, Generation Locks, Level-Walls) │
├────────────────────────────────────────────────────────────────────────┤
│ 4. Cognitive Scheduler & Concept Planner (NCM, Intent Dispatcher)      │
├────────────────────────────────────────────────────────────────────────┤
│ 3. Continuous Perception & Sensory Stream (Grim, Clipboard, Audio)     │
├────────────────────────────────────────────────────────────────────────┤
│ 2. Inferenz-Runtime & Hardware-Scheduler (Vulkan/CUDA/CPU, Rust)       │
├────────────────────────────────────────────────────────────────────────┤
│ 1. Modell-Dateien & Multi-Modell-Speicherformate (GGUF, SafeTensors)  │
└────────────────────────────────────────────────────────────────────────┘
```

---

## 2. Detaillierte Bestandteils-Matrix

> ### Exkurs: Warum „Begabungen / Talente“ statt „Skills“?
> In traditionellen LLM-Harnesses ist ein **„Skill“** lediglich eine Text-Anleitung (ein Prompt-Schnipsel oder JSON-Schema), das einem Sprachmodell erklärt, wie es eine Funktion aufrufen soll.  
> In einem **hybriden OS-Harness** geht ein **„Talent“** weit über ein LLM hinaus: Es ist eine **intrinsische Fähigkeit des Betriebssystems selbst**. Ein Talent existiert deterministisch, kann von Mikro-Modellen, NCM oder direktem IPC ausgelöst werden – völlig unabhängig davon, ob gerade ein großes LLM aktiv ist. Das LLM ist lediglich *ein möglicher Dirigent*, aber nicht der alleinige Besitzer des Talents.

---

### 1. Modell-Dateien & Multi-Modell-Speicherformate
* **Aufgabe:** Bereitstellung, Kapselung und Zero-Copy-Zugriff auf die Gewichte mehrerer simultan koexistierender Modelle (Embedding, NCM, LLM).
* **Industriestandard:** Separate GGUF-Dateien für `llama.cpp` oder HuggingFace SafeTensors in Python-Environments.
* **Neudenken im hybriden OS-Harness:**
  * Deklarative Verwaltung im `/nix/store` (kryptografisch verifiziert, unveränderlich).
  * Direct OS Page Cache Mapping (`mmap`) ohne Duplizierung im RAM.
  * Hierarchische VRAM-Partitionierung (Resident vs. Paged).

### 2. Inferenz-Runtime & Hardware-Scheduler (Rust-Ebene)
* **Aufgabe:** Direkte hardwarenahe Ausführung ohne langsames HTTP/JSON-Daemon-Overhead.
* **Industriestandard:** Python-Wrapper über REST-API (z. B. Ollama HTTP-Server).
* **Neudenken im hybriden OS-Harness:**
  * Nativer Rust-Core (`candle`, `llama.cpp` C-Bindings oder Wasm/WGPU).
  * Unix Domain Sockets oder Shared Memory (`shm`) für Sub-Millisekunden-IPC.
  * Asynchrones, nicht-blockierendes Event-Streaming (`tokio`).

### 3. Continuous Perception & Sensory Stream (Sinnesorgane)
* **Aufgabe:** Erfassung des realen Betriebssystemzustands in Echtzeit – **rein deterministisch in Rust**, ohne Hintergrund-KI-Inferenz.
* **Goldene Regel (100 % Reaktiver AI-Standby):** Im Hintergrund laufen ausschließlich deterministische Rust-Event-Listener (0 % GPU, minimale CPU). **Kein LLM oder Modell denkt ungefragt im Hintergrund nach.** Modelle sind auf reinem Standby und wachen nur reaktiv durch Nutzer-Interaktion (UI / Hotkey) auf.
* **Konkrete Architektur im hybriden OS-Harness:**
  * **Visuell (Niri Compositor-Native):** Nutzung von Niris nativer Wayland-Screencopy-Pipeline (DMA-BUF Zero-Copy in Rust statt langsamer `grim`-PNG-Dateien).
  * **Android-Style Privacy Block-Out:** In den *Balonix Einstellungen* auswählbare Apps (Online-Banking, Passwort-Manager, Chats) erhalten deklarativ Niris `block-out-from "screen-capture"` Window-Rule – sie werden direkt vom Compositor auf GPU-Ebene geschwärzt, bevor ein Frame überhaupt entsteht.
  * **Multimodales Clipboard & Primary Selection:** Typisierter Rust-Puffer für `text/plain`, `image/png`, `image/svg+xml` und `text/uri-list`.
  * **Push-to-Sense Audio (Stufe C + Privacy Indicator):** System-Audio & Mikrofon werden **nur bei gedrücktem Hotkey (Push-to-Hold)** mitgeschnitten und sind hart an die Privacy-Indikatoren in **AGS4 / Astal** gekoppelt. Passiv läuft nur reine PipeWire-Graph-Telemetrie (XRuns, aktive Knoten) in Rust.
  * **Konfigurierbares Ordner-Monitoring (`inotify`):** In den *Balonix Einstellungen* definierbare Projektordner (`~/Projects`, `~/Pictures` etc.) melden Dateiänderungen an einen Rust-Ringpuffer.
  * **System-Schmerzgedächtnis:** Stiller Rust-Ringpuffer für `journald` / `coredumpctl` / `dmesg` (fängt Segfaults, OOMs und Service-Crashes auf, damit Balo bei Rückfrage sofort die Ursache kennt).

### 4. Cognitive Scheduler & Concept Planner (NCM & Routing)
* **Aufgabe:** Zerlegung komplexer Absichten in parallele, deterministische Handlungsschritte über eine 4-stufige Kaskade: **`reflex`** ($\le 0{,}1$ ms, deterministisch) $\rightarrow$ **`match`** ($\le 10$ ms, Embedding) $\rightarrow$ **`planner`** ($\le 60$ ms, NCM/Grammar-DAG) $\rightarrow$ **`llm`** (System 2).
  Die verbindlichen Namen, Budgets und die Regel „kein Modell in `reflex`" stehen in **ADR-0006**; frühere Formulierungen mit „0,01 ms" meinten ausschließlich den deterministischen Teil.
* **Konkrete Architektur im hybriden OS-Harness:**
  * **Interaktives A/B-Disambiguieren mit Lerneffekt:** Bei mittlerer Vektor-Sicherheit (z. B. 55–85 %) bietet die UI in < 10 ms ein klickbares A/B-Paar an. Die Auswahl des Nutzers verschiebt lokal das Vektor-Gewicht für künftige Anfragen.
  * **Modularer `ConceptPlanner`-Trait:** Aktuell Constrained Grammar / State-Machine Decoding (erzwingt reine DAG-Aktionsbäume ohne Prosatext-Overhead), nahtlos austauschbar gegen native NCM-Gewichte (Coarse-to-Fine).
  * **Sofort-Ausführung für Lese- & Media-Ketten:** Nicht-destruktive Pipelines (Suchen, Lesen, Bild-Konvertierungen) feuern sofort ohne Bestätigungs-Bremse durch, da sensible Bereiche bereits hart in Schicht 3/0 geschützt sind.
  * **Deterministische Proaktivität (0 % LLM im Hintergrund):** Wenn das Rust-Schmerzgedächtnis einen App-Crash registriert, legt der Scheduler beim Öffnen der UI automatisch einen Aktions-Chip bereit (*„App X gecrasht – analysieren?“*). Das LLM wacht erst beim Klick auf.
  * **Unsichtbare Magie (mit Debug-Toggle):** Standardmäßig arbeitet die Stufen-Kaskade unsichtbar unter der Haube; in den *Balonix Einstellungen* kann eine visuelle Telemetrie-Anzeige zugeschaltet werden.
  * **Local-First + LAN/Home-Server Offloading:** Standard ist On-Device-Ausführung. Der Scheduler unterstützt jedoch transparentes Auslagern schwerer Modelle (Stufe 2/3) auf einen eigenen Heim-Desktop/Home-Server im Netzwerk (z. B. Laptop nutzt GPU des Desktop-PCs).
  * **Finish-to-Standby Lifecycle:** Das Schließen der Pill bricht laufende Jobs **nicht** ab; der Job rechnet sauber zu Ende, legt das Ergebnis für das nächste Öffnen bereit und fährt das Modell sofort zurück in den Standby.

### 5. Neuro-Symbolic Safety Cage (Immunsystem)
* **Aufgabe:** Verhindern destruktiver Aktionen, Sicherstellen der Systemintegrität und Garantieren einer rückgängig machbaren Arbeitsweise (Mediengestalter-`Strg+Z` auf Betriebssystem-Ebene).
* **Konkrete Architektur im hybriden OS-Harness:**
  * **Strikte Transparenz bei AST- & Ground-Truth-Checks:** Vor jedem Dateizugriff prüfen `rnix` (Nix AST), `kdl-rs` (Niri KDL) und der lokale Nix-Store-Index die Validität. Scheitert die Prüfung, gibt es **keine heimlichen Hintergrund-Schleifen**, sondern sofort eine transparente Diagnose im UI (mit optionalem 1-Klick-Korrektur-Trigger).
  * **4-Zonen-Berechtigungsmodell (Ergonomie + Sicherheit):**
    * *Grün (Sofort-Ausführung):* Lesen, Suchen, Fenster-Management, Audio-Routing sowie **visuelle Live-Ästhetik** (Theme, Dark/Light-Mode, Nachtlicht – sofortiges visuelles Feedback wie im Grafikprogramm).
    * *Gelb (Disclaimer-Card + Vorher/Nachher-Diff):* Deklarative Config-Mutationen (`~/balonix-personal/settings/modules/06-apps/02-packages.nix` gemäß ADR-0013, dauerhafte Niri-Regeln, Firewall-Ports).
    * *Rot (Explizite System-Freigabe):* Destruktive Löschungen, `nixos-rebuild switch`, Generation-Rollbacks (Polkit `balonix-rebuild` / `balonix-rollback`).
    * *Schwarz (Hart im Rust-Code blockiert):* `level0-secrets/` (Agenix) und `platform/` (Boot, Disko, LUKS, Kernel).
  * **Kernel-Immunsystem & Isolation (`balo-immune v0 (experimental)` + `ProtectHome=tmpfs`, ADR-0017):** Synchrones `fanotify` (`FAN_OPEN_PERM`) Vault-Gate vor Tresor-Zugriffen, Landlock LSM Prozess-Isolation, Closure-CVE-Scanner sowie systemd-`ProtectHome=tmpfs` mit strikten Path-Whitelists auf allen LLM-Diensten (`balonix-harness`, `balonix-llama-server`, `balonix-embed-server`).
  * **Zero-Cost Undo (`Strg+Z` für das OS):** Keine schreibende Aktion ohne vorherigen 0-Byte Btrfs-Reflink-Clone (`FICLONE`) oder Git-Snapshot. Jede ausgeführte Aktion bietet in der UI einen sofortigen „Rückgängig“-Button.
  * **Desktop-Ruckelschutz (Linux Cgroups):** Vom Harness gestartete Werkzeuge (Builds, Medien-Jobs) laufen in einer isolierten Cgroup (`balonix-harness.scope` mit reduzierter CPU/IO-Priorität), damit Niri-Animationen und PipeWire-Audio niemals stottern.
  * **Taint-Tracking gegen Prompt-Injection:** Sobald fremde Daten (Zwischenablage / Primary Selection via `ambient_context`, Dokumente) im Kontext liegen, wird der Durchlauf als `tainted` markiert; System-Talente sind dann zwingend an deine manuelle Bestätigung gekoppelt.
  * **Netzwerk-Quarantäne:** Der Rust-Daemon darf ausschließlich mit `localhost` und dem selbst konfigurierten Heimserver/Desktop kommunizieren.

### 6. OS Tool-Execution & IPC (Begabungen/Talente)
* **Aufgabe:** Deklarative Mutation von Konfigurationen und direkte Steuerung von Desktop, Medien und System über streng typisierte Rust-Traits (`trait Talent`).
* **Konkrete Architektur im hybriden OS-Harness:**
  * **Fest einkompilierte Architektur-Hoheit:** Keine unkontrollierten, selbstgeschriebenen Laufzeit-Makros der KI. Neue Begabungen werden bewusst vom Architekten (Balo) entworfen und typsicher in Rust kompiliert.
  * **Atomare Sammel-Transaktionen:** Wenn ein Wunsch mehrere Dateien berührt (z. B. Paket-Installation + Niri Window-Rule), bündelt Schicht 6 alle Mutationen in **einer einzigen gemeinsamen Disclaimer-Card** (ein Klick für Apply, ein gemeinsamer Undo-Punkt).
  * **Fokus- & App-Kontext-Bewusstsein:** Jedes Talent erhält automatisch die aktive `app-id` und Fenster-Metadaten aus Niri. Befehle wie *„Zeig die letzten Fehler“* beziehen sich ohne Rückfrage auf die gerade fokussierte App.
  * **Unaufdringliches Fortschritts-Feedback:** Langlaufende Aufgaben (wie `nixos-rebuild test`) blenden keine störenden Balken ein; der aktive Bau-Zustand zeigt sich nativ am **drehenden Logo bei `Mod + Space`** und meldet erst den Abschluss.
  * **Typisierte `TalentArtifact`-Rückgaben:** Strukturierte Ergebnis-Payloads für **AGS4 / Astal** (Diffs, Datei-Referenzen, Medien-Vorschauen).

### 7. Memory & Continuity Store (Persistentes Gedächtnis)
* **Aufgabe:** Speichern von Datei-/Medien-Vektoren, gelernten A/B-Präferenzen und Arbeitskontexten in drei strikt getrennten Gedächtnis-Kammern (RAM Working Memory, `sqlite-vec` Medien-Index, Präferenz-Store).
* **Konkrete Architektur im hybriden OS-Harness:**
  * **Idle- & On-Demand-Vektorisierung:** Neue Dateien aus `inotify` werden in Rust sofort als Pfad registriert (0 % GPU). Die Vektorisierung durch `EmbeddingGemma 2` läuft nur im System-Leerlauf (Idle) oder bei Bedarf – niemals während aktiver GPU/Kreativ-Last.
  * **Smart Pill-State beim Öffnen:** Ist seit dem letzten Schließen ein *Finish-to-Standby*-Auftrag fertig geworden, präsentiert die Pill beim Öffnen das fertige Ergebnis; andernfalls startet `Mod + Space` sofort frisch und bereit für neue Eingaben (ältere Sessions liegen im Verlauf).
  * **Volle Gedächtnis-Transparenz in *Balonix Einstellungen*:** Einsehbarkeit und Einzel-Löschung gelernter A/B-Entscheidungen, Index-Reset und 1-Klick-Amnesie für das Kurzzeitgedächtnis.
  * **Strikte `state/`-Trennung (Sauberes Git-Repo):** Alle Laufzeit-Datenbanken, Vektoren und Historien liegen unter `~/.local/share/balonix/state/`. Das Git-Repository `~/balonixOS` wird niemals durch Laufzeit-Logs verschmutzt.
  * **Zero-Ghost-Garantie:** Bei `inotify::Delete` oder Verschieben in unüberwachte Ordner löscht Rust in derselben Millisekunde restlos alle zugehörigen Vektoren und Vorschaubilder aus der Datenbank.

### 8. Experience & Interaction Layer (Mensch-Maschine-Schnittstelle)
* **Aufgabe:** Nahtlose, verzögerungsfreie Interaktion in **AGS4 / Astal** (`Mod + Space`) ohne Modus-Reibung und ohne Rahmen (`border: none`).
* **Konkrete Architektur im hybriden OS-Harness:**
  * **Echtzeit-Unix-Socket (`$XDG_RUNTIME_DIR/balonix-harness.sock`):** Kein langsames Spawnen von Python-Prozessen mehr; direkte Sub-Millisekunden-Verbindung zwischen Rust-Daemon und **AGS4 / Astal**.
  * **Unified Omni-Bar (Kein `Tab`-Umschalt-Zwang):** Durch das 4-stufige Routing-System (Schicht 4) verschmelzen App-Launcher, Dateisuche, Begabungs-Ausführung und Dialog in **ein einziges Eingabefeld**. Das Routing erkennt automatisch, ob gesucht, geschaltet oder gefragt wird.
  * **TL;DR Sammel-Disclaimer-Card:** Gebündelte Änderungen zeigen standardmäßig eine aufgeräumte TL;DR-Zusammenfassung + Sicherheits-Disclaimer. Die technischen Code-Diffs sind standardmäßig **eingeklappt** und bei Bedarf per Klick aufklappbar.
  * **Muskelgedächtnis-Tastatursteuerung:** A/B-Auswahl per Pfeiltasten oder `1`/`2`, Bestätigen mit `Enter`, Verwerfen mit `Esc`, und `Strg + Z` direkt in der offenen Pill für das sofortige Btrfs/Git-Undo.
  * **Alles unter „Balo“ in den *Balonix Einstellungen*:** Die 4 Steuerbereiche (App-Privacy-Sperrliste via Niri `block-out-from`, überwachte Ordner, Gedächtnis/A/B-Reset, Heimserver-Offloading & Debug-Toggle) sind zentral im Balo-Tab vereint.

---

## 3. Debatten-Status & Changelog

| Komponente | Status | Kernfragen & Beschlüsse |
|---|---|---|
| **1. Modell-Dateien & Multi-Modell** | **Konsens erreicht** | • **Format:** Trait-Abstraktion in Rust (`WeightsSource`), Entscheidung GGUF vs. SafeTensors pragmatisch nach Modellbedarf vertagt.<br>• **VRAM-Schutzgrenze:** Aktives NVML/Sysfs-Headroom-Monitoring (Mindestpuffer für Niri & Kreativ-Apps; dynamisches CPU-Offloading bei VRAM-Engpässen).<br>• **Reproduzierbarkeit:** Content-Addressed Model Manifests (SHA256-Lock), deklarative Einbindung über Nix-Derivationen / Pinning. |
| **2. Inferenz-Runtime & Hardware-Scheduler** | **Konsens erreicht** | • **Prozess-Isolation:** Out-of-Process Compute Worker (`balonix-compute-worker`) via Shared Memory (`/dev/shm`) und Unix Domain Sockets. In-Process verworfen wegen Absturzgefahr des OS.<br>• **Desktop-Scheduling:** Keine Android-artigen Task-Kills. Nicht-destruktives kooperatives Pausieren/Yielden von Hintergrund-Jobs (Erhalt von KV-Caches; Linux-Kernel übernimmt Prozess-Management via `nice`).<br>• **Hardware-Backend:** Pragmatische Auto-Erkennung (CUDA bevorzugt auf NVIDIA; automatischer Fallback auf Vulkan/CPU). |
| **3. Perception Stream (Sinnesorgane)** | **Konsens erreicht** | • **100 % Reaktiver Standby:** Im Hintergrund laufen nur deterministische Rust-Daemons (Ringpuffer), **keine LLMs**.<br>• **Niri-Native Capture & Block-Out:** Zero-Copy Wayland Screencopy + App-Sperrliste in *Balonix Einstellungen* via Niris nativem `block-out-from "screen-capture"` (wie Android Banking-Schutz).<br>• **MIME-Clipboard:** Text, PNG, SVG, Dateipfade (`uri-list`) + explizite Primary Selection.<br>• **Push-to-Hold Audio:** System-/Mic-Audio nur bei gedrücktem Hotkey + zwingender **AGS4/Astal** Privacy-Indikator.<br>• **Inotify & Schmerzgedächtnis:** Konfigurierbare Ordner-Überwachung + Crash-Ringbuffer (`journald`/`coredump`). |
| **4. Cognitive Scheduler & Concept Planner** | **Konsens erreicht** | • **4-Stufen-Kaskade:** Rust-Reflex (< 0.2ms) $\rightarrow$ Embedding-Match (~8ms) $\rightarrow$ `ConceptPlanner` DAG (~50ms) $\rightarrow$ LLM.<br>• **A/B-Lern-UI:** Klickbare A/B-Auswahl bei Mehrdeutigkeit trainiert lokale Nutzerpräferenzen.<br>• **Sofort-Pipelines:** Lese-/Media-Ketten laufen sofort durch.<br>• **Proaktive Crash-Chips:** Deterministischer Hinweis bei UI-Öffnung ohne Hintergrund-LLM.<br>• **Home-Server/Desktop-Offloading:** Lokale Modelle können im Heimnetzwerk auf eigenen Server/Desktop ausgelagert werden.<br>• **Finish-to-Standby:** Jobs laufen beim Schließen der UI fertig und fahren dann in den Standby. |
| **5. Neuro-Symbolic Safety Cage (Immunsystem)** | **Konsens erreicht** | • **Transparenz statt Heimlichkeit:** AST-Fehler (`rnix`, `kdl-rs`) werden transparent gemeldet statt stillschweigend im Hintergrund geloopt.<br>• **4-Zonen-Modell:** Grün (inkl. Live-Theme/Nachtlicht), Gelb (Disclaimer + Diff), Rot (System-Switch), Schwarz (`level0-secrets`/`platform` hart blockiert).<br>• **OS-weites `Strg+Z`:** Automatischer 0-Byte Btrfs-Reflink/Git-Punkt vor jeder Mutation.<br>• **Cgroup-Drosselung, Taint-Tracking & LAN-Only-Quarantäne.** |
| **6. OS Tool-Execution & IPC (Die Begabungen)** | **Konsens erreicht** | • **Hoheit beim Entwickler:** Begabungen werden ausschließlich vom Architekten in Rust entwickelt (keine unkontrollierten KI-Eigenmakros).<br>• **Atomare Sammel-Cards:** Mehrteilige Config-Änderungen werden in *einer* Änderung gebündelt.<br>• **App-Fokus-Kontext:** Aktives Niri-Fenster wird automatisch mitübergeben.<br>• **Progress-UI:** Laufende Builds zeigen sich über das **drehende Logo bei `Mod + Space`**. |
| **7. Memory & Continuity Store (Gedächtnis)** | **Konsens erreicht** | • **Idle/On-Demand Indexing:** Vektorisierung nur im Leerlauf oder bei Bedarf (0 % GPU während aktiver Arbeit).<br>• **Smart Pill-Open:** Zeigt fertiggestellte Hintergrund-Jobs einmalig an, sonst frisches Eingabefeld.<br>• **`state/`-Trennung:** Alle DBs/Logs unter `~/.local/share/balonix/state/` (sauberes Git-Repo).<br>• **Zero-Ghost & Einstellungs-Kontrolle:** Sofortiges Tilgen gelöschter Dateien + volle Einsicht/Löschbarkeit in *Balonix Einstellungen*. |
| **8. Experience & Interaction Layer (UI & IPC)** | **Konsens erreicht** | • **Unified Omni-Bar:** Kein `Tab`-Zwang zwischen Suche und Balo; das Schicht-4-Routing entscheidet automatisch.<br>• **TL;DR Disclaimer-Card:** Code-Diffs standardmäßig eingeklappt (per Klick aufklappbar).<br>• **Tastatur-Flow:** Pfeile/`1`/`2` für A/B, `Enter` für Apply, `Strg+Z` für Undo.<br>• **Echtzeit-Socket & Zentraler Einstellungs-Tab („Balo“).** |
