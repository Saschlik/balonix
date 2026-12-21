# Balonix-Architektur — NixOS als Herz, Balo als Nervensystem

**Status:** Kern-Architektur umgesetzt (Takt 1–3, Katalog-Generator, `state/` + `settings/modules/**/*.nix`) · **Datum:** 06.11.2026 (Aktualisiert 11/2026) · **Ebene:** 0–3 (Querschnitt)
**Kernsatz:** *NixOS besitzt den Zustand. Balo besitzt die Absicht. Es gibt keinen zweiten Zustand.*

---

## 1. Problemdefinition

### 1.1 Was NixOS stark macht (und was wir nicht aufgeben dürfen)

1. **Ein deklarierter Zustand.** Das System ist beschreibbar, nicht nur benutzbar.
2. **Atomare Generationen.** Jede Änderung ist ein Schnappschuss; der Bootloader ist ein Undo-Knopf.
3. **Reproduzierbarkeit.** Gleiche Eingaben → gleiches System, auf jeder Maschine.
4. **Typprüfung vor der Anwendung.** `nix eval`/`nix build` finden Fehler, *bevor* das System sie erlebt.
5. **Kein Drift.** Was nicht deklariert ist, existiert nach dem nächsten Switch nicht mehr.

Das sind Eigenschaften, die kein imperative Distribution hat. Sie sind der Grund, warum BalonixOS überhaupt möglich ist.

### 1.2 Wo NixOS weh tut (die ehrliche Liste)

| # | Schwäche | Wie sie sich im Alltag zeigt |
| :--- | :--- | :--- |
| S1 | **Latenz** | Regler bewegt → 20–120 s Rebuild. Kein „Gefühl" beim Einstellen. |
| S2 | **Ausdruckslücke** | Wer kein Nix kann, kommt an 80 % der Optionen nicht heran. |
| S3 | **Zwei Schreiber** | Mutable Nutzerdateien *und* Deklaration beanspruchen dieselbe Wahrheit (in diesem Repo real: `settings/input.kdl` + Symlink → gegenseitiges Überschreiben). |
| S4 | **Fehlerdiagnose** | `infinite recursion encountered` ist für Nicht-Entwickler eine Wand. |
| S5 | **Zustand außerhalb** | Browser-Profile, Datenbanken, Caches, Secrets: Nix weiß nichts davon; Rollback kann Daten kosten. |
| S6 | **Hardware-Sonderfälle** | Pro Maschine Handarbeit, kein „probier und sieh". |
| S7 | **Einstiegshürde** | Die ersten 30 Minuten entscheiden, ob jemand bleibt. |

**Beobachtung:** S1–S7 sind *keine* Fehler von Nix. Sie sind Folgen davon, dass zwischen **Absicht** und **Zustand** keine Schicht existiert. Genau diese Schicht ist Balo.

---

## 2. Die These

> **NixOS ist das Herz: es hält den Zustand, garantiert die Transaktion und liefert das Undo.
> Balo ist das Nervensystem: es übersetzt Absicht in typisierte Werte, wählt den richtigen Takt und erklärt, was passiert ist.**

Daraus folgen drei harte Regeln, die das ganze Konzept tragen:

- **R1 — Ein Zustand.** Balo schreibt nie an Nix vorbei. Keine Parallel-Wahrheit, keine „schnelle" Kopie.
- **R2 — Drei Takte.** Jede Einstellung gehört genau einem Takt (Live / Session / Generation). Der Nutzer spürt den Unterschied nur als Reaktionszeit.
- **R3 — Jede Änderung ist eine Transaktion.** Sie hat einen Vorschau-Zustand, ein Ergebnis und einen Rückweg — auch wenn sie live angewendet wird.

---

## 3. Der Kern: drei Takte, ein Zustand

Die zentrale Einsicht: „Einstellung" ist kein einheitlicher Begriff. Es gibt drei physikalisch verschiedene Klassen — unterschieden durch **Kosten bis zur Wirksamkeit**.

| Takt | Wirksamkeit | Was passiert | Beispiele | Rückweg |
| :--- | :--- | :--- | :--- | :--- |
| **Takt 1 — Live** | ≤ 50 ms | Wert in laufenden Prozess schreiben | Lautstärke, Helligkeit, Gaps, Nachtlicht, DND | Wert zurückschreiben |
| **Takt 2 — Session** | 0,2–2 s | Komponente liest Konfiguration neu | Niri-Layout, Keybinds, PipeWire-Puffer, Matugen-Theme | vorherige Datei + Reload |
| **Takt 3 — Generation** | 20–120 s | `nix build` + `switch` | Treiber, Kernel, Dienste, Pakete, Boot, LUKS | **vorherige Generation** |

**Warum das die Latenz-Schwäche (S1) löst:** Ein Slider darf nicht auf einen Rebuild warten. Er gehört in Takt 1. Ein neuer Grafiktreiber darf *nicht* live passieren — er gehört in Takt 3. Die heutige Diskussion „Nix ist zu langsam für Einstellungen" entsteht nur, weil beides in einen Topf geworfen wird.

**Die Zuordnung ist keine Meinung, sondern eine Eigenschaft der Option.** Jede Option trägt ihr `takt`-Attribut im Katalog. Balo liest es, die UI zeigt es (dezenter Hinweis „wird übernommen…"), und niemand muss raten.

**Grenze, ehrlich benannt:** Takt 3 bleibt langsam. Das ist Physik (Kompilieren, Herunterladen, Schreiben). Balo kann die *Wartezeit* verkürzen (Hintergrund-Build, Vorschau, Ergebnis-Cache) — nicht die Arbeit. Wer Sekunden verspricht, lügt.

---

## 4. Die sechs Bausteine

### 4.1 Der eine Zustand — Option-Layer statt Dateischreiber

**Problem:** S3 (zwei Schreiber). Heute schreibt die Einstellungs-App in `.kdl`-Dateien, die auch der Nutzer von Hand bearbeitet. Ergebnis: letzter Schreiber gewinnt, Kommentare werden mitüberschrieben, Toggles heben sich selbst auf.

**Baustein:** Nix-Optionen sind die einzige Wahrheit. Die App ist **Ansicht**, nicht Schreiber.

```
Nutzer/UI → Option (typisiert, mit takt + min/max + enum)
         → nix eval --json   (Lese-API, ~200–400 ms, gecacht)
         → nix build         (Prüfung, ohne das System anzufassen)
         → switch            (Anwendung = neue Generation)
```

Drei Unterregeln:

- **R1.1 — Generierte Dateien sind markiert.** Was die App aus Optionen erzeugt, liegt in `settings/generated/*.kdl` und beginnt mit `// GENERIERT — nicht von Hand bearbeiten`.
- **R1.2 — Nutzerdateien sind unberührbar.** Eigener Kram lebt in `settings/user/*.kdl`, eingebunden über `include` (niri kann das; belegt in `configs/niri/config.kdl`). Die App liest sie, schreibt sie **nie**.
- **R1.3 — Schreibfehler sind sichtbar.** Kein `except Exception: pass` mehr. Jede Aktion liefert `{ok, error, generation}` — und die UI zeigt es.

Damit verschwindet die Überschreib-Angst strukturell: es gibt keinen zweiten Schreiber mehr.

### 4.2 Der Übersetzer — Intent-Leiter (Sprache → Option)

**Problem:** S2 und S7. „Ich will nicht 101 Schalter suchen."

**Baustein:** Eine Leiter aus neun Stufen; die Kette stoppt, sobald die Konfidenz reicht. Das Modell ist die *letzte* Stufe, nicht die erste.

| Stufe | Methode | Kosten | Zweck |
| :--- | :--- | ---: | :--- |
| 0 | Alias-Tabelle (Hash) | ~0,01 ms | „wlan aus", „dnd an" |
| 1 | Normalisierung (Umlaute, Füllwörter, Zahlwörter) | ~0,05 ms | „Mach bitte mal das WLAN aus!" |
| 2 | Token-Matching, **UND**-Semantik | ~0,1 ms | „monitor heller" ≠ „monitor dunkler" |
| 3 | Fuzzy (Trigramme + Levenshtein) | 0,2–1 ms | „lautstärk", „lautstarcke" |
| 4 | BM25 über den Katalog | 1–5 ms | 101 Zeilen ranken statt raten |
| 5 | Vektor-kNN (embeddinggemma-2) | 10–40 ms | „leiser" → Lautstärke, Mischsprache |
| 6 | Kontext-Umranking (Seite, Fokus, Verlauf) | ~0 ms | „lauter" auf der Audio-Seite |
| 7 | Slot-Füllung ohne Modell (Zahl, Einheit, Enum, Objekt) | ~0,2 ms | „auf siebzig prozent" |
| 8 | Rückfrage bei knapper Ambiguität | 0 ms | 2 Kandidaten statt falscher Sicherheit |
| 9 | LLM mit **Grammatik-Zwang** (GBNF/JSON-Schema) | Sekunden | nur wenn 0–8 scheitern |

**Zwei Eigenschaften, die ein Modell allein nie liefert:**

- **Auditierbarkeit:** „Stufe 4, Score 12,3, `audio_set_volume`, Kontext-Bonus: Audio-Seite." Jede Entscheidung ist erklärbar.
- **Testbarkeit:** 200 deutsche Sätze als Fixture → Trefferquote pro Stufe als Regressionsschutz.

**Grenze:** Stufe 5+ kostet RAM und Thermik. Deshalb bleibt sie optional und wird nur auf die Top-20 aus Stufe 4 angewendet (Hybrid), nicht auf den ganzen Katalog.

### 4.3 Der Katalog — eine Quelle für UI, Router und Audit

**Problem:** UI, Agent und Doku wissen nichts voneinander. Die App hat 11 Seiten und ~101 Backend-Aktionen; `settings/agent-tools/registry.json` enthält 4 Tools **ohne** Beschreibungen.

**Baustein:** Der Katalog wird **aus dem UI-Spec-Baum generiert** (`pages/*.py` beschreibt bereits Titel-Key, Beschreibung, `action`, `args`, min/max, Optionen). Ein Generator erzeugt daraus `settings/generated/catalog.json` mit:

```
id, titel (en/de), beschreibung, aktion, argumente (typ, min/max, enum),
takt (live|session|generation), ebene (0–3), gefahrenklasse
```

Nutzen in drei Richtungen: der Router bekommt seine Kandidaten, die UI bleibt synchron (eine neue Zeile füttert automatisch den Router), und das Audit weiß, was überhaupt möglich ist.

### 4.4 Der Vertrag — Transaktion, Vorschau, Rückweg

**Problem:** S1/S5. Änderungen sind heute „feuern und hoffen".

**Baustein:** Jede Änderung durchläuft denselben Vertrag:

```
1. Vorschlag    → Zielzustand berechnen (ohne anzuwenden)
2. Prüfung      → nix build / nix-instantiate (Takt 3) bzw. Wertebereich (Takt 1/2)
3. Vorschau     → menschenlesbarer Diff: „Gaps 12 → 20 px · Layout · sofort"
4. Anwendung    → apply → neue Generation (bei Takt 3)
5. Bestätigung  → {ok, generation, dauer}
6. Rückweg      → ein Klick: vorherige Generation / vorheriger Wert
```

Der entscheidende Unterschied zu heute: **Schritt 2 passiert vor Schritt 4.** Ein kaputtes `switch` kann so nicht mehr entstehen. `nixos-rebuild test` ist der Standard, `switch` ist eine bewusste Bestätigung.

### 4.5 Der Arzt — Diagnose statt Fehlermeldung

**Problem:** S4. Nix-Fehler sind für Nutzer unlesbar.

**Baustein:** Eine Übersetzungsschicht für die **20 häufigsten** Fehlerklassen (Option existiert nicht, Typfehler, fehlende Datei, Kollision, unendliche Rekursion, Evaluierungsfehler, fehlende Berechtigung). Ausgabe in Klartext + nächster Schritt:

```
✗ Option balonix.audio.surround.enable existiert nicht
  Meintest du: balonix.audio.surround.active ?
  → Zeile 42 in settings/personal.nix
```

**Grenze:** Das ist ein Endlicher-Automat-Problem — es gibt unendlich viele Nix-Fehler. Deshalb: Top-20-Muster abdecken, alles andere fällt auf „Rohfehler anzeigen" zurück. Kein Anspruch auf Vollständigkeit.

### 4.6 Die Hintertür, die keine ist — Custom-Slot

**Problem:** VPN-Szenarien, Hardware-Quirks, Sonderfälle. Die App kann sie nicht abbilden, und sie sollen **nicht** in der App landen.

**Baustein:** Ein klar deklarierter Ort für Handarbeit, den keine Automatik anfasst:

- `settings/user/*.kdl` — freies Niri-KDL, per `include` eingebunden, für Takt 1/2.
- `nix/custom/*.nix` — freie Nix-Module für Takt 3, mit Pflicht-Prüfung (`nix-instantiate`).
- Die App **listet** diese Dateien, zeigt ihren Zustand (aktiv / syntaktisch fehlerhaft / nicht eingebunden) und öffnet sie im Editor. Sie schreibt nie hinein.

Das ist die ehrliche Antwort auf „die App gibt mir nicht genug Freiheit": nicht mehr Regler, sondern ein respektierter Ort für eigenen Code.

---

## 5. Datenfluss — ein Satz durch alle Schichten

> „mach den ton auf siebzig"

| Schritt | Schicht | Ergebnis | Zeit |
| :--- | :--- | :--- | ---: |
| 1 | Normalisierung | `ton 70` | 0,05 ms |
| 2 | BM25 + Kontext | `audio_set_volume` (Score 14,1) | 3 ms |
| 3 | Slot-Füllung | Wert `70`, Einheit `%` → 0,70 | 0,2 ms |
| 4 | Katalog | Takt = **live**, Ebene 3, Gefahr = niedrig | 0 ms |
| 5 | Vertrag | Bereichsprüfung 0–100 ✓ | 1 ms |
| 6 | Anwendung | `wpctl set-volume 0.70` | 14 ms |
| 7 | Bestätigung | `{ok, takt: live}`, Kachel aktualisiert sich | — |

**Summe: ~18 ms, kein Modell, kein Rebuild.** Zum Vergleich: derselbe Satz über ein LLM = Sekunden Volllast auf allen Kernen.

Für „installier mir qbittorrent" läuft derselbe Weg bis Schritt 4 — dort steht Takt = **generation**, also: Vorschau → `nix build` → Bestätigung → `switch` → Generation 295. Der Nutzer sieht denselben Dialog, nur mit dem ehrlichen Hinweis „dauert ~40 s, rückrollbar".

---

## 6. Ebenen-Mapping (wer darf was)

| Ebene | Inhalt | Schreiber | Takt | Balo-Zugriff |
| :--- | :--- | :--- | :--- | :--- |
| **0 — Secrets** | `.age`, Tokens, Keys | nur agenix, nur der Nutzer | Generation | **nie** — nur Pfade nennen |
| **1 — Plattform** | Boot, LUKS, TPM2, Kernel, Disko | nur der Nutzer | Generation | **nur vorschlagen**, nie anwenden |
| **2 — System** | Dienste, Pakete, Nix-Module | Nutzer; Balo nach Bestätigung | Generation | Vorschlag + Prüfung + Anwendung nach Freigabe |
| **3 — Erfahrung** | Niri, Shell, Themen, Nutzerdateien | Nutzer; App/Balo | Live, Session | frei, mit Rückweg |

**Regel:** Je höher die Ebene, desto mehr Bestätigung. Balo ist auf Ebene 3 ein Werkzeug, auf Ebene 2 ein Assistent, auf Ebene 1 ein Berater, auf Ebene 0 stumm.

---

## 7. Sicherheitsbetrachtung

- **Kein Freitext wird ausgeführt.** Balo gibt ausschließlich strukturierte Aufrufe aus (`[ACTION:id(args)]`), die gegen den Katalog validiert werden. Was nicht im Katalog steht, wird nicht ausgeführt.
- **Grammatik-Zwang statt Nachparsen.** Wenn ein Modell zum Einsatz kommt, darf es nur aus dem Schema wählen (GBNF/JSON-Schema) — es kann nichts erfinden.
- **Secrets bleiben unlesbar.** Level-0-Dateien werden nie geöffnet, nur referenziert.
- **Kein stiller Fehler.** Jede Aktion liefert ein Ergebnisobjekt; Schreibfehler werden als Toast gezeigt (behebt die heutige `except: pass`-Klasse).
- **Immer ein Rückweg.** Vor jeder Takt-3-Änderung existiert eine funktionierende Generation; `test` vor `switch`.
- **Lokal.** Kein Netzwerk im Regelpfad. Modelle laufen lokal; der Router funktioniert auch ohne Modell.

---

## 8. Messbare Ziele (SLOs)

| Kennzahl | Ziel | Warum messbar |
| :--- | :--- | :--- |
| Absichten ohne Modell gelöst | ≥ 80 % | Fixture-Set, pro Stufe auswertbar |
| Intent-Latenz p95 (ohne Modell) | ≤ 30 ms | jede Stufe einzeln gemessen |
| Stille Schreibfehler | 0 | jede Aktion liefert `{ok, error}` |
| Takt-3-Änderungen mit Rollback | 100 % | Generation vorhanden = nachweisbar |
| Fehlgeschlagene `switch`-Versuche | ≤ 1 % | `build` vor `switch` |
| Bootfähige Generationen | immer ≥ 2 | Bootloader-Einträge |

Diese Zahlen sind der Unterschied zwischen „Architektur" und „Idee": sie sind prüfbar.

---

## 9. Migrationsplan

| Phase | Inhalt | Ergebnis | Aufwand |
| :--- | :--- | :--- | :--- |
| **P0 — Fundament** | Zwei-Schreiber beseitigen (Symlink-Dedupe ✓ erledigt), Status-Latenz trennen (Live-Pfad ✓ erledigt), Schreibpfad-Inventur aller 101 Aktionen | keine Überschreibung mehr | 2–3 Tage |
| **P1 — Leiter** | `router_ladder.py` Stufen 0–4, 7, 8 + Katalog-Generator aus `pages/*.py` + 200 Fixtures + Messung | 80 %-Ziel belegbar oder widerlegt | 1 Woche |
| **P2 — Ein Zustand** | Option-Generator, `nix eval --json` als Lese-API, `settings/generated/*` + `settings/user/*` mit `include` | App ist Ansicht, nicht Schreiber | 1–2 Wochen |
| **P3 — Vertrag** | Diff-Vorschau, Hintergrund-`build`, „Übernehmen", Rollback-Knopf, Generation in der UI | transaktionale Einstellungen fühlbar | 1 Woche |
| **P4 — Arzt & Modell** | Fehlerklassen-Mapping (Top 20), LLM nur als Erklärer/Autor mit Grammatik-Zwang, Messwerte veröffentlichen | Einstiegshürde sinkt | 1–2 Wochen |

Jede Phase ist einzeln nutzbar. P0 und P1 verbessern das heutige System sofort, ohne die App umzubauen.

---

## 10. Grenzen und Risiken (bewusst nicht weggelassen)

1. **Takt 3 bleibt langsam.** Physik. Wir können sie verstecken, nicht aufheben.
2. **Nicht alles ist deklarierbar.** Browser-Profile, Datenbanken, Caches bleiben außerhalb. Der Rollback kann Daten kosten — die UI muss das sagen, nicht verschweigen.
3. **Der Katalog ist Arbeit.** 101 Aktionen brauchen Metadaten (Takt, Ebene, Gefahr, Argumente). Ohne sie ist der Router blind.
4. **Nix-Fehler sind unendlich.** Die Arzt-Schicht deckt Muster ab, keine Vollständigkeit.
5. **Modelle kosten RAM und Wärme.** Deshalb ist Stufe 5 optional und Stufe 9 die Ausnahme.
6. **Zwei Systeme bleiben zwei.** BalonixOS erbt NixOS-Grenzen (keine Binärkompatibilität, Lernkurve, Store-Wachstum). Balo macht sie *benutzbar*, nicht *verschwinden*.

---

## 11. Abgleich mit den bestehenden Dokumenten (06.11.2026)

Dieses Konzept ist **kein Neuanfang**, sondern die Zusammenführung. Nach Lesen des
Harness-Blueprints, der Talents-Disclaimer, der Intent-DSL, des MCP-Strategiepapiers und des
Whitepapers gilt:

| Thema | Vorher (dieses Dokument) | Jetzt verbindlich |
|---|---|---|
| Intent-Stufen | neunstufige Leiter (eigener Entwurf) | **vier Stufen** `reflex`/`match`/`planner`/`llm` als Ausbau der bestehenden 4-Stufen-Kaskade — **ADR-0006** |
| Risiko-Klassen | „Level 0–3 + Bestätigung" | **4 Zonen** grün/gelb/rot/schwarz (aus Harness §5) — **ADR-0007, ADR-0012** |
| Latenz-Klassen | „drei Takte" | bleibt, ist aber jetzt **orthogonal zur Zone** und Pflichtfeld im Katalog — **ADR-0012** |
| Katalog | „101 Aktionen aus `pages/*.py`" | **Domain-Grenze**: Talent → Domain (max. 8 Aktionen) → Action — **ADR-0010** |
| Schreibzone | „`settings/generated/`" | **`state/`** (gitignored, ADR-0008) für Takt 1/2 & KDL; **`settings/modules/**/*.nix`** für Takt 3 (ADR-0013) |
| Rückweg | Generation-Rollback (nur Takt 3) | **ein Undo-Stapel** für Reflink *und* Generation — **ADR-0011** |
| Settings-App | „das Ziel" | **Settings 2.0 in GTK4 / Libadwaita** (`experience/settings/`, Katalog-Quelle) — Tauri/WebKit verworfen — **ADR-0007 (revidiert)** |
| Shell | — | **AGS/Astal**, Quickshell historisch — **ADR-0009** |

Was aus den bestehenden Papieren **übernommen** wurde und hier vorher fehlte:
A/B-Disambiguierung mit Lerneffekt, Taint-Tracking bei fremden Daten, Cgroup-Drosselung für
Builds, Finish-to-Standby, rotierendes Logo als Bau-Indikator, `state/`-Trennung.

## 12. Was dieses Dokument nicht mehr behauptet

Drei Sätze aus der ersten Fassung sind durch die ADRs widerlegt und gelten nicht:

1. ~~„Der Katalog kann 101 Aktionen an das Modell geben."~~ — Nein: eine Domäne, max. 8
   Aktionen (ADR-0010). Alles andere ist MCP-Bloat.
2. ~~„Generierte Dateien liegen in `settings/generated/` im Repo."~~ — Nein: `state/`
   (ADR-0008), sonst wird das Repository schmutzig.
3. ~~„Das LLM ist Stufe 9 der Leiter."~~ — Nein: `planner` (Mikro-Modell mit
   Grammatik-Zwang, ~50 ms) und `llm` (Freitext, Sekunden) sind zwei verschiedene Stufen
   (ADR-0006).

## 13. Die Takt-Matrix

Vollständig in **ADR-0012**. Kurzform:

| | 🟢 grün | 🟡 gelb | 🔴 rot | ⚫ schwarz |
|---|---|---|---|---|
| **`live`** | Lautstärke, Helligkeit, DND, Nachtlicht | – | – | – |
| **`session`** | Gaps, Keybinds, Fensterregeln | Audio-Puffer, Latenz | – | – |
| **`generation`** | – | Standard-Apps, Pakete | Firewall, Dienste, Kernel | Secrets, Boot, LUKS |

Die leeren Felder sind keine Lücke, sondern eine Aussage: eine Einstellung, die sofort
wirken soll, darf nicht riskant sein — und eine riskante Einstellung darf nicht so tun, als
wäre sie sofort.

## 14. Glossar (für Nicht-Entwickler)

- **Option** — ein typisierter Einstellwert im NixOS-Modulsystem (`balonix.audio.surround.active = true`).
- **Generation** — ein vollständiger System-Schnappschuss; im Bootloader auswählbar.
- **Derivation** — das Rechenergebnis eines Builds; `nix build` erzeugt es, ohne es zu aktivieren.
- **Takt** — die Klasse einer Einstellung: live / session / generation.
- **Transaktion** — Vorschlag → Prüfung → Vorschau → Anwendung → Rückweg.
- **include** — Niri-Anweisung, eine weitere Konfigurationsdatei einzubinden (unsere Naht zwischen App- und Nutzerdateien).

---

*Dieses Dokument beschreibt die Zielarchitektur. Der Umsetzungsstand steht in `docs/experience/settings-app-v2.md`; die Ebenen-Grenzen in `docs/architecture/levels.md`; die Sicherheitsregeln in `docs/architecture/security-model.md`.*
