# 📜 Balonix Scripts Catalog

> *Every script in `scripts/`, grouped by purpose, with how it is invoked.*

**Last regenerated**: November 2026 · **Total**: 91 tracked files in 21 folders

Legend for "Aufgerufen von": **AGS** = Astal / AGS4 (GTK4) · **Nix** = systemd/Nix module ·
**KDL** = Niri keybind/autostart · **CLI** = manually / via `balonix` CLI

---

## 🔧 Root (Entry Points & Audits)

| Script | Zweck | Aufgerufen von |
|---|---|---|
| `install_balonix.sh` | Distribution & settings guide / template initializer (ISO-first) | CLI |
| `update_balonix.sh` | Flake update + template regen + rebuild | AGS, CLI |
| `gate-check.sh` | Pre-push security gate (paths, secrets, templates, flake, Rust, scoreboard, catalog) | `pre-push`, `balonix check` |
| `install-git-hooks.sh` | Installs `git-hooks/` into `.git/hooks/` | `flake.nix` devShell |
| `set_font.sh` | Font switcher → `balo-engine theme font` (regenerates `*.src.*` templates) | KDL autostart, `update_balonix.sh` |
| `balonix-sandbox` | Sandbox wrapper for unapproved scripts | Nix (`security/sandbox.nix`) |
| `balonix-watchdog.sh` | System watchdog | Nix (`services/watchdog.nix`) |
| `desktop_state.py` | JSON ground truth of the desktop (for agents) | `balonix state`, MCP |
| `check_catalog.py` | Action catalog validation gate (`experience/settings/catalog.py --check`) | `gate-check.sh`, `dod.sh` |
| `check_i18n.py` | i18n parity & placeholder validator (`en.json` ↔ `de.json`) | CLI / QA |
| `audit_settings.py`, `audit_roundtrip.py`, `audit_ui.py` | Settings 2.0 dispatcher, roundtrip & GTK4 row audits | CLI / QA |

## 🪝 `git-hooks/`

| Hook | Zweck |
|---|---|
| `pre-commit` | Blocks secrets, large files, `.env`; warns on missing `set -euo pipefail` |
| `pre-push` | Runs `gate-check.sh --push-hook`; blocks push to main |

## 🤖 `agent/` — Local Level 2 Agent runtime (Legacy Bash Wrapper)

`orchestrator.sh`, `run_script.sh`, `write_file.sh`, `rebuild.sh`, `test-suite.sh` —
see [`scripts/agent/README.md`](../scripts/agent/README.md). Tool whitelist:
`~/balonix-personal/settings/agent-tools/registry.json`.

## 🚀 `launcher/` — Launcher & AI bridge

| Script | Zweck | Aufgerufen von |
|---|---|---|
| `launcher_bridge.py` | Launcher backend (apps, actions, Balo bridge) | Nix → `balonix-launcher-bridge`, AGS |
| `balonix_job_runner.py` | Background job runner | Settings backend, CLI |
| `timeline_daemon.py` | Desktop activity timeline | KDL autostart |
| `nix_package_resolver.py` | Fuzzy nixpkgs resolver | `apply_change.py` (import), Settings |

## 🖥️ `desktop_apps/` — Desktop helpers & daemons

| Script | Zweck | Aufgerufen von |
|---|---|---|
| `balo-engine` | CLI wrapper for the unified `balo_engine` | KDL, AGS, scripts |
| `settings_backend.py` (+ `settings_modules/*.py`) | Modular backend for Settings 2.0 & AGS (`actions`, `audio`, `display`, `input_devices`, `network`, `niri_generated`, `niri_input`, `nix_engine`, `rebuild`, `state`, `status`, `system`, `undo`) | AGS, Settings 2.0 |
| `balonix_event_daemon.py` | Hardware/display/audio event daemon (+ input sync) | Nix (`services/default.nix`) |
| `balonix_session_restore.py` | Restores session on login | KDL autostart |
| `balonix-space` | Calendar/notes studio launcher | AGS |
| `balonix-sudo`, `balonix_uac_dialog.py` | Graphical sudo prompt | Settings backend |
| `brightness_daemon.py` | DDC/CI brightness backend | Nix (`services/default.nix`), AGS |
| `balonix_clipboard.py`, `whisper_dictate.py` | Designer clipboard & Whisper STT dictation | Nix (`desktop-tools.nix`), KDL |
| `balonix_flow_protection.py`, `balonix_project_graph.py`, `balonix_search_query.py` | Flow protection, SQLite co-occurrence graph & search helpers | `balo_engine`, Rust orchestrator |
| `cache_purge.sh`, `launch_browser.sh`, `reload_shell.sh`, `tablet_mode.sh`, `tablet_mouse_bridge.py`, `web_search.sh` | Shell reload, browser/tablet helpers & utilities | AGS, KDL |

## 🎨 `niri/` · `theme_matugen/` · `sliders/`

| Script | Zweck | Aufgerufen von |
|---|---|---|
| `niri/niri_idle.sh`, `niri_idle_toggle.sh` | Idle daemon & toggle | KDL autostart, AGS |
| `niri/monitor_wizard.py` | Monitor layout wizard | Event daemon, AGS |
| `theme_matugen/theme_ctl.sh` | Light/dark + matugen (canonical) | AGS, KDL, `balonix-ctl` replacements |
| `theme_matugen/random_theme.sh` | Random wallpaper + matugen | AGS, KDL |
| `sliders/ddc_brightness_slider.sh` | DDC external-monitor brightness | AGS, KDL |

## 🔊 `audio/` · `music/` · `clickclick/`

| Script | Zweck | Aufgerufen von |
|---|---|---|
| `audio/audio_switch.sh`, `mic_switch.sh` | Cycle sink/source (→ `balo-engine`) | AGS, KDL |
| `audio/mono_audio_pipewire.sh` | Mono downmix toggle | AGS, KDL |
| `audio/set_surround_profile.py` | Surround / spatial profiles | AGS, `balo-engine` |
| `music/music_recognition.sh` | Song recognition (`songrec`) | AGS, KDL |
| `clickclick/clickclick.sh` + `clickclick_rs/` | Keyboard & mouse sound daemon (Rust, packaged in `pkgs/clickclick`) | Settings 2.0, `desktop-tools.nix` |

## 💾 `drives/` · `calendar/`

| Script | Zweck | Aufgerufen von |
|---|---|---|
| `drives/drive_monitor.sh` | `udisks2` drive notifier | Nix (`services/default.nix`) |
| `drives/drive_manager.sh` | Drive actions | `drive_monitor.sh` |
| `calendar/sync_calendar.py` | Calendar sync | AGS, `balo_engine` |

## 🧠 `ai/` · 📊 `bench/` · 🏛️ `quality/` · 🛡️ `security/`

| Script | Zweck | Aufgerufen von |
|---|---|---|
| `ai/balonix-llama-server.sh` | On-demand `llama-server` launcher (`gemma-4-e2b`, `embeddinggemma-2`) | Nix (`llm-agent/runtime.nix`) |
| `ai/balonix-wiki.py` | Local Arch/Nix wiki RAG helper | Rust `wiki.rs` |
| `bench/make_corpus.py`, `bench/scoreboard.py` | Generates 700+ seeded test utterances & evaluates ADR-0015 intent scoreboard | `gate-check.sh`, `dod.sh` |
| `quality/dod.sh`, `quality/ratchet.py`, `quality/ratchet-baseline.json` | Definition-of-Done runner & Quality Ratchet (`R-01`..`R-12`) | Pre-commit / QA |
| `security/verify_immune_v2_poc.sh` | Live `fanotify FAN_OPEN_PERM` PoC verification for `balo-immune v0 (experimental)` (ADR-0017) | QA / Security |

## 🛠️ `dev/`

| Script | Zweck |
|---|---|
| `dev-check.sh` / `dev-watch.sh` | Fast offline checks / `inotify` watcher (`balonix dev …`) |
| `balo_gui_driver.py` | Wayland GUI test driver (used by MCP server) |
| `test_gui_driver.py` | GUI test suite for the driver |

---

## 🗑️ Cleanup-Historie

- **November 2026:** Veraltete Prototypen und Altlasten entfernt (`tts_stt/`, `llm/ollama_terminal.sh`, `screensavers/`, `performance/`, `balonix-ctl`, `clickclick_gui.py`, `git-identity-repair.sh`, `audio_helper.py`, `clipboard_persistance.sh`, `file_manager_switch.sh`, `mouse_button_reverse.sh`, `balonix_print_file.sh`, `balo`, `adjust_scale.sh`, `screen_rotate.sh`, `niri_idle_config.sh`, `scripts/INDEX.md`, `drives/btrfs_zstd_compression_stats.sh`, `drives/io_monitor.sh`).
- **Oktober 2026:** 38 Dateien entfernt — alle Hyprland-Reste (`battery/` komplett,
  `hyprland-colors.conf`), ungenutzte Libraries (`lib/`), Netzwerk-/Konverter-Tools
  (`network_manager/`, `networking/`, `media_converter/`, `external/`),
  `events/`, Einmal-Konverter und Test-Helfer, Tippfehler-Symlink
  `faster_whisper_sst.sh`. Tote Verweise (`set_radius.sh`, `agstest.sh`,
  `niri_canvas.py`) bereinigt.
- **Juni 2026:** 22 Dateien entfernt (alte `tts_stt`-Versionen, `swayosd`, Backup-Ordner).