# 🎨 BalonixOS — Richtlinie 01: UI/UX & Design-Standards

> **Status:** Verbindlich für alle Entwickler und AI-Agenten (Antigravity, Claude, Balo)  
> **Gültigkeitsbereich:** Level 3 Experience (`experience/settings/`, `configs/astal/`, `configs/niri/`, `configs/matugen/`)  
> **Zielgruppe:** Mediengestalter, Frontend-Entwickler, KI-Subagenten (`balonix_experience_agent`, `balonix_architect`)

---

## 1. Gestaltungsphilosophie & Vision

BalonixOS ist ein Desktop-Betriebssystem, das speziell für Kreative, Mediengestalter und Entwickler erschaffen wurde. Die visuelle Sprache vereint **Material 3 Expressive**, physikbasierte Feder-Animationen (Spring Physics) und ein radikal reduziertes, beruhigendes Interface.

### Die drei goldenen Gestaltungsgesetze
1. **Ruhe durch Flächen statt Linien:** Die Benutzeroberfläche atmet durch Tiefe, Weichzeichnung (Backdrop-Blur) und Flächenhierarchien – nicht durch technische Trennstriche.
2. **Organische Haptik:** Jede Bewegung fühlt sich an wie ein physikalisches Objekt mit Masse, Federkraft und Dämpfung.
3. **Kompromissloses dynamisches Theming:** Das System passt seine Farbpalette automatisch und harmonisch an das aktuelle Hintergrundbild an (Matugen).

---

## 2. Das fundamentale No-Border-Dogma (`border: none`)

> [!IMPORTANT]
> **Strikte Regel:** In BalonixOS gibt es **niemals sichtbare Umrandungen oder Borders** (`border: none; outline: none;`) auf UI-Elementen. Das gilt für Buttons, Karten, Pills, Tabs, Hover-Zustände, Tooltips und Fensterelemente.

### Warum keine Rahmen?
Umrandungen und Outlines wirken technisch, kleinteilig und erzeugen unnötige visuelle Reibung für das menschliche Auge. Mediengestalter schätzen großflächige, harmonische Übergänge.

### Wie Zustände stattdessen dargestellt werden:

| Zustand | ❌ Falsch (Borders/Outlines) | ✅ Richtig (Flächen & Kontraste) |
| :--- | :--- | :--- |
| **Ruhezustand (Idle)** | Dünner grauer Rahmen um Button/Karte | Ruhige, flächige Oberfläche (`@surface_container_low` / `surface_card`) |
| **Hover / Fokus** | Aufleuchtender Rahmen (`border: 1px solid @primary`) | Vollflächige Aufhellung der Fläche (`@surface_bright` / `@primary_container`) |
| **Aktiv / Ausgewählt** | Dicker Rahmen oder Unterstrich | Vollflächige Akzentfarbe (`@primary`) mit **invertierter, dunkler Schrift** (`@on_primary`) |
| **Fehler / Warnung** | Roter Rahmen um das Eingabefeld | Flächiger Error-Ton (`@error_container`) mit kontraststarkem Icon & Text (`@on_error_container`) |

### Beispiel: Button in AGS4 / Astal GTK4 CSS (`configs/astal/style.css`)
```css
/* ❌ VERBOTEN: Rahmenbasierter Button */
.balonix-btn-bad {
    background: transparent;
    border: 1px solid @outline;   /* VERBOTEN! */
}

/* ✅ BALONIX-STANDARD: Reiner Flächen- & Farbkontrast */
.balonix-btn {
    min-height: 36px;
    border-radius: 999px;         /* Kapselform (h/2) */
    border: none;                 /* Keine Rahmen! */
    outline: none;
    background-color: @surface_container_low;
    color: @on_surface;
}

.balonix-btn:hover {
    background-color: @surface_bright;
}

.balonix-btn.active {
    background-color: @primary;
    color: @on_primary;           /* Invertierte Schrift für klaren Kontrast */
}
```

---

## 3. Dynamisches Farb- & Token-System (Matugen)

In BalonixOS werden Farben niemals erraten oder als starre Hex-Codes hardcodiert. Sämtliche Farben speisen sich in **AGS4 / Astal** aus Matugen (`configs/matugen/generated/astal-colors.json` → `@define-color` in `configs/astal/style.css`) bzw. in **Settings 2.0** aus `experience/settings/tokens.py` + `experience/settings/theme.py` (GTK4 CSS / Libadwaita).

### 🚫 Striktes Verbot von statischen Hex-Werten
Es ist verboten, in `.css`-, `.tsx`- oder `.py`-UI-Dateien eigene Farbcodes wie `#ffffff` oder `#1e1e2e` fest zu verdrahten (ausgenommen definierte Token-Fallbacks in `theme.py`/`style.css` vor erstem Matugen-Lauf).

### Semantischer Token-Leitfaden:

```mermaid
graph LR
    subgraph Flächen
        S1["@surface_container_low<br>(Karten, Pills Hintergrund)"]
        S2["@surface_bright<br>(Hover-Hintergrund)"]
        S3["@primary<br>(Aktive Buttons / Selektion)"]
    end
    subgraph Typografie
        T1["@on_surface<br>(Standard-Text)"]
        T2["@on_surface_variant<br>(Untertitel & Metadaten)"]
        T3["@on_primary<br>(Invertierter Text auf Akzent)"]
    end
    S1 --> T1
    S2 --> T1
    S3 --> T3
```

- **`@primary` & `@on_primary`:** Für die wichtigste Aktion im Sichtfeld (Primary CTA, aktiver Tab, gedrückter Button).
- **`@surface_container` / `low` / `high`:** Für gestapelte UI-Ebenen (Popups, Menüs, Werkzeugleisten).
- **`@surface_bright`:** Für interaktive Aufhellungen bei Mausberührung (Hover).
- **`@error` & `@on_error`:** Für destruktive Aktionen (Löschen, System beenden).

---

## 4. Formen & Kapsel-Regel (Shape & Capsules + G11-Deckel)

Balonix setzt auf sanfte, konsistente Konturen (`docs/architecture/niri-grid-whitepaper.md` G11):

1. **Die Kapsel-Regel (Pill-Rule):**  
   Für runde Nav-Buttons, Chips und Pills gilt mathematisch exakt:  
   $$\text{radius} = \frac{\text{height}}{2}$$  
   *Beispiel:* Bei einer Höhe von `36px` beträgt der Eckenradius exakt `18px` (`border-radius: 999px` für Kapseln).
2. **Radius-Hierarchie & Obergrenze (`r <= 18px`, G11):**  
   Größere Container, Popover, Bar-Layer und Niri-Fenster erben das Maß der kleinsten Form und liegen bei maximal **18px** (Cards `16px`, Controls `12px`, Chips `8px`). Spitze oder kantige Standard-Rahmen sind untersagt.
3. **Flächen-Schatten:**  
   Zur räumlichen Trennung von überlagernden Elementen werden dezente, weiche Schatten oder Flächenkontraste verwendet, niemals harte Konturlinien.

---

## 5. Typografie & Schriftsystem

Die Schriftfamilien sind klar hierarchisch gegliedert (`configs/font.conf` / `scripts/set_font.sh`):

- **Fließtext, Menüs & UI-Labels:** **Geist Sans** – Elegante, geometrische Grotesk mit hervorragender Lesbarkeit.
- **Code, Terminal & Systemdaten:** **GeistMono Nerd Font** – Für Ghostty, System-Logs und Entwickler-Panels.
- **Uhren, Timer & digitale Anzeigen:** **Geist (Tabular Numerals)** – Klare geometrische Ziffern mit fester Laufweite (`font-feature-settings: "tnum"`) ohne Springen bei laufenden Sekunden.
- **GTK4 Skalierung & Tokens:** Größen orientieren sich in CSS (`rem`/`px`) bzw. `experience/settings/tokens.py` sauber an den System-Font-Einstellungen:
  ```css
  .clock-text { font-family: "Geist", sans-serif; font-size: 13.5px; font-weight: 600; font-feature-settings: "tnum"; }
  ```

---

## 6. Organische Bewegungsphysik (Spring Animations)

Balonix verzichtet auf steife, lineare Animationen. Bewegungen folgen den Gesetzen mechanischer Feder-Dämpfer-Systeme (Harmonische Oszillatoren):

### Spatial vs. Effects Trennung:
- **Spatial (Räumlich: Position, Skalierung, Ausdehnung):**  
  Besitzen eine simulierte träge Masse. Beim Ausfahren des Launchers oder Morphen der Pillbar schwingt das Element sanft und lebendig über das Ziel hinaus (*Expressive Bounce*).
- **Effects (Optisch: Farbe, Transparenz, Blur):**  
  Verlaufen stets gleichmäßig und monoton ohne Überschwinger. Farben und Transparenzen schwingen nicht hin und her.

### Zero-Latency Prinzip (Sofortstart):
Beim Öffnen von Such- oder Eingabefenstern (z. B. `Alt+Space` für den Spotlight-Launcher) muss das UI-Element im selben Frame (< 16ms) sichtbar sein. Es darf keine merkbare Lade- oder Scan-Verzögerung geben. Aufwendige Suchen werden im Hintergrund mit 150ms Entprellung (Debounce) asynchron geladen.

---

## 7. Niri Window Manager Ästhetik

Auch im Wayland-Compositor Niri wird die No-Border-Philosophie strikt durchgesetzt (`configs/niri/source/layout.kdl`):

- **Keine Fensterrahmen:**  
  ```kdl
  border {
      off
  }
  focus-ring {
      off
  }
  ```
- **Luftige Gaps:**  
  Standard-Abstand zwischen Fenstern beträgt `gaps 12` für eine aufgeräumte, moderne Magazin-Ästhetik.
- **Struts (Reservierter Raum für Systemleisten):**  
  `struts { left 96; right 96; top 48; }` sorgt gemäß `niri-grid-whitepaper.md` (G5/G12) dafür, dass Fenster niemals unter schwebende Kapseln (Pills) oder Navigations-Ecken rutschen.

---

## 8. Checkliste für KI-Agenten vor jedem UI-Commit

Bevor ein Agent Änderungen an UI-Komponenten vorschlägt oder eincheckt, **muss** diese Checkliste Punkt für Punkt abgearbeitet werden:

- [ ] **1. Border-Scan:** Ist im gesamten geänderten GTK4-CSS `border: none; outline: none;` gewährleistet? Gibt es keinerlei sichtbare Rahmen auf Buttons oder Karten?
- [ ] **2. Farb-Token-Audit:** Werden alle Farben über Matugen (`@primary`, `@surface_*` etc.) bzw. `experience/settings/tokens.py` bezogen?
- [ ] **3. Kontrastprüfung:** Haben aktive/gedrückte Buttons invertierte Schriftfarben (`@on_primary` auf `@primary`), sodass der Text gestochen scharf lesbar ist?
- [ ] **4. Kapsel- & G11-Formel:** Beträgt bei Pills/Nav-Buttons der Radius `height / 2` und überschreitet keine große Fläche `18px`?
- [ ] **5. Typografie & I18n:** Werden semantische Font-Tokens genutzt und besteht `python3 scripts/check_i18n.py`?
- [ ] **6. Live-Reload & Klick-Test:** Wurde AGS4/Astal nach der Anpassung neu geladen (`bash scripts/desktop_apps/reload_shell.sh`) und echte Klick-Durchlässigkeit geprüft?
