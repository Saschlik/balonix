# ADR-0007: Ein Toolkit — AGS4 als Shell, GTK4 für alles andere

**Status**: ✅ Accepted (revidiert 06.11.2026) · **Author**: Sascha (with Hermes)
**Ersetzt:** ADR-0007 v1 („zwei Stacks: GTK für System, Tauri für Inhalt") — **Tauri ist verworfen.**
**Löst auf:** W2 (Tauri vs. GTK) und W6 (Settings-App als Übergang)

---

## Context

Die erste Fassung dieses ADR teilte die Oberflächen in zwei Klassen: GTK4 für
System-Oberflächen, Tauri 2.0 für Inhalts-Oberflächen (Software Hub, Agent-Panel). Begründung
war „WebKit lohnt sich für medienlastige Ansichten".

Nach der Umsetzung der Einstellungs-App (11 Routen, 312 i18n-Keys, Matugen-Bridge,
`Adw.Breakpoint`-Responsive, gemessenes Raster) ist die Bilanz klarer als vorher:

- Die anspruchsvollsten Ansichten (Kartenraster, Scroll-Verhalten, Live-Werte,
  Theme-Wechsel) sind in GTK4 vollständig lösbar — auch das, was als „braucht Web" galt.
- Jeder zweite Stack bringt einen **zweiten Theme-Pfad**, ein zweites Layoutmodell, eine
  zweite Schriftglättung und eine zweite Barrierefreiheits-Kette. Genau daraus entstand der
  „Pflasterstein"-Eindruck, der zur Neufassung der Settings-App geführt hat.
- Tauri zieht WebKitGTK + Node-Toolchain in Build und Update-Fläche — für Oberflächen, die
  zu 90 % aus Listen, Karten und Formularen bestehen.

## Decision

**Genau ein Rendering-Toolkit: GTK4 + Libadwaita.** Zwei Sprachen, ein Stack:

| Schicht | Stack | Aufgabe |
|---|---|---|
| **Shell** (Level 3, Overlays) | **AGS4 / Astal** (TypeScript, GTK4) | Pill, Launcher, Notifications, OSD, Agent-Overlay |
| **Apps** (Level 3, Fenster) | **GTK4 + Libadwaita** (Python/PyGObject) | Einstellungen, First-Boot, Software Hub, Agent-Cockpit, Dialoge |

**Tauri wird nicht verwendet.** Kein WebKit, keine Node-Toolchain, kein zweites CSS-System.

**Begründung (First Principles):**

1. **Ein Theme-Kanal.** Matugen erzeugt `gtk-4.css`; AGS4 und PyGObject lesen denselben
   `CssProvider`. Ein Hintergrundbildwechsel färbt Shell **und** Apps gleichzeitig um — ohne
   Brücke, ohne Nachbau.
2. **Ein Layout-Modell.** `Adw.Breakpoint`, `Gtk.FlowBox`, `Adw.Clamp` verhalten sich in
   Shell und App identisch. Responsive wird damit eine Eigenschaft des Systems, nicht jeder
   einzelnen Fläche.
3. **Eine Barrierefreiheit.** GTK4 bringt AT-SPI, Fokusringe und Screenreader-Rollen. Ein
   Web-Frontend müsste das nachbauen — und würde es teilweise falsch machen.
4. **Kleinere Angriffs- und Update-Fläche.** Jede zusätzliche Laufzeit ist zusätzlicher
   Code, der gepatcht werden muss. Für eine Einstellungsseite ist das kein guter Tausch.
5. **Konsistenz schlägt Bequemlichkeit.** Wer zwei Systeme pflegt, baut zwei Systeme, die
   sich unterscheiden — messbar an Typo-Leiter, Radien und Abständen.

**Was „reichhaltige Ansichten" konkret heißt:** Der Software Hub zeigt Screenshots als
`Gtk.Picture` in `Gtk.FlowBox`-Kacheln, Changelogs als `Adw.ExpanderRow` mit Markdown-Text.
Das ist mehr Arbeit als `<img>` — aber es sieht aus wie der Rest des Systems und wiegt 20 MB
statt 300 MB.

**Zusatzentscheidung (W6, unverändert):** Die Einstellungs-App ist **Übergang, nicht Ziel**.
Die Zukunft ist der Katalog (ADR-0010) plus Balo; die GTK-App bleibt „Notfenster" für
Menschen, die klicken wollen, und **Quelle der Katalog-Metadaten**. Regel: **keine neue
Einstellung ohne Katalog-Eintrag.**

## Consequences

- `tauri-and-typesafe-concept.md` ist **historisch** (Status gesetzt); seine Ideen zu
  System-1-Routing leben in ADR-0006 weiter (`reflex`/`match`/`planner`).
- Software Hub und Agent-Cockpit werden als **GTK4-Apps** geplant, nicht als Tauri-Projekte.
  Kein `package.json` außerhalb von `configs/astal/`.
- Die Shell bleibt TypeScript (AGS4) — dort ist TypeScript die Sprache der Shell, nicht ein
  zweiter Rendering-Stack.
- Ein Wechsel zu einem Web-Stack bräuchte ein neues ADR **mit Messung** (RAM, Startzeit,
  Theme-Parität) — nicht einen Beschluss.
- Die GTK-App bleibt unter `experience/settings/`; jede neue Zeile braucht Takt, Zone,
  Domain und Argumente im Katalog (siehe ADR-0010/ADR-0012).
