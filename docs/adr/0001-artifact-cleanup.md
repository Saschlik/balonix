# ADR-0001: Phase-1 Artifact Cleanup

**Status**: ✅ Accepted · **Date**: 2026-06-18 · **Author**: Sascha (with Hermes)

---

## Context

Balonix had accumulated dead artifacts from its evolution (legacy
heritage, waybar/swaync/swayosd migration to AGS, multiple parakeet
versions). The repo's `.gitignore` had grown stale, and several
hardcoded paths in `gate-check.sh` referenced removed components
(`radius.conf`).

Specific symptoms:

- 23 `configs/matugen/generated/*` files modified per session (regenerable noise)
- `configs/swayosd/` + `scripts/swayosd/` + 2 matugen templates left over
  from the swayosd → AGS in-pill OSD migration (Juni 2026)
- 4 `scripts/tts_stt/parakeet/version_*/` + `works_*`/`verson_2` (typo)
  directories — legacy artifacts, never worked, never used
- `scripts/tts_stt/{kokoro_gpu/old_working_scripts,faster_whisper/backup_old_works}`
- `scripts/rofi/rofi_cliphist_old.sh`, `configs/uwsm/backup_old/env`,
  `configs/firefox_extention_export_data_backup/`,
  `configs/mpv/mpv.conf.bak.*`
- Broken symlink `configs/mpv/scripts/thumbfast.lua`
- Stale `docs/balonix-setup-log.md` (mentions SwayOSD + SwayNC)
- `.gitignore` listed `graphify-out/` twice
- `gate-check.sh` had a latent `pipefail` bug that exited early + a stale
  `radius.conf` check for a removed feature

## Decision

We removed all dead artifacts in **one atomic commit** (`refactor: cleanup
Phase 1 — remove dead artifacts`). We also fixed `gate-check.sh` (pipefail
bug + stale check) and extended `.gitignore` to cover
`configs/matugen/generated/`.

### Removed files (47 tracked + 1 untracked)

| Category | Count | Examples |
|----------|------:|----------|
| `configs/matugen/generated/*` (untrack, keep on disk) | 23 | All `.css/.toml/.ini/.json` regenerable |
| `configs/swayosd/` | 3 | config.toml, style.css, style.src.css |
| `configs/matugen/templates/{swayosd,hyprlock}-*` | 2 | Templates for removed components |
| `scripts/swayosd/restart_swayosd.sh` | 1 | Replaced by AGS in-pill OSD |
| `scripts/tts_stt/parakeet/version_*` | 8 | 4 versions × 2 files |
| `scripts/tts_stt/kokoro_gpu/old_working_scripts` | 2 | speak.py, speak.sh |
| `scripts/tts_stt/faster_whisper/backup_old_works` | 3 | config.py, 2x *.sh |
| `scripts/tts_stt/parakeet/parakeet.sh + transcribe_parakeet.py` | 2 | User reported "never used, doesn't work" |
| `configs/uwsm/backup_old/env` | 1 | Leftover backup |
| `configs/firefox_extention_export_data_backup/` | 1 | 2025-12-13 uBlock snapshot |
| `scripts/rofi/rofi_cliphist_old.sh` | 1 | Explicitly named "_old" |
| `configs/mpv/mpv.conf.bak.20260114_213316` | 1 | Tracked backup file |
| `configs/mpv/scripts/thumbfast.lua` | 1 | Broken symlink, not referenced in nix |
| `docs/balonix-setup-log.md` (untracked) | 1 | Mentions removed SwayOSD/SwayNC |
| `scripts/rofi/system_menu.sh` parakeet ref | (1 line) | Rofi menu entry removed |

### Decisions NOT made (deferred)

- `configs/mpv/scripts/uosc/bin/ziggy-{linux,darwin,windows.exe}` (18 MB
  prebuilt binaries tracked in git) — **kept for now**, tracked as a
  separate ADR candidate. Removing risks breaking mpv for users who
  source the script outside Nix.
- 41 scripts without `set -euo pipefail` — **documented, not fixed
  wholesale** (incremental risk, pre-commit hook now warns on new scripts)
- `/tmp/` hardcoded paths in 6 scripts — **documented** in
  `docs/script-security-audit.md`, fix-on-touch policy

## Consequences

### Positive

- `git status` shows only legitimate working changes (not 25 noise lines)
- `gate-check.sh` runs all 5 checks instead of dying on the pipefail bug
- `.gitignore` is now sane (no duplicates, generated artifacts ignored)
- Repo is ~5 MB lighter (swayosd templates + parakeet versions)
- Onboarding is clearer: `docs/INDEX.md` + `docs/scripts-catalog.md` are
  the single source of truth for "what exists?"

### Negative

- Users who relied on the old parakeet scripts lose access (mitigated:
  rofi menu ref removed in same commit)
- `configs/matugen/generated/` files now require `matugen image` to
  regenerate (previously they were tracked but always overwritten anyway)

### Follow-ups

- Phase 2: Git security hooks (✅ done in same atomic scope)
- Phase 3: Script security audit + checklist (✅ done in same atomic scope)
- Phase 4: L2A agent-manifest expansion (✅ done in same atomic scope)
- Phase 5: docs/INDEX.md + scripts-catalog.md + this ADR (✅ done in same atomic scope)
- Phase 6+: ADR for mpv/uosc binaries (18 MB question)

## Notes

This ADR is intentionally verbose — future maintainers and the L2A will
need to know **why** certain removals happened, not just **what** was
removed. The full inventory above is searchable via
`git log -p --all --diff-filter=D | head -10000` if needed.