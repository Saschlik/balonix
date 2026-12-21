# 🎧 BalonixOS — Richtlinie 04: Audio-, DSP- & Medien-Standards

> **Status:** Verbindlich für alle Entwickler und AI-Agenten (Antigravity, Claude, Balo)  
> **Gültigkeitsbereich:** `system/audio/`, Audio-Skripte in `scripts/audio/`, AGS4/Astal Audio-Integration (`configs/astal/`) und Settings 2.0 (`experience/settings/pages/audio.py`)  
> **Zielgruppe:** Toningenieure, Mediengestalter, KI-Subagenten (`balonix_system_agent`, `balonix_experience_agent`, `balonix_qa_agent`)

---

## 1. Philosophie & Audio-Vision

BalonixOS liefert professionelle Tonstudio-Akustik "out of the box". Für Mediengestalter, Creator, Gamer und Musiker bietet das System:
1. **Bit-perfekte Wiedergabe:** Keine verwaschenen Klangfarben durch minderwertiges Zwangs-Resampling.
2. **Kopfhörer-Raumklang (Spatial HRTF):** Authentische 3D-Bühne für Stereo-Kopfhörer über physikalische Faltungsakustik (Convolution).
3. **Echtzeit-Stabilität (Low Latency):** Knisterfreie Latenzen für Live-Monitoring, Video-Schnitt und Streaming.

---

## 2. PipeWire-Architektur & Takt-Konfiguration

Das Audio-Subsystem wird zentral in `system/audio/default.nix` als Level-2-Modul verwaltet. Klassisches PulseAudio ist deaktiviert; PipeWire stellt die Emulationsschichten für ALSA, PulseAudio und JACK bereit.

### ⏱️ Takt & Sampleraten (`context.properties`)
```nix
"context.properties" = {
  "default.clock.rate" = 48000;
  "default.clock.allowed-rates" = [ 44100 48000 88200 96000 192000 ];
  "default.clock.quantum" = 512;
  "default.clock.min-quantum" = 128;
  "default.clock.max-quantum" = 2048;
};
```

- **48.000 Hz Basis-Takt:** Der weltweite Standard für Broadcast, Video- und Spielevon BalonixOS.
- **Bit-Perfect Dynamic Switching:** Spielt eine App echtes Hi-Res-Audio (z. B. 96 kHz oder 192 kHz FLAC) ab, schaltet die Soundkarte unterbrechungsfrei auf die native Samplerate um.
- **RTKit:** `security.rtkit.enable = true;` gewährt dem Audio-Server Priorität im Linux-Scheduler, um Pufferabrisse (Xruns) bei hoher CPU-Last zu verhindern.

### 🎚️ Latenz- & Pufferstufen (Quantum)

| Modus | Quantum | Latenz (bei 48 kHz) | Einsatzbereich |
| :--- | :--- | :--- | :--- |
| **Ultra Low** | `128` | ~2,6 ms | Live-Audio-Monitoring, E-Gitarren-DSP, Rhythm Games |
| **Pro Studio** | `256` | ~5,3 ms | Musikproduktion in Bitwig/Reaper, Synchron-Sprachaufnahme |
| **Desktop Default** | `512` | ~10,6 ms | Standard-Betrieb: Video-Schnitt, Gaming, Medienkonsum |
| **Power Saver** | `1024` / `2048` | ~21,3 ms / 42,6 ms | Akkubetrieb, reine Hintergrund-Musik |

---

## 3. 3D Spatial Audio & Binaural HRTF (Raumklang)

Für binauralen Raumklang auf Stereokopfhörern nutzt BalonixOS physikalische Faltungsfilter (`filter-chain` mit HRIR-Impulsantworten).

```mermaid
graph LR
    App["7.1 Surround Audio Stream<br>(Spiel, Film, Video-Editor)"] --> Sink["Virtuelle 7.1 Surround-Senke<br>(PipeWire Filter-Chain)"]
    Sink --> Conv["Binaural Convolution<br>(HRIR Impulsantworten nach Ohr-Geometrie)"]
    Conv --> Out["Binaurales Stereo-Signal<br>(Physikalischer Kopfhörer)"]
```

### Die kuratierten Akustik-Profile:
1. **`oal_dflt` (OpenAL Soft Standard):** Neutraler, transparenter 3D-Klang für Spiele und Filme.
2. **`oal+` / `oal++` / `oal+++`:** Stufenweise verstärkte Raumtiefen-Staffelung.
3. **`hear` (MIT KEMAR):** Wissenschaftlich exakt vermessener KEMAR-Dummy-Head Datensatz (MIT Media Lab) für maximale akustische Ortungsgenauigkeit.

---

## 4. Strikte FOSS- & Lizenz-Compliance (Rechtliche Schranken)

> [!CAUTION]
> **Rechtliche Schutzschranke:** Es ist streng verboten, proprietäre Sound-Treiber, DSP-Blobs oder lizenzpflichtige Binärdateien (z. B. extrahierte Dolby Atmos, DTS:X, Sennheiser GSX oder Creative SoundBlaster Treiber) in das Repository einzuchecken oder zu referenzieren.

### Gesetzliche Richtlinien für BalonixOS:
- **Erlaubt:** Ausschließlich frei lizenzierte Impulsantworten unter **LGPL v2.0+**, **MIT** oder **Public Domain / CC0** (siehe [docs/legal/LICENSES_AND_COMPLIANCE.md](../legal/LICENSES_AND_COMPLIANCE.md)).
- **Reine Mathematik:** Räumliche Ortung erfolgt über physikalisch fundierte Signalverarbeitung, nicht über herstellerspezifische Black-Box-Lizenzen.
- **Unfree Software:** Proprietäre Anwendersoftware (z. B. Reaper DAW oder Spotify) darf vom Endnutzer über Nix-Pakete bezogen werden, darf aber niemals als Binary im Balonix-Quellcode liegen.

---

## 5. UI-Integration & Desktop-Steuerung

Die Audiosteuerung ist nahtlos in das Level-3-Erlebnis integriert:

- **AGS4 / Astal UI (`configs/astal/`):**  
  Schneller Klick auf die Right/Audio-Pill öffnet das Audio-Popover zum Wechseln von Ausgabegeräten, Mikros und HRTF-Profilen (`astal` + GTK4).
- **Keine UI-Blockaden:**  
  Audio-Abfragen (via `wpctl` oder `pactl`) müssen im UI asynchron ausgeführt werden. Der AGS4/GTK4-Hauptthread darf niemals auf blockierende D-Bus- oder Shell-Aufrufe warten.
- **Zentrale CLI & Skript-Controller:**  
  Audioparameter können jederzeit direkt über `balo-engine` oder `scripts/audio/` gesteuert werden:
  ```bash
  balo-engine audio status
  python3 scripts/audio/set_surround_profile.py --list
  ```

---

## 6. Checkliste für KI-Agenten vor Audio-Commits

- [ ] **1. Bit-Perfect Integrität:** Wurden keine festen Abtastraten erzwungen, die automatisches Umschalten verhindern?
- [ ] **2. Lizenz-Check:** Sind alle referenzierten Audio-Assets, HRIRs oder Sound-Packs 100 % FOSS / CC0 lizenziert?
- [ ] **3. Xrun-Sicherheit:** Wurde geprüft, dass keine zu aggressiven Puffer (< 64 Samples) als Standard gesetzt wurden?
- [ ] **4. Level 2 Zuordnung:** Werden Audio-Treiber und PipeWire-Dienste ausschließlich in `system/audio/` definiert (nicht in Level 3 Skripten)?
- [ ] **5. Kein UI-Lag:** Läuft das AGS4/Astal Audio-Widget flüssig ohne Hänger bei Pegel- und Lautstärkeänderungen?
