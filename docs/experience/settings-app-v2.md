# BalonixOS Settings 2.0 — Konzept & Architektur

> **Status:** Produktiv umgesetzt (`experience/settings/`, abgelöst und verifiziert — November 2026)
> **Ebene:** Level 3 — Experience (`experience/settings/`)
> **Erstellt:** 06.11.2026 (Aktualisiert: November 2026)
> **Stack (entschieden):** Python 3 + PyGObject + **GTK 4.22** + **Libadwaita 1.9** — GNOME-Stack, Balonix-Design
> **Nicht Teil dieses Projekts:** die AGS-Shell (`configs/astal/`) bleibt eigenständig. Shell ist Shell, Settings ist Settings.
> **Ersetzt:** die frühere Settings-1.0-App (`experience/balonix-settings/`, entfernt)
> **Maßstab:** Mediengestalter-Perspektive — Typografie, Raster, Abstände, Hierarchie vor Feature-Liste

---

## Umsetzungsstand (06.11.2026)

**Fertig und verifiziert** — `experience/settings/` (17 Dateien, eigenständige GTK4/Libadwaita-App, App-ID `org.balonix.Settings2`):

| Bereich | Stand |
| :--- | :--- |
| Routen | 11/11 live: Start · Erscheinungsbild · Desktop & Fenster · Bildschirme & Eingabe · Klang · Netzwerk & Geräte · Apps & Pakete · Balo KI · Datenschutz & Sicherheit · System & Updates · Sprache & Region |
| Backend | unverändert `settings_backend.py` (101 Actions, 20 Domains); Aktionen liefern den neuen Vollstatus zurück → kein Nachladen |
| Designsystem | `tokens.py` (4er-Raster, Typo-Leiter, Zeilenhöhen, Breakpoints) + Komponenten-Kit mit 9 Zeilenarten |
| Zweisprachig | 318 Keys, `en`/`de`, Gate `scripts/check_i18n.py` grün |
| Responsive | `Adw.Breakpoint` (< 760 sp klappt Sidebar), `FlowBox`-Spalten 1/2/3, `Adw.Clamp` 1000 px |
| Live-Theme | `FileMonitor` auf Matugen `gtk-4.css`; `Adw.StyleManager` folgt `theme.mode` |
| Kompatibilität | CLI `--page=` / Positional / `BALONIX_SETTINGS_PAGE`, Legacy-Aliase (`niri`, `input`, `display`, `printers`, `vpn`, `notifications`, `shortcuts`, `hardware`) |

**Bewusste Abweichung vom ursprünglichen Entwurf:** Die geplanten „Unterseiten“ je Kategorie sind als **Sektionen** einer Seite umgesetzt. Das hält die Regel „keine dritte Navigationsebene“ ein — Sidebar → Seite → Sektion — und macht beim Scrollen den Zusammenhang sichtbar.

**Umgesetzter Rebuild- & Paritätsstand:**
1. Update- & Rollback-Buttons (Takt 3 „Übernehmen“) nutzen jetzt produktiv die Polkit-Units `balonix-rebuild.service` und `balonix-rollback.service` (`system/security/rebuild.nix`, `runuser` + `flock` + Zwei-Repo-Support).
2. Migration abgeschlossen: `system/niri/desktop-tools.nix` paketiert `experience/settings` mit zwei Binärnamen (`balonix-settings2` und `balonix-settings`); die alte App wurde entfernt.
3. Katalog- & i18n-Parität wird automatisch durch `scripts/check_catalog.py` (126 Katalog-Aktionen), `scripts/audit_settings.py` und `scripts/check_i18n.py` (589 Schlüssel) im Gate geprüft.
4. Feinschliff nach Sichtprüfung: Zeilen-Geometrie bei sehr langen deutschen Labels, Slider-Optik.

Prüfstand 07.11.2026 (nachgemessen, nicht geschätzt):

- **11/11 Seiten bauen fehlerfrei** gegen den echten Backend-Status (20 Domains, 33 KB) — `pages.load()` für jede Kategorie, keine Fehlerseite, 138–402 Widgets je Seite.
- **i18n-Rauschen beseitigt:** Die Heuristik „enthält einen Punkt ⇒ Schlüssel“ hielt Dateinamen für Keys (`gemma2-2b-q4.gguf`, `nordvpn-creds.age`) und schrieb `MISSING KEY` für jede Anzeige — echte Lücken waren darin nicht mehr zu finden. Neue Regel in `_looks_like_key()`: punktgetrennte Bezeichner aus Buchstaben/Ziffern/Unterstrichen; der Bindestrich trennt Werte von Schlüsseln. Alle 318 Schlüssel bestehen die Regel.
- **57 von 59 Katalog-Aktionen** sind in der Oberfläche verdrahtet. Ohne Oberfläche: `audio_set_volume`, `display_set_brightness` — beide laufen als Live-Regler (Tasten/OSD), nicht als Seitenzeile.
- Nebenbefund, **nicht** App-Fehler: `~/.config/gtk-4.0/settings.ini` setzt `gtk-application-prefer-dark-theme=1`; Libadwaita ignoriert das und warnt im Log. Die App setzt `Adw.ColorScheme` korrekt selbst.

---

## 0. Kurzfassung der Entscheidungen

| Frage | Entscheidung | Begründung |
| :--- | :--- | :--- |
| **Stack** | Python 3 + GTK 4.22 + Libadwaita 1.9, eigenständige GTK-App | GNOME-Basis ist in Balonix schon überall (Niri-Integration, GTK-Theming, `.desktop`-Standards). Die Shell bleibt AGS — getrennte Prozesse = getrennte Risiken. |
| **Warum kein AGS** | Shell-Instanz wird **nicht** angefasst | Ein Settings-Fenster in der Shell hieße: Shell-Neustart reißt das Fenster mit, jede Settings-Änderung kann die Shell brechen. Stabilität vor Bequemlichkeit. |
| **Backend** | `scripts/desktop_apps/settings_backend.py` bleibt unverändert (JSON-CLI) | 20 Domains, 101 Actions, 89–209 ms gemessen. Kanonische Action-API. Kein Rewrite-Risiko. |
| **Designsystem** | `tokens.py` (Code) + `style.css` nur für Farben/Typo/Zustände | GTK4-CSS kennt **kein** Grid, kein `gap`, keine Variablen (verifiziert, siehe §5.1). Zahlen müssen im Code liegen. |
| **Navigation** | 1 Sidebar: 4 Bereiche, 9 Kategorien, Unterseiten; **Startseite** als Einstieg | Aufgaben-orientiert statt technisch. Legacy-Routen bleiben per Alias gültig. |
| **Responsive** | `Adw.Breakpoint` + `Adw.NavigationSplitView` (nativ) | Kein nachträglicher Modus-Umschalter: Libadwaita faltet Sidebar und Spalten selbst. |
| **Sprachen** | `en` (kanonisch) + `de`, JSON-Kataloge + Parity-Gate | Nur zwei Sprachen, aber 100 % Abdeckung erzwungen durch einen Prüfskript-Gate. |
| **Update-Flow** | Voller Flow: Prüfen → Build-Vorschau → Freigabe | Setzt Polkit-Action `org.balonix.rebuild` voraus (AI-Harness Paket 3) — bewusst als Abhängigkeit eingeplant. |
| **Migration** | Parallelbetrieb bis Parität, dann alter Ordner raus | Kein Big-Bang. Deep-Links (`--page=`) bleiben durchgehend funktionsfähig. |
| **Kompatibilität** | Binärname `balonix-settings`, App-ID `org.balonix.Settings`, CLI-Vertrag bleiben | 8 externe Aufrufer (RadialMenu, `audio.ts`, `privacy.ts`, Session-Restore, DDC-Slider, ClickClick, UAC-Dialog, Keybind). |

---

## 1. Ist-Zustand — warum es sich wie „Pflasterstein“ anfühlt

Gemessen am 06.11.2026:

| Kennzahl | Wert |
| :--- | :--- |
| Seiten | 17 Python-Module |
| Code | ~6.000 LOC (davon `main.py` 1.153 Zeilen) |
| Navigationsmodelle | **3 parallel** (Sidebar-Liste, Subpage-Pill-Leiste, Overview-Grid) |
| Layout-Modi | 2 (`list` / `grid`, per Breakpoint hart umgeschaltet) |
| Status-Polling | alle 3 s, danach vollständiger UI-Aufbau |
| Layout-CSS | als String im Python-Code (`ZERO_BORDER_CSS`) |
| Theme-Reaktion | **keine** — Matugen-Wechsel braucht App-Neustart |

**Wichtig für die Diagnose:** Die alte App nutzt Libadwaita *schon*. Das Toolkit war nie das Problem. Fünf echte Ursachen:

1. **Kein Designsystem.** Jede Seite setzt eigene Zahlen: `margin_top=12`, `14`, `18`, `10`, `22`, `3`, `2` — quer durch `main.py` und `subpage_view.py`. Ohne Skala kein Rhythmus.
2. **Drei Navigationsebenen, die dasselbe zeigen.** Sidebar-Unterpunkte, Pill-Leiste und Overview-Karten sind drei Darstellungen derselben Information, bidirektional synchron gehalten.
3. **Zweisprachige Strings inline.** `tr("Open", "Öffnen")` — jeder Text lebt doppelt im Quellcode, über 17 Dateien verteilt. Textpflege strukturell unmöglich.
4. **UI als Imperativcode.** `Gtk.Box.append(...)` Zeile für Zeile: kein wiederverwendbares Zeilenmuster.
5. **Kein Live-Theme.** Obwohl Matugen die Palette bei jedem Hintergrundwechsel neu schreibt, lädt die App sie nur beim Start.

> Die App ist organisch gewachsen, nicht schlecht gebaut. Deshalb: neues Fundament, gleiche Sprache, gleiches Toolkit.

---

## 2. Zielbild

> **Eine Settings-App, die sich wie ein Teil von BalonixOS anfühlt: eine Startseite, die den Systemzustand erzählt; ein Menü, das nach Aufgaben gruppiert; ein Raster, das atmet; und ein Baukasten, in dem eine neue Einstellung drei Zeilen kostet.**

Sechs Designprinzipien:

1. **Fläche statt Linie** — Zustände über Helligkeit und Akzentfarbe, nie über Rahmen.
2. **Ein Raster** — 4-px-Basis, 8-px-Rhythmus. Alle Abstände kommen aus `tokens.py`.
3. **Eine Hierarchie** — Display → Headline → Title → Body → Caption. Nie zwei Ebenen mit gleicher Größe.
4. **Ruhe durch Rhythmus** — gleiche Zeilenhöhen (56/72/88), gleicher Innenabstand (0 20), gleiche Icongröße (20).
5. **Sofortigkeit** — kein Lade-Zustand beim Öffnen, keine 3-Sekunden-Sprünge, Suche in Millisekunden.
6. **Ein Weg zur Einstellung** — Suche findet jede Zeile; jede Statuskachel verlinkt in ihre Seite.

---

## 3. Technische Architektur

```
┌────────────────────────────────────────────────────────────────┐
│  GTK-App "org.balonix.Settings"   (eigener Prozess, Python)    │
│                                                                │
│  main.py      Adw.Application · CLI (--page, --connect)         │
│    │                                                           │
│    ├── window.py    Adw.NavigationSplitView + Breakpoints       │
│    ├── tokens.py    Abstände · Typo · Raster · Breakpoints      │
│    ├── theme.py     gtk-4.css + style.css → CssProvider         │
│    │                + Gio.FileMonitor (Live-Theme)              │
│    ├── i18n/        en.json | de.json  (Parity-Gate)            │
│    ├── widgets/     Zeilen-Fabrik: Spec → Adw-Widget             │
│    ├── pages/       ein Modul pro Kategorie                     │
│    ├── router.py    Route ↔ (Kategorie, Unterseite) + Aliase    │
│    └── backend.py   subprocess → JSON · Cache · Aktionen        │
└───────────────┬────────────────────────────────────────────────┘
                │  JSON über stdout (kein Socket, kein Daemon)
                ▼
   scripts/desktop_apps/settings_backend.py        (bleibt!)
     status            → 20 Domains
     query <domain>    → ein Domain-Objekt
     action <name> …   → Mutation
                │
                ▼
   settings/*.kdl · settings/personal.nix · NixOS-Runtime
                │
                ▼
   Ledger (Git-Diff) → Rollback über bestehende Action
```

**Prozess- und Theme-Modell (wichtig):**

Matugen schreibt `~/.config/matugen/generated/gtk-4.css` und verlinkt zusätzlich `~/.config/gtk-4.0/gtk.css` dorthin. Das heißt: **beim Start** hat jede GTK4-App automatisch die richtige Palette. Für **Live-Wechsel** (Hintergrund ändern → Farben sofort) lädt die App die Datei zusätzlich selbst:

```python
# theme.py (Kernidee)
provider = Gtk.CssProvider()
provider.load_from_data((matugen_css + app_css).encode(), -1)
Gtk.StyleContext.add_provider_for_display(display, provider, Gtk.STYLE_PROVIDER_PRIORITY_USER)

mon = Gio.File.new_for_path(MATUGEN_CSS).monitor_file(Gio.FileMonitorFlags.NONE, None)
mon.connect("changed", lambda *_: GLib.timeout_add(80, reload_theme))   # debounced
```

Damit ist der visuelle Zustand identisch mit der Shell, ohne dass die Shell-Komponenten angefasst werden.

**Interaktionsmodell (kein Polling-Rebuild):**
- Beim Öffnen: **ein** `status`-Aufruf (~90 ms), im Hintergrund-Thread, bevor das Fenster gemappt wird.
- Pro Seitenwechsel: `query <domain>`, nur beim ersten Betreten (Cache 5 s TTL).
- Nach jeder Aktion: optimistisches UI-Update + gezielter Nachlauf **nur** des betroffenen Domain.
- Kein `_build_ui()`-Rundumschlag bei Statusänderungen. Sprachwechsel baut nur den Inhaltsbereich neu auf (§8).

---

## 4. Informationsarchitektur

**9 Kategorien in 4 Bereichen** (statt 16 flache Einträge). Gruppierung nach Nutzerabsicht, nicht nach Technik.

| Bereich | Kategorie (Route-ID) | Unterseiten | Backend-Domains |
| :--- | :--- | :--- | :--- |
| — | **Start** (`home`) | — | alle (nur lesend) |
| **Persönlich** | **Erscheinungsbild** (`appearance`) | Farbe & Modus · Hintergrund · Typografie · Cursor & Icons · Effekte | `theme` |
| | **Desktop & Fenster** (`desktop`) | Layout & Abstände · Fensterregeln · Leiste & Shell · Benachrichtigungen & Fokus · Tastenkürzel | `niriLayout`, `dnd` |
| | **Bildschirme & Eingabe** (`devices`) | Monitore · Nachtlicht & Skalierung · Maus · Touchpad · Grafiktablett · Tastatur | `display`, `input` |
| | **Klang** (`audio`) | Ausgabe · Eingabe · Surround & HRTF · Latenz · ClickClick | `audio` |
| **Verbinden** | **Netzwerk & Geräte** (`network`) | WLAN · Bluetooth · VPN & Fernzugriff · Drucker | `wifi`, `bluetooth`, `vpnRemote`, `printers` |
| **Software** | **Apps & Pakete** (`apps`) | Standard-Apps · Nix-Pakete · Flatpak | `applications` |
| | **Balo KI** (`ai`) | Persona · Modelle · Wissensindex · MCP-Server · Talente · Kalender & Notizen | `ai`, `dnd` |
| **System** | **Datenschutz & Sicherheit** (`privacy`) | Berechtigungen · Firewall · Secrets · LUKS & Sandbox | `privacy` |
| | **System & Updates** (`system`) | Über · Updates · Generationen · Hardware & Energie · Speicher · Sitzung | `nixos`, `osIdentity`, `hardware`, `storage`, `sessionRestore`, `ledger` |
| | **Sprache & Region** (`region`) | Sprache · Region · Uhrzeit · Barrierefreiheit | `locale` |

**Regeln, die die Kategorien „sinnvoll“ machen:**

- **Kein Eintrag ohne eigenes Ziel.** VPN und Drucker sind Unterseiten von „Netzwerk & Geräte“ — keine eigenen Lebensbereiche.
- **Hardware ist kein Menüpunkt.** GPU/CPU/Speicher sind *Anzeigen* in „System & Updates“ und Kacheln auf der Startseite — keine Einstellungen.
- **Bei Überschneidung gewinnt die Nutzerabsicht.** (Nachtlicht liegt bei Bildschirmen, obwohl es technisch `display` *und* Theme berührt.)
- **Legacy-Routen bleiben gültig.** `niri`, `notifications`, `shortcuts`, `input`, `display`, `printers`, `vpn`, `hardware` werden per Alias aufgelöst — die 8 externen Aufrufer brechen nicht.

---

## 5. Designsystem

### 5.1 Die gemessene Toolkit-Realität

Empirisch gegen GTK 4.22.4 geprüft (`Gtk.CssProvider` Parser-Fehler):

| CSS-Feature | Ergebnis | Konsequenz für Balonix |
| :--- | :--- | :--- |
| `display: grid` | **FAIL** — „No property named display“ | Raster über `Gtk.Grid` / `Gtk.FlowBox` |
| `gap` | **FAIL** — „No property named gap“ | Abstände über `spacing`/`row-spacing` + Tokens |
| `-gtk-line-clamp` | **FAIL** | Umbruch/Clamp über `Gtk.Label.set_lines(2)` |
| `var(--x)` | parst **ohne Fehler**, wird aber nicht aufgelöst | **Gefährlich:** stiller Fallback auf Defaults → Tokens gehören in den Code |
| `@define-color` | **OK** | Farb-Aliase dürfen in `style.css` leben |
| `letter-spacing` | **OK** | Eyebrow-Tracking möglich |
| `box-shadow: inset` | **OK** | Fokusring ohne `border` |
| `transition` | **OK** | 120 ms Hover/Press |
| `min-height`, `text-transform`, `font-feature-settings` | **OK** | Zeilenhöhen, Eyebrow-Versalien, Tabellenziffern |

**Daraus folgt:** Tokens sind Code, nicht Stylesheet. Das ist der Grund, warum die alte App keine Konsistenz halten konnte — Abstände lagen verstreut in Python-Aufrufen.

```python
# experience/settings/tokens.py
SPACE = {"xs": 4, "sm": 8, "md": 12, "lg": 16, "xl": 24, "xxl": 32, "xxxl": 48, "huge": 64}
RADIUS = {"chip": 8, "control": 12, "card": 16, "panel": 20, "sheet": 24}
LAYOUT = {
    "window_min": (640, 560), "window_default": (1120, 760),
    "sidebar": 264, "sidebar_rail": 76,
    "content_max": 1000, "form_max": 720,
    "card_min": 240, "gutter": 16, "page_pad": 32,
    "row_single": 56, "row_double": 72, "row_slider": 88,
}
BREAKPOINTS = {
    "compact": "max-width: 760sp",     # Sidebar faltet zu, 1 Spalte
    "medium":  "max-width: 1080sp",    # Rail-Sidebar, 2 Spalten
}
TYPE = {
    "display":  {"size": 32, "line": 38, "weight": 600},
    "headline": {"size": 24, "line": 30, "weight": 600},
    "title":    {"size": 18, "line": 24, "weight": 600},
    "item":     {"size": 15, "line": 20, "weight": 500},
    "body":     {"size": 14, "line": 20, "weight": 400},
    "label":    {"size": 13, "line": 18, "weight": 500},
    "caption":  {"size": 12, "line": 16, "weight": 400},
    "eyebrow":  {"size": 11, "line": 14, "weight": 600, "tracking": 0.04},
}
```

### 5.2 Abstände — 4er-Basis

| Token | px | Verwendung |
| :--- | ---: | :--- |
| `xs` | 4 | Icon→Text in Chips, Badge-Innenabstand |
| `sm` | 8 | Steuerelemente untereinander, Icon zu Label |
| `md` | 12 | Zeilen-Innenabstand vertikal, Karten-Gap kompakt |
| `lg` | 16 | Standard-Innenabstand Zeile/Karte, Karten-Gap |
| `xl` | 24 | Sektion zu Sektion, Karten-Innenabstand groß |
| `xxl` | 32 | Seiten-Innenabstand horizontal |
| `xxxl` | 48 | Header zu erster Sektion |
| `huge` | 64 | nur Startseite (Hero-Atemraum) |

**Vertikaler Rhythmus:** Sektionstitel → 8 px → Beschreibung → 12 px → Karte. Zwischen Karten 16 px, zwischen Sektionen 24 px. Kein Abstand ohne Token.

### 5.3 Typografie

Schrift: **Geist** (UI) / **GeistMono** (Werte, Gerätepfade, Diff). Alle Größen × `fontScale` (Barrierefreiheit „großer Text“ aus `locale`).

| Ebene | px / LH | Gewicht | Verwendung | Umsetzung |
| :--- | :--- | ---: | :--- | :--- |
| Display | 32 / 38 | 600 | Startseiten-Begrüßung | `.b-display` (eigene Klasse) |
| Headline | 24 / 30 | 600 | Seitentitel | `.b-headline` (eigene Klasse) |
| Title | 18 / 24 | 600 | Sektionstitel | `Adw.PreferencesGroup`-Titel / `.b-title` |
| Item | 15 / 20 | 500 | Karten- und Zeilentitel | Adw-Row `title` (Standard) |
| Body | 14 / 20 | 400 | Fließtext | `body` |
| Label | 13 / 18 | 500 | Steuerelement-Beschriftung | `caption-heading` / eigene Klasse |
| Caption | 12 / 16 | 400 | Metadaten, Hilfetexte | `caption` + `dim-label` |
| Eyebrow | 11 / 14 | 600 +.04em | Bereichs-Überschrift Sidebar | `.b-eyebrow` |

**Prinzip:** Innerhalb von Zeilen benutze ich **Libadwaitas eigene Klassen** (damit sich die App wie jede andere GNOME-App verhält und Barrierefreiheit/Skalierung geschenkt bekommt). Nur die **drei Balonix-Ebenen** (Display, Headline, Eyebrow) definiere ich selbst — das ist die sichtbare Marken-Hierarchie.

**Hierarchie-Regel:** Pro Bildschirm maximal **eine** Headline. Sektionstitel sind Title, niemals Headline. Keine Größe wird „zur Betonung“ übersprungen.

**Deutsch ist ~30 % länger.** Zeilen: `set_lines(2)` + Ellipsis (per Widget-Property, nicht per CSS — siehe §5.1). Steuerelemente: Mindestbreite 160 px, damit „Automatisch (empfohlen)“ nicht umbricht.

### 5.4 Formen

- **Kapsel-Regel:** `radius = height / 2` für interaktive Leisten/Chips/Buttons (36 px → 18 px).
- **Karten:** 16 px, **Panels/Sheets:** 20–24 px. Keine spitzen Ecken.
- **Verschachtelung:** innen immer kleinerer Radius als außen (card 16 → control 12 → chip 8).

### 5.5 Farbe

Ausschließlich Matugen-Tokens, **keine Hex-Werte** in der App-CSS:

```css
/* experience/settings/style.css */
@define-color s_surface         @window_bg_color;
@define-color s_surface_raised  shade(@window_bg_color, 1.18);
@define-color s_surface_hover   shade(@window_bg_color, 1.30);
@define-color s_on_surface      @window_fg_color;
@define-color s_on_surface_dim  alpha(@window_fg_color, 0.64);
@define-color s_primary         @accent_color;
@define-color s_on_primary      @accent_fg_color;
@define-color s_primary_soft    alpha(@accent_color, 0.16);
@define-color s_danger          @error_color;
@define-color s_danger_soft     alpha(@error_color, 0.18);
```

`@error_color` kommt aus Libadwaita (nicht aus Matugen) — deshalb ist Rot theme-stabil und muss nicht abgeleitet werden.

### 5.6 Zustände ohne Rahmen

| Zustand | Darstellung |
| :--- | :--- |
| Ruhe | `s_surface_raised`, Radius nach Höhe |
| Hover | `s_surface_hover` (Fläche heller, 120 ms) |
| Aktiv / gewählt | `s_primary` + `s_on_primary` (Text invertiert) |
| Tastatur-Fokus | `s_primary_soft` Fläche + `box-shadow: inset 0 0 0 2px @s_primary` (kein `border`) |
| Deaktiviert | 45 % Deckkraft, keine Interaktion |
| Zerstörend | `s_danger_soft` Fläche, `s_danger` Text — erst nach `Adw.AlertDialog`-Bestätigung |

### 5.7 Raster & Responsive

Kein CSS-Grid — ein **Rastervertrag**, umgesetzt mit Libadwaita-Mitteln:

| Fensterbreite | Modus | Sidebar | Inhalt | Karten/Zeile |
| :--- | :--- | :--- | :--- | ---: |
| < 760 sp | `compact` | `collapsed` (Zurück-Pfeil im Header) | 100 %, Pad 16 | 1 |
| 760–1080 sp | `medium` | Rail 76 px (nur Icons + Tooltip) | 100 %, Pad 24 | 2 |
| 1080–1440 sp | `expanded` | 264 px, Labels sichtbar | `Adw.Clamp` max 1000, Pad 32 | 3 |
| ≥ 1440 sp | `wide` | 264 px | `Adw.Clamp` max 1000 | 4 (nur Startseite) |

**Umsetzung (nativ, kein Eigenbau):**
- `Adw.NavigationSplitView` faltet Sidebar ↔ Inhalt selbst (`collapsed`).
- `Adw.Breakpoint` mit `Adw.BreakpointCondition.parse("max-width: 760sp")` setzt zusätzlich Inhalts-Padding und Spaltenzahl.
- Spaltenzahlen über `Gtk.FlowBox` (`min_children_per_line` / `max_children_per_line`) — echtes, fließendes Umbrechen statt Modus-Umschaltung.
- `Adw.Clamp` begrenzt die Lesebreite (1000 px), Formulare zusätzlich auf 720 px.

**`sp` statt `px`** ist hier kein Detail: Breakpoints in `sp` skalieren mit der Systemschrift. Wer die Schrift vergrößert, bekommt eher die kompakte Ansicht — nicht abgeschnittene Labels.

### 5.8 Zeilen-Geometrie (der wichtigste Vertrag)

```
┌───────────────────────────────────────────────────────────────┐
│ [icon 20]  Titel (Item 15/20)                    [Control]    │  min-height 56
│            Beschreibung (Caption 12/16, dim)     160 px min   │  pad 0 20
└───────────────────────────────────────────────────────────────┘
   gap 16        gap 8                    rechtsbündig, gap 24
```

- Einzeilig: 56 px. Mit Beschreibung: 72 px. Slider-Zeile: 88 px (Wert rechts, Slider darunter volle Breite).
- Icon optional — nur wenn es die Erfassung beschleunigt, nie als Dekoration.
- Gruppierung in Gruppen-Karten: erste Zeile oben 16 px Radius, letzte unten. Trennungen nur als 1 px Fläche in `s_surface_hover` — kein `border`, keine Linie zwischen jeder Zeile.

---

## 6. Komponenten-Kit (dünn, weil Libadwaita viel liefert)

| Komponente | Basis | Geometrie / Varianten |
| :--- | :--- | :--- |
| `SettingsWindow` | `Adw.ApplicationWindow` | 1120×760, min 640×560, Breakpoints, `Adw.ToastOverlay` |
| `Sidebar` | `Adw.NavigationSplitView` + `Gtk.ListBox` | 264 px, Item 40 px, aktiv = Akzentfläche, Bereiche als Eyebrow |
| `PageHeader` | `Adw.HeaderBar` + `Adw.WindowTitle` | Headline + Subline, Aktionen rechts, Zurück bei `compact` |
| `Section` | `Adw.PreferencesGroup` | Titel + Beschreibung, Abstand 24 |
| `Row`-Fabrik | `Adw.ActionRow` / `SwitchRow` / `ComboRow` / `SpinRow` / `ExpanderRow` + `SliderRow` (eigen) | 56/72/88 px, Spec-getrieben |
| `StatCard` | `Gtk.Box` + `.b-card` | 240×112 min, Wert groß (tabular), Label, klickbar |
| `SearchField` | `Gtk.SearchEntry` | global in Sidebar, 36 px |
| `Badge`/`Chip` | `Gtk.Label` + `.pill` | neutral, akzent, warnung |
| `Kbd` | `Gtk.Label` `.mono` + `.pill` | 24 px, Radius 8 |
| `EmptyState` | `Adw.StatusPage` | Icon 48, Titel, Aktion |
| `Confirm` | `Adw.AlertDialog` | destruktiv, Bestätigung nötig |
| `About` | `Adw.AboutDialog` | Version, Lizenz, Issue-URL |

**Regel:** Keine Seite baut eigene Controls. Wenn eine Seite etwas braucht, das es nicht gibt, wird die **Fabrik** erweitert — nicht die Seite.

Die `Row`-Fabrik ist der Kern der Modularität: eine Spec (Dict) beschreibt die Zeile, die Fabrik baut das Adw-Widget, verbindet das Value-Binding und die Action:

| `kind` | Widget | Spec-Felder |
| :--- | :--- | :--- |
| `switch` | `Adw.SwitchRow` | `value`, `action` |
| `select` | `Adw.ComboRow` | `options`, `value`, `action` |
| `slider` | `SliderRow` (ActionRow + `Gtk.Scale`) | `min`, `max`, `step`, `suffix`, `action` |
| `spin` | `Adw.SpinRow` | `min`, `max`, `step`, `action` |
| `button` | `Adw.ActionRow` + Button | `label`, `action`, `style` (`suggested`/`destructive`) |
| `info` | `Adw.ActionRow` | `value` (nur lesen, mono für Pfade) |
| `link` | `Adw.ActionRow` | `label`, `on_click` (Deep-Link in andere Seite) |
| `entry` | `Adw.EntryRow` | `value`, `action` (z. B. Tastenkürzel) |
| `expander` | `Adw.ExpanderRow` | `children` (verschachtelte Rows) |

---

## 7. Modularität — eine Einstellung hinzufügen

**Ein Seitenmodul ist eine Datei.** Kein Kopieren von Boilerplate, keine Registrierung an drei Stellen.

```python
# experience/settings/pages/appearance.py
from ..widgets import Section, switch, select, slider

def sections():
    return [
        Section(
            title="appearance.color.title",
            rows=[
                select("mode", title="appearance.mode.label",
                       options=[("dark", "common.dark"), ("light", "common.light")],
                       value=lambda s: s["theme"]["mode"],
                       action="theme_set_scheme"),

                select("font", title="appearance.font.label",
                       options=lambda s: [(f, f) for f in s["theme"]["availableFonts"]],
                       value=lambda s: s["theme"]["font"],
                       action="theme_set_font"),

                slider("cursor", title="appearance.cursorSize.label",
                       min=16, max=64, step=2, suffix="px",
                       value=lambda s: s["theme"]["cursorSize"],
                       action="theme_set_cursor_size"),
            ],
        ),
    ]
```

**Drei Schritte, um eine Einstellung zu ergänzen:**
1. Eine Zeile in `sections()` schreiben (Spec, kein Widget-Code).
2. Zwei Keys in `i18n/en.json` + `i18n/de.json`.
3. Fertig — Suche, Sidebar-Eintrag, Status-Binding und Fehlerbehandlung greifen automatisch.

**Neue Kategorie:** Datei anlegen + **eine** Zeile in `registry.py`. Der Rest (Sidebar, Suche, Routing, Deep-Link, Alias) ist generisch.

**Was die Modularität erzwingt:**
- Kein Seitenmodul importiert `Gtk` für Layout — nur die Fabrik.
- Kein Seitenmodul kennt Farben oder Abstände — nur Tokens.
- Kein Seitenmodul spawnt Prozesse — nur `action()` / `query()`.

---

## 8. Zweisprachigkeit (en/de)

**Kanonisch ist Englisch**, Deutsch ist die vollständige Übersetzung. Nur diese zwei (fr/es entfallen ersatzlos).

```json
// i18n/en.json
{
  "page.appearance.title": "Appearance",
  "page.appearance.subtitle": "Colors, wallpaper, typography and effects",
  "appearance.mode.label": "Color mode"
}
```

```json
// i18n/de.json
{
  "page.appearance.title": "Erscheinungsbild",
  "page.appearance.subtitle": "Farben, Hintergrund, Typografie und Effekte",
  "appearance.mode.label": "Farbmodus"
}
```

- **Kein stiller Fallback.** `scripts/check_i18n.py` vergleicht beide Kataloge in beide Richtungen (fehlend *und* überzählig), prüft `{placeholder}`-Gleichheit und meldet Längen-Drift. Exit-Code ≠ 0 → Gate in `scripts/gate-check.sh`.
- **Live-Umschaltung** ohne App-Neustart: nur der Inhaltsbereich wird neu aufgebaut (eine zentrale Funktion, nicht 17 Seiten-Hacks). Sidebar, Fenstertitel und laufende Aktionen bleiben stehen.
- **Persistenz** in `~/.config/balonix/locale.json` — dieselbe Datei, die Shell und Balo lesen. Eine Wahrheit, drei Konsumenten.
- **Textregeln:** Satzcase (nicht Title Case) · kein Punkt am Ende von Labels · Buttons im Imperativ („Übernehmen“, „Zurücksetzen“) · Zahlen immer mit Einheit · Platzhalter `{n}` statt Konkatenation.
- **Längenprüfung:** Deutsch darf 30 % länger sein — der Gate warnt ab +45 %, damit niemand versehentlich eine Zeile sprengt.

---

## 9. Startseite (Home)

Die Startseite beantwortet drei Fragen: *Läuft alles? · Gibt es etwas zu tun? · Wo war ich zuletzt?*

| Block | Inhalt | Datenquelle (real vorhanden) |
| :--- | :--- | :--- |
| **Hero** | Begrüßung nach Tageszeit, `BalonixOS · Gen 294 · <Kernel>` | `osIdentity`, `nixos.generation` |
| **Update-Karte** | Zustand (aktuell / Update verfügbar / Änderungen offen) + „Prüfen“ + „Neu bauen“ | `nixos`, `ledger` + **neu**: `update_check` (§12 R6) |
| **Status-Kacheln** | CPU-Temp/Power, GPU-Temp/Auslastung, Lautstärke, WLAN-SSID, Bluetooth-Gerät, freier Speicher | `hardware`, `audio`, `wifi`, `bluetooth`, `storage` |
| **Zuletzt geändert** | Geänderte Dateien, „Verwerfen“ | `ledger.changedFiles`, Action `ledger_rollback` |
| **Schnellzugriff** | Dark/Light, DND, Surround, Nachtlicht — je ein Toggle | `theme`, `dnd`, `audio`, `display` |
| **Alle Bereiche** | 3×3-Kachelraster: Icon, Name, Kurzzeile | statisch aus `registry.py` |

**Kachel = Shortcut.** Jede Status-Kachel springt beim Klick in ihre Detailseite. Status ohne Ziel wird nicht angezeigt.

**Update-Flow (bewusst dreistufig, weil Rechte im Spiel sind):**

1. **Prüfen** (lesend, kein Rebuild): `git fetch` im Repo → Commits hinter `origin`, `flake.lock`-Alter, offene Ledger-Änderungen.
2. **Build-Vorschau**: `nixos-rebuild build` in der Harness-Sandbox (kein Switch, kein Bootloader) → Ergebnis: Paket-Diff, Store-Größe, Fehlerausgabe. Erst wenn das grün ist, wird „Übernehmen“ aktiv.
3. **Freigabe**: Polkit-Units `balonix-rebuild.service` und `balonix-rollback.service` (`system/security/rebuild.nix`) → `nixos-rebuild switch --flake "$BUILD_REAL#desktop"`.

---

## 10. Performance- & Interaktionsziele

| Ziel | Wert | Messung |
| :--- | :--- | :--- |
| Fenster sichtbar | < 250 ms | App-Start → map |
| Erste gefüllte Startseite | < 400 ms | inkl. `status` (89–209 ms gemessen) |
| Seitenwechsel | < 80 ms (gecacht), < 250 ms (kalt) | `query <domain>` |
| Suche | < 16 ms pro Tastendruck | In-Memory-Index |
| Hover/Press | 120 ms ease-out | CSS-Transition |
| Theme-Wechsel | ohne Neustart | `FileMonitor` auf `gtk-4.css` |

---

## 11. Migration & Entfernung der alten App

**Phase A — Parallelbetrieb:** neue App als `balonix-settings2` mit App-ID `org.balonix.Settings2` (kein ID-Konflikt mit der installierten alten App). Gleicher CLI-Vertrag. Der Keybind zeigt weiter auf die alte App.

**Phase B — Umschaltung:** Binärname `balonix-settings` + App-ID `org.balonix.Settings` wandern auf die neue App; alte Datei eine Woche als `balonix-settings-legacy`.

**Phase C — Entfernung (Checkliste, alles nachweisbar):**

| Ort | Aktion (✅ Abgeschlossen) |
| :--- | :--- |
| Legacy Settings 1.0 | Verzeichnis entfernt |
| `system/niri/desktop-tools.nix:30` | `callPackage ../../experience/settings {}` |
| `~/balonix-personal/settings/keybinds.kdl` | `balonix-settings` (Vertrag) |
| `configs/astal/service/audio.ts` | `balonix-settings audio` |
| `configs/astal/service/privacy.ts` | `BALONIX_SETTINGS_PAGE=privacy` |
| `configs/astal/widget/RadialMenu.tsx` | unverändert |
| `scripts/desktop_apps/balonix_session_restore.py` | App-ID-Mapping (`org.balonix.Settings2`) |
| `scripts/desktop_apps/balonix_event_daemon.py` | `launch_settings()` auf `balonix-settings` |
| `scripts/clickclick/clickclick.sh`, `balonix_uac_dialog.py` | Wrapper-Pfad auf Settings 2.0 |
| `docs/INDEX.md` | Doku aktualisiert |
| `experience/settings/assets/niri-symbolic.svg` | Icon übernommen |

---

## 12. Risiken & offene Punkte

| # | Risiko | Warum kritisch | Gegenmaßnahme |
| :--- | :--- | :--- | :--- |
| **R1** | GTK4-CSS-Fallen (`var()`, `gap`, Grid) | Werte fallen **still** auf Default zurück → inkonsistentes Bild ohne Fehlermeldung | Verifiziert und dokumentiert (§5.1); Tokens nur aus `tokens.py`; Dev-Schalter `GTK_DEBUG=interactive` |
| **R2** | Backend-Pfad `~/balonixOS/...` (Dev) vs. Store | Auf fremden Rechnern existiert der Repo-Pfad nicht | Backend ins Paket installieren, `BALONIX_REPO` bevorzugen (wie `pkgs/balonix-shell`) |
| **R3** | Update-Flow braucht Polkit-Berechtigung | „Aktualisieren“ ohne Rechte wäre ein Fake-Button | Über `balonix-rebuild.service` + `balonix-rollback.service` (`system/security/rebuild.nix`) gelöst |
| **R4** | Fenster-Optik in Niri (Blur/Rundung) | Ohne Window-Rule eckiger Kasten im Designer-Look | `configs/niri/source/window-rules.kdl` Window-Rule für `org.balonix.Settings2` (`corner-radius 18` per G11) |
| **R5** | Sprachwechsel-Rebuild | Falsch gemacht flackert das Fenster / verliert Scrollposition | Zentraler Rebuild nur des Inhaltsbereichs + Scrollposition wiederherstellen |
| **R6** | Kein `update_check` im Backend vorhanden | Startseite braucht „Update verfügbar“ | Neue Query `update_check` (git fetch + flake.lock-Alter) — rein lesend, Level 3 |
| **R7** | 101 Actions = 101 Fehlerquellen | Falsche Argumenttypen fallen erst zur Laufzeit auf | `ACTIONS`-Tabelle (Name → Arg-Typen) + Dev-Overlay, das unbekannte Antworten laut macht |
| **R8** | Design-Drift zur Shell | Zwei Designsysteme, die auseinanderlaufen | Tokens als Kopie der Shell-Werte, dokumentiert; Abgleich bei Shell-Änderungen |

---

## 13. Phasenplan mit Abnahmekriterien

| Phase | Inhalt | Abnahme (messbar) |
| :--- | :--- | :--- |
| **P0 — Spike** (~1 h) | Fenster + Matugen-Live-Theme + `status`-Fetch + Breakpoints + eine Test-Seite | Fenster < 400 ms, Theme wechselt live ohne Neustart, `status`-Werte sichtbar, 4 Breiten korrekt |
| **P1 — Fundament** | `tokens.py`, `theme.py`, i18n + Gate, Zeilen-Fabrik, Shell + Routing + Suche, **Startseite** | Startseite komplett; Suche findet alle Kategorien; Sprachwechsel ohne Neustart; Gate grün |
| **P2 — Referenzseiten** | Erscheinungsbild, Klang, Bildschirme & Eingabe, Netzwerk & Geräte | 1:1-Parität zu den alten Seiten; Deep-Links geprüft |
| **P3 — Vervollständigung** | Desktop & Fenster, Apps, Balo KI, Datenschutz, System, Sprache | 101 Actions abgedeckt oder bewusst als „nicht GUI-fähig“ dokumentiert |
| **P4 — Ablösung** | Paket, App-ID, Keybind, Cleanup-Checkliste, Doku | Alte App entfernt, `gate-check.sh` grün, `nix flake check` grün, Log im externen Logbuch |

**Reihenfolge-Begründung:** Erst das Fundament (Tokens + Fabrik), dann *vier* Seiten als Beweis, dass es trägt — erst danach die Masse. Sonst entsteht wieder Pflasterstein, nur in neuen Dateien.

---

## 14. Ziel-Dateibaum

```
experience/settings/
├── main.py                  # Adw.Application, CLI (--page/--connect), Instanz-Handling
├── window.py                # NavigationSplitView, Breakpoints, Sidebar, Suche, Toasts
├── theme.py                 # Matugen gtk-4.css + style.css → CssProvider + FileMonitor
├── tokens.py                # Abstände, Typo, Raster, Breakpoints   ← einzige Zahlenquelle
├── backend.py               # subprocess → JSON, Cache (5 s), Aktionen, Fehler
├── router.py                # Route ↔ (Kategorie, Unterseite) + Legacy-Aliase
├── registry.py              # Kategorien & Bereiche (eine Zeile pro Eintrag)
├── search_index.py          # In-Memory-Index aus registry + i18n-Keys
├── i18n/
│   ├── __init__.py          # tr(), {n}-Interpolation, Live-Switch, Katalog-Loader
│   ├── en.json              # kanonisch
│   └── de.json              # vollständig (Gate-geprüft)
├── widgets/
│   ├── shell.py · sidebar.py · page_header.py
│   ├── section.py · card.py · rows.py          # rows.py = Spec → Adw-Widget-Fabrik
│   ├── stat_card.py · search_field.py · badges.py
│   └── empty_state.py · confirm.py
├── pages/
│   ├── __init__.py
│   ├── home.py · appearance.py · desktop.py · devices.py · audio.py
│   ├── network.py · apps.py · ai.py
│   └── privacy.py · system.py · region.py
├── assets/                  # niri-symbolic.svg u. a. (von alt übernehmen)
├── style.css                # Farb-Aliase + 3 Typo-Klassen + Zustände (.b-display …)
├── org.balonix.Settings2.desktop
└── default.nix              # Paketierung (`balonix-settings2` + `balonix-settings`)
```

---

## 15. Was dieses Konzept bewusst **nicht** tut

- **Keine Shell-Änderung.** `configs/astal/` bleibt unangetastet — Stabilität der Shell hat Vorrang.
- **Kein Backend-Rewrite.** Kein Rust, kein Socket, kein Daemon — solange 89–209 ms reichen.
- **Keine neuen Features.** Erst Parität, dann Ideen (`docs/roadmap/feature_backlog.md`).
- **Keine dritte Navigationsebene.** Sidebar → Unterseiten. Punkt. Keine Pill-Leiste **und** Karten **und** Sidebar-Unterpunkte gleichzeitig.
- **Kein Kit-Framework.** Kein Blueprint, kein eigenes Theme-System: Libadwaita liefert die Widgets, Balonix liefert die Zahlen.

---

## Live-Werte (Nachtrag 06.11.2026)

**Befund:** Die App las den Status ausschließlich beim Seitenaufbau. Werte wie Lautstärke, Temperatur oder Belegung waren eingefroren, bis man die Seite neu öffnete — obwohl sie sich live ändern.

**Warum kein einfacher Timer auf `get_full_status()`:** gemessen **1,76–1,86 s** pro Aufruf (nix-Generationen, Druckerqueue, Bluetooth-Scan). Als Sekundentakt unbrauchbar.

**Lösung — eigener billiger Pfad (`live.py`, gemessen 16–36 ms):**

| Quelle | Messung | Liefert |
| :--- | ---: | :--- |
| `wpctl get-volume @DEFAULT_AUDIO_SINK@` | 14 ms | Lautstärke 0.0–1.0 + Mute |
| `/proc/stat` (Delta) | 0 ms | CPU-Last |
| `/sys/class/hwmon/*/temp*_input` | 0 ms | CPU-Temperatur |
| `os.statvfs("/")` | 0 ms | Belegung, frei, Dateisystem |
| `brightnessctl -m` | 2 ms | Helligkeit |
| `nmcli … connection show --active` | ~15 ms | aktive Verbindung (SSID/Ethernet) + IP |

**Zwei Auslöser:**
1. **Takt** — `GLib.timeout_add(1000)`, Lektüre im Hintergrundthread, Zustellung über `GLib.idle_add`.
2. **Ereignis** — `pactl subscribe` meldet Sink-Änderungen sofort (Entprellung 120 ms). Damit reagiert die Lautstärke auch auf Tastendrücke und fremde Apps, nicht erst im nächsten Takt.

**Kern der Architektur: kein Neuaufbau.**
Jede Zeile kann sich über `ctx.bind(setter)` bzw. `window.live_bind(setter)` an den Live-Takt hängen. `window.apply_live()` mischt die Fragmente tief in `self.status` (`_merge_status`, damit z. B. weitere Datenträger in `storage.mounts` erhalten bleiben) und ruft **nur die gebundenen Setter** auf. Daraus folgt:

- kein Fokusverlust (wichtig: man kann tippen, während Werte ticken),
- kein Scroll-Sprung,
- kein Flackern, weil nur Labels/Schalter/Regler ihren Wert ändern.

**Schutz gegen Rückkopplung:** Setter markieren das Widget als `_live_suppress`; die Handler (`notify::active`, `notify::selected`, `value-changed`) brechen dann ab. Sonst hätte jedes Live-Update eine Aktion ausgelöst (eine Lautstärke-Aktualisierung → ein `pactl`-Schreibvorgang).

**Abgedeckt:** Startseite (Prozessor, Grafik-Detail, Lautstärke, Netzwerk, Speicher) sowie alle Seiten mit `value`-Aufrufen — Schalter, Auswahlfelder, Regler und Info-Zeilen binden automatisch.

**Verifikation:** Lautstärke von außen auf 72 % gesetzt → Kachel zeigt ohne Neustart 25 % → 22 % (Systemwert), CPU 58 °C → 57 °C.

**Nachtrag 07.11.2026 — der Live-Takt darf eine Änderung nicht zurücknehmen.** `_bind_value()` registrierte nur einen Setter und wandte den Wert nie an: Jede neu gebaute Zeile stand auf ihrem Vorgabewert (erste Option / „aus") und bekam den echten Wert erst beim nächsten Takt. Da jede Aktion die Seite neu aufbaut, sah der Nutzer nach jedem Klick *richtig → Vorgabewert → richtig*. Jetzt setzt `_bind_value` den Wert sofort; zusätzlich schweigt der Takt, solange ein Status unterwegs ist (`_live_until`), und Status-Antworten sind nummeriert (`_status_seq`), damit eine langsamere ältere Abfrage keine neuere überschreibt.

**Nachtrag 07.11.2026 — was mit `generation`-Einstellungen passiert:** siehe [`settings-apply.md`](settings-apply.md). Kurz: Die App gruppiert nach Takt, zeigt was wartet, und löst über genau eine Polkit-Regel (`balonix-rebuild.service`, nur `start`) Build und Wechsel aus.
