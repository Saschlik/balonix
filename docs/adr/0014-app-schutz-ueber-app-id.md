# ADR-0014: App-Schutz über `app_id` und PID-Ownership — nicht über Wortlisten

**Status**: 📝 Proposed (Konzept, noch keine Freigabe) · **Date**: 2026-11-11 · **Author**: Sascha (with Hermes)
**Löst auf:** Widerspruch zwischen `AGENTS.md` §11.3 („niemals wachsende `starts_with()`/`contains()`-Wortlisten")
und dem realen Zustand der Schutzschranke in `layer6_talents/apps.rs` (neun Commits F-108…F-116 in drei Tagen,
jeder mit einem neuen Wort).

---

## Context

### Was in drei Tagen passiert ist

| Commit | Was hinzukam |
|---|---|
| `79c982b` | `"balo"`, `"herdr"`, `"ghostty"`, `"agy"`, `"opencode"` in `PROTECTED_APPS` |
| `c0fde7f` | Satzzeichen-Trim-Liste, deutsche Imperative (`schliess`, `beend`, `stopp`) |
| Arbeitsbaum | `is_protected_app_id`, Unicode-Satzzeichen, Pfad-Behandlung, Tippfehler `opne` |

Neun Commits, jedes Mal ein Wort oder eine Satzzeichen-Variante mehr. Das ist genau das Muster, das
`AGENTS.md` §11.3 verbietet:

> „Baue **niemals** wachsende `starts_with()`/`contains()`-Wortlisten für Tippfehler oder Slang.“

Die Liste ist nicht verschwunden — sie ist in die **Sicherheitsschicht** gewandert. Das ist schlechter als
vorher: eine Wortliste in der Intent-Erkennung ist hässlich, eine Wortliste in der Schutzschranke gibt
**falsche Sicherheit**.

### Vier gemessene Defekte der aktuellen Umsetzung

Alle vier sind nachprüfbar (isolierter `rustc`-Lauf gegen die echte `PROTECTED_APPS`-Liste):

| Defekt | Ursache | Wirkung |
|---|---|---|
| `"s"` → geschützt | zwei `len() >= 7`-Guards waren durch ungeschützte Duplikate derselben Prüfung wirkungslos | fail-safe, aber der Code behauptet eine Prüfung, die nicht stattfindet |
| `.xwayland-satel` (14 Zeichen) | Linux kürzt `comm` auf 15 Zeichen | nur durch Präfix-Vergleich zu retten (jetzt gelöst) |
| `.ghostty-wrappe` | Nix verpackt in `.{name}-wrapped` | nur durch Suffix-Strip zu retten (jetzt gelöst) |
| X11-Apps teilen eine PID (`xwayland-satellite`) | `kill spotify` trifft den Server | `SIGTERM` auf die Fenster-PID tötet **alle** X11-Clients (F-115, nur teilweise gelöst) |

### Der eigentliche Grund: zwei Fragen in einem Codepfad

Der Code beantwortet zwei Fragen, die nichts miteinander zu tun haben, mit demselben Werkzeug (Textmatching):

| Frage | Charakter | Werkzeug |
|---|---|---|
| **Q1 — Was will der Nutzer?** | unscharf, mehrsprachig, Tippfehler, Slang | semantische Stufe (`match`/`planner`/`llm`) |
| **Q2 — Darf dieser Prozess sterben?** | hart, deterministisch, faktenbasiert | Identität: `app_id`, PID, `/proc` |

Weil Q1 mit Wortlisten beantwortet wurde, wächst die Liste mit jedem Tippfehler.
Weil Q2 mit Textmatching auf **Nutzerworte** beantwortet wurde, ist sie umgehbar (`mitchellh`, `com`) und
braucht trotzdem dauerhaft Pflege.

Beweis im Code: die „erste Schranke“ prüft die *Worte des Nutzers*, die „zweite Schranke“ die *echte `app_id`*.
Nur die zweite ist verlässlich. Die erste ist eine Heuristik, die man für immer mitfüttern muss.

---

## Decision

**Trenne Q1 und Q2. Q2 wird eine reine Identitätsprüfung gegen eine deklarative Liste, Q1 bleibt semantisch.**

### Regeln

**R1 — Eine Frage, eine Funktion.**
`is_protected_app_id()` ist die einzige Stelle, die „darf sterben?“ beantwortet. Erstprüfung,
Fensterprüfung und `/proc`-Scan rufen sie auf. *(umgesetzt in `c986b47`)*

**R2 — Identität deterministisch, Absicht semantisch.**
Das Sicherheits-Gate bekommt **keine** Tippfehler-Aliase. Der deterministische Pfad akzeptiert nur die
kanonischen Verben (`open`/`close`/`kill` + die etablierten deutschen Formen). Alles andere geht an
`match`/`llm`. Ein Tippfehler darf nie ein Sicherheitsentscheid sein.

**R3 — Die Schutzliste ist Konfiguration, kein Code.**
`PROTECTED_APPS` wird eine Nix-Option (`balonix.agent.protectedApps`). Eine neue geschützte Anwendung
ist dann **eine Zeile Nix mit Review** — kein Code-Patch mit neun Tests.

**R4 — PID-Ownership statt Namensraten.**
`SIGTERM` geht nur an eine PID, die (a) aus einem Niri-Fenster stammt, (b) dessen `app_id` ungeschützt ist,
(c) deren `comm` ungeschützt ist und (d) die **genau ein** Fenster trägt. Geteilte PIDs (X11) werden
ausschließlich über `niri msg action close-window --id` behandelt.

**R5 — Jede Sperre hat einen Test mit genau dem Fehler, der sie nötig gemacht hat.**
Kein Test, der nur die glückliche Formulierung prüft.

### Was wir ausdrücklich **nicht** tun

- Keine neuen Wörter in einer Typo-Liste im Gate.
- Kein `SIGTERM` auf eine PID, deren Ownership nicht eindeutig ist.
- Keine Hotfix-Einträge in `PROTECTED_APPS` ohne ADR-Bezug.

---

## Consequences

**Gewinn**
- Neue geschützte App: 1 Zeile Nix statt Code-Patch + Testreihe.
- Tippfehler kosten keinen Commit mehr — sie sind Aufgabe des Modells, nicht der Schranke.
- Die letzte Schranke bleibt deterministisch und damit auditierbar, auch wenn ein Modell falsch routet.

**Kosten**
- Ein Nix-Option → Orchestrator-Pfad muss gebaut werden (generierte JSON zur Build-Zeit, Fallback auf das eingebaute `const`).
- Zwei bestehende Duplikate bleiben vorerst: `route.rs` (`is_studio_reflex`) und `studio.rs` (`classify_nightlight`) führen je eine eigene Nachtlicht-Wortliste. Vereinheitlichung ist Schritt 5.

**Risiko**
- Wird R2 zu früh umgesetzt (Aliase entfernt, semantische Stufe noch nicht abgedeckt), verschlechtert sich
  die Erkennung echter Tippfehler. Deshalb steht R2 **nach** R3/R4 im Migrationsplan.

---

## Migrationsplan

1. [x] **Eine Regel, eine Funktion, ein Test.** `is_protected_comm` auf drei benannte Fälle reduziert,
   `AppVerb`-Enum statt sechs Wortlisten, `classify_nightlight` als reine Funktion. (`c986b47`)
2. [ ] **Schutzliste als Nix-Option.** `balonix.agent.protectedApps` → `state/generated/agent-protection.json`;
   Orchestrator liest sie beim Start, Fallback auf das eingebaute `const`. Ein Test prüft, dass die
   generierte Liste die eingebaute ablösen kann.
3. [ ] **Tippfehler-Aliase raus aus dem Gate.** `opne`/`oeffne` aus `AppVerb::parse` entfernen, sobald
   `match` sie abdeckt (Fixture-Nachweis nötig, sonst Rückschritt).
4. [ ] **Kill-Pfad auf Ownership.** `SIGTERM` nur bei eindeutiger PID-Ownership; X11-Shared-PID immer
   über `close-window`. Test ohne echtes Beenden (Fixture-Fensterliste).
5. [ ] **Nachtlicht-Wortliste vereinheitlichen.** `route.rs`/`is_studio_reflex` ruft `classify_nightlight`.
6. [ ] **Fixture-Tabelle statt Wortliste.** 20 echte Äußerungen pro Schutzfall als Testdaten,
   inklusive Tippfehler und Mischsprache — ohne dass Produktionscode sie kennt (§11.1).
