# ⚖️ BalonixOS — Legal, Licensing & Compliance Audit

> **Datum:** November 2026  
> **Status:** 100 % Geprüft, Lizenzkonform & Sicher zur Verteilung  
> **Hauptlizenz:** GNU General Public License v3.0 (`GPL-3.0`) · Eigenständige Standalone-Projekte (`SpatialWire`, `ClickClick`, `Niri Canvas`): `MPL-2.0` (Copyright © 2026 Aleksander Sebalo / Saschlik) · Alle ClickClick Switch-, Maus- & Event-Sounds: `MPL-2.0 / CC0` (100 % eigene prozedurale Synthese, keine Drittanbieter-Samples)

---

## 1. Zusammenfassung (Executive Summary)

BalonixOS ist ein deklaratives, quelloffenes Betriebssystem auf Basis von NixOS, Niri (Wayland), AGS4 / Astal (GTK4) und GTK4 / Libadwaita.  
Es folgt dem strategischen Grundprinzip **„EU-First & Open-Source-Strict“**: Bevorzugung europäischer Infrastruktur und Ökosysteme (z. B. NixOS Foundation, europäische KI-/Cloud-Partner wie Mistral AI, Hetzner DE) sowie strikte Open-Source-Lizenzpflicht (`GPL-3.0`, `MPL-2.0`, `MIT`, `LGPL`, `CC0`) für sämtliche Nicht-EU-Komponenten im OS-Kern.  
Dieses Dokument bestätigt und belegt die **vollständige urheberrechtliche und lizenzrechtliche Unbedenklichkeit** von BalonixOS zur freien Verteilung, Nutzung und Weiterentwicklung.

---

## 2. Audio- & 3D-Surround (HRTF) Compliance

Das 3D-Audio- und HRTF-Raumklang-Subsystem wurde nach strengen Open-Source-Kriterien auditiert:

| Profil-ID | Name | Akustischer Ursprung | Lizenz / Rechtsstatus |
|---|---|---|---|
| `oal_dflt` | OpenAL Soft (Standard) | OpenAL Soft Open-Source HRTF Projekt | **LGPL v2.0+ / MIT** |
| `oal+` | OpenAL Soft (Stark) | OpenAL Soft Synthetisierte HRIR | **LGPL v2.0+ / MIT** |
| `oal++` | OpenAL Soft (Sehr stark) | OpenAL Soft Multi-Angle Messung | **LGPL v2.0+ / MIT** |
| `oal+++` | OpenAL Soft (Maximal) | OpenAL Soft Diffuse Field Equalized | **LGPL v2.0+ / MIT** |
| `oal_cia0` | OpenAL Soft CIA Preset 0 | OpenAL CIA Open Dataset | **LGPL v2.0+ / MIT** |
| `oal_cia1` | OpenAL Soft CIA Preset 1 | OpenAL CIA Open Dataset | **LGPL v2.0+ / MIT** |
| `hear` | MIT KEMAR / Open Reference | MIT Media Lab KEMAR Messungen (Gardner & Martin, 1994) | **Public Domain / CC0** |

### Wichtige rechtliche Klarstellung:
* **Keine proprietären Codecs oder DSP-Treiber:** Es sind keinerlei proprietäre Dolby-, DTS-, Creative-, Sennheiser GSX- oder Razer-Treiber, Marken-Assets oder urheberrechtlich geschützte Soundaufnahmen im System hinterlegt.
* **Reine Faltungs-Akustik (Convolution):** PipeWire nutzt ausschließlich freie mathematische Impulsantworten (HRIRs) auf physikalischer Basis der menschlichen Ohr-Geometrie.

---

## 3. Desktop- & UI-Komponenten Lizenzen

Alle Kernkomponenten der BalonixOS-Benutzeroberfläche unterliegen anerkannten Open-Source-Lizenzen:

| Komponente | Funktion | Lizenz | Upstream-Autor |
|---|---|---|---|
| **BalonixOS Core, `Balo-Orchestrator` & `balo-immune v0 (experimental)`** | Flake, Module, Skripte, Orchestrator & Kernel-Schutz | **GPL-3.0** | Saschlik |
| **SpatialWire / ClickClick / Niri Canvas** | Eigenständige Standalone-Projekte (Subdomains) | **MPL-2.0** | Saschlik |
| **Niri** | Scrollender Wayland-Window-Manager | **GPL v3.0** | YaLTeR |
| **AGS4 / Astal** | Reaktives GTK4 / TypeScript Wayland-Shell-Framework | **GPL v3.0 / LGPL v2.1** | Aylur |
| **GTK4 / Libadwaita / PyGObject** | Native Einstellungs-App (`experience/settings/`) & Session-Splash (`scripts/desktop_apps/balonix_boot_splash.py`) | **LGPL v2.1+** | GNOME Project |
| **gtk4-layer-shell** | Wayland Layer-Shell-Anbindung für GTK4-Overlays | **MIT License** | wmww |
| **llama.cpp (`llama-server`)** | Lokale On-Demand LLM- & Embedding-Inferenz | **MIT License** | Georgi Gerganov |
| **Lanzaboote** | Signierte NixOS Unified Kernel Images (Secure Boot UKI) | **GPL v3.0** | nix-community |
| **PipeWire & WirePlumber** | Professioneller Audio/Video Multimedia-Server | **MIT / LGPL v2.1** | Wim Taymans / Collabora |
| **Matugen** | Material You Dynamischer Farbschema-Generator | **GPL v3.0** | InioX |
| **Ghostty** | Hardware-beschleunigter Wayland-Terminal-Emulator | **MIT License** | Mitchell Hashimoto |
| **ClickClick** | Mechanischer Tastatur-, Maus- & Eventsound-Daemon (`scripts/clickclick/`, s. `AUDIO_LICENSES.md`) | **MPL-2.0** (Engine) · **MPL-2.0 / CC0** (100 % eigene prozedurale Synthese) | Saschlik (100 % prozedurale Synthese, keine Drittanbieter-Samples) |

---

## 4. Umgang mit Drittanbieter- & "Unfree"-Software (`allowUnfree`)

In `system/core/packages.nix` ist `nixpkgs.config.allowUnfree = true` aktiviert.

### Rechtlicher Hintergrund bei NixOS:
* **Keine unberechtigte Weitergabe:** Das BalonixOS-Repository verteilt **keine** proprietären Binärdateien (wie z. B. Nvidia-Grafiktreiber, Steam oder Spotify) im Quellcode.
* **Benutzerseitige Installation:** Bei einem Rebuild lädt der Nix-Paketmanager die entsprechenden Pakete im Auftrag des Endbenutzers direkt von den offiziellen Servern der jeweiligen Hersteller herunter. Der Endanwender akzeptiert dabei lokal die jeweilige Endbenutzer-Lizenzvereinbarung (EULA).
* **Konformität:** Dieses Verfahren ist der offizielle und rechtlich anerkannte Standard in Linux-Distributionen (analog zu Ubuntus `restricted`/`multiverse` oder Arch Linux `multilib`).

---

## 5. Fazit & Freigabe zur Verteilung

BalonixOS ist:
1. **Frei von proprietären Audio- und Medien-Dateien.**
2. **Frei von hardcodierten Schlüsseln, Passwörtern oder geschützten Assets.**
3. **Konform mit allen verwendeten Open-Source-Lizenzen (GPL-3.0, MPL-2.0, LGPLv3, MIT, CC0).**

Das Repository kann uneingeschränkt auf GitHub veröffentlicht, geteilt, geklont und von Dritten installiert werden.
