# BalonixOS — Offizielle Logo-Spezifikation & Geometrisches Design-Lehrbuch

> **Status:** Offizielle Marken-Norm · **100 % reine Zirkel- & Tangenten-Geometrie (`0` freie Bézier-Kurven)**
> **ArtCraft Suite Master-Dokumente (100 % nativer Vektor, 0 Rasterbilder):**
> - [`BalonixOS-Logo-Katalog.pdf`](./BalonixOS-Logo-Katalog.pdf) — 8-seitiges Konstruktions-Lehrbuch (A4 Querformat, Tagged PDF)
> - [`BalonixOS-Logo-Katalog.designcraft`](./BalonixOS-Logo-Katalog.designcraft) — Bearbeitbares ArtCraft DesignCraft-Quelldokument (4 Ebenen)
> - [`BalonixOS-Logo-Master.vectorcraft`](./BalonixOS-Logo-Master.vectorcraft) — Bearbeitbarer VectorCraft-Konstruktionsmaster (`1200 × 900 pt`, inkl. `evenOdd`-Binnenlöchern & Maßleiste)

---

## 1. Konstruktions-Philosophie & Koordinatensystem

Das BalonixOS-Signet überführt das sechsteilige Baukasten-Prinzip (sechs um jeweils `60°` gedrehte „B“-Module um einen regulären Sechseck-Kern) in eine mathematisch geschlossene Kreis- und Tangenten-Geometrie auf Basis eines `1024 × 1024` Konstruktionsfelds (`Zentrum C = (512, 512)`).

Jedes der sechs Module besteht aus einem geraden Rücken entlang der zentralen Sechseck-Kante, einem konstant `1,000 u` breiten Mittelsteg und zwei symmetrischen Zirkelbögen ohne eine einzige handgezogene Bézier-Kurve. Alle sechs Module trennt ein exakt paralleler `30°`-Kanal von konstanter Breite `2 g = ⅓ u`.

### 1.1 Kern-Konstanten & `⅙ u`-Harmonie-Leiter

| Sprosse (`u`) | Wert (1024er Feld) | Geometrische Bedeutung |
|---|---:|---|
| **`⅙ u`** | `6,144` | Halb-Spalt `g` zum `30°`-Trennstrahl |
| **`⅓ u`** | `12,288` | Kanalbreite `2 g`, Kusskreis `K10` (`Ø = ⅓ u`), Innen-Fillet-Radius `r_f` (`24×`) |
| **`½ u`** | `18,432` | Prüfkaliber-Radius, halber Mittelsteg |
| **`1,00 u`** | `36,864` | **Grundmodul `u`:** Wandstärke, Mittelsteg, Vesica-Piscis-Breite, Doppelring-Breite |
| **`4/3 u`** | `49,152` | Sehnen-Gesetz: Differenz `d_adj − d_same` zwischen Nachbar- & Eigenbäuchen |
| **`1,437 u`** | `52,962` | Innenloch-Radius `r_in = R − u` (`K7`, `12×`) |
| **`2,00 u`** | `73,728` | Mindest-Schutzzone rundum (`2 u`) & `6×` Kusskreis-Spalt |
| **`2,437 u`** | `89,826` | Außenbauch-Radius `R` (`K6`, `12×`) |
| **`4,424 u`** | `163,082` | Zentral-Sechseck-Inkreis `r_hex` (`K1`, Apothem) |
| **`5,108 u`** | `188,311` | Zentral-Sechseck-Umkreis `R_hex` (`K2`, Kantenlänge) |
| **`8,384 u`** | `309,072` | Gemeinsamer Tangenten- & Kussring (`R_tan = 8,384 u`, `R_kiss = 8,382 u`) |
| **`8,777 u`** | `323,571` | Bauchmitten-Ring `R_centers` (`K3`, `12×` Bogenzentren) |
| **`10,040 u`** | `370,109` | Kerben-Ring `R_cleft` (`K4`, `6×` Bogen-Schnittpunkte) |
| **`10,998 u ≈ 11 u`** | `405,422` | Außen-Hexagon-Apothem `R_out` (`K5`, `12×` Bauch-Scheitelpunkte) |

### 1.2 Geschlossene Lösungs-Gleichung

Aus dem Außenmaß `R_out = 405,4220` und der geforderten Spaltbreite `2 g = ⅓ u` am `30°`-Strahl ergibt sich der exakte Bauchradius analytisch ohne jede Annäherung:

```text
R = (R_out · sin 30° − u/6 + ½ u · cos 30°) / (cos 30° + 1,5) = 89,8256
r_in = R − u = 52,9616
x_c  = R − u/2 = 71,3936      y_c = R − R_out = −315,5964
```

Jede gerade Kante (Basis, Mittelsteg, `30°`-Flanken) berührt jeden angrenzenden Zirkelkreis exakt tangential (`C1`-stetig, knickfrei).

---

## 2. Verifizierte Geometrische Gesetze

1. **Doppel-Sechseck & `3+3` Hexagramm:**
   - **Inneres Sechseck `K1` (`r_hex = 4,424 u`):** Seine 6 Kanten bilden die geraden Rücken aller sechs Module.
   - **Äußeres Tangenten-Hexagon (`Apothem = R_out = 11,000 u`):** Alle 12 Bauch-Scheitelpunkte berühren exakt die 6 parallelen Außenkanten dieses Groß-Sechsecks.
   - **Verbundenes `3+3` Hexagramm:** Die Zentren der drei primären (`0° / 120° / 240°`) und der drei tertiären Module (`60° / 180° / 300°`) bilden auf dem Ring `K3` (`R_c = 8,777 u`) zwei um `60°` verschränkte gleichseitige Dreiecke. Alle zwölf Bauchzentren teilen den Vollkreis unter exakt `±12,747°` (`25,49°` innerhalb eines Moduls, `34,51°` über den Nachbarkanal).
2. **`65+` Kreise (`K1–K10`) & zwei `1,000-u`-Doppelringe:**
   - Alle 12 Außenbäuche (`K6`) und 12 Binnenlöcher (`K7`) werden innen und außen von zwei exakt `1,000 u` breiten Ringbändern umschlossen:
     - **Innerer `1-u`-Doppelring:** `[R_c − R ; R_c − r_in] = [6,341 u ; 7,341 u]` (`233,745` bis `270,609`)
     - **Äußerer `1-u`-Doppelring:** `[R_c + r_in ; R_c + R] = [10,214 u ; 11,214 u]` (`376,533` bis `413,397`)
3. **Vesica Piscis = Mittelsteg (`1,000 u`):**
   - Beide Außenbäuche (`K6`, Radius `R`) eines Moduls schneiden sich symmetrisch in einer Fischblase (Vesica Piscis). Ihre lichte Überlappungsbreite beträgt exakt `2 R − 2 x_c = 36,864 = 1,000 u` — sie erzeugt den Mittelsteg direkt aus dem Kreisschnitt heraus. Der zugehörige Kerben-Sehnenkreis um `(0, y_c)` misst `r = 1,479 u` (`54,512`).
4. **`4/3 u` Sehnen-Gesetz (`d_adj − d_same = 4/3 u`):**
   - Im selben Modul liegen die Bauchzentren `d_same = 2 R − u = 142,787` (`3,873 u`) auseinander; über den Nachbarkanal hinweg beträgt ihr Abstand `d_adj = 2 R + ⅓ u = 191,939` (`5,207 u`). Die Differenz misst exakt `4/3 u = 49,152`.
5. **Gemeinsamer `8,38-u`-Tangenten- & Kussring:**
   - Die äußeren Flanken-Tangentenpunkte (`R_tan = 309,072 = 8,384 u`) und die Kusskreis-Zentren `K10` (`R_kiss = 309,011 = 8,382 u`) liegen nahezu deckungsgleich auf einem gemeinsamen `8,38-u`-Ring.
6. **Eingeschriebene Loch-Bodenkreise (`r = 0,814 u`):**
   - Im Boden jedes der 12 Binnenlöcher liegt exakt ein Kreis mit Radius `r = 30,016` (`0,814 u`), der gleichzeitig den Mittelsteg, die Sechseck-Basis und die `30°`-Außenflanke berührt (`3×` Tangente).
7. **Rollendes `1,000-u`-Prüfkaliber & `⅓ u`-Gesetz:**
   - Ein Kreis mit Durchmesser `Ø = 1,000 u` (`36,864`) rollt lückenlos entlang von Scheitel, Kerbe, Schulter, `30°`-Flanke, Mittelsteg und Basis. Alle 24 Binnen-Ecken (`90°` & `120°`) nutzen denselben Radius `r_f = ⅓ u = 12,288` wie der `2 g`-Kanal und der `K10`-Kusskreis (`Ø = ⅓ u`).

---

## 3. Markenregeln, UI-System & Don'ts

### 3.1 Farbsystem & `border: none` Gebot

- **Primäre Modul-Triade (`0° / 120° / 240°`):** `#7EBAE4` (Primary Sky)
- **Tertiäre Modul-Triade (`60° / 180° / 300°`):** `#5277C3` (Tertiary Blue)
- **Monochrom Dunkel / Katalog-Ink:** `#18242B`
- **Monochrom Hell:** `#FFFFFF` / `#F6F4EC`
- **Matugen Material-3 Live-Theming:** Über [`configs/matugen/templates/balonix-logo.svg`](../../configs/matugen/templates/balonix-logo.svg) werden `primary` und `tertiary` automatisch für Top-Bar, WindowPill und OmniBar synchronisiert.
- **UI-Blüte (BalonixOS Radial-Menü):** In [`configs/astal/widget/radial/cairoHelpers.ts`](../../configs/astal/widget/radial/cairoHelpers.ts) nutzt die 6-Blüten-Geometrie exakt dieselbe kreisbogen-konstruierte Außenkontur (ohne Binnenlöcher) um den zentralen Sechseck-Hub.
- **Strikte `border: none` Regel:** Niemals Umrandungen oder Outlines um Signet, Radial-Menü-Sektoren, Buttons oder Status-Karten zeichnen — aktive Zustände arbeiten ausschließlich mit vollflächigen Hintergründen und kontrastreicher Typografie.

### 3.2 Schutzzone & Mindestgrößen

- **Schutzzone:** Mindestens `2 u` (`73,73` im `1024`-System) unantastbarer Freiraum rund um das Gesamtzeichen.
- **Mindestgrößen:** `16 px` (Favicon / Tray, ausschließlich monochrom), `24 px` (Top-Bar / WindowPill Minimum farbig), `42 px` (OmniBar / IdleBar), `256 px+` (Boot-Splash & Print).

### 3.3 Verbotene Verwendungen (Don'ts)

| Anti-Pattern | Regelverstoß |
|---|---|
| **Eingeschnürte Kerbe** | Unparallele Flanken, verengte Mittelbrücke oder Durchbrechung des konstanten `1,000-u`-Kalibers |
| **Borders / Umrandungen** | Hinzufügen von Outlines, Konturen oder Rahmen um Module oder UI-Flächen (`border: none` Gebot) |
| **Verzerren & Stauchen** | Nicht-proportionale Skalierung zerstört exakte Kreisbögen, Vesica-Piscis-Brücke und `30°`-Winkel |
| **Symmetrie- / Farbbruch** | Beliebige Einzelfarben pro Flügel außerhalb der `3+3`-Dreieckslogik oder Monochrom-Norm |

---

## 4. Verifizierte Produktions-Assets

- **Generator für offizielle Produktions-Assets:** [`export_official_logos.py`](./export_official_logos.py)
- **Vektor- & Raster-Exports:** [`assets/logo/`](../../assets/logo/)
  - `balonix-logo.svg` -> `logo_balonix_d_soft_dark.svg` (`.png` `1024×1024`)
  - `logo_balonix_d_soft_light.svg` (`.png` `1024×1024`)
  - `balonix-logo-mono.svg` -> `logo_balonix_d_soft_mono.svg` (`.png` `1024×1024`)
  - `logo_balonix_transparent.svg` / `logo_balonix_transparent_mono.svg` (`.png` `1024×1024`)
  - `boot_logo.png` (`256×256`)
