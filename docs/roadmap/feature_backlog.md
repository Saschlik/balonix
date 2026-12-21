# BalonixOS — Feature & Hardware Backlog

> *Living document capturing future feature ideas, hardware assistance tools, and scope decisions for BalonixOS.*

---

## 1. Hardware- & Systemeinstellungs-Assistenten (Settings 2.0 Backlog)

Status und Ideen für die GTK4/Libadwaita Balonix Settings App (`experience/settings/`, Binärname `balonix-settings` / `balonix-settings2`):

### 🔹 Bluetooth-Kopplung & CUPS-Druckerverwaltung (✅ Abgeschlossen)
- Grafische Bluetooth- (Kopplung, Verbinden/Trennen, Geräte-Scan & Akku-Status) und Netzwerk-Seite (`experience/settings/pages/network.py`) sowie Drucker-/Geräteverwaltung (`pages/devices.py`).
- Live-Bluetooth-Akkuanzeige verbundener Geräte direkt in AGS4/Astal (`configs/astal/widget/RadialMenu.tsx`).

### 🔹 Grafik- & Display-Kalibrierung (✅ Abgeschlossen)
- Grafischer Umschalter für Gamma / Nachtlicht (`wlsunset`) sowie ICC-Farbprofil-Auswahl pro Monitor (`display_set_icc_profile` via `colord`) in Settings 2.0 (`experience/settings/pages/devices.py`, `actions.py`) aktiv.

### 🔹 Visueller System-Generationen-Wiederherstellungs-Helfer (✅ Abgeschlossen)
- Grafische Liste aller vorhandenen NixOS-Generationen in `experience/settings/pages/system.py`.
- **1-Klick-Übernehmen & Rollback** über Polkit (`balonix-rebuild.service` und `balonix-rollback.service` in `system/security/rebuild.nix`).
- Automatische Speicherplatzbereinigung und Garbage Collection.

### 🔹 Gerätesicherheit, App-Sandboxing & Krypto-Agilität (✅ Kern-Meilensteine umgesetzt · PQC-Upstream laufend)
- **Umgesetzt (`system/security/hardening.nix`, `app-sandbox.nix`, `wireguard.nix`, Settings 2.0 & CI):**
  - **AppArmor LSM** im Kernel aktiviert (`killUnconfinedConfinables = false`, voll kompatibel mit `balo`, `balonix-sandbox` und Niri).
  - **Deklaratives GUI-App-Sandboxing (`scripts/balonix-app-sandbox` + `system/security/app-sandbox.nix`):** Bubblewrap-Isolation für Browser, PDF-/Dokumentenbetrachter (`balonix-pdf-viewer`) und Messenger; maskiert Level-0-Secrets, SSH/GnuPG-Schlüssel und Orchestrator-Status bei erhaltenem Wayland-, PipeWire- und XDG-Desktop-Portal-Zugriff (`isolatedApps`-Option).
  - **Rootless Container (Podman / OCI)** ohne privilegierten Root-Daemon.
  - **FIDO2 / WebAuthn-Basis** (`libfido2` + udev-Regeln) für offene Hardware-Sicherheitsschlüssel.
  - **Geführter 3-Schritte-Assistent in Settings 2.0** (`experience/settings/pages/privacy.py`): Grafischer Einrichtungsablauf für **LUKS2**, **Secure Boot (`Lanzaboote`)** und **TPM2 Measured Boot (`systemd-pcrlock`)** plus Live-Statusanzeige für `App-Sandbox`, `WireGuard`, `TPM2`, `AppArmor`, `Rootless Container (Podman)` und `FIDO2 / WebAuthn`.
  - **Post-Quantum-bereites WireGuard-Modul & `age`-CLI** (`system/network/wireguard.nix` + `balonix-wg-gen-psk` + `pkgs.age`): Deklarative VPN-Konfiguration mit agenix-Laufzeit-Schlüsseln (`/run/agenix/...`) und optionalem 256-Bit Pre-Shared-Key als Post-Quantum-Schutzschicht.
  - **Wöchentlicher CVE-CI-Scan** (`.github/workflows/security-cve.yml` mit `RustSec` + `OSV` + Flake-Check) inklusive `balo`-Orchestrator-Audit.
- **Offenes Upstream-Enhancement:**
  - **Hybride Post-Quantum-Empfänger in `age`:** Aktivierung hybrider PQ-Schlüsseltypen, sobald der Upstream-Standard in `age` / `nixpkgs` stabil freigegeben ist.

---

## 2. KI-Agent-gesteuertes Paketmanagement & Capability Recipes (✅ Abgeschlossen)

BalonixOS verzichtet auf einen klassischen, überladenen grafischen App Store:
- **Deklarative Verwaltung:** Software wird rein deklarativ über das Takt-3-Fragment `~/balonix-personal/settings/modules/06-apps/02-packages.nix` (ADR-0013) bzw. OS-Profile (`profiles/`) geführt.
- **Fuzzy Resolver & Alias-Cache:** Tippfehler werden aufgelöst und Wayland-Aliase über `scripts/launcher/nix_package_resolver.py` in `nixpkgs` geprüft.
- **Curated Capability Recipes:** Workstations (`streaming`, `audioStudio`, `videoProduction`, `animation3d`, `design` in `system/llm-agent/recipes/`) mit vollständigen Treibern, Codecs und Systemoptionen deklarativ schaltbar.
- **Local Agent Integration:** Der Benutzer äußert Wünsche in natürlicher Sprache (Omni-Bar via `Mod+Space`). Balos Rust-Orchestrator (`balonixos-orchestrator`) validiert Tool-Calls über `SafetyCage` und wendet Änderungen transaktional an.

---

## 3. Balo-Ausbauplan (4 Etappen — Alltag, Kreativität & Multimodalität)

Aufbauend auf der gehärteten Vektor- und Talent-Architektur (`Balo = Rust-Orchestrator + embeddinggemma-2 + gemma-4-e2b + Kontext + Talente`):

1. **Etappe 1 — Arbeits-Szenen & stiller „Design-Kontext-Sinn“ (✅ Umgesetzt):**
   - **Szenen-Talent (`workspace_scenes`):** Komponierbare Arbeitsmodi (*Design*, *Fokus*, *Feierabend*, *Meeting*, *Normal* + nutzerdefinierte Szenen in `~/.config/balonix/scenes.json`) auf Basis der typisierten Allowlist (`ScheduledTarget`, ohne Shell-Strings).
   - **Design-Kontext-Sinn (`balonix_event_daemon.py`):** Event-getriebener, 100 % generischer Hinweis via XDG-`.desktop`-Kategorien (`Graphics`, `Photography`, `Video`), wenn eine farbverbindliche Kreativ-App bei aktivem Nachtlicht startet (1-Klick: *„Nachtlicht pausieren“*), plus `statvfs`-Speicherwarnung (*„Alte NixOS-Generationen aufräumen?“*).
2. **Etappe 2 — „Self-Healing“ System-Erklärer & Workstation-Rezepte (✅ Umgesetzt):**
   - Erweiterung von `hardware_doctor` (`doctor.rs`) um verständliche Diagnose fehlgeschlagener Dienste (`systemctl --failed` / `journalctl`, read-only) mit 1-Klick-Heilung.
   - Direktes deklaratives Schalten der Workstation-Rezepte (`design`, `videoProduction`, `audioStudio`, `animation3d`, `streaming`) in Zone Gelb (`state/active-recipes.nix`) mit Diff-Vorschau.
3. **Etappe 3 — Kreativ-Batch-Tools & Aufräum-Assistent (✅ Umgesetzt):**
   - Erweiterung von `creative_tools` (`media_tools.rs`) um Ordner-Batches (`media batch` mit `max_width` & Video-`max_mb`) und einen Ordner-Aufräumer (`organize preview|apply|undo`) mit Vorschau-Diff und Undo-Manifest.
4. **Etappe 4 — Multimodales Sehen (`mmproj-embeddinggemma-2` & `mmproj-gemma-4-E2B`) (✅ Umgesetzt):**
   - Lokaler visueller Bild-Index (`visual_media_index_v1.json`) in `vision.rs` für inhalts-/palettenbasierte Bildsuche (`vision index` / `vision search`).
   - On-Demand-Screenshot- & Bildanalyse (`vision window|screen|image|colors`) inkl. `invoke_on_demand_vision` unter strikter Einhaltung von Privacy-Blockout (`privacy_blockout.json` + Secret-App-Basis).
   - *Hinweis:* TTS/STT-Ausbau bleibt bewusst separat für eine detaillierte Planung zurückgestellt.
5. **Erweiterte Kreativ-, Alltags- & System-Talente (✅ Umgesetzt):**
   - `pdf_studio` (Merge, Split, Kompression, Offline-OCR via Tesseract), `design_inspector` (WCAG-2.1-Kontrast, EXIF/GPS-Stripper, Schriften, Favicons), `storage_detective` (Speicherfresser, SHA-256-Duplikate, sichere `.tar.zst`/`.zip`-Archive mit Zip-Slip-Schutz), `unit_calc` (DPI, Aspect, Bitrate, MwSt, Mathe, Weltzeit), `time_tracker` (Projekt-Timer + Focus-Kopplung + CSV-Export), `clipboard_vault` (Secret-gefilterter Verlauf & Snippets), `btrfs_timetravel` (Snapshot-Status & nicht-überschreibender Restore), `creative_bridges` (Blender IPC/Render & OBS-Brücke).

---

## 4. Explizit Ausgeklammert (Out of Scope / Pausiert)

Aufgrund des Fokus auf Ein-Entwickler-Machbarkeit, Datenschutz und System-Purity werden folgende Bereiche vorerst **nicht** weiterverfolgt:

* 🚫 **Cloud- & Ökosystem-Synchronisation:** Keine proprietären Cloud-Sync-Dienste (iCloud, OneDrive, Apple Handoff). BalonixOS bleibt lokal, datenschutzkonform und cloud-unabhängig.
* 🚫 **Kommerzielle Anti-Cheat-Spiele:** Keine Entwicklung für Kernel-Anti-Cheat-Systeme (z. B. Vanguard/Valorant). Standard-Proton/Steam-Gaming wird unterstützt.
* 🚫 **Biometrische Entsperrung:** Kamera-Gesichtserkennung (Windows Hello) und Fingerabdruck-Entsperrung werden als unnötiger Luxus/Overhead eingestuft. TPM2 + LUKS Festplattenverschlüsselung bleibt der Standard.
* 🚫 **Systemweite Sprachsteuerung:** Komplexe Offline-Sprachsteuerung zur Desktop-Navigation entfällt.
