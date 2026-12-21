# 🔧 `scripts/` — Desktop Automation & Daemons (Level 3)

> **Zweck:** Enthält **Automatisierungsskripte, Desktop-Daemons und Hilfswerkzeuge** für BalonixOS.
> **Level:** Level 3 (User Space).
> **Katalog aller Skripte:** [`docs/scripts-catalog.md`](../docs/scripts-catalog.md)

---

## 📂 Struktur der Skripte

| Ordner | Inhalt & Zweck |
|---|---|
| [`agent/`](agent/) | Legacy Bash L2A-Runtime & Regressionstests (`test-suite.sh`) |
| [`ai/`](ai/) | On-Demand `llama-server` Launcher & lokaler Wiki-RAG-Helfer (`balonix-wiki.py`) |
| [`audio/`](audio/) | Audio-Switcher, Mono-Audio, Mikrofon-Umschaltung & Spatial Profiles |
| [`bench/`](bench/) | Intent-Corpus-Generator (`make_corpus.py`) & Scoreboard-Gate (`scoreboard.py`, ADR-0015) |
| [`calendar/`](calendar/) | Kalender-Synchronisation (`sync_calendar.py`) |
| [`clickclick/`](clickclick/) | Rust Keyboard-/Mouse-Sound-Daemon (`clickclickd`) & CLI (`clickclick.sh`) |
| [`desktop_apps/`](desktop_apps/) | Settings-2.0-Backend, Helligkeits-/Event-Daemons, Session-Restore, Clipboard, STT |
| [`dev/`](dev/) | Entwickler- und Testwerkzeuge (Wayland GUI-Driver, Pre-Flight Checks) |
| [`drives/`](drives/) | `udisks2` Drive-Monitor/-Manager & manuelle Speicherdiagnose |
| [`git-hooks/`](git-hooks/) | Pre-Commit & Pre-Push Git-Hooks (`install-git-hooks.sh`) |
| [`launcher/`](launcher/) | Launcher-Bridge, Job-Runner, Timeline-Daemon & Nixpkgs-Resolver |
| [`music/`](music/) | Audio-Musikerkennung (`music_recognition.sh`) |
| [`niri/`](niri/) | Compositor-Helfer (`niri_idle.sh`, `niri_idle_toggle.sh`, `monitor_wizard.py`) |
| [`quality/`](quality/) | Definition-of-Done-Runner (`dod.sh`) & Quality Ratchet (`ratchet.py`, R-01..R-12) |
| [`sliders/`](sliders/) | DDC/CI Hardware-Monitor-Helligkeit (`ddc_brightness_slider.sh`) |
| [`theme_matugen/`](theme_matugen/) | Wallpaper- & Theme-Controller (`theme_ctl.sh`, `random_theme.sh`) |

---

## ⚠️ Regeln für AI-Agenten
* Erstelle keine neuen Skripte in `scripts/`, ohne sie in [`docs/scripts-catalog.md`](../docs/scripts-catalog.md) einzutragen.
* Skripte müssen stets `set -euo pipefail` und sichere temporäre Dateien verwenden.
