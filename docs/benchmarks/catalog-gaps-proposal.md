# Katalog-Lücken aus dem Vector-OS – Vorschlag

> **Status: Vorschlag. Nichts übernommen.** Der Katalog
> (`state/generated/catalog.json`, 137 Aktionen) ist unverändert.

## Warum

Der Katalog ist Balos **Freigabeliste** – nur Aktionen, die dort stehen, können
semantisch geroutet werden. Das Vector-OS (`layer6_talents/vector_os/specs.rs`)
kennt 57 Aktionen, von denen mehrere im Katalog nicht erreichbar sind. Die
LLM-Aufschlüsselung zeigt den Effekt: 406 von 503 LLM-Fällen (81 %) hatten die
richtige Aktion in den Top 6 und durften trotzdem nicht ausführen.

Auffälligster Fall: **Mikrofon stummschalten.** `audio_toggle_mute`
(„Ausgabe stummschalten") hat in der Settings-App sogar die Zeile `mic-mute` –
aber als Aktion existiert nur die Ausgabe. Wer „Mikrofon stumm" sagt, landet
über die Phrase `mikrofon` bei `audio_cycle_source` („Nächstes Mikrofon") oder
mutet die **Ausgabe**. Das ist eine echte Lücke, kein Routing-Fehler.

## Die Lücken

### 1. Mikrofon stummschalten (Vector-OS: `pw.mic_mute_toggle`, `pw.mic_mute_on`, `pw.mic_unmute`)

Höchste Priorität: heute gibt es gar keinen Weg zum Mikrofon-Mute über Balo.

```json
{
  "id": "audio_toggle_mic_mute",
  "talent": "BinauralArtisan",
  "domain": "audio.input",
  "tier": "live",
  "zone": "green",
  "executor": "backend",
  "title": { "en": "Mute microphone", "de": "Mikrofon stummschalten" },
  "pages": ["audio"],
  "rows": ["mic-mute"],
  "args": [],
  "phrases": ["mikrofon stumm", "mikro stumm", "mic mute", "mikrofon aus", "stumm mikrofon"],
  "warning": null
}
```

**Vor Aufnahme klären:** `audio_cycle_source` besitzt heute die Phrase
`mikrofon` – die beiden würden kollidieren. Entweder die Phrase dort entfernen
oder auf `mikrofon wechseln` umstellen.

### 2. Media-Steuerung (Vector-OS: `media.play_pause`, `media.next_track`, `media.prev_track`, `media.now_playing`)

Der Katalog hat **keine** Media-Aktion, obwohl das Vector-OS sie kennt.

```json
{
  "id": "media_play_pause",
  "talent": "SpaceShaper",
  "domain": "media.player",
  "tier": "live",
  "zone": "green",
  "executor": "backend",
  "title": { "en": "Play/Pause", "de": "Wiedergabe umschalten" },
  "pages": ["media"],
  "rows": ["play-pause"],
  "args": [],
  "phrases": ["pause", "play", "wiedergabe", "weiter abspielen", "anhalten"],
  "warning": null
}
```

**Feld `talent` ist zu prüfen** – ich habe es aus dem Muster der Desktop-Aktionen
geraten, nicht aus dem Rust-Code gelesen.

### 3. Niri-Fensteraktionen (Vector-OS: `niri.overview_toggle`, `floating_toggle`, `fullscreen_toggle`, `maximize_column`, `consume_window`, `expel_window`, `focus_column_*`, `move_column_*`, `workspace_*`, Screenshots, Casting)

Der Katalog deckt nur Niri-*Darstellung* ab (Gaps, Radius, Schatten …), keine
Fenster- oder Workspace-Bedienung.

```json
{
  "id": "niri_toggle_overview",
  "talent": "SpaceShaper",
  "domain": "desktop.niri.window",
  "tier": "live",
  "zone": "green",
  "executor": "backend",
  "title": { "en": "Overview", "de": "Übersicht" },
  "pages": ["desktop"],
  "rows": ["overview"],
  "args": [],
  "phrases": ["übersicht", "overview", "exposé", "alle fenster"],
  "warning": null
}
```

Screenshots (`niri.screenshot_area/screen/window`) sind ein Sonderfall: `area`
braucht eine Auswahl-Interaktion, `screen`/`window` nicht → nur letztere wären
parameterlos freigebbar.

### 4. Wayland-Werkzeuge (Vector-OS: `wayland.color_picker`, `wayland.list_windows`)

`color_picker` schreibt in die Zwischenablage – umkehrbar, aber mit sichtbarem
Effekt außerhalb des Systems. `list_windows` ist read-only und damit ein
Kandidat für den Frage-Pfad, nicht für den Aktionspfad.

### 5. PipeWire-Diagnose (Vector-OS: `pw.status`, `pw.active_streams`)

Read-only – gehört eher an den Frage-Pfad als an den Katalog der Aktionen.

## Was vor einer Aufnahme geprüft werden muss

- `talent`, `executor` und `rows` je Eintrag aus dem Rust-Code belegen (ich habe
  nur `talent` und `domain` aus bestehenden Einträgen abgeleitet).
- `zone`: grün nur, wenn die Aktion wirklich ohne Risiko ist; Mikrofon-Mute ist
  umkehrbar, Screenshot nicht.
- Safe-Green-Allowlist (`SAFE_ZERO_ARG_CATALOG_ACTIONS`) nur für parameterlose,
  umkehrbare Aktionen erweitern.
- Phrasen mehrsprachig (DE/EN/RU) und ohne Kollision mit bestehenden Aktionen.
- Danach: Index neu bauen und das Eval-Set erneut messen.

Die Lücken-Erkennung über Titel-Ähnlichkeit ist zu grob – sie hat
`pw.mic_mute_toggle` übersehen, weil `audio_cycle_source` („Nächstes Mikrofon")
titelnah liegt. Ein echter Abgleich braucht die Semantik, nicht die Zeichenkette.
