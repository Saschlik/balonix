# ADR-0013: Deklarative Einstellungen gehören ins Repo — die Ausnahme zu ADR-0008

**Status**: ✅ Accepted · **Date**: 2026-11-09 · **Author**: Sascha (with Hermes & Antigravity)
**Löst auf:** Widerspruch zwischen ADR-0008 Regel 1 („keine Schreibzugriffe in `settings/`")
und dem realen Schreibpfad der Nix-Engine (`settings/modules/**/*.nix`)

---

## Context

ADR-0008 hat am 06.11.2026 eine harte Grenze gezogen:

> **Regel 1:** Keine Schreibzugriffe in `settings/` oder `configs/niri/source/` durch App
> oder Balo — ausnahmslos.

Seit dem 07.11.2026 schreibt die Einstellungs-App aber genau dorthin. `nix_engine.py`
adressiert `settings/modules/<NN-kategorie>/<NN-sektion>.nix`, `settings/personal.nix`
importiert diesen Baum automatisch, und jede Änderung erscheint als `git diff`. Damit
existieren zwei gültige Dokumente mit gegensätzlicher Aussage — der Zustand, den ADR-0008
selbst vermeiden wollte.

### Der naheliegende Ausweg ist technisch versperrt

Die saubere Lösung nach ADR-0008 wäre, die Nix-Module nach `state/generated/nix/` zu legen
(Zone „Generiert", gitignoriert, App darf schreiben). Das funktioniert für KDL und
**nicht** für Nix. Der Grund ist die Flake-Purity, und er ist messbar:

| Messung | Ergebnis |
|---|---|
| `.gitignore` | `86: state/` |
| `nix flake metadata` → Store-Abbild des Flakes | enthält `settings/modules/01-appearance` … `03-devices` |
| dasselbe Store-Abbild | enthält **kein** `state/` — das Verzeichnis existiert dort nicht |

Ein git-basierter Flake kopiert nur **getrackte und nicht-ignorierte** Dateien in den Store.
Ein `import ../../state/generated/nix/x.nix` scheitert deshalb bei jedem puren Eval mit
„path does not exist" — in `nix flake check`, in `nix build`, in `nixos-rebuild`.

Der Unterschied zwischen den beiden Fällen ist nicht die Zone, sondern **wer die Datei liest**:

| Takt | Datei | Leser | Store nötig? |
|---|---|---|---|
| `session` (KDL) | `state/generated/niri.kdl` | Niri, zur Laufzeit vom Datenträger | nein |
| `generation` (Nix) | `settings/modules/**/*.nix` | Nix-Evaluator, aus dem Store | **ja** |

`state/generated` ist also nicht „unrein" — es ist für KDL schlicht unsichtbar für den
Evaluator. Für deklarative Werte ist es unbrauchbar.

## Decision

**ADR-0008 bleibt in Kraft, mit einer benannten Ausnahme.**

1. **KDL und Laufzeit unverändert (ADR-0008 gilt vollständig).**
   `settings/*.kdl` bleibt Mensch-Eigentum und für App/Balo nur lesbar.
   `state/generated/` bleibt die Schreibzone für Takt 2 (`niri load-config-file`).

2. **Ausnahme: `settings/modules/**/*.nix` ist die einzige deklarative Fläche, die
   Takt 3 schreiben darf.** Begründung ist nicht Bequemlichkeit, sondern die drei
   Eigenschaften, die eine Einstellung nach `generation` mitbringen muss:
   - **Sichtbar für den Evaluator** (Store-Abbild, siehe oben),
   - **auditierbar** (der `git diff` *ist* der Änderungsnachweis),
   - **umkehrbar** (`git checkout settings/modules/` stellt den alten Stand wieder her,
     ohne Generationwechsel).

3. **Der Zaun ist eng und geprüft.** `_resolve_safe_module_path()` akzeptiert nur Pfade,
   die nach `realpath` unter `settings/modules/` liegen und auf `.nix` enden; Symlinks sind
   verboten. Nachgewiesen, nicht behauptet:

   | Versuch | Ergebnis |
   |---|---|
   | `modules/06-apps/02-packages.nix` | erlaubt |
   | `../platform/storage/luks-tpm2.nix` | abgewiesen |
   | `modules/../../platform/kernel/zen.nix` | abgewiesen |
   | `/etc/passwd` | abgewiesen |
   | Symlink `.probe_escape.nix` → `/etc/passwd` | abgewiesen |

   `platform/` und `level0-secrets/` bleiben damit auch auf diesem Weg unerreichbar.

4. **Schreiben ist atomar und laut.** Tempfile im Zielverzeichnis, Syntaxprüfung der
   Tempfile (`nix-instantiate --parse`), erst dann `os.replace`; Dateirechte werden
   erhalten (0644), bei Fehler bleibt die alte Datei unberührt und die Aktion liefert
   `{ok: false, error}`.

5. **Die App bereitet den Diff vor, sie committet nie.** `git add --intent-to-add` ist
   erlaubt und gewollt: die Änderung wird sichtbar, die Entscheidung bleibt beim Menschen.

6. **Wirksamwerden nur über den einen Weg** (ADR-0012, Takt `generation`):
   `balonix-rebuild.service` → `nixos-rebuild switch`. Kein zweiter Pfad, kein `pkexec`,
   kein Direktschreiben in eine Generation.

## Consequences

- **`settings/personal.nix` importiert automatisch.** Jede `.nix` in einem Unterordner von
  `settings/modules/` ist ohne weitere Anmeldung Teil der Systemkonfiguration. Die
  alphabetische Ordnung der Ordner und Dateien ist damit Ordnungssemantik, nicht Kosmetik.
- **`git status` ist nach einer Einstellungs-Session nicht leer.** Das ist die gewollte
  Gegenleistung für Reversibilität — wer einen sauberen Baum will, committet den Diff.
- **Es gibt jetzt zwei erlaubte Zonen statt einer:** `state/` (Laufzeit) und
  `settings/modules/` (deklarativ). Alles andere bleibt für App und Balo schreibfrei.
- **Die Regel ist dokumentiert statt implizit.** Wer künftig in `settings/` schreiben will,
  muss dieses ADR ändern, nicht den Code.

### Restrisiken (bewusst akzeptiert)

| Risiko | Bewertung |
|---|---|
| TOCTOU zwischen `realpath`-Prüfung und `os.replace` (Verzeichnisanteil als Symlink getauscht) | Ein Benutzerprozess schreibt in sein eigenes Home; kein Angreifer-Szenario, aber benannt |
| `nix-instantiate --parse` prüft **Syntax, nicht Typen** | Ein `gaps = "breit"` ist syntaktisch gültig und bricht erst im Build. Deshalb ADR-0012 Regel 2: `build` vor `switch` |
| Undo-Stapel (ADR-0011) rettet die **Datei**, nicht die **Generation** | Für Takt 3 bleibt der Rückweg der Bootloader |
| `balonix.custom` ist Schreibfläche ohne Konsumenten | Blöcke können entstehen, die evaluieren und nichts tun. Braucht einen Vertrag (welche Schlüssel, wer liest sie), sonst ist es ein Wirkungsversprechen ohne Wirkung |

## Verhältnis zu den anderen ADRs

| ADR | Verhältnis |
|---|---|
| 0007 (Oberflächen-Stack) | Die GTK4-App bleibt der einzige Schreiber dieser Fläche |
| 0008 (Write-Fence) | Gilt weiter für KDL; dieses ADR ist die benannte Ausnahme für Nix |
| 0010 (Katalog) | Die Aktionen tragen Takt `generation`; der Katalog bleibt Metadatenquelle |
| 0011 (Undo) | Datei-Undo deckt den Schreibvorgang; Generation-Undo bleibt separat |
| 0012 (drei Takte) | Liefert die Begründung, warum diese Fläche überhaupt existieren muss |

## Nachtrag (09.11.2026): was am Baum gemessen wurde

- `nix build .#nixosConfigurations.desktop.config.system.build.toplevel --no-link` → Exit 0.
- `bash scripts/gate-check.sh` → 11 Checks, 0 Fail, 0 Warn.
- Nix-Engine, Ende-zu-Ende geprüft: neue Datei 0644, Überschreiben behält 0644,
  Syntaxfehler lässt die alte Datei unverändert und liefert `{ok: false}`.
- Purity-Nachweis: Store-Abbild des Flakes enthält `settings/modules/`, aber kein `state/`.
