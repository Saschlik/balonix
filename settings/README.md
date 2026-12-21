# ⚙️ `settings/` — Machine-Local Configuration (Level 3 Platzhalter)

> **Zwei-Repo-Split:** Im öffentlichen OS-Repo (`~/balonixOS`) ist dieser Ordner bewusst ein **Platzhalter** (`.gitignore` schließt persönliche Dateien aus).  
> Alle echten persönlichen Einstellungen einer Maschine leben im privaten Host-Repo **`~/balonix-personal/settings/`** (Vorlagen für Neuinstallationen liegen in [`config-templates/`](../config-templates/)).

---

## 🧭 Leitfaden für AI-Agenten (Wo liegt was im privaten Repo?)

Wenn der Benutzer ausdrücklich eine persönliche Abweichung („für mich persönlich“) wünscht, liegt die Quelle der Wahrheit in `~/balonix-personal/settings/`:

| Benutzeranfrage / Absicht | Zieldatei in `~/balonix-personal/settings/` | Wichtiger Hinweis |
|---|---|---|
| *"Installiere mir App X"* / *"Paket hinzufügen"* | `modules/06-apps/02-packages.nix` *(und `personal.nix`)* | Takt-3-Schreibzone gemäß ADR-0013 (`balonix.personal.packages`). |
| *"Ändere meine Tastaturkürzel"* / *"Shortcut für X"* | `keybinds.kdl` | Wird per Symlink nach `~/balonixOS/configs/niri/source/keybinds.kdl` eingebunden. |
| *"Monitor auflösen / skalieren / anordnen"* | `monitors.kdl` | Bildschirmausgänge, Positionen, Bildwiederholraten. |
| *"Maus / Touchpad / Tastaturlayout anpassen"* | `input.kdl` | Zeigerbeschleunigung, Natural Scrolling, Touchpad-Taps. |
| *"Passe den KI-Assistenten Balo an"* | `ai_persona.json` | Name, Antwortstil, indizierte Ordner, Talente. |
| *"Audit-Historie des lokalen OS-Agenten"* | `agent-logs.md` | **NUR für den lokalen OS-Daemon `balo`** (externe IDE-Agenten schreiben nach `~/Projects/balonix-agent-logs.md`). |
| *"Werkzeug-Definitionen für lokalen Agenten"* | `agent-tools/registry.json` | JSON-Registry für erlaubte Legacy-L2A-Skripte. |

---

## ⚠️ Wichtige Regeln für AI-Agenten
1. **Standard-Arbeitsort beachten (`AGENTS.md` §3):** Allgemeine OS-Features gehören nach `~/balonixOS`; Änderungen in `~/balonix-personal/settings/` erfolgen nur auf expliziten Wunsch für die persönliche Workstation.
2. **Nicht mit `configs/` verwechseln:** Die Dateien `keybinds.kdl`, `input.kdl` und `monitors.kdl` in `configs/niri/source/` sind **Symlinks**, die auf `~/balonix-personal/settings/` zeigen — niemals direkt überschreiben!
3. **Nicht mit `config-templates/` verwechseln:** `config-templates/` enthält unpersonalisierte `.example`-Vorlagen für neue BalonixOS-Nutzer.
4. **Takt-3-Module (ADR-0013):** `~/balonix-personal/settings/modules/**/*.nix` werden bei Flake-Rebuilds als getrackte Dateien mitgebaut.
