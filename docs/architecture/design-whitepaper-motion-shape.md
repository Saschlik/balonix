# Material 3 Expressive Motion & Shape für Balonix mit Niri-Blur – Physikalische Herleitung und Design-Whitepaper

> **Stack-Hinweis (ADR-0007 / ADR-0009 / G11):** Der aktive UI-Stack ist **AGS4 / Astal (GTK4 CSS)** (`configs/astal/`) sowie **GTK4 / Libadwaita** (`experience/settings/`). Nach **G11** (`niri-grid-whitepaper.md`) gilt für alle großen Flächen und Fenster verbindlich der Radius-Deckel **$r \le 18\text{ px}$**.

## 1. Zielsetzung und Kontext

Balonix ist ein NixOS-basiertes, lokal reguliertes Agenten-System mit einer klaren Vier-Ebenen-Architektur:
1. **Level 0 (Secrets & Identity):** Verschlüsselte Anmeldedaten und Schlüssel (`~/balonix-personal/level0-secrets/`).
2. **Level 1 (Platform & Foundation):** Bootloader (Lanzaboote UKI), LUKS2/TPM2 und Kernel.
3. **Level 2 (System & Capabilities):** Systemd-Dienste, Audio, Netzwerk, Rust-Orchestrator und Niri-Kompositor-Integration.
4. **Level 3 (Experience & Interaction):** Benutzeroberfläche (AGS4 / Astal GTK4, Settings 2.0 Libadwaita, Desktop-Panels, Agent-Omni-UI).

Ziel dieses Whitepapers ist es, die Animations- und Formensprache (Motion & Shape) von **Material 3 Expressive** physikalisch fundiert herzuleiten und konsistent in die Level-3-Ebene von Balonix zu integrieren. Dabei verbinden wir die Prinzipien von Material Design 3 mit den Fähigkeiten des Wayland-Compositors **Niri** (Backdrop-Blur, Opacity und Corner Radii) und dem **AGS4/Astal-GTK4-Theme** (ohne Borders: `border: none`).

Balonix pflegt einen wissenschaftlichen Ansatz: Bei Widersprüchen zwischen der empirischen M3-Dokumentation und physikalischer Strenge bevorzugt Balonix die physikalisch plausible Formulierung. Abweichungen werden in diesem Dokument explizit benannt.

---

## 2. Material 3 Expressive Motion – Systemüberblick

### 2.1 Motion Physics System
Material 3 Expressive wendet sich von klassischen, rein zeitbasierten Easing-Funktionen ("Easing + Duration") ab und führt ein **federbasiertes Motion-System (Spring Physics)** ein. Im echten Feder-Dämpfer-System wird die Bewegung nicht durch eine feste Dauer bestimmt, sondern ergibt sich dynamisch aus:
- **Federsteifigkeit ($k$):** Bestimmt die Rückstellkraft. Höhere Werte beschleunigen die Bewegung.
- **Dämpfung ($c$):** Wirkt der Bewegung entgegen. Bestimmt das Ausmaß des Überschwingens (Bounce).
- **Anfangsgeschwindigkeit ($v_0$):** Die Geschwindigkeit des Elements beim Start der Transition.

UI-Elemente verhalten sich dadurch wie mechanische Massen-Feder-Systeme: Sie beschleunigen sanft, überwinden Reibung, schwingen gegebenenfalls kurz über ihr Ziel hinaus (Overshoot) und pendeln sich harmonisch ein.

### 2.2 Motion Schemes: Expressive vs. Standard
Das System deklariert zwei Bewegungsschemata:
1. **Expressive:** Lebendig und schwungvoll (bouncy). Vorgesehen für Hero-Elemente, primäre Navigationsübergänge, Dialog-Popups und zentrale Agent-Interaktionen. Es vermittelt Dynamik und Reaktionsfreudigkeit.
2. **Standard:** Zurückhaltend und funktional. Weist eine kritische bis leichte Überdämpfung auf (kein Bounce). Vorgesehen für rein utilitäre Systemelemente (z. B. systemnahe Log-Fenster, Terminal-Popups, Fehlerdiagnosen).

Unter Balonix wird dieses Schema zur visuellen Codierung genutzt: Level-3-UX-Elemente nutzen primär *Expressive*, während administrative und systemnahe Warnungen des Level-2-Systemkerns das *Standard*-Schema nutzen, um Seriosität und technische Nüchternheit zu signalisieren.

### 2.3 Spatial vs. Effects Spring Tokens
Animationsparameter werden semantisch nach ihrer physikalischen Natur getrennt:
- **Spatial Tokens (Räumliche Parameter):** Animieren translationale und skalierende Eigenschaften wie Position ($x, y$), Größe, Rotation und Eckenradien. Sie weisen im Expressive-Schema einen sichtbaren Bounce (Überschwinger) auf, um Trägheit und Masse zu simulieren.
- **Effects Tokens (Nicht-räumliche Parameter):** Animieren rein optische Phänomene wie Farbe, Opazität (Transparenz) und Blur-Stärken (Weichzeichnung). Da Licht und Durchlässigkeit in der physikalischen Realität keine mechanische Trägheit oder Federkräfte besitzen, verlaufen diese Transitionen streng monoton ohne Überschwinger.

### 2.4 Web-Konvertierung: Springs → Cubic-Bezier
Da CSS-Transitions und Standard-Web-APIs keine echten Differenzialgleichungssysteme zur Laufzeit lösen, übersetzt die M3-Spezifikation die Feder-Bewegungen für Web-Frontends in angenäherte **Cubic-Bézier-Kurven** mit festen Zeitdauern ($T$):

| Balonix / M3-Token | Cubic-Bézier-Kurve | Standard-Dauer ($T$) |
| :--- | :--- | :--- |
| **Spatial Fast** | `cubic-bezier(0.42, 1.67, 0.21, 0.90)` | 350 ms |
| **Spatial Default** | `cubic-bezier(0.38, 1.21, 0.22, 1.00)` | 500 ms |
| **Spatial Slow** | `cubic-bezier(0.39, 1.29, 0.35, 0.98)` | 650 ms |
| **Effects Fast** | `cubic-bezier(0.31, 0.94, 0.34, 1.00)` | 150 ms |
| **Effects Default** | `cubic-bezier(0.34, 0.80, 0.34, 1.00)` | 200 ms |
| **Effects Slow** | `cubic-bezier(0.34, 0.88, 0.34, 1.00)` | 300 ms |

---

## 3. Physikalische Herleitung der Spring-Bewegung

### 3.1 Mathematisches Modell: Der gedämpfte harmonische Oszillator
Die Dynamik eines UI-Elements der Masse $m$ unter dem Einfluss einer Rückstellfeder mit Steifigkeit $k$ und einer Dämpfungskraft mit Koeffizient $c$ wird durch eine lineare homogene Differenzialgleichung 2. Ordnung beschrieben:

$$m \ddot{x}(t) + c \dot{x}(t) + k x(t) = 0$$

Hierbei repräsentiert $x(t)$ die Auslenkung (Abweichung von der Zielposition) zum Zeitpunkt $t$. Für UI-Animationen setzen wir die symbolische Masse normierend auf $m = 1$. Die Bewegung wird maßgeblich durch das dimensionslose Dämpfungsverhältnis $\zeta$ (Zeta) charakterisiert:

$$\zeta = \frac{c}{2\sqrt{m k}} = \frac{c}{2\sqrt{k}}$$

Je nach Wert von $\text{\zeta}$ unterscheiden wir drei physikalische Zustände:
1. **Unterdämpft ($\zeta < 1$):** Das System schwingt um die Ruhelage. Dies erzeugt den für *Expressive Spatial* erwünschten "Bounce-Effekt".
2. **Kritisch gedämpft ($\zeta = 1$):** Das System kehrt in kürzester Zeit ohne Oszillation in die Ruhelage zurück.
3. **Überdämpft ($\zeta > 1$):** Das System nähert sich langsam und kriechend (monoton) der Ruhelage. Dies entspricht dem Verhalten von *Effects-Tokens*.

### 3.2 Analytische Lösung für den unterdämpften Fall ($\zeta < 1$)
Unter der Annahme der Anfangsbedingungen $x(0) = x_0$ und $\dot{x}(0) = v_0$ lautet die Lösung der Differenzialgleichung:

$$x(t) = A e^{-\zeta \omega_0 t} \cos(\omega_d t + \phi)$$

wobei:
- $\omega_0 = \sqrt{\frac{k}{m}} = \sqrt{k}$ die ungedämpfte Eigenkreisfrequenz ist.
- $\omega_d = \omega_0 \sqrt{1 - \zeta^2}$ die gedämpfte Eigenkreisfrequenz ist.
- $A = \sqrt{x_0^2 + \left(\frac{\zeta \omega_0 x_0 + v_0}{\omega_d}\right)^2}$ die Anfangsamplitude darstellt.
- $\phi = \arctan\left(-\frac{\zeta \omega_0 x_0 + v_0}{\omega_d x_0}\right)$ die Phasenverschiebung ist.

Das Element überschwingt die Ruhelage $x(t) = 0$, wenn die Kosinusschwingung ihr Vorzeichen wechselt. Die maximale Amplitude des ersten Überschwingers (Overshoot) lässt sich über das logarithmische Dekrement bestimmen. Die wahrgenommene Animationsdauer $T$ entspricht der Einschwingzeit $t_{\text{settle}}$, bei der die Amplitude dauerhaft unter eine visuelle Schwelle (z. B. 0.5 Pixel oder 1% des Gesamtweges) fällt:

$$|x(t_{\text{settle}})| < \epsilon \implies t_{\text{settle}} \approx \frac{\ln(1/\epsilon)}{\zeta \omega_0}$$

Unter Balonix modellieren wir die Tokens wie folgt:
- **Expressive Fast Spatial:** Hohes $k$ (schnelle Frequenz $\omega_0$), moderates $\zeta \approx 0.65$ (ausgeprägter, aber schnell abklingender Bounce).
- **Expressive Default Spatial:** Mittleres $k$, $\zeta \approx 0.70$.
- **Expressive Slow Spatial:** Niedriges $k$ (trägere Bewegung), $\zeta \approx 0.75$.

### 3.3 Entsprechung zu Cubic-Bézier-Kurven
Eine Cubic-Bézier-Transition ordnet dem normierten Zeitfortschritt $t \in [0, 1]$ einen Animationsfortschritt $s(t) \in [0, s_{\text{max}}]$ zu. Sie wird über zwei Kontrollpunkte $P_1(x_1, y_1)$ und $P_2(x_2, y_2)$ definiert.

Physikalisch interpretieren wir $s(t)$ als normierten zurückgelegten Weg: $s(t) = 1 - \frac{x(t)}{x_0}$. 
Bei der Kurve `cubic-bezier(0.42, 1.67, 0.21, 0.90)` liegt der Y-Wert des ersten Kontrollpunkts mit $y_1 = 1.67$ über dem Zielwert von $1.0$. Dies führt dazu, dass die Funktion $s(t)$ im Intervall temporär Werte größer als $1.0$ annimmt ($s(t) > 1.0$), was einer physikalischen Auslenkung über den Zielpunkt hinaus entspricht. Dies bildet mathematisch die erste Halbwelle der unterdämpften Schwingung ($\zeta < 1$) ab.

Da Cubic-Bézier-Kurven Polynome 3. Grades sind, können sie keine echten periodischen Oszillationen darstellen. Sie bilden lediglich die erste Phase des Überschwingens und das anschließende Zurückpendeln ab, bevor sie bei $s(1.0) = 1.0$ künstlich abschneiden.

---

## 4. Material 3 Shape-System – Formensprache als Geometrie

### 4.1 Corner Radius Scale (mit verbindlichem G11-Deckel $r \le 18\text{ px}$)
Balonix adaptiert die Eckenrundungs-Skala von Material 3 als geometrische Primitive für Niri-Surfaces und GTK4/Astal-Widgets. **Verbindliche Deckelung (Gesetz G11, `niri-grid-whitepaper.md`):** Da das kleinste Raster-Element ein 36-px-Button ist ($r_{\min} = 18\text{ px}$), deckelt BalonixOS alle größeren Container und Fenster in der Produktion auf **maximal $18\text{ px}$** (statt ungedeckelter 28/32/48 dp):

| Stufe | Balonix-Token | Logischer Radius (px) | Verwendung im Desktop-Kontext |
| :---: | :--- | :---: | :--- |
| **1** | `balonix.shape.none` | 0 | Unbearbeitete Kanten, Hard Fullscreen |
| **2** | `balonix.shape.xs` | 4 | Kontextmenü-Einträge, Tooltips |
| **3** | `balonix.shape.sm` | 8 | Chips, kleine Steuerelemente, Eingabefelder |
| **4** | `balonix.shape.md` | 12 | Standard-Controls, Buttons, Slider-Handles |
| **5** | `balonix.shape.lg` | 16 | Content-Karten, innere Kacheln |
| **6** | `balonix.shape.panel` | **18** *(G11-Deckel)* | Niri-Fenster, Bar-Layer, Astal-Pills, Popover, Sheets |
| **7** | `balonix.shape.full` | 999 / 9999 | Kapselformen, Kreise (36 px Nav-Pfeile, Close-Button) |

### 4.2 Symmetrie und Asymmetrie
- **Symmetrische Formen:** Werden für freistehende, isolierte Oberflächen eingesetzt (z. B. Anwendungsfenster, zentrierte Dialoge, Pill-Buttons). Sie vermitteln Eigenständigkeit.
- **Asymmetrische Formen:** Finden Anwendung bei verketteten oder verankerten Elementen sowie Gruppen-Controls (z. B. Segmented Buttons mit gerundeten Außenecken).

### 4.3 Optical Roundness (Geometrische Konzentrizität)
Beim Verschachteln von Containern führt die Verwendung desselben Eckenradius für äußere und innere Boxen zu einer optischen Verzerrung (die Ecken wirken gequetscht). Um geometrische Konsistenz zu wahren, muss der innere Eckenradius ($r_{\text{innen}}$) proportional zum Abstand bzw. Padding ($p$) reduziert werden:

$$r_{\text{innen}} = r_{\text{außen}} - p$$

*Physikalische Analogie:* Betrachten wir die abgerundeten Kanten als Äquipotentiallinien eines elektrischen oder gravitativen Feldes, das von einer Punktladung ausgeht. Die Krümmung nimmt mit abnehmendem Abstand zum Zentrum (also nach innen) stetig ab. Nur durch Einhaltung dieser Formel bleibt die Energiedichte im Zwischenraum homogen.

*Beispiel für Balonix (G11-konform):* Wenn eine äußere Card oder ein Popover einen Radius von $18\text{ px}$ besitzt und ein Padding von $6\text{ px}$ nutzt, erhalten die inneren Controls einen Radius von $18 - 6 = 12\text{ px}$ (`sm`/`md`).

```
       Äußerer Radius r_außen = 18px
      ┌──────────────────────────────┐
      │  Padding p = 6px             │
      │  ┌────────────────────────┐  │
      │  │                        │  │
      │  │  Innerer Radius        │  │
      │  │  r_innen = 12px        │  │
```

*Spezialfall Geteilte Kacheln / „Buttons in Buttons“ (AGS4/Astal Split Tiles):*
Wenn ein geteilter Button aus separaten interaktiven Schaltflächen besteht, die schwebend in einer Kachel sitzen (Abstand $p = 4\text{ px}$):
- Der äußere Kachel-Radius $r_{\text{außen}}$ beträgt $16\text{ px}$–$18\text{ px}$.
- Die inneren Schaltflächen erhalten $r_{\text{innen}} = r_{\text{außen}} - 4\text{ px}$ ($12\text{ px}$ bzw. $14\text{ px}$).
Dieser geometrische Parallelismus erzeugt einen ruhigen, konzentrischen Kurvenverlauf ganz ohne Trennlinien oder Borders.

### 4.4 Formfamilien: Rounded vs. Cut
- **Rounded Family:** Weiche Kreisbögen für Level-3-UX-Elemente.
- **Cut Family:** Gerade Fasen (45°) optional für administrative Level-2/Level-1-Frames (Terminal-Ausgaben, Diagnose-Frames).

---

## 5. Niri-Blur und Material 3 – Physikalisch konsistente Fusion

Der Wayland-Compositor Niri steuert die visuellen Effekte direkt auf der Surface-Ebene der Fenster über seinen Renderer. **AGS4 / Astal (GTK4 CSS)** und **Settings 2.0 (Libadwaita)** steuern das UI-Rendering. Um eine physikalisch konsistente Interaktion zu erzielen, koppeln wir Niri-Effekte und GTK4-CSS-Transitionen an dieselben Motion-Tokens.

### 5.1 Blur als rein gedämpfter Effekt
Der Übergang der Niri-Hintergrundunschärfe (Blur-Radius) zwischen einem Anfangswert $b_0$ und einem Endwert $b_1$ (z. B. beim Fokussieren eines Fensters) darf **keinen Bounce** aufweisen. Ein Überschwingen des Blurs würde bedeuten, dass der Hintergrund visuell kurzzeitig unnatürlich stark verschwimmt und wieder schärfer wird. Das wirkt unruhig.

Wir modellieren den Übergang des Blur-Radius $b(t)$ daher als rein exponentiellen Zerfall eines kritisch gedämpften Systems ($\zeta \ge 1$):

$$b(t) = b_1 + (b_0 - b_1) e^{-\lambda t} \quad (\lambda > 0)$$

In CSS/QML entspricht dies den **Effects-Tokens** (z. B. `cubic-bezier(0.34, 0.80, 0.34, 1.00)`).

### 5.2 Opacity (Deckkraft) als trägheitsloses Feld
Ähnlich wie Blur besitzt auch der Transparenzwert $\alpha(t)$ eines Fensters keine mechanische Masse. Ein Überschwingen der Deckkraft ($\alpha > 1.0$ oder Schwingungen um den Endwert) würde visuell als störendes Flackern oder kurzes Aufblitzen wahrgenommen.

Transitionen von $\alpha(t)$ werden daher strikt monoton fallend oder steigend über das **Effects-Default**- oder **Effects-Slow**-Token animiert.

### 5.3 Eckenradius als Spatial-Spring-Animation
Im Gegensatz zu Blur und Opazität repräsentieren die Eckenradien $r(t)$ von Oberflächen eine geometrische Begrenzung, die sich visuell wie eine verformbare elastische Membran verhält. Wenn ein Fenster fokussiert oder gehovert wird, darf die Kante elastisch reagieren.

Wir modellieren $r(t)$ daher als unterdämpfte Schwingung ($\zeta < 1$) unter Verwendung des **Spatial-Tokens**:

$$r(t) = r_1 + (r_0 - r_1) e^{-\zeta \omega_0 t} \cos(\omega_d t + \phi)$$

*Visuelles Verhalten:* Beim Überfahren eines Buttons mit der Maus weitet sich der Eckenradius kurzzeitig über den Zielwert von z. B. 12 dp auf 14 dp aus und federt weich auf 12 dp zurück. Dies erzeugt ein haptisches, hochgradig reaktives Bediengefühl.

### 5.4 Integrationstabelle für Niri & AGS4 / Astal (GTK4)

| UI-Parameter | Animierendes Token-Schema | Physikalisches Modell | Visueller Effekt |
| :--- | :--- | :--- | :--- |
| **Fenster-Position ($x,y$)** | `balonix.motion.spring.spatial.default` | Unterdämpft ($\zeta \approx 0.70$) | Einrasten mit dezentem Trägheits-Overshoot |
| **Fenster-Skalierung ($s$)** | `balonix.motion.spring.spatial.fast` | Unterdämpft ($\zeta \approx 0.65$) | Elastisches Aufblähen bei Klick/Hover |
| **Niri Corner-Radius ($r$)** | `balonix.motion.spring.spatial.fast` | Unterdämpft ($\zeta \approx 0.68$) | Ecken verformen sich elastisch bei Fokus |
| **Niri Backdrop-Blur ($b$)** | `balonix.motion.spring.effects.default` | Kritisch gedämpft ($\zeta = 1.0$) | Weiches, flackerfreies Einblenden der Unschärfe |
| **Fenster-Opacity ($\alpha$)** | `balonix.motion.spring.effects.default` | Kritisch gedämpft ($\zeta = 1.0$) | Monotones Ein- und Ausblenden |
| **Farb-Transitionen ($C$)** | `balonix.motion.spring.effects.fast` | Überdämpft ($\zeta > 1.1$) | Schnelles, ruhiges Ineinanderfließen |

---

## 6. Token-System für Balonix – Deklarative Spezifikation

Dieses Schema übersetzt die physikalischen Herleitungen in konkrete, plattformübergreifende Design-Tokens für BalonixOS.

### 6.1 JSON-Spezifikation (Design System Source)
Die Design-Tokens werden als Single Source of Truth in einer zentralen JSON-Datei verwaltet (z. B. zur Weiterverarbeitung durch Matugen):

```json
{
  "balonix": {
    "motion": {
      "scheme": {
        "active": "expressive",
        "expressive": {
          "spatial": {
            "fast": { "bezier": [0.42, 1.67, 0.21, 0.90], "duration_ms": 350 },
            "default": { "bezier": [0.38, 1.21, 0.22, 1.00], "duration_ms": 500 },
            "slow": { "bezier": [0.39, 1.29, 0.35, 0.98], "duration_ms": 650 }
          },
          "effects": {
            "fast": { "bezier": [0.31, 0.94, 0.34, 1.00], "duration_ms": 150 },
            "default": { "bezier": [0.34, 0.80, 0.34, 1.00], "duration_ms": 200 },
            "slow": { "bezier": [0.34, 0.88, 0.34, 1.00], "duration_ms": 300 }
          }
        },
        "standard": {
          "spatial": {
            "fast": { "bezier": [0.20, 0.80, 0.20, 1.00], "duration_ms": 200 },
            "default": { "bezier": [0.20, 1.00, 0.20, 1.00], "duration_ms": 300 },
            "slow": { "bezier": [0.30, 1.00, 0.30, 1.00], "duration_ms": 500 }
          },
          "effects": {
            "fast": { "bezier": [0.25, 1.00, 0.25, 1.00], "duration_ms": 100 },
            "default": { "bezier": [0.25, 1.00, 0.25, 1.00], "duration_ms": 150 },
            "slow": { "bezier": [0.30, 1.00, 0.30, 1.00], "duration_ms": 250 }
          }
        }
      }
    },
    "shape": {
      "none": 0,
      "xs": 4,
      "sm": 8,
      "md": 12,
      "lg": 16,
      "panel": 18,
      "full": 999
    }
  }
}
```

---

## 7. Implementierungs-Beispiele (GTK4 CSS & Python Tokens — No-Border Dogma)

> **Wichtig für GTK4:** GTK4 CSS unterstützt **keine** Web-CSS-Custom-Properties (`var(--bx-...)`) und benötigt strikt `border: none` / `outline: none` nach dem Balonix No-Border-Dogma! Stattdessen werden Tokens als Matugen `@define-color` (in `configs/astal/style.css`) sowie direkt in Python (`experience/settings/tokens.py` + dynamisches `style.css`) aufgelöst.

### 7.1 AGS4 / Astal GTK4-CSS (`configs/astal/style.css`)

```css
/* Pill / Card ohne Umrandung (No-Border-Dogma) mit M3-Transitions & G11-Deckel */
.omni-expanded-card {
  background-color: alpha(@surface_container_high, 0.92);
  color: @on_surface;
  border: none;
  outline: none;
  border-radius: 18px;
  transition:
    background-color 200ms cubic-bezier(0.34, 0.80, 0.34, 1.00),
    border-radius 350ms cubic-bezier(0.42, 1.67, 0.21, 0.90),
    opacity 200ms cubic-bezier(0.34, 0.80, 0.34, 1.00);
}

.omni-expanded-card:hover {
  background-color: @surface_bright;
  border: none;
  opacity: 1.0;
}

.action-button.active {
  background-color: @primary;
  color: @on_primary;
  border: none;
  border-radius: 12px;
}
```

### 7.2 Libadwaita Settings 2.0 (`experience/settings/tokens.py`)

In GTK4/Libadwaita werden Shape- und Spacing-Werte zentral in `experience/settings/tokens.py` definiert (u. a. `panel: 18`, `sheet: 18`, `card: 16`, `control: 12`, `chip: 8`, `capsule: 999`) und als reine CSS-Literale gerendert.

---

## 8. Kritische Abgleichung: M3-Physik vs. Physikalische Strenge

Material 3 postuliert in seinen Design-Richtlinien eine "physikalisch basierte Animation". Bei präziser wissenschaftlicher Betrachtung offenbaren sich jedoch gravierende konzeptionelle und mathematische Brüche zwischen der M3-Dokumentation und realer Physik. Balonix analysiert diese Widersprüche und definiert seinen Umgang damit.

### 8.1 Die Widersprüche im Detail

#### 1. Feste Animationsdauer ($T$) vs. Erhaltungsgesetze
*M3-Spezifikation:* Jedes Motion-Token besitzt eine fest definierte Zeitdauer (z. B. $350\text{ ms}$ für Spatial Fast).
*Physikalische Realität:* In einem echten Feder-Dämpfer-System nach Gleichung (1) ist die Zeitdauer $T$ (bis zum Erreichen der Ruhelage innerhalb einer Toleranz $\epsilon$) eine **abgeleitete Größe**. Sie hängt von der Masse $m$, der Federkonstante $k$, dem Dämpfungsgrad $c$ und vor allem von der **Anfangsgeschwindigkeit $v_0$** sowie der **Streckung (Amplitude $x_0$)** ab. 
Wird ein Element über eine weite Strecke geschleudert ($x_0$ groß), benötigt es physikalisch länger, um seine kinetische Energie abzubauen, als bei einem minimalen Ruck. Die M3-Festschreibung einer statischen Zeitdauer verletzt somit den Energieerhaltungssatz und die Newtonsche Mechanik.

#### 2. Cubic-Bézier-Interpolation vs. Gedämpfte Sinusschwingung
*M3-Spezifikation:* Zur Web-Kompatibilität werden Federbewegungen über statische Bézier-Kurven wie `cubic-bezier(0.42, 1.67, 0.21, 0.90)` angenähert.
*Physikalische Realität:* Die analytische Lösung einer unterdämpften Schwingung (Gleichung 3) enthält das Produkt einer abklingenden Exponentialfunktion und einer trigonometrischen Kosinusfunktion ($e^{-\zeta \omega_0 t} \cos(\omega_d t)$). Dies ist eine transzendente Funktion. Eine Cubic-Bézier-Kurve hingegen ist eine parametrische, polynomiale Kurve 3. Grades:

$$B(t) = (1-t)^3 P_0 + 3(1-t)^2 t P_1 + 3(1-t) t^2 P_2 + t^3 P_3$$

Ein solches Polynom kann per Definition maximal **zwei Wendepunkte** besitzen. Es ist mathematisch unmöglich, damit eine periodische Schwingung mit mehreren Nulldurchgängen (Überschwingen, Unterschwingen, Einpendeln) exakt darzustellen. Die M3-Kurven schneiden nach dem ersten Überschwingen abrupt ab, was zu einer unphysikalischen Unstetigkeit in der Beschleunigung ($\ddot{x}(t)$) am Endpunkt führt (sogenannter "Beschleunigungs-Schock").

#### 3. Trägheitslosigkeit von Zuständen
*M3-Spezifikation:* Ästhetische Richtlinien schlagen vor, Eckenradien und Skalierungen harmonisch springen zu lassen.
*Physikalische Realität:* Ein Eckenradius ist eine geometrische Eigenschaft einer Fensterbegrenzung, die keine eigene Masse besitzt. Die elastische Verformung einer Fensterkante ohne physikalische Masseverteilung zu animieren, ist eine rein visuelle Metapher.

---

### 8.2 Balonix-Entwurfsentscheidungen (Plausibilität vor Dogma)

Balonix löst diese Widersprüche durch eine pragmatische Einteilung in **Perzeptions-Physik (Wahrnehmungsästhetik)** und **Echte Simulation (System-Engine)**:

1. **Akzeptanz der Bézier-Approximation als visuelle Konvention (Level 3):**
   Auf der visuellen Interaktionsebene (Level 3 — AGS4/Astal GTK4 CSS) akzeptiert Balonix die M3-Bézier-Kurven. Der Grund ist **Recheneffizienz** und volle GPU-Komposition durch GTK4/GSK ohne CPU-Overhead für den lokalen `llama-server`-Compute-Pfad.
2. **Vermeidung des Beschleunigungs-Schocks:**
   Bei weiten translationalen Bewegungen (z. B. Öffnen/Schließen von Popovern oder Nav-Pills) vermeidet Balonix überzogene Bézier-Amplituden zugunsten sauber abgestimmter Niri-Compositor-Springs (`configs/niri/source/animations.kdl`) und gezielter GTK4-Reveal-Dauern (`ease-out-back` bei den Nav-Pfeilen).
3. **Zukünftiger Pfad zu nativer Niri-Physik (Level 2):**
   Sobald der Niri-Compositor native Unterstützung für echte physikalische Triangulationen von Fenster-Surfaces bietet, wird Balonix das CSS/Bézier-Fallback auf der Desktop-Ebene deaktivieren. Die Bewegung von Anwendungsfenstern wird dann direkt durch die Integration von Kräften (Benutzer-Mausgeschwindigkeit beim Loslassen) berechnet, wodurch sich die Dauer der Fensterbewegung vollkommen dynamisch aus der kinetischen Energie ergibt.

---

## 9. Ausblick und Erweiterungen

### 9.1 Custom Motion-Schemes für Barrierefreiheit
Balonix erweitert das M3-System um ein drittes Motion-Scheme:
- **Balonix Calm:** Für Benutzer mit visuell bedingter Reizüberflutung oder Vestibulär-Erkrankungen. Dieses Schema deaktiviert alle räumlichen Überschwinger ($\zeta \ge 1.0$) und verlängert die Dämpfungszeiten proportional, um abrupte visuelle Reize zu minimieren.

### 9.2 Formale Token-Spezifikation im Declarative Basic Law
In Phase 5 des Roadmaps (Agent & Experience) werden diese Motion- und Shape-Tokens als feste Bestandteile des deklarativen APIs (Level 2/3 Schnittstelle) festgeschrieben. Dadurch wird sichergestellt, dass der lokale Agent bei der automatischen Generierung neuer Benutzeroberflächen oder Cards keine willkürlichen Radien oder Easing-Werte deklariert, sondern sich zwingend an diese physikalisch begründete Geometrie hält.
