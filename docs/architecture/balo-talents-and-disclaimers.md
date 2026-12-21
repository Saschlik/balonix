# BalonixOS — Balo Begabungen (Talents) & Sicherheits-Disclaimer

> *Konzeption für Balos kognitive Talente, deklarative Systemeingriffe ohne GUI-Bloatware und das 4-Zonen-Sicherheitsmodell mit Pflicht-Disclaimer (vgl. ADR-0008, ADR-0012, ADR-0013).*

---

## 1. Philosophie: Begabungen statt Technokraten-Sprech

In der Linux- und Software-Welt wird oft von *„Skills“*, *„MCP-Tools“*, *„Connectors“* oder *„Subroutinen“* gesprochen. Für BalonixOS – ein ästhetisches Betriebssystem für Mediengestalter, Kreative und Entwickler – wählen wir ein menschliches, klares mentales Modell:

> **Balo hat Begabungen (Talents).**

Eine **Begabung** ist ein Bündel aus:
1. **Kontextverständnis** (Erkennung aktiver Apps, Niri-Fenster, Intentionen).
2. **Technischer Ausführung** (Deklarativer Nix-Code, Niri KDL-Live-Reload, PipeWire-Sockets oder MCP-Steuerung).
3. **Sicherheitsstufe & Disclaimer-Pflicht** (Grün, Gelb oder Rot).

---

## 2. Der Vergleich zu Windows: Warum BalonixOS überlegen ist

### Das zersplitterte Windows-Problem:
* **Einstellungs-App (WinUI):** Kann nur ca. 20–25 % der Alltagsfunktionen.
* **Alte Systemsteuerung (Win32):** Ein Relikt aus den 90ern mit unzähligen verschachtelten Reitern.
* **Die unsichtbare Hintertür:** Registry (`regedit`), PowerShell-Skripte, Gruppenrichtlinien (`gpedit.msc`), `netsh advfirewall`.
* **Folge:** Niemand weiß nach einigen Wochen, welche Registry-Schlüssel verändert wurden. Bei Fehlern hilft oft nur Neuinstallation oder stundenlanges Suchen in Foren.

### Die BalonixOS-Lösung: Deklarativ + Balo
* **Keine Bloatware-GTK-Apps:** Wir müssen nicht für jedes Experten-Feature (Portfreigabe, SSD-TRIM, Scheduler-Profile, Audio-Puffer) eine eigene grafische Einstellungsseite programmieren, die ohnehin veraltet.
* **Alles ist Code (`.nix` / `.kdl`):** Balo formuliert den exakten, reproduzierbaren Zustand.
* **Balo als intelligentes Interface:** Der Benutzer formuliert seinen Wunsch in natürlicher Sprache. Balo übersetzt ihn in die richtige Konfigurationsdatei.
* **Garantierte Unzerstörbarkeit:** Durch `nix flake check` vor jeder Aktivierung und atomare Rollback-Generationen gibt es keinen Blindflug und keine Systemzerstörung.

---

## 3. Die 5 Kern-Begabungen von Balo

```
┌────────────────────────────────────────────────────────────────────────┐
│                        BALO: DIE 5 BEGABUNGEN                          │
├────────────────────────────────────────────────────────────────────────┤
│  🛡️  Netzwerk- & Port-Flüsterer  │  Firewall, Ports, Dev-Server, DNS   │
│  🎨  Kreativ-Co-Pilot            │  Blender MCP, OBS, Kdenlive Codecs  │
│  🎧  Akustik-Meister             │  3D-HRTF, PipeWire Latenzen, Studio │
│  🪟  Raumgestalter               │  Niri KDL Rules, Keybinds, Layouts  │
│  ⚙️  System-Schmied              │  Nix Packages, Module, Rollbacks    │
└────────────────────────────────────────────────────────────────────────┘
```

### 1. 🛡️ Netzwerk- & Port-Flüsterer (`NetworkSentinel`)
* **Aufgabe:** Sichere Steuerung von Ports (TCP/UDP), Firewall-Regeln, lokalen Entwicklungsservern und DNS.
* **Zieldatei:** `system/llm-agent/managed-network.nix` (verschmilzt nahtlos mit `system/network/default.nix`).
* **Sicherheitsstufe:** **🔴 Rot (Explizite Disclaimer-Pflicht)**.

### 2. 🎨 Kreativ-Co-Pilot (`CreativeDirector`)
* **Aufgabe:** Steuerung von Kreativanwendungen über standardisierte Schnittstellen (z. B. Blender Python API via MCP, OBS Studio-Profile, Render-Codecs).
* **Ausführung:** Direkte Socket-Kommunikation mit laufenden Kreativ-Apps.
* **Sicherheitsstufe:** **🟢 Grün / 🟡 Gelb**.

### 3. 🎧 Akustik-Meister (`BinauralArtisan`)
* **Aufgabe:** Verwaltung des PipeWire 3D-Binaural-HRTF-Raumklangs, Wechsel von Audio-Profilen (Gaming, Music, Studio), Latenzoptimierung.
* **Ausführung:** Echtzeit-IPC mit PipeWire / WirePlumber ohne System-Neustart.
* **Sicherheitsstufe:** **🟢 Grün**.

### 4. 🪟 Raumgestalter (`SpaceShaper`)
* **Aufgabe:** Konfiguration des Niri Window Managers (Tastenkürzel, Fensterregeln, Monitor-Skalierung, Animationen).
* **Zieldatei:** `state/generated/niri.kdl` (ADR-0008, über `include` in `configs/niri/config.kdl` eingebunden — niemals manuelle `settings/{keybinds,monitors,input}.kdl` überschreiben).
* **Ausführung:** KDL-Syntaxvalidierung via `niri validate` und Live-Reload.
* **Sicherheitsstufe:** **🟢 Grün**.

### 5. ⚙️ System-Schmied (`ConfigSmith`)
* **Aufgabe:** Deklarative Paketverwaltung, Aktivierung von System-Rezepten, Kernel-Tweaks, Systemd-Dienste und Rollbacks.
* **Zieldatei:** `~/balonix-personal/settings/modules/**/*.nix` (Takt-3-Schreibzone gemäß ADR-0013, z. B. `06-apps/02-packages.nix`).
* **Sicherheitsstufe:** **🟡 Gelb bis 🔴 Rot**.

---

## 4. Das 4-Zonen-Sicherheitsmodell (ADR-0012)

| Zone | Farbcode | Risikoklasse | UI-Verhalten | Benutzerinteraktion |
| :--- | :--- | :--- | :--- | :--- |
| **🟢 Zone 1** | Smaragdgrün | **Minimal (Experience & Live)** | Dezente Pill-Meldung | Direkte Ausführung (z. B. Theme, Lautstärke, Helligkeit, Audio-Profil). |
| **🟡 Zone 2** | Bernsteingelb | **Moderat (Apps & Sessions)** | Diff-Vorschau + Bestätigungsbutton | Erfordert Klick auf *„Anwenden & Testen“* (z. B. Paket via `settings/modules/*.nix` installieren). |
| **🔴 Zone 3** | Rubinrot / Glutrot | **Hoch (Netzwerk, Ports, Systemd)** | **M3 Sicherheits-Disclaimer Banner** mit Risiko-Analyse | **Pflicht-Bestätigung mit Risiko-Erklärung**, Diff-Inspektion & Polkit (`balonix-rebuild`). |
| **⚫ Zone 4** | Tiefschwarz | **Verboten (Level 0 & Level 1)** | **Hart im Rust-Code blockiert** | `level0-secrets/` und `platform/` werden vom Agenten niemals geschrieben. |

---

## 5. Anatomie des M3-Sicherheits-Disclaimers (AGS4 / Astal UI)

Wenn Balo ein Talent der Zone 🔴 Rot einsetzt, generiert **AGS4 / Astal** (`configs/astal/`) einen hochgradig lesbaren, visuellen Disclaimer:

```
┌────────────────────────────────────────────────────────────────────────┐
│  🤖 BALO                                   [ 🛡️ Talent: Port-Flüsterer ]│
├────────────────────────────────────────────────────────────────────────┤
│  „Ich habe verstanden: Du möchtest Port 8080 für TCP öffnen,           │
│   damit dein lokaler Dev-Server im Netzwerk erreichbar ist.“           │
│                                                                        │
│  ┌─ ⚠️ SICHERHEITS-DISCLAIMER (Stufe Rot) ──────────────────────────┐  │
│  │  Erhöhte Angriffsfläche im lokalen Netzwerk!                      │  │
│  │  Jedes Gerät in deinem aktuellen WLAN kann nun Verbindungen zu     │  │
│  │  Diensten aufbauen, die auf TCP-Port 8080 lauschen.               │  │
│  └──────────────────────────────────────────────────────────────────┘  │
│                                                                        │
│  Geplante Änderung in system/llm-agent/managed-network.nix:           │
│  ┌──────────────────────────────────────────────────────────────────┐  │
│  │  networking.firewall.allowedTCPPorts = [                         │  │
│  │ +  8080    # Lokaler Entwicklungsserver                          │  │
│  │  ];                                                              │  │
│  └──────────────────────────────────────────────────────────────────┘  │
│                                                                        │
│  🛡️ Rollback-Schutz: Generation 43 bleibt als Boot-Option erhalten.   │
│  ✓ Nix Flake Check: Syntax & Modulprüfung erfolgreich                  │
│                                                                        │
│  [ ✕ Verwerfen ]                         [ ⚡ Anwenden & Testen ]      │
└────────────────────────────────────────────────────────────────────────┘
```

### Die vier Säulen der Sicherheit beim Disclaimer:
1. **Verständliche Risikobeschreibung:** Keine kryptischen Linux-Codes, sondern klare Sprache für Mediengestalter (*„Anderen Geräten im WLAN wird Zugriff gewährt“*).
2. **Exakter Nix-Diff:** Der Benutzer sieht haargenau, welche Zeilen Code geschrieben werden.
3. **Semantische Vorprüfung:** `nix flake check` wird im Hintergrund als Dry-Run validiert.
4. **Sichtbarer Rollback-Schutz:** Der Benutzer sieht sofort, dass seine bestehende Generation unberührt bleibt.

---

## 6. Technische Umsetzung in NixOS: Listenverschmelzung

NixOS bietet durch sein Modulsystem eine unvergleichliche Eleganz:
Optionen wie `networking.firewall.allowedTCPPorts` sind vom Typ `types.listOf types.port`. 

In NixOS werden Listen über alle importierten Module hinweg **automatisch zusammengeführt** (merged).
Das bedeutet:
* `system/network/default.nix` definiert die statische System-Firewall.
* `system/llm-agent/managed-network.nix` definiert die durch Balo verwalteten Ports.
* **Ergebnis:** Balos Agent muss niemals gefährliche Ersetzungen in Kern-Systemdateien durchführen, sondern pflegt isoliert seine eigene deklarative Moduldatei!
