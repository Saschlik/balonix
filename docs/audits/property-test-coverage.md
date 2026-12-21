# Property-Test-Abdeckung der Bug-Historie

Stand: `4b8c4738` (Analyse aller **113** Fix-Commits in `git log`).

> **Prinzip:** Ein Property-Test ist die verallgemeinerte Form eines Bugs:
> Statt einen Fall zu prüfen („0.78/0.79 darf kein A/B sein“), gilt die Regel für
> alle Eingaben („unterhalb der Floors gibt es nie A/B“). Damit kann derselbe
> Fehler nicht durch eine andere Tür zurückkommen.

## Zusammenfassung

| Status | Anzahl | Bedeutung |
|---|---|---|
| **Property-Test** | 8 Commits / 27 Properties | Algorithmisches Verhalten, als Gesetz formuliert |
| Beispiel-Regression vorhanden | s. `tests/engine_tests.rs` (F-48…F-107) | Konkrete Eingabe, kein Gesetz |
| Kein automatisches Orakel | 105 | UI, Audio-Hardware, Boot, deklarative Config |

## 1. Abgedeckt durch Property-Tests

Dateien: `system/llm-agent/orchestrator/tests/regression_properties.rs` sowie die `property_tests`-Module in `undo.rs`, `desktop_undo.rs`, `studio/tests.rs` und `route_semantic/tests.rs`.

| Commit | Fix | Properties |
|---|---|---|
| `4b8c4738` | Undo-Ehrlichkeit, Szenen-Rollback, Zeitzonen-Slot | prop_missing_backup_is_reported_honestly, prop_created_paths_are_deleted_and_history_shrinks, prop_restore_reports_any_failed_command, prop_nightlight_never_kills_what_it_cannot_restore, prop_next_clock_epoch_is_within_one_day |
| `323f9b0a` | Undo-Write-Fence, Grün-Zonen-Katalog, Helligkeit/Alarm-Parsing | prop_undo_is_atomic_when_one_target_is_fenced, prop_hidden_targets_outside_balonix_data_are_forbidden, prop_explicit_percent_wins_over_monitor_count |
| `7e2206d5` | atomare SHM-Reservierung, Hardlink-/Undo-Store-Guards | prop_secure_write_read_roundtrip, prop_secure_io_never_follows_symlinks, prop_shm_roundtrip_preserves_payload |
| `94fa80fb` | SHM-Spinlock, CRC32-Integrität, atomare Writes | prop_crc32_matches_bitwise_reference, prop_crc32_detects_every_single_bit_flip, prop_shm_corrupted_payload_is_rejected |
| `e9e72d35` | Schutzliste gegen Satzzeichen/Füllwörter härten | prop_protected_comm_survives_wrapper_and_dots, prop_protected_app_id_survives_punctuation, prop_short_comm_never_prefix_matches |
| `2b5cabbd` | Agent-Daemon, Herdr, Ghostty vor Close/Kill schützen | prop_protected_comm_survives_wrapper_and_dots, prop_protected_app_id_survives_punctuation, prop_short_comm_never_prefix_matches |
| `76433ae9` | Kalender-Add-Parsing, Sandbox-Pfade, Orientierungs-Helligkeit | prop_hh_mm_accepts_exactly_valid_clocks, prop_schedule_parse_is_total_and_bounded, prop_cue_number_is_not_confused_with_monitor_id |
| `e8ffc25c` | Katalog-False-Positives, Noise-A/B-Ties, Wiki-Hijacks | prop_below_floor_never_triggers_ab, prop_ambiguity_pair_names_both_sorted_candidates |

Ausführen:

```bash
cd system/llm-agent/orchestrator
cargo test --test regression_properties   # öffentliche API
cargo test --lib property_tests            # interne Invarianten
cargo test --lib semantic_properties
cargo test --lib brightness_properties
```

### Nebenbei gefunden und behoben

`prop_transaction_ids_are_unique` hat einen echten, bisher unbekannten Bug aufgedeckt:
Zwei Undo-Transaktionen in derselben Millisekunde bekamen dieselbe `tx_id` (`tx_<millis>`).
Beim Pruning (max. 25 Einträge) hätte das falsche Backup-Verzeichnis gelöscht werden können.
Fix: monotone Sequenz `tx_<millis>_<seq>` in `undo.rs`.

## 2. Bereits vorhandene Beispiel-Regressionen

`tests/engine_tests.rs` enthält F-nummerierte Einzelfall-Tests aus früheren Audits
(F-48, F-52, F-54, F-58, F-64, F-69, F-82, F-83, F-85, F-86, F-89, F-90, F-96,
F-97, F-98, F-99, F-101, F-103, F-104, F-105, F-107). Sie bleiben gültig; die
Properties oben generalisieren dieselben Klassen.

## 3. Warum nicht jeder Bug ein Property werden kann

- **UI/visuell (42)** – Kein programmatisches Orakel: Layout, Animation, Hover, Fokus, Pixel-Geometrie. Verifikation nur im Live-Desktop (Niri/Astal) durch Menschen.
- **Audio/Event-Loop (5)** – Klangausgabe + evdev-Eventloop: ohne Audio-Hardware nicht reproduzierbar; manuell verifiziert.
- **Branding (8)** – Visuelle Geometrie (Pfadkurven, Strichstärken): menschliche Abnahme.
- **Platform (L1) (3)** – Boot, LUKS/TPM2, Kernel, Installer: nur auf realer Hardware via `nixos-rebuild test` verifizierbar.
- **System (Nix) (17)** – Deklarative Dienst-/Systemkonfiguration: wird durch Build und Gate validiert, hat kein Laufzeit-Orakel im Test.
- **Niri-Config (2)** – Deklarative KDL-Werte: Niri-Validator/Gate; ein Property wäre nur eine Konfig-Assertion.
- **Python/Settings (17)** – Bestehende pytest-Suite unter `tests/python/`; Hypothesis-Properties sind nicht Teil dieses Pakets.
- **Rust-Core (5)** – Lint-/Beispieltest oder umgebungsabhängig (LLM-Worker, Niri-Live-IPC) – kein deterministisches Property ohne Mock.
- **Packaging/CI (2)** – Supply-Chain/CI: durch Lockfile, Audit und Workflows validiert.
- **Sonstiges (4)** – Kein automatisches Orakel im Repo.

Ein visueller Bug hat kein Wahrheitswert-Orakel: „Pill ist 26 px statt 24 px“
lässt sich ohne Pixel-Renderer nicht prüfen. Diese Fälle brauchen Screenshot-
Vergleich oder menschliche Abnahme – ein Property-Test würde dort nur
Sicherheit vortäuschen.

## Anhang: alle Fix-Commits nach Fläche

### Property (8)

- `4b8c4738` fix(orchestrator,gate): enforce honest undo semantics, full Rust integration test gate and timezone slot ✅
- `323f9b0a` fix(orchestrator): enforce undo write-fence, green-zone catalog guard, search timeout and brightness/alarm parsing ✅
- `e8ffc25c` fix(orchestrator): block catalog false-positives, noise A/B ties, imperative wiki hijacks and compound A/B overrides ✅
- `76433ae9` fix(harness): fix calendar add parsing, sandbox paths, orientation brightness, and undo tx metadata ✅
- `e9e72d35` fix(talents): harden protected apps guard against punctuation and filler words ✅
- `2b5cabbd` fix(talents): protect agent daemon, herdr and ghostty from close and kill actions ✅
- `94fa80fb` fix(engine): harden SHM spinlock, payload CRC32 integrity, atomic file writes and IPC error handling ✅
- `7e2206d5` fix(orchestrator): atomic multi-producer shm slot reservation, hardlink and undo-store write guards, honest undo snapshots ✅

### System (Nix) (17)

- `358335a4` fix(flake,core): pin astal with lang/gjs and fix repo-location local-fs dependency
- `f52d82e1` fix(orchestrator): bump serde_json to 1.0.157 (RUSTSEC-2026-0649/0650/0659)
- `064aaf46` fix(nix): remove herdr cachix substituter and update home-manager
- `2c4caf42` fix(security): disable hyprlock screencopy and pre-blur wallpaper on CPU for Nvidia
- `e6f11415` fix(system): harden lockscreen, idle daemon targeting, swappiness, and profile defaults
- `13092af7` fix(router): handle no sentence you did not fully understand (ADR-0015)
- `2287e7ac` fix(niri): give xwayland the same keyboard layout as the session
- `c5227b6c` fix(security): harden CORS, add local auth, whitelist packages and optimize prefix cache
- `6c8f51fd` fix(harness): eliminate placebo assistant and implement smart hardware and studio routing without regex
- `71229839` fix(desktop): prevent false positive window closing and implement window undo/restore
- `c0841448` fix(watchdog): resolve systemd ordering cycle with graphical.target
- `62f67c1b` fix(niri): add qt6ct platform theme and nvidia egl config dirs
- `9c1e1f05` fix(niri): set SDL_VIDEO_DRIVER=wayland in sessionVariables
- `e81b61a3` fix(services): make flake auto-update safe without switch, harmonize /etc/balonix paths
- `cd039a13` fix(home-manager): prevent gtk settings.ini conflict with dynamic theming on boot
- `a5a0d750` fix(agent): improve CLI — strip markdown from LLM output, stricter prompt
- `e1172799` fix(paths): replace all ~/balonix references with ~/balonixOS

### Packaging/CI (2)

- `1248371f` fix(research): sanitize user home paths in benchmark JSON outputs
- `d59f9390` fix(ci): grant checks:write to rust-cve-audit job for RustSec check-run

### Python/Settings (17)

- `793d0061` fix(docs): remove hardcoded home paths flagged by the security gate
- `0edf778b` fix(settings,ci): fall back to checkout root for BALONIX_DIR and mock missing nix-instantiate in CI
- `cbd41f55` fix(stt): explicitly pass -l auto and anchor prompt to prevent english fallback
- `11a0b28c` fix(clipboard): decode binary images into live thumbnails and preserve mime type
- `34c05e50` fix(settings): name the real reason before blaming the agent
- `0a25badc` fix(settings): write the whole struts block, not one side
- `86471c7c` fix(settings): stop the action audit flagging app-side internals
- `8e54e5f2` fix(settings): read the hotkey overlay flag from the generated layer
- `e65a569d` fix(settings): read effective values from the generated layer
- `a0f5bff6` fix(settings): implement the missing audio_set_volume action
- `2a676035` fix(bridge): restore native Spotify Wayland IPC and window focus on NixOS
- `b472e9ed` fix(launcher): deduplicate desktop entries and prioritize user application overrides
- `5e50eef7` fix(persona): remove hardcoded surname assumptions and generalize AI identity
- `9d2fa577` fix(keybinds): restore Mod+Space for Radial Menu and Alt+Space for Island Launcher
- `f11e93b5` fix(audio): handle both file paths and profile IDs in set_surround_profile
- `fb8be2c0` fix(audio): correct 7-channel and 14-channel HRTF spatial mapping and service integration
- `3a91a829` fix(experience): synchronize system-wide GTK and XDG portal dark/light mode state

### UI/visuell (42)

- `ed72893f` fix(shell): arrow-key grid navigation from app-drawer search entry
- `0ee48158` fix(ci,settings,audio): fix GitHub CI/CVE workflows, Secure Boot detection, and PipeWire deprecation
- `9c663218` fix(settings): single hover on cards, open System Build from rebuild pill details
- `a3e997fa` fix(settings): restore full sidebar on resize and tune rail breakpoint below Niri 50% width
- `14c85f05` fix(gate): support personal repo in L2A suite and curate Settings 2.0 catalog phrases
- `147842cd` fix(orchestrator): harden wiki talent, sanitize search wildcards and enforce no-border styling
- `10cd1ea4` fix(experience): disable niri compositor shadows on astal layer surfaces and increase audio mixer padding
- `f601363a` fix(experience): synchronize omni pill border-radius to exact 26px and 320ms curve
- `37ce8da2` fix(settings): apply bound values immediately instead of waiting for the tick
- `527606a7` fix(settings): curate catalog phrases and assign tablet domain
- `9b8b76d2` fix(astal): preserve search caret after pill morph
- `e9a20000` fix(quickshell): prevent truncation of fast-typed prompts in Omni-Bar and Launcher
- `0440012b` fix(experience): vertically center terminate button in privacy app delegates
- `cdc84699` fix(experience): eliminate UI overflows, separate tags bar in notes, and overhaul privacy center
- `b0c2293b` fix(quickshell): resolve notification overlap bug caused by spring displaced animation and missing deduplication
- `d60d7cc7` fix(clickclick): purify mouse click audio to eliminate room hiss and simplify launcher menu to Logitech Superlight
- `8823dc61` fix(quickshell): set top bar layer to WlrLayer.Top so fullscreen applications cover the bar
- `fb62b157` fix(quickshell): cap maximum width of CombinedWindowPill and title text to 360px
- `063f512d` fix(quickshell): fix SysTrayPill item count evaluation by referencing trayRepeater.count
- `158b38c4` fix(quickshell): synchronize side pills fade-in timing with MorphingPill collapse dimensions via isIdleReady
- `3e771a5a` fix(quickshell): instantiate centerWindow last in Bar.qml to place idle clock pill on top of side pills in Niri layer stack
- `a9880004` fix(quickshell): lock CasioText implicitWidth to target string to prevent width bouncing during scramble ticks
- `0883007c` fix(quickshell): fix 1-frame layout flicker during active window switches by using static centerHalfWidth
- `51aa6821` fix(niri): disable xray on side bar pills and unmap side layer surfaces when MorphingPill expands
- `17218864` fix(quickshell): move window control buttons to the right side of CombinedWindowPill and remove old internal privacy dots from MorphingPill
- `744af7c3` fix(quickshell): remove hover border highlight from MorphingPill
- `cbeb7e79` fix(quickshell): account for Niri gap (12px) on top of struts.left (72px) for exact 84px window alignment
- `d880bc76` fix(quickshell): align left window pill with Niri struts (72px) and top strut (7px)
- `31f77f87` fix(quickshell): split bar into 3 separate PanelWindows for individual per-pill window blur
- `9d3fe06b` fix(quickshell): restore MorphingPill standalone sizing and align pills with Theme design system
- `d524e5a1` fix(quickshell): declare Timer as property in NiriService.qml QtObject
- `91b45b01` fix(niri): render Quickshell decoration surfaces outside clipping
- `f3b886b0` fix(niri): check title for decoration prefix instead of just app_id
- `6264c90e` fix(window-controls): resolve QML anchors error, restore inside-window Y offset, and update Rust agent scroll centering math
- `1cf53b82` fix(experience): align coordinate agent with Niri's layout centering and add off-screen visibility checks
- `c0dadffc` fix(experience): avoid focus warping mouse cursor on active window drag
- `5af70c9f` fix(experience): shift controls horizontally and hide during active drag
- `297f8cb7` fix(experience): resolve cursor feedback loop during active dragging
- `72d9a263` fix(experience): implement fade transition on window movement
- `126f1ef6` fix(experience): restore snappy window controls animations
- `bfedc92a` fix(quickshell): prevent expanded pill and notifications overflow by capping heights and enabling scrolling
- `7b2446ac` fix(desktop): fix quickshell startup, disable ags autostart, repair early-boot agenix decryption, and fix multi-monitor stutter

### Sonstiges (4)

- `381b5d12` fix(scripts): point update_balonix.sh flake checks and rebuilds to balonix-personal
- `05b33117` fix(security): prevent home overmount and secret exposure in bubblewrap sandbox
- `095a0980` fix(experience): dereference nix store symlinks for settings.ini during theme sync
- `f8a588e7` fix(ghostty): disable GTK single instance to prevent DBus timeout hangs

### Platform (L1) (3)

- `340fe319` fix(installer): recreate gitignored niri kdl symlinks on fresh install
- `083ca3f5` fix(platform): switch to standard 6.18 kernel and harden installer and boot modules
- `6c905fea` fix(boot): disable plymouth to prevent early DRM grab on DisplayPort outputs

### Rust-Core (5)

- `40c8c799` fix(orchestrator): resolve all clippy findings, clippy -D warnings is green
- `66e18c12` fix(agent): bound the worker call instead of waiting 18 minutes
- `679f1422` fix(niri): implement dynamic side-by-side window arrangement and fix false focus reflex
- `4edfa76d` fix(niri-window-agent): clamp scroll_x to layout boundaries to match Niri physics exactly
- `7fef6644` fix(agent): fix Rust test + verify orchestrator works

### Branding (8)

- `47f65f17` fix(branding): calibrate uniform 18px stroke thickness across notch and knuckle
- `db86497e` fix(branding): make outer flank wall uniformly 18px thick
- `7baa0118` fix(branding): calibrate outer notch curve to uniform 18px stroke thickness
- `b5135902` fix(branding): restore clean typographic D counters with uniform 18px stroke
- `2a3c3583` fix(branding): harmonize B counters with clean typographic curves and uniform stroke
- `cce1baa8` fix(branding): make inner hole curvature and stroke width uniform across B lobes
- `226a2784` fix(branding): make gaps between B petals uniform (6px parallel flanks)
- `2872d39a` fix(branding): apply 8px fillet to outer and inner flank corners of B logo while preserving hexagonal core

### Audio/Event-Loop (5)

- `19b0ca86` fix(clickclick): unconditionally filter mouse keycodes and set NovelKeys Cream as active preset
- `a0b30076` fix(clickclick): synthesize clean mouse microswitch click and prevent mouse buttons from falling back to keyboard sounds
- `6c08e71e` fix(clickclick): ignore mouse button events by default so mouse clicks do not play keyboard sounds
- `165dd104` fix(clickclick): run engine detached in background so launcher/terminal cleanup does not kill daemon
- `db93e942` fix(scripts): replace all $HOME/balonix paths with $HOME/balonixOS

### Niri-Config (2)

- `886db69c` fix(niri): set center-focused-column to never so scrolling keeps focused window left-aligned
- `ccaee827` fix(configs): replace ~/balonix paths in kdl/toml config files
