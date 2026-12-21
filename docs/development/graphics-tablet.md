# Grafiktabletts in BalonixOS

BalonixOS unterstützt Grafiktabletts und Pen-Displays **herstellerunabhängig**. Niri spricht Tablets direkt über das Wayland-Tablet-Protokoll an — standardmäßig ohne zusätzlichen Daemon.

> **Markenhinweis:** „Wacom" ist eine eingetragene Marke der Wacom Co., Ltd. BalonixOS steht in keiner Verbindung zu Wacom und wird von Wacom weder gesponsert noch unterstützt. Markennamen werden nur zur Beschreibung der Kompatibilität verwendet.

---

## 1. Aktivierung (Level 2)

In deinem persönlichen Host-Modul (z. B. `~/balonix-personal/settings/modules/`, Vorlage [`config-templates/personal.nix.example`](../../config-templates/personal.nix.example)):

```nix
balonix.hardware.tablet = {
  enable = true;
  driver = "kernel"; # native Kernel-Treiber + libinput
};
```

Das Modul [`system/hardware/tablet.nix`](../../system/hardware/tablet.nix) lädt im Kernel-Modus beide Treiber:

- `wacom` — Wacom-Geräte (CTL, Intuos, Cintiq, …)
- `hid-uclogic` — UC-Logic-basierte Geräte (XP-Pen, Huion, Ugee, Gaomon, Veikk, …)

Zusätzlich werden die libwacom-Gerätedatenbank und `65-libwacom.rules` installiert (stabile `/dev/input/by-id`-Symlinks, Metadaten für libinput/Apps).

---

## 2. Bildschirm-Zuordnung (Level 3)

In `~/balonix-personal/settings/input.kdl` *(Vorlage: [`config-templates/input.kdl.example`](../../config-templates/input.kdl.example) — niemals den Symlink `configs/niri/source/input.kdl` direkt bearbeiten!)*:

```kdl
input {
    tablet {
        map-to-output "HDMI-A-1"
        // left-handed
        // calibration-matrix 1.0 0.0 0.0 0.0 1.0 0.0
    }
}
```

- `map-to-output` auf den Monitor setzen, auf dem du zeichnest.
- Ohne `map-to-output` spannt Niri das Tablet über **alle** Monitore — bei kleinen Tablets kaum brauchbar.
- Verfügbare Ausgänge anzeigen: `niri msg outputs`.

Die Zuordnung lässt sich auch in der **Balonix Settings App** ändern:
`Maus, Touchpad, Tablet & Tastatur → Grafiktablett & Stift`.

---

## 3. Treiber-Backends

| Backend | Geeignet für | Eigenschaften |
|---|---|---|
| `kernel` (Standard) | Wacom, XP-Pen, Huion, Ugee, Gaomon, Veikk u. a. | Kein Daemon, geringste Latenz, native Niri-Unterstützung |
| `opentabletdriver` | Geräte, die der Kernel nicht abdeckt; per-App-Profile | Userspace-Daemon (.NET), GUI, breite Markenunterstützung |

Beide Backends schließen sich gegenseitig aus: OpenTabletDriver blacklistet `wacom` und `hid-uclogic`. Das Modul erzwingt daher genau ein Backend.

```nix
# OpenTabletDriver statt Kernel-Treiber:
balonix.hardware.tablet.driver = "opentabletdriver";
```

---

## 4. Druckstufen in Anwendungen

- **Native Wayland-Apps** (Krita, GIMP, Blender, Inkscape) erhalten Druck, Neigung und Stift-Tasten direkt über das Wayland-Tablet-Protokoll.
- **XWayland-Apps** laufen über `xwayland-satellite` und erhalten dieselben Daten.

---

## 5. Modus-Wechsel: Tablet ↔ Maus

Nicht jede Anwendung versteht das Wayland-Tablet-Protokoll. Editoren wie **Zed**
oder Electron-Apps bekommen vom Stift deshalb gar keine Eingaben. Für solche
Fälle gibt es einen **Maus-Modus**, in dem der Stift wie eine normale Maus wirkt.

| Modus | Was passiert | Geeignet für |
|---|---|---|
| **Tablet** (Standard) | Niri erhält den Stift direkt über libinput | Krita, GIMP, Inkscape, Blender — mit Druckstufe |
| **Maus** | Stift wird als absolute Maus ausgegeben | Zed, Electron-Apps, Spiele — ohne Druckstufe |

### Umschalten

```bash
# Tastaturkürzel
Mod+Shift+T

# Oder direkt
~/balonixOS/scripts/desktop_apps/tablet_mode.sh          # umschalten
~/balonixOS/scripts/desktop_apps/tablet_mode.sh on       # Maus-Modus
~/balonixOS/scripts/desktop_apps/tablet_mode.sh off      # Tablet-Modus
~/balonixOS/scripts/desktop_apps/tablet_mode.sh status   # tablet | maus
```

Der Wechsel läuft **ohne Root-Rechte** und ohne System-Rebuild (input-Gruppe +
`/dev/uinput`).

### Maus-Modus: relative Bewegung

Im **Maus-Modus** bewegt der Stift den Zeiger **relativ** — wie eine echte Maus.
Es gibt keine Monitor-Zuordnung und kein Strecken: Der Zeiger wandert einfach in
die Richtung, in die du den Stift bewegst, und erreicht dadurch alle Monitore.

Die Geschwindigkeit wird in **Pixel pro Millimeter** Stiftbewegung angegeben
(Standard: 40). Einstellbar in den Balonix Settings unter *Maus, Touchpad, Tablet & Tastatur → Grafiktablett & Stift* bzw. über `~/balonix-personal/settings/tablet_mouse.json` (bzw. `$XDG_CONFIG_HOME`):

```json
{
  "speed": 40,
  "scroll_step": 300,
  "scroll_invert": false,
  "upper_button": "scroll"
}
```

Im **Tablet-Modus** bleibt alles absolut: Dort gilt `map-to-output` aus
`~/balonix-personal/settings/input.kdl`, und Niri übernimmt die Positionierung.

### Stift-Tasten im Maus-Modus

| Taste | Funktion |
|---|---|
| Stiftspitze | Linksklick |
| Untere Stift-Taste | Rechtsklick |
| Obere Stift-Taste (halten) | Scrollen — Stift nach oben/unten bewegen |

**Scrollen:** Obere Stift-Taste gedrückt halten und den Stift bewegen. Der
Cursor bleibt dabei stehen, stattdessen wird gescrollt (vertikal und
horizontal). Eine Raste entspricht standardmäßig 300 Tablet-Einheiten
(≈ 3 mm).

Einstellbar in der Settings App (Schreibweise: `settings/tablet_mouse.json`)
oder per Umgebungsvariable:

| Einstellung | JSON-Schlüssel | Env-Variable | Standard |
|---|---|---|---|
| Raste | `scroll_step` | `BALONIX_TABLET_SCROLL_STEP` | `300` |
| Richtung | `scroll_invert` | `BALONIX_TABLET_SCROLL_INVERT` | `false` |
| Obere Taste | `upper_button` | `BALONIX_TABLET_UPPER_BUTTON` | `scroll` |

`upper_button` akzeptiert `scroll`, `middle`, `right` oder `none`.

Die Scroll-Richtung folgt dem `natural-scroll`-Verhalten deiner Maus: Stift nach
unten bewegt den Inhalt nach unten (wie beim Touchpad).

Im **Tablet-Modus** ist die obere Taste frei — dort navigierst du mit der
Anwendung selbst (z. B. Krita-Leinwand).

### Technischer Hintergrund

[`tablet_mouse_bridge.py`](../../scripts/desktop_apps/tablet_mouse_bridge.py)

greift das Tablet-Event-Gerät exklusiv (`EVIOCGRAB`), damit keine
Doppel-Eingaben entstehen, und gibt die Stift-Eingaben über `/dev/uinput` als
absolutes Zeigegerät aus. Die Koordinaten werden auf den in `~/balonix-personal/settings/input.kdl`
konfigurierten Monitor umgerechnet, damit sich der Stift genauso anfühlt wie im
Tablet-Modus. Das Skript nutzt ausschließlich die Python-Standardbibliothek.

---

## 6. Test & Fehlersuche

```bash
# Sind die Kernel-Treiber geladen?
lsmod | grep -E "wacom|uclogic"

# Sind die Module im Kernel vorhanden?
modinfo wacom
modinfo hid-uclogic

# Welche Ausgänge gibt es?
niri msg outputs

# Geräte-Details (benötigt root)
sudo libinput list-devices

# udev-Erkennung prüfen
udevadm info --query=property --name=/dev/input/by-id/<dein-tablet>
```

Nach Änderungen an Level-2-Dateien:

```bash
nix flake update balonix --flake ~/balonix-personal
sudo nixos-rebuild test --flake ~/balonix-personal#desktop
# Wenn alles läuft:
sudo nixos-rebuild switch --flake ~/balonix-personal#desktop
```

Ein **Reboot** ist empfehlenswert, damit der Kernel-Treiber sauber lädt und ein eventuell vorher aktiver OTD-Daemon vollständig verschwindet.
