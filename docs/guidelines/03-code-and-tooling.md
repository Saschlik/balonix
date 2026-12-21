# ⚙️ BalonixOS — Richtlinie 03: Code-, Skript- & Werkzeug-Standards

> **Status:** Verbindlich für alle Entwickler und AI-Agenten (Antigravity, Claude, Balo)  
> **Gültigkeitsbereich:** Alle Skripte in `scripts/`, Rust-Crates in `system/llm-agent/`, GTK4-Settings/Shell in `experience/` + `configs/astal/` und Git-Commits  
> **Zielgruppe:** Skript-Entwickler, Backend-Ingenieure, KI-Subagenten (`balonix_rust_agent`, `balonix_system_agent`, `balonix_qa_agent`)

---

## 1. Philosophie der defensiven Entwicklung

BalonixOS setzt auf reproduzierbare, fehlschlag-sichere und hermetisch gekapselte Software. Jedes Skript und jedes Programm muss so konstruiert sein, dass es:
1. **Sofort abbricht, wenn ein Fehler auftritt** (Fail-Fast), anstatt mit korrumpierten Variablen weiterzulaufen.
2. **Keine ungeschützten Systemressourcen hinterlässt** (Bereinigung temporärer Dateien).
3. **Auf jedem Rechner identisch ausgeführt wird** (Nix-Hermetik).

---

## 2. Shell-Scripting-Standards (Bash)

Alle Shell-Skripte in `scripts/` müssen den strengen Sicherheits- und Qualitätsanforderungen des Balonix-Immunsystems genügen.

### 🛡️ Das Fail-Fast-Gebot: `set -euo pipefail`
Jedes ausführbare Skript **muss** als erste Anweisung nach dem Shebang den Fail-Fast-Modus aktivieren:

```bash
#!/usr/bin/env bash
set -euo pipefail
```

- `-e` (errexit): Bricht das Skript sofort ab, wenn ein Befehl einen Fehlercode liefert.
- `-u` (nounset): Behandelt nicht gesetzte Variablen als Fehler (verhindert z. B. katastrophale `rm -rf "$UNSET_VAR/*"`).
- `-o pipefail`: Verhindert, dass Fehler in Pipes (`cmd1 | cmd2`) durch den Erfolg des letzten Befehls verschleiert werden.

---

### 🚫 Saubere Temporärdateien (Kein statisches `/tmp`)
> [!WARNING]
> Verwende niemals statische Dateipfade wie `/tmp/balonix-cache.log` oder `/tmp/test.txt`. Auf Mehrbenutzersystemen erzeugt dies gefährliche Symlink-Schwachstellen (TOCTOU) und Rechtekonflikte.

#### Der Balonix-Standard für temporäre Daten:
1. **Flüchtige Runtime-Daten (bevorzugt):**  
   Nutze das userspezifische XDG-Runtime-Verzeichnis:
   ```bash
   RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/balonix"
   mkdir -p "$RUNTIME_DIR"
   TMP_FILE="$RUNTIME_DIR/stream.json"
   ```
2. **Einmalige temporäre Dateien:**  
   Immer mit `mktemp` und automatischem Aufräumen via `trap`:
   ```bash
   TEMP_FILE=$(mktemp -t balonix-job.XXXXXX)
   trap 'rm -f "$TEMP_FILE"' EXIT
   ```

---

### 🔒 Variablen-Quoting & Pfad-Auflösung
- Jede Variable muss in Anführungszeichen gesetzt werden (`"$MEIN_PFAD"`), um Whitespace-Splitting zu verhindern.
- Relative Skript-Pfade immer dynamisch über das eigene Verzeichnis auflösen:
  ```bash
  SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
  REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
  ```

---

## 3. Hermetische Builds (Rust)

Auf NixOS existieren Compiler wie `gcc`, `rustc` oder `cargo` nicht zwingend global in `/usr/bin`, sondern liegen im schreibgeschützten `/nix/store`.

### 🦀 Rust-Build-Regel für Agenten
Wenn ein Agent Rust-Code kompilieren oder testen muss (z. B. `balonixos-orchestrator`, `balo-immune` oder `clickclickd`):
- **❌ Falsch:** `cargo build` direkt im Terminal aufrufen (schlägt fehl mit `linker cc not found`).
- **✅ Richtig:** Immer über eine hermetische Nix-Umgebung ausführen:
  ```bash
  nix develop ~/balonixOS --command cargo test
  ```
  Oder für isolierte Pakete: `nix build .#balo-immune`.

---

## 4. Sandboxing & Agent-Tool-Registry

BalonixOS schützt das System vor unkontrollierten Befehlen von KI-Modellen:

1. **Die Agent-Tool-Registry (`~/balonix-personal/settings/agent-tools/registry.json`):**  
   Der Legacy-Skript-Runner darf nur Skripte ausführen, die explizit in der Registry freigegeben und mit statischen Argument-Filtern versehen sind.
2. **Bubblewrap Sandbox (`scripts/balonix-sandbox`):**  
   Neue, experimentelle oder potenziell unsichere Werkzeuge müssen über den Sandbox-Wrapper gestartet werden. Dieser isoliert das Dateisystem und entzieht dem Prozess den Zugriff auf persönliche Benutzerdaten und Secrets.

---

## 5. Git-Workflow & Conventional Commits

Alle Änderungen am Repository müssen sauber dokumentiert und nach dem internationalen **Conventional Commits** Standard formatiert werden.

### Formatierung:
```
<typ>(<scope>): <kurze beschreibung auf englisch>
```

### Gültige Typen & Scopes:
- **`feat(experience)`:** Neues AGS4/Astal-Widget, Settings-2.0-Seite oder Design-Anpassung.
- **`feat(system)`:** Neues NixOS-Modul, Recipe oder Daemon.
- **`fix(niri)`:** Fehlerbehebung in Fenster-Regeln oder Keybindings.
- **`fix(audio)`:** Korrektur von PipeWire-Latenzen oder Filterketten.
- **`docs(guidelines)`:** Neue oder aktualisierte Dokumentation.
- **`refactor(orchestrator)`:** Code-Umbau ohne Verhaltensänderung.

### 🪝 Automatisches Pre-Commit & DoD Gate
Vor jedem Commit/Push prüfen `scripts/gate-check.sh` und `scripts/quality/dod.sh`:
- Klartext-Schlüssel, Tokens oder persönliche Pfade im Diff? (Sofortiger Abbruch)
- `cargo fmt --check`, `cargo clippy -- -D warnings`, Unit-/Engine-Tests & `ratchet.py --check`?
- `scripts/check_catalog.py` & `scripts/bench/scoreboard.py` (ADR-0010 / ADR-0015)?
- NixOS Flake-Evaluation & `niri validate` sauber?

---

## 6. Anti-Cheat-Gesetz: Kein Test-Tuning, kein Hardcoding, echtes LLM-Tool-Calling

> [!CAUTION]
> **Strikte Verbotsregel für alle KI-Agenten:** Es ist strengstens verboten, Produktionscode auf den exakten Wortlaut einzelner Tests oder auf die persönliche Ordnerstruktur eines einzelnen Benutzers zuzuschneiden („Test-Tuning").

1. **Verbot von Test-String-Hacks:**
   - Schreibe **niemals** Abfragen wie `q.contains("lisr")`, `q.contains("suche mach")`, `!w.starts_with("dimens")` oder `q == "meme"` in Rust/Python, nur damit ein Test in `golden_intents.rs` grün wird.
   - Schreibe **niemals** persönliche Ordnernamen (`"Books"`) oder meinungsbehaftete Paket-Aliase (`"browser" => "zen-browser"`) fest in den Such- oder Paket-Code.
2. **Semantik & Tool-Calling über die Modelle (`[ACTION:...]`):**
   - Tippfehler, Grammatikfehler, Umgangssprache und Mischsprache (Deutsch/Englisch) dürfen **nicht** über immer längere `starts_with()`/`contains()`-Wortlisten abgefangen werden.
   - Stattdessen interpretiert das LLM (`gemma-4-e2b` / `embeddinggemma-2`) die Absicht des Nutzers und gibt einen strukturierten `[ACTION:<tool> <arg>]`-Befehl aus.
   - Die Sicherheitsprüfung (`SafetyCage::gate_post_llm_tool_call`) und die Ausführung (`dispatch_llm_tool_call`) prüfen und verarbeiten diesen strukturierten Tool-Call nach der Interpretation durch das Modell.
3. **Live-Desktop-Verifikation vor Freigabe:**
   - **`balo-immune v0 (experimental)` (ADR-0017):** Vault-Schutz arbeitet synchron über Kernel-`fanotify` (`FAN_OPEN_PERM`) + Landlock LSM + Closure-CVE-Scanner. Vor `enforce = true` stets per `verify_immune_v2_poc.sh` / `--dry-run` gegen echte Desktop-Prozesse verifizieren; sichtbare Niri/Wayland-Fenster (`niri msg -j windows`) dürfen vom Mitigator niemals pauschal per `SIGSTOP` eingefroren werden.
   - **AGS4 / Astal GTK4 UI:** Nicht nur auf Kompilierung/Bundle prüfen, sondern echte Klick-Durchlässigkeit sicherstellen (keine klick-blockierenden Overlay-/Tooltip-Kindelemente).

---

## 7. Checkliste für KI-Agenten vor jedem Code- & Script-Commit

- [ ] **1. Fail-Fast aktiv?** Beginnt das Skript mit `#!/usr/bin/env bash` und `set -euo pipefail`?
- [ ] **2. Pfad-Sicherheit:** Wurden Variablen sauber gequotet (`"$VAR"`) und keine statischen `/tmp/...`-Pfade hardcodiert?
- [ ] **3. Bereinigung:** Werden temporäre Dateien über `trap '...' EXIT` garantiert gelöscht?
- [ ] **4. Hermetik & DoD:** Wurden Rust-Tests/Clippy in `nix develop`, `ratchet.py --check` und `dod.sh` bestanden?
- [ ] **5. Ausführungsrechte:** Wurden neue Skripte mit Ausführungsrechten versehen (`chmod +x <skript.sh>`)?
- [ ] **6. Conventional Commit:** Entspricht die Commit-Message dem Schema `feat/fix/docs(scope): description`?

---

## 8. Pfadfinder-Regel & Wartbarkeits-Budget (Python & Astal)

Damit BalonixOS langfristig pflegeleicht bleibt und keine neuen „Monster-Dateien“ (God-Files) entstehen:

1. **Dateigrößen-Budget (Soft Target < 500 Zeilen · Ratchet-Limit 1.000 Zeilen):**
   - Neue Module bleiben unter **500 Zeilen** mit klarer Einzelverantwortung.
   - Bestehende Dateien über **800 Zeilen** werden bei neuen Features **nicht** weiter aufgebläht — stattdessen wird die neue Logik direkt in ein eigenes Submodul ausgelagert.
   - `scripts/quality/ratchet.py` überwacht `py_files_over_1000_lines` und `ts_files_over_1000_lines` (dürfen nur sinken, niemals steigen).
2. **Settings-Aktionen (`action_handlers/` Registry):**
   - Backend-Aktionen gehören als kleine Handler-Funktionen in die passenden Fachmodule unter `scripts/desktop_apps/settings_modules/action_handlers/` und registrieren sich über `ACTION_HANDLERS` — keine monolithische `if/elif`-Kette.
   - Jede neue Aktion und kritische Pfad-/Config-Logik bekommt einen seiteneffektfreien `unittest` unter `tests/python/`.
3. **Reine Astal-Logik in `configs/astal/lib/`:**
   - Rechen-, Parser- und Formatierungslogik für AGS4/Astal-Widgets gehört **ohne** `gi://`-Imports nach `configs/astal/lib/*.ts`, sodass Node (`node --test tests/astal/*.test.ts`) und `scripts/gate-check.sh` sie direkt prüfen können.
   - Längere Hilfsskripte werden als eigene Python-Dateien in `scripts/` abgelegt statt als riesige String-Blöcke in `.tsx` eingebettet.
