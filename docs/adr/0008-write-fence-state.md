# ADR-0008: Write-Fence — `state/` ist die einzige schreibbare Zone

**Status**: ✅ Accepted · **Date**: 2026-11-06 · **Author**: Sascha (with Hermes)
**Löst auf:** Widerspruch W5 (Whitepaper fordert Write-Fence, die Settings-App schreibt ins Git-Repo)

---

## Context

`BALONIX_WHITEPAPER_2026.md` §4 legt fest: `state/` ist „[WRITE-FENCE FÜR BALO] Einzige
durch KI mutierbare Zone". Realität am 06.11.2026:

- `state/` existiert und ist in `.gitignore:86` ausgenommen — die Zone ist da.
- **Aber:** Die Einstellungs-App schreibt nach `settings/*.kdl` und
  `configs/niri/source/*.kdl`. Beide sind git-verfolgt und über
  `/etc/balonix → ~/balonixOS` erreichbar.
- **Und:** `state/` enthält Symlinks **zurück** in die read-only-Zone
  (`state/ai_persona.json → ../settings/ai_persona.json`,
  `state/installed-packages.nix → ../system/llm-agent/installed-packages.nix`). Damit ist die
  Fence halb geöffnet: ein Schreibzugriff „in `state/`" landet in Wahrheit im Repo.

Folgen, die bereits eingetreten sind:

1. **Zwei Schreiber, ein Opfer.** `settings/input.kdl` und
   `configs/niri/source/input.kdl` zeigen auf dieselbe Datei (Symlink). Zwei
   Bearbeitungsdurchläufe hintereinander hoben sich gegenseitig auf — die Toggles für
   Linkshänder, Natürliches Scrollen, Fokus-folgt-Maus und Touchpad-Tippen waren
   **wirkungslos** (behoben über `unique_paths` in `settings_modules/common.py`, aber nur
   symptomweise).
2. **Das Repo wird schmutzig.** Jede App-Einstellung erzeugt einen Git-Dirty-State;
   `git checkout` löscht Nutzereinstellungen.
3. **Handarbeit wird überschrieben.** `re.sub(r"gaps\s+\d+", …)` trifft auch Kommentare
   (real: `layout.kdl:83`).

## Decision

Es gilt genau **ein Besitzer pro Datei**. Drei Zonen, hart getrennt:

| Zone | Pfad | Besitzer | Schreibzugriff | Git |
|---|---|---|---|---|
| **Nutzer** | `settings/*.kdl`, `nix/custom/*.nix` | Mensch | nur Mensch | verfolgt |
| **Generiert** | `state/generated/*.kdl` | App/Balo | App/Balo (atomar) | ignoriert |
| **Laufzeit** | `state/…` (DBs, Telemetrie, A/B-Präferenzen) | App/Balo | App/Balo (atomar) | ignoriert |

**Regeln:**

1. **Keine Schreibzugriffe in `settings/` oder `configs/niri/source/`** durch App oder Balo —
   ausnahmslos. Bestehende Aktionen werden migriert, nicht ausgenommen.
   > **Ausnahme, seit 09.11.2026:** Für *deklarative Nix-Module* gilt
   > [ADR-0013](0013-deklarative-schreibzone.md). `settings/modules/**/*.nix` darf von der
   > Einstellungs-App geschrieben werden, weil nur git-verfolgte Dateien im Store-Abbild des
   > Flakes landen — `state/` ist für den Nix-Evaluator unsichtbar. Für KDL, Laufzeitdaten und
   > `configs/niri/source/` bleibt diese Regel unverändert und ausnahmslos.
2. **Niri bindet die generierte Schicht per `include` ein**, geprüft am 06.11.2026:
   `include "../../state/generated/niri.kdl"` (relativ zum Repo-Root) ist gültig, ebenso
   absolute Pfade. Die Datei wird bei der Aktivierung angelegt (darf leer sein), damit
   Niri nicht an einer fehlenden Datei scheitert.
3. **Symlinks aus `state/` in die read-only-Zone werden aufgelöst.** Wo Kompatibilität
   nötig ist, zeigt der Link künftig *von* `settings/` *nach* `state/` — nie umgekehrt.
4. **Schreiben ist atomar und laut:** temp-Datei + `os.replace`, vorher `.bak`, bei Fehler
   ein Fehlerobjekt (`{ok: false, error}`) und ein Toast. Das heutige
   `except Exception: pass` in den Action-Handlern ist abzuschaffen.
5. **Ein Schreiber pro Aktion.** `unique_paths()` bleibt als Sicherheitsnetz, ist aber
   nicht die Lösung — die Lösung ist, dass es die zweite Datei nicht mehr gibt.

## Consequences

- Die 101 Aktionen in `settings_modules/` werden nach Ziel klassifiziert:
  `state/generated` (App-Einstellungen), `state/runtime` (Sitzung, Verlauf),
  `settings/` (**nur lesen**), `systemd`/IPC (Takt 1, keine Datei).
- `docs/experience/settings-app-v2.md` verliert den Satz „App schreibt in settings/*.kdl".
- Ein `git status` nach einer Einstellungs-Session ist sauber — das ist die Voraussetzung
  dafür, dass Balo überhaupt committen darf.
- Niri bleibt live konfigurierbar (Takt 2), ohne dass der Nutzer seine Dateien teilt.
- Der Nutzer kann jederzeit `git checkout settings/` fahren, ohne seine App-Einstellungen zu
  verlieren — weil sie woanders liegen.

## Nachtrag (06.11.2026): vier gemessene Regeln des Includes

Beim Bau der ersten migrierten Aktionen sind vier Eigenschaften aufgefallen, die dieses ADR
präzisieren. Alle sind mit `niri validate` bzw. am laufenden Compositor geprüft, nicht aus der
Doku abgeleitet:

1. **Der letzte Include gewinnt** — doppelte *Skalare* über Includes sind gültig. Geprüft mit
   `gaps 40` in der generierten Schicht: Fenster sichtbar kleiner, nach Rücknahme wieder exakt
   wie vorher.
2. **Ein Block in der generierten Schicht ersetzt den gleichnamigen Block der Nutzerdatei**,
   er mischt ihn nicht. Folge: Wer `input { mouse { natural-scroll } }` schreibt, verliert
   `accel-speed` und `accel-profile` aus `settings/input.kdl` — der Zeiger verhält sich anders.
   **Regel:** Alles, was im selben Block gelten soll, muss mit in die generierte Schicht
   (`mirror_device_scalars`).
3. **Flags sind „anwesend = an".** Für `tap`, `natural-scroll`, `skip-at-startup` gibt es keinen
   Aus-Wert. „Aus" geht nur durch Weglassen — und weil Regel 2 gilt, durch einen **leeren Block**
   in der generierten Schicht. Ein leerer Block ist gültig (geprüft).
4. **Ein Include auf eine fehlende Datei ist ein Fehler.** Die generierte Datei muss existieren,
   auch leer.

Daraus folgt für jede neue Aktion: erst prüfen, *ob* der Zielblock schon Einträge hat, die der
Mensch dort pflegt — sonst wandert stillschweigend Verhalten mit.
