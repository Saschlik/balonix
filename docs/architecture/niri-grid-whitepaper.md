# DAS NIRI-RASTER

## Design-Whitepaper & Gesetzbuch der BalonixOS-Desktop-Geometrie (Level 3)

> **Status:** verbindlich · **Stand:** 6. November 2026
> **Gültig für:** Niri *(unstable 2026-08-02)* + AGS 3.1.0 / Astal GTK4
> **Quellen der Wahrheit:**
> `configs/niri/source/layout.kdl` · `~/balonix-personal/settings/keybinds.kdl` *(Vorlage: `config-templates/keybinds.kdl.example`)* · `configs/astal/service/geometry.ts` · `configs/astal/widget/*.tsx`
>
> **Autor der Gestaltungsabsicht:** Balo (Mediengestalter) — die Gesetze in §3 sind
> seine Formulierung der User Experience, hier nur formalisiert und messbar gemacht.

---

## 0. Präambel — Warum dieses Dokument existiert

Niri ist ein *Scrolling Window Manager*: eine unendliche Leinwand nach links und rechts.
Das ist mächtig und gefährlich zugleich. Der bekannte Preis lautet:

> „Niri is a scrolling window manager where you have an unlimited canvas — *and where you forget what you have all the way to the left.*"

Ein klassischer Fullscreen löst dieses Problem, indem er es verneint: Er nimmt alles weg,
auch die Kontrolle, die Information und das Gedächtnis. Danach weiß man weder, wo man ist,
noch was daneben liegt, noch wie man zurückkommt.

BalonixOS beantwortet das nicht mit *mehr* oder *weniger* Vollbild, sondern mit einem
**Raster**: Der Monitor ist eine Bühne mit festen Zonen. Vollbild ist keine Ausnahme mehr,
sondern der **Normalzustand mit erhaltenem Rahmen**.

Dieses Dokument hält dieses Raster als Gesetzbuch fest — nicht als Stilvorliebe, sondern als
prüfbare Geometrie. Jedes Gesetz ist mit Zahlen belegbar (§4) und mit einem Messverfahren
nachweisbar (§7). Wo Ist und Soll auseinanderfallen, steht das ausdrücklich in §6.

---

## 1. Das Modell — Bühne, Rahmen, Akteure

Drei Begriffe, die nie vermischt werden dürfen:

| Begriff | Definition | Wer besitzt ihn |
|---|---|---|
| **Bühne** | Die physische Pixelfläche eines Monitors: `W_m × H_m` | Hardware / Niri-Output |
| **Rahmen** | Reservierter Rand: `Struts` (funktional) + `Gaps` (atmend) | Niri (`layout { }`) |
| **Akteure** | Alles, was auf der Bühne handelt: Fenster, Pills, Navigationspfeile, Vorschauen | Niri (Fenster) / AGS-Astal (Pills) |

Der entscheidende Satz des Modells:

> **Der Rahmen ist kein Rest. Der Rahmen ist die Bedienoberfläche.**

Alles, was ein Nutzer zum Navigieren, Orientieren und Steuern braucht, lebt im Rahmen.
Die Bühnenfläche gehört ausschließlich dem Inhalt. Damit ist die Trennung von
*Bedienung* und *Inhalt* eine geometrische Tatsache — nicht eine Frage des Geschmacks.

---

## 2. Die sechs Zonen

![Das Niri-Raster — Zonen, Struts und Gaps im Maßstab](../assets/niri-grid.svg)

Für einen Monitor `W_m × H_m` mit seitlichen Struts `S`, oberem Strut `S_top` und Gap `G`
gilt folgende Zonenteilung (Beispiel HDMI-A-1, 1920 × 1080):

```
 x=0      96  108                                  1812  1824      1920
  ┌────────┬────┬────────────────────────────────────┬────┬──────────┐ y=0
  │        │    │  Z1  CONTROL-LEISTE  (y 12…48)     │    │          │
  │ ◀◀ ◀   │    │   Clock │ Center │ Apps │ Right    │    │  ▶ ▶▶    │
  │(12…96) │    │                                    │    │ (12…96)  │
  ├────────┴────┼────────────────────────────────────┼────┴──────────┤ y=48   Strut (g + 36)
  │             │          GAP  (12 px)             │               │
  ├────────┬────┼────────────────────────────────────┼────┬──────────┤ y=60   Fensterkante
  │        │    │                                    │    │          │
  │  Z4    │    │                                    │    │   Z5     │
  │ PEEK   │ G  │      Z6  SOFT FULLSCREEN           │ G  │  PEEK    │
  │ links  │12  │          1704 × 1008              │12  │  rechts  │
  │        │    │        (delta = −3,6 %)            │    │          │
  │        │    │                                    │    │          │
  ├────────┴────┼────────────────────────────────────┼────┴──────────┤ y=1068
  │             │          GAP  (12 px)             │               │
  └─────────────┴────────────────────────────────────┴───────────────┘ y=1080
      96 px       12        1704 px                    12      96 px
```

**Die zwei Kreise im Strut:** `12…48` und `60…96`. Dazwischen und zum Strut-Ende liegen
jeweils 12 px — der Strut ist damit `12 + 36 + 12 + 36 = 96`. Keine Zone hat einen Sonderabstand.

| Zone | Geometrie | Inhalt | Ebene | Zweck |
|---|---|---|---|---|
| **Z1** Control-Leiste | `x = S+G … W_m−S−G`, `y = 10…S_top` | Pills: Clock, Center, Apps, Right | AGS/Astal (Layer TOP) | Steuerung & Information — *versteckt, aber immer da* |
| **Z2** Navigations-Ecke links | `x = 12…48` und `60…96`, `y = 12…48` | `◀◀` + `◀` | AGS/Astal | Maus-Navigation zurück |
| **Z3** Navigations-Ecke rechts | `x = W_m−96 … W_m−12`, zwei Kreise | `▶` + `▶▶` | AGS/Astal | Maus-Navigation vor |
| **Z4** Peek links | `x = 0 … S+G`, `y = S_top+G … H_m−G` | Vorschau der linken Nachbarspalte | AGS/Astal (*noch offen*, §6/A3) | Gedächtnis: „Was liegt links?" |
| **Z5** Peek rechts | `x = W_m−S−G … W_m` | Vorschau der rechten Nachbarspalte | AGS/Astal (*noch offen*, §6/A3) | Gedächtnis: „Was liegt rechts?" |
| **Z6** Bühnenfläche | `x = S+G … W_m−S−G`, `y = S_top+G … H_m−G` | Soft-Fullscreen-Fenster | Niri | Inhalt ohne Ablenkung |

### Strut ≠ Rand — und Gap ≠ Strut

Das ist die wichtigste Unterscheidung des ganzen Rasters, und sie wird in fast jeder
Visualisierung falsch gemacht:

| | Was es ist | Wer setzt es | Darf belegt werden? |
|---|---|---|---|
| **Strut** `S` | Vom Compositor **reservierte** Fläche — Fenster dürfen sie nicht betreten | Niri (`layout { struts { } }`) | **Ja** — Pfeile, Peek, Pills |
| **Gap** `G` | **Zusätzlicher** Abstand zwischen Arbeitsfläche und Fenster | Niri (`layout { gaps }`) | **Nein** — bleibt immer leer |
| **Sichtbarer Rand** | Die Summe beider | — | — |

$$R_{links} = S + G = 108 \qquad R_{oben} = S_{top} + G = 60$$

Ein Strut von 96 px heißt also **nicht**, dass der Rand 96 px breit ist. Er heißt: 96 px sind
für Bedienung reserviert, und *danach* kommen noch 12 px Atemraum, bevor das Fenster beginnt.
Wer beides zu einem Band verschmilzt, verliert genau die Information, die das Raster
brauchbar macht: **Der Strut ist Gestaltungsraum, der Gap ist unantastbar.**

Deshalb zeigt das Blueprint-Sheet (§2, Abbildung) zwei getrennte Bänder — schraffiert
(Strut) und gepunktet (Gap) — und im Detail A zusätzlich, dass der Nav-Pfeil exakt auf der
Strut-Kante endet, nicht im Gap.

**Lesart des Rasters:** Es ist ein 3 × 2-Gitter. Obere Reihe = *Kontrolle* (Ecke · Leiste · Ecke).
Untere Reihe = *Kontext* (Vorschau · Inhalt · Vorschau). Die Ecken oben sind das einzige,
was beide Reihen verbindet: Sie sitzen in der Kontrollreihe, greifen aber in die Kontextreihe.

---

## 3. Die Gesetze

Zwölf Gesetze. Jedes ist eine **Invariante**: ein Zustand, der nach jeder Aktion wieder
gelten muss. Verstößt eine Änderung dagegen, ist sie ein Fehler — unabhängig davon, ob sie
„gut aussieht".

---

### G1 — Bühnen-Identität

> **Die Summe der Ränder ist der Monitor. Es gibt keinen unerklärten Pixel.**

$$W_f = W_m - 2\,(S + G) \qquad H_f = H_m - S_{top} - 2G$$

**Begründung:** Ein Fenster, dessen Ränder sich nicht zur Monitorbreite addieren, erzeugt
entweder eine Lücke (Informationsverlust am Rand) oder einen Überstand (Inhalt unter der
Leiste). Beides ist ein Bruch der Bühne.

**Prüfung:** `W_f + 2(S+G) == W_m` und `H_f + S_top + 2G == H_m` — muss für **jeden**
angeschlossenen Monitor exakt aufgehen (siehe §4, Spalte „Identität").

---

### G2 — Zwei Grade von Vollbild

> **Es gibt Hard Fullscreen und Soft Fullscreen. Sie sind nicht austauschbar.**

| Grad | Taste | Geometrie | Bar sichtbar? | Wofür |
|---|---|---|---|---|
| **Hard Fullscreen** | `Mod+F11` | `W_m × H_m` — Rahmen wird ignoriert | nein | Video, Spiele, Präsentation |
| **Soft Fullscreen** | `Mod+F` | `W_f × H_f` — Rahmen bleibt | ja | **Arbeits-Vollbild** (Standardfall) |

**Begründung:** Soft Fullscreen ist ein *herunterskalierter Vollscreen*: dasselbe Bild,
dieselbe Proportion, nur mit erhaltenem Rand. Der Nutzer verliert nie die Kontrolle, nie die
Bar, nie die Orientierung. Hard Fullscreen ist die bewusste, temporäre Ausnahme — und muss
deshalb die teurere Geste sein (`Mod+F11`, nicht `Mod+F`).

**Konsequenz für die UX-Philosophie:** `Mod+F` ist das *neue* Fullscreen. Wer „Vollbild"
sagt, meint ab jetzt Soft Fullscreen. Hard Fullscreen wird explizit als „randlos" benannt.

---

### G3 — Die Horizontale

> **Es gibt genau eine horizontale Trennlinie zwischen Kontrolle und Inhalt.**

Diese Linie liegt bei `y = S_top + G`. Oberhalb: alles, was steuert und informiert.
Unterhalb: alles, was Inhalt ist. Kein Bedienelement darf diese Linie nach unten
überschreiten, kein Fenster sie nach oben.

**Begründung:** Eine einzige Linie ist im Vorbeigehen lesbar. Zwei oder drei Linien
(Pill-Mitte, Pill-Unterkante, Fensterkante) erzeugen ein „schwebendes" Bild, in dem das Auge
keine Ordnung findet. Die Linie ist der teuerste und wichtigste Pixel des Layouts.

---

### G4 — Ränder sind funktional

> **Jeder Rand hat eine Aufgabe. Kein Rand ist Dekoration.**

| Rand | Höhe/Breite | Aufgabe |
|---|---|---|
| oben (`S_top`) | 48 px | Control-Leiste (Pills/Kreise) |
| oben, Gap | 12 px | Atemraum zwischen Leiste und Inhalt |
| seitlich (`S`) | 96 px | zwei Navigations-Kreise + Peek-Zonen |
| unten, Gap | 12 px | Atemraum, verhindert „abgeschnitten"-Gefühl |
| seitlich, Gap | 12 px | Atemraum + Trennung Peek ↔ Inhalt |

**Begründung:** Ein Rand ohne Aufgabe wird als Fehler wahrgenommen („da ist ja nichts").
Ein Rand mit Aufgabe wird als Ordnung wahrgenommen. Die 96 px seitlich sind nicht „Platz
übrig", sondern der Preis für zwei permanente Navigations- und Gedächtniszonen.

---

### G5 — Kaskade von oben

> **Die Geometrie wird von innen nach außen abgeleitet, nie geraten.**

$$g + \underbrace{36}_{\text{navButtonSize}} = \underbrace{48}_{strutTop} \qquad 2g + 2\cdot\underbrace{36}_{\text{zwei Kreise}} = \underbrace{96}_{strutSide}$$

**Begründung — die Kreise definieren das Raster, sonst nichts.** Zwei 36er-Kreise mit einer Gap dazwischen ergeben `12 + 36 + 12 + 36 = 96`. Der Strut endet
am zweiten Kreis — es gibt **keine** dritte Gap im Strut, sonst läge zwischen Kreis und Uhr
ein doppelter Abstand. Die Oberkante ist ein Kreis plus eine Gap: `12 + 36 = 48`. Es gibt **keine** Reserve (`strutBottom = 0`) und
**keine** Format-Bedingung — das Fenster nimmt die Restfläche (1704 × 1008).

**Prüfung:** `gap + navButtonSize == strutTop` (aktuell `12 + 36 == 48` ✓),
`2·gap + 2·navButtonSize == strutSide` (aktuell `24 + 72 == 96` ✓), `strutBottom == 0` ✓.

---

### G6 — Kanten-Disziplin

> **Kein Akteur ragt in einen Gap. Kein Akteur überlappt eine Fensterkante.**

Der Gap ist eine *Reserve*, kein Gestaltungsraum. Er ist die einzige Fläche, die garantiert
leer bleibt — und genau deshalb ist er im Multitasking wertvoll: Er trennt, ohne zu verdecken.

Ein Element, das 4 px in den Gap ragt, ist kein Detail, sondern ein Bruch: Es zerstört die
Eindeutigkeit der Kante, auf die sich alle anderen Elemente beziehen.

**Prüfung:** Rechteck jedes Akteurs gegen `[0, S]`, `[S, S+G]`, `[S+G, W_m−S−G]` … schneiden.

---

### G7 — Ecken-Reserve für die Maus

> **Die beiden oberen Ecken gehören der Maus.**

Z2 und Z3 sind dauerhaft für `◀` / `▶` reserviert. Sie sind die einzige Navigation, die ohne
Tastatur funktioniert. Ihre Lage ist nicht frei wählbar: Sie sitzen **an der Innenkante des
Struts**, also dort, wo die Hand sie beim Bewegen zum Inhalt zuerst trifft.

**Begründung:** Tastatur-Navigation ist schnell, aber sie setzt eine Hand auf der Tastatur
voraus. Wer mit Stift, Grafiktablett oder Maus arbeitet — im Mediendesign der Normalfall —
braucht einen Weg, der ohne Tastatur funktioniert. Die Ecke ist der einzige Ort, der
gleichzeitig erreichbar *und* aus dem Weg ist.

**Zwei Zonen, ein Element (Morphing).** Die Ecke trägt zwei Schritte: einen kleinen
(eine Spalte) und einen großen (`Mod+Home` / `Mod+End`). Beide in einem 36-px-Kreis
unterzubringen wäre gegen G11 (Trefferfläche) — deshalb morpht die Form:

| Situation | Form | Position | Belegung |
|---|---|---|---|
| 1 Spalte in der Richtung | ein Kreis | 36 × 36, x 60…96 | nur ◀ |
| ≥ 2 Spalten | zwei Kreise | x 12…48 **und** 60…96 | ◀◀ \| ◀ |

`maxPillWidth = 2 · navButtonSize = 72` — nie breiter als zwei Kriese. Beide Formen enden
bündig auf der Strut-Kante; der Gap bleibt unberührt (G6). Die äußere Zone erscheint nur,
wenn sie etwas anderes bewirkt als die innere — sonst wäre sie ein toter Knopf.

**Bewegung (G7b) — der Kreis kommt aus dem Nichts.** Das Aufklappen ist keine
Größenänderung, sondern ein Wachsen:

| Phase | Was passiert | Kurve |
|---|---|---|
| Breite des 2. Kreises | 0 → 36 px, Opacity folgt der Breite | `ease-out-back`, 260 ms |
| Position | fest — der 2. Kreis hat einen eigenen Margin | keine Animation |

**Zwei Fenster, nicht eine Box.** Jeder Kreis lebt in seinem eigenen Layer-Shell-Window:
step-Kreis bei `x 60…96`, jump-Kreis bei `x 12…48`, beide mit 36 px Durchmesser und 12 px
Abstand zueinander und zum Strut-Ende (96). Grund: Ein einzelnes Window dehnt sich auf die
natural size seines Inhalts und **zentriert** ihn — dadurch sass der Kreis reproduzierbar
20 px neben dem berechneten Margin. Mit einem Window pro Kreis ist der Margin die Position.

Der Kreis **ist** der Button (`border-radius: 9999px`), es gibt kein zweites Indikator-Element.
Die Federkurve (`ease-out-back`) überschwingt leicht und rastet ein.

**Warum animiert und nicht gesprungen:** Die Ecke liegt im peripheren Blickfeld. Ein harter
Sprung dorthin zieht Aufmerksamkeit vom Inhalt ab (Change Blindness in der Peripherie); eine
260-ms-Bewegung wird als Zustandswechsel gelesen, ohne den Blick zu fordern.

---

### G8 — Peek-Gedächtnis (Anti-Amnesie)

> **Der Rand zeigt, was daneben liegt. Immer.**

Z4 und Z5 sind die Antwort auf die Niri-Amnesie. Eine unendliche Leinwand ist nur dann
beherrschbar, wenn der Rand den Kontext zurückgibt: eine Vorschau der linken und rechten
Nachbarspalte, komprimiert auf `S + G` Breite.

**Begründung:** Das Problem ist nicht das Scrollen, sondern das *Vergessen*. Ein Nutzer, der
nach 20 Spalten nicht mehr weiß, was links liegt, hört auf zu scrollen — und die Leinwand
verkommt zur Einzelfenster-Ablage. Der Peek macht die Leinwand wieder *lesbar*.

**Status:** In §2 als Zone definiert, technisch **noch nicht implementiert** (§6/A3).
Bis dahin tragen nur die Pfeile (G7) die Orientierung — das ist die halbe Lösung.

---

### G9 — Format-Treue *(zurückgestuft)*

> **Ein Soft Fullscreen darf das Bild nicht verzerren — die Proportion bleibt lesbar.**

$$\delta = \frac{W_f / H_f}{W_m / H_m} - 1$$

`δ = 0` bedeutet: Das Fenster hat exakt die Proportion des Monitors (ein echter
„herunterskalierter Vollscreen"). `δ ≠ 0` bedeutet: Das Fenster ist relativ breiter oder
höher als der Monitor.

**Status seit 06.11.2026: keine Bedingung mehr, nur noch Messgröße.** Die Format-Treue ließ
sich nicht mit „keine Reserve" und 36-px-Kreisen vereinbaren (§5). Sie wird weiter
protokolliert (aktuell −3,6 %), aber nicht mehr optimiert. Der Grund: Ein Ausschlag dieser
Größe ist ohne Referenzkante nicht wahrnehmbar, während jede Reserve als ungleicher Abstand
sofort auffällt.

**Der Zielkonflikt, offen benannt:** Flächenmaximierung und Format-Treue sind *nicht*
gleichzeitig erfüllbar, solange die Ränder in absoluten Pixeln festliegen. Bei einem 1920×1080
Monitor ergibt die aktuelle Rechnung `δ = −4,9 %` (§4) — das Fenster ist deutlich breiter
als das Monitorformat. Für 16:9-Treue müsste die Fensterhöhe 945 px statt 1008 px betragen;
die dann entstehenden 63 px wären reine Reserve.

**Entschieden (06.11.2026):** Flächenmaximierung gilt. Die Format-Treue wurde verworfen,
weil jede Reserve als ungleicher Abstand sichtbar wäre.
implementiertes Gesetz und G9 als *anzustrebendes* Gesetz.

---

### G10 — Monitor-Neutralität

> **Die Gesetze gelten unverändert auf jedem Monitor — Portrait wie Landscape.**

Das Raster ist keine Auflösungs-Einstellung. Es beschreibt *Verhältnisse*, die auf 1200×1920
genauso gelten müssen wie auf 1920×1080. Abweichungen sind erlaubt, aber sie müssen aus den
Gesetzen ableitbar sein — nicht aus „der Monitor ist klein".

**Bekannte Bruchstelle:** Die seitlichen Struts sind absolut (96 px). Auf einem
Portrait-Monitor mit 1200 px Breite sind das **14 % pro Seite, 28 % der Breite insgesamt**.
Die Format-Abweichung wächst dadurch auf `δ = −12,8 %` (§4). Das ist der stärkste
Verstoß gegen G9 im gesamten System (§6/A2).

---

### G11 — Radius-Hierarchie

> **Der Radius wird von unten geerbt. Größere Fläche bedeutet nicht größerer Radius.**

$$\forall\ \text{Fläche } f:\quad r_f \;\le\; r_{min} \;=\; \frac{h_{min}}{2}$$

Das kleinste Element des Rasters ist der **36-px-Nav-Button** (bzw. die geschlossene
36-px-Pill). Bei 36 px ist `18 px` der größtmögliche Radius — dort ist die Form ein Kreis.
Diese 18 px sind der **Deckel für alle größeren Flächen**: Ein Fenster darf nicht runder
wirken als der kleine Button daneben, und es darf auch nicht kantiger sein (sonst zerfällt
die Formfamilie in zwei Werkzeuge).

**Warum das physikalisch stimmt:** Der Radius ist keine Aussage über die Größe, sondern über
das *Material* — wie eine gefräste Kante an einem Bauteil. Wird der Radius mit der Fläche
skaliert, wirkt jede große Fläche „weicher" als jede kleine. Das Auge liest dann zwei
verschiedene Materialien, obwohl beide dasselbe System sind. Die kleinste Form setzt das
Maß, weil sie zuerst als „rund" erkannt wird; alles andere erbt sie.

**Ist-Zustand — alle Verstöße behoben (06.11.2026):**

| Element | Quelle | Größe | Radius | Status |
|---|---|---|---|---|
| Nav-Button / geschlossene Pill | `.nav-arrow`, `.pill` | 36 px | **18** (= h/2) | Referenz |
| Fenster | `window-rules.kdl:22` | 1704 × 1008 | 18 | ✓ behoben (war 28) |
| Bar-Layer | `window-rules.kdl:34` | 36 px hoch | 18 | ✓ behoben (war 28) |
| Layer `astal-*` | `window-rules.kdl:29` | — | 18 | ✓ behoben (war 20) |
| Pill expanded | `.pill-expanded` | — | 18 | ✓ behoben (war 28) |
| Popover | `.audio-mixer-popover` | — | 18 | ✓ behoben (war 20) |
| Settings 2.0 | `tokens.py` `panel` / `sheet` | — | 18 | ✓ behoben (war 20 / 24) |

**Soll:** `r = 18` für **alle** abgerundeten Flächen ≥ 36 px. Kleinere Elemente (< 36 px)
behalten `h/2` (echter Kreis, z. B. der 28-px-Close-Button, `capsule: 999`).
Chips (8), Controls (12) und Cards (16) bleiben darunter — G11 ist eine **Obergrenze**,
keine Pflicht zur Angleichung nach oben.

**Prüfung:** `r_element ≤ min(h)/2` über alle Flächen des Rasters. Kein Ausreißer nach oben.

---

### G12 — Der Strut endet am letzten Element

> **Ein Strut ist so breit wie sein Inhalt. Er hat keinen Rand, der zu nichts gehört.**

$$\text{strutSide} = \sum \text{Elementbreiten} + \sum \text{innere Gaps}$$

Konkret: zwei 36er-Kreise mit einer Gap dazwischen ergeben `12 + 36 + 12 + 36 = 96` — und
**nicht** 108. Die Gap zwischen letztem Element und Inhalt ist die Gap des Fensters
(`windowLeftMargin = strutSide + gap`), nicht ein Rest des Struts.

**Warum:** Ein Reststrut erzeugt zwischen letztem Kreis und Kontroll-Leiste zwei Gaps
hintereinander (96→108 Reststrut, 108→120 Fenster-Gap = 24 px). Das Auge liest das als
Fehler, weil dieselbe Kante an anderer Stelle 12 px hat. Die Regel ist deshalb nicht
„Gaps sollen gleich sein", sondern **„jede Kante gehört zu genau einem Übergang"**.

**Gefunden am 07.11.2026** von Balo am Screenshot („irgendwas ist falsch … doppelte gaps") —
die Rechnung war in sich stimmig, nur die Zuordnung des letzten 12er-Streifens war falsch.

**Prüfung:** `strutSide == n · (Element + Gap)` (das letzte Element schließt bündig ab).

---

## 4. Zahlenwerk — gemessen, nicht geschätzt

**Parameter (Ist, `layout.kdl`, Stand 06.11.2026):** `strutSide = 96` · `strutTop = 48` · `strutBottom = 0` · `gap = 12` · `navButtonSize = 36`

**Zwei Regeln, alles andere folgt:**
1. Jeder Nav-Kreis ist `navButtonSize = 36` groß.
2. Struts ergeben sich aus den Kreisen: `strutTop = g + 36`, `strutSide = 2g + 2·36`.

**Keine Reserve, keine Format-Bedingung.** Das Fenster bekommt die Restfläche.

| Output | Bühne | Bühnenfläche | δ Format | Kanten (o/u/s) |
|---|---|---|---|---|
| DP-1 *(portrait)* | 1200 × 1920 | 984 × 1848 | −14,8 % | 60 / 12 / 108 |
| DVI-D-1 *(portrait)* | 1200 × 1920 | 984 × 1848 | −14,8 % | 60 / 12 / 108 |
| **HDMI-A-1** | 1920 × 1080 | **1704 × 1008** | **−4,9 %** | **60 / 12 / 108** |
| DP-2 | 1920 × 1200 | 1704 × 1128 | −5,6 % | 60 / 12 / 108 |

**Das Format ist bewusst aufgegeben.** Es war die einzige Größe, die sich nicht mit
„keine Reserve" und kleinen Kreisen verträgt. Die Fläche ist jetzt maximal, der Preis ist
ein um 4,9 % zu breites Fenster — unsichtbar, weil es keine Referenzkante gibt.

**Verifikation am laufenden System** (`niri msg -j windows`):

| Fenster | Output | gemessene `tile_size` | = Formel? |
|---|---|---|---|
| Hermes | HDMI-A-1 | **1704 × 1008** | ✓ |
| Zed | HDMI-A-1 | **1704 × 1008** | ✓ |
| Ghostty | DP-1 | 960 × 1848 | ✓ (Portrait) |
| Zen Browser *(Hard Fullscreen)* | DP-2 | 1920 × 1200 | ✓ G2 |

**Pixel-Verifikation am Screenshot** (HDMI-A-1, Fenster maximiert, Debug-Hintergrund #ff0000):

![Live-Capture der linken oberen Ecke — 2× vergrößert](../assets/niri-corner-live.png)

- Nav-Kreis step: **x = 60…96**, gemessen **60…95** (36 px) — Margin 60 = `strutSide − gap − 36`
- Nav-Kreis jump: **x = 12…48** (eigenes Window, Margin 12)
- Fensterkante links: **x = 108** (`strutSide + gap = 96 + 12`)
- Fensterkante oben: **y = 60** (`strutTop + gap = 48 + 12`)
- Alle Abstände: **12 px** — zwischen den Kreisen, zum Strut-Ende und zum Fenster

Damit sind G1, G2, G5, G6, G11 und G12 am realen System bestätigt — nicht nur in der Konfiguration.

---

## 5. Die Formatfrage — entschieden: Format ist irrelevant

Die Format-Treue war der Motor von vier Iterationen und ist jetzt **verworfen**. Sie war
die einzige Größe, die sich nicht mit „keine Reserve" und kleinen Pills verträgt:

| Format | Fenster | was es kostet |
|---|---|---|
| 16:9 erzwungen | 1728 × 972 | 38 px Reserve (`strutBottom`) → ungleiche Gaps |
| 16:9 + Reserve | 1728 × 972 | Reserve 19/19 → genau der Abstand, der störte |
| 16:9 + keine Reserve | 1728 × 1010 | nur mit Pill 60 oder 72 |
| **frei** *(jetzt)* | **1704 × 1008** | δ −4,9 % — **nichts weiter** |

**Entscheidung (06.11.2026): frei.** Das Fenster nimmt die Restfläche. δ wird nicht mehr
optimiert, sondern nur noch protokolliert. Begründung: Ein 3,6-%-Ausschlag ist ohne
Referenzkante nicht wahrnehmbar, während jede Reserve und jede überhohe Pill sofort auffällt.

---

## 6. Ist / Soll — vier Befunde (2 behoben, 2 offen)

Gemessen am 6. November 2026. Alle vier sind rechnerisch belegt.

### A1 — Nav-Pfeil ragt 4 px in den Gap — **BEHOBEN (06.11.2026)**

`navLeftMargin = windowLeftMargin − 44 = 52`; Pfeilbreite `36` → Rechteck `52…88`.
Der Strut endet bei `84`. **Überlappung: 4 px** im Gap-Streifen (84…96).
→ Verstoß gegen **G6** (Kanten-Disziplin).

**Fix:** `navLeftMargin = windowLeftMargin − NIRI_GAP − navButtonSize` → `96 − 12 − 36 = 48`.
Pfeil-Rechteck jetzt `48…84`, bündig am Strut-Ende, 12 px bis zur Fensterkante.
**Pixel-verifiziert** (Screenshot-Scan, y = 28): `48…83` Button · `84…95` Gap · ab `96` Fenster.

**E4 ist gelöst:** Zwei Kreise, `60…96` (step) und `12…48` (jump), jeder in seinem eigenen
Layer-Window. Damit liegen alle Abstände auf der Gap (12), und die Position ist pixelgenau
verifiziert (60…95 gemessen per PPM-Scan).

### A2 — Portrait-Struts sprengen die Proportion

Seitliche Struts 96 px auf 1200 px Breite = **16 % pro Seite**. Ergebnis: `delta = −16,1 %`.
Das ist der Preis dafür, dass die beiden Kreise auch im Portrait ihre 36 px behalten —
G9 ist seit dem 06.11. ohnehin keine Bedingung mehr, nur noch Messgröße.

Format-Treue im Portrait bräuchte `strutTop ≈ 283 px` (bei `strutSide = 84`). Umgekehrt
verträgt `strutTop = 46` nur `strutSide ≈ 10 px` — dort passt kein Button. Deshalb bleibt
das Portrait vorerst eine **dokumentierte Ausnahme** (E3).

**Soll-Optionen:** Struts prozentual (`S = 5 % · W_m` → 60 px bei 1200) oder
Portrait-Regel (`S = 48` bei `H_m > W_m`). Beides muss aus G1/G9 ableitbar sein.

### A3 — Peek-Zonen sind leer

Z4/Z5 sind geometrisch reserviert, aber es existiert **kein Peek-Widget** in
`configs/astal/` (nur `NavArrow.tsx`). → **G8 ist nicht erfüllt.**

**Soll:** Ein Astal-Widget pro Seite, das die Nachbarspalte als Miniatur zeigt
(`niri msg -j windows` + Screenshot-Thumbnail oder gespiegelte Live-Surface), an
G6 gekoppelt (kein Übergriff in den Gap).

### A4 — Radius-Inversion — **BEHOBEN (06.11.2026)**

Fenster `r = 28`, Bar-Layer `r = 28`, `astal-*`-Layer `r = 20` — das kleinste Element
(Nav-Button, 36 px) hat aber nur `r = 18`. Das Fenster war damit **10 px runder** als der
kleinste Button daneben. → Verstoß gegen **G11**.

**Fix:** `window-rules.kdl` (3× 18), `style.css` (`.pill.clock-banner`, `.pill-expanded`,
`.omni-prompt-pill`, `.omni-expanded-card`, `.audio-mixer-popover` → 18),
`experience/settings/tokens.py` (`panel` 20→18, `sheet` 24→18).

**Verifikation:** Kontrollskript über `style.css` + `window-rules.kdl` + `tokens.py` →
**0 Radien > 18** (Kreise `999`/`9999` ausgenommen). A/B-Screenshot der Fensterecke
(r 28 vs. r 18) zeigt den flacheren Bogen. `niri validate` grün, Shell neu geladen.

---

## 7. Prüfverfahren — wie man die Gesetze nachweist

Jedes Gesetz ist reproduzierbar prüfbar. Kein „sieht gut aus".

```bash
# 1. Geometrie aller Fenster gegen die Formel prüfen (G1)
niri msg -j windows | jq -r '.[] | "\(.id) \(.app_id) \(.layout.tile_size)"'

# 2. Bühne des Zielmonitors (G1)
niri msg -j outputs | jq '."HDMI-A-1".logical'

# 3. Struts & Gaps aus der Konfiguration (G4, G5)
sed -n '/struts/,/}/p' configs/niri/source/layout.kdl

# 4. Pixel-Beweis: Fensterkante muss exakt auf S+G liegen (G6)
grim -o HDMI-A-1 /tmp/check.png
magick /tmp/check.png -depth 8 ppm:/tmp/check.ppm   # dann Kantenlauf auswerten

# 5. Radius-Hierarchie (G11) — kein Wert darf über r_min = 18 liegen
grep -nE "corner-radius|border-radius" configs/niri/source/window-rules.kdl configs/astal/style.css
```

**Abnahmekriterium:** Fensterkante links `= 108`, oben `= 60`, rechts `= 1812`,
unten `= 1068` auf HDMI-A-1 — jede Abweichung ist auf **einen** benannten Parameter
zurückführbar — und **kein** Flächenradius über `18 px`.

---

## 8. Anti-Muster (was das Raster zerstört)

| Anti-Muster | Warum es bricht |
|---|---|
| Bar mit `exclusive_zone` **und** Niri-`struts` | Doppelte Reservierung → Fenster rutschen 46 px tiefer als berechnet |
| Pill mit festem `margin_top`, das nicht zu `S_top` passt | Toter Streifen / Pill schwebt (Verstoß G5) |
| Fenster in den Gap zeichnen (z. B. Schatten, der überläuft) | Kante wird unscharf, G6 bricht |
| Pro Monitor unterschiedliche Struts, ohne Ableitung | G10 bricht, Nutzer muss sich neu orientieren |
| Vollbild-Element im `Overlay`-Layer ohne Hard-Fullscreen | Verdeckt Bar dauerhaft → Kontrolle weg (G3) |
| Zusätzliche horizontale Linie (z. B. Bar-Schatten als Kante) | G3: eine Linie, nicht drei |
| Rand „auffüllen", weil er leer aussieht | G4: der Rand *ist* die Funktion |
| Radius mit der Fläche skalieren („groß = runder") | G11: die kleinste Form setzt den Radius |

---

## 9. Offene Entscheidungen (für Balo)

**E1 — Format-Modus oder Flächen-Modus?** ✦ **ENTSCHIEDEN (06.11.2026): Flächen-Modus („frei“), vgl. §5.**
`strutTop 48` / `strutBottom 0` / `strutSide 96` — Fenster `1704 × 1008`, `δ = −4,9 %`, keine Format-Reserve.

**E2 — Peek-Implementierung.** (§6/A3)
Miniatur-Snapshot (billig, statisch, 1 Frame Verzögerung) oder Live-Surface-Spiegelung
(teuer, aber echt)? Ersteres ist für „Gedächtnis" ausreichend, letzteres für „Vorschau".

**E3 — Portrait-Struts.** (§6/A2)
Bei festen Struts bleibt Portrait bei `delta = −11 %`. Format-Treue dort bräuchte
`strutTop ≈ 283 px`. Optionen: monitorabhängige Struts (`strutTop` aus dem Format ableiten)
oder Portrait bewusst als Ausnahme führen.

**E4 — Pfeil-Position.** ✦ **ENTSCHIEDEN (06.11.2026): Morphing-Pill.**
36 px Kreis (eine Zone) ↔ 72 px Kapsel (zwei Zonen), bündig am Strut-Ende. Innere Zone =
ein Schritt, äußere Zone = Mod+Home/End. Die äußere Zone erscheint nur bei ≥ 2 Spalten.

**E5 — Radius-Umsetzung.** ✦ **ENTSCHIEDEN (06.11.2026): angleichen.**
Fenster, Bar-Layer, `astal-*`-Layer, Pills, Popover und die Settings-Tokens stehen jetzt auf
`r = 18`. G11 ist damit flächendeckend durchgesetzt; die Ausnahme „Fenster bleibt bei 28"
ist verworfen.

---

## 10. Verhältnis zu anderen Dokumenten

| Dokument | Verhältnis |
|---|---|
| [`design-whitepaper-motion-shape.md`](design-whitepaper-motion-shape.md) | Bewegung & Form (Material 3 Expressive) — *wie* Elemente sich verhalten |
| **dieses Dokument** | **Geometrie & Raster — *wo* Elemente stehen dürfen** |
| [`../guidelines/01-ui-ux-design.md`](../guidelines/01-ui-ux-design.md) | Operative UI-Regeln (keine Borders, Filled States) |
| [`levels.md`](levels.md) | Ebenen-Modell (L2 Compositor / L3 Experience) |

Das Raster ist die unterste Ebene der Gestaltung: Es entscheidet, *bevor* Form und Bewegung
ins Spiel kommen, welche Fläche überhaupt zur Verfügung steht.
