# ADR-0021: Enterprise 4-Level User-Space Protection & Transactional Update Architecture

- **Status:** Accepted
- **Date:** 2026-12-06
- **Context:** Two-Repo Split (`~/balonixOS` vs. `~/balonix-personal`), 4-Ring Trust Model (ADR-0018), Three Cadences (ADR-0012), Declarative Write Zone (ADR-0013)

---

## Problem

NixOS guarantees atomic system closures inside `/nix/store`, yet desktop distributions frequently break **user space** across updates through four failure modes:

1. Direct symlinks from `~/.config/<app>` into OS defaults prevent or lose user customizations.
2. Renamed or removed `balonix.*` Nix options break downstream personal flakes during `nixos-rebuild`.
3. Blind `nixos-rebuild switch` during kernel, GPU driver, or Wayland compositor upgrades risks destabilizing the running desktop session.
4. System generation rollbacks revert `/nix/store`, while mutable config/state in `$HOME` remains unversioned.

## Decision

Instead of inventing a parallel mechanism, BalonixOS completes its existing **4-Level Architecture** (`levels.md`) so every ring enforces strict **Never Break User Space** isolation:

| Level | BalonixOS Standard (Read-Only Core) | External User-Space (`~/balonix-personal`, Update-Taboo) | Enforcement Mechanism |
| :--- | :--- | :--- | :--- |
| **Level 0** | Empty placeholder | `level0-secrets/agenix/*.age` | Agenix RAM decryption (`/run/agenix/`), `secret_scan.sh` |
| **Level 1** | `platform/` (`boot`, `luks`, `kernel`) | `hosts/desktop/` (`hardware-configuration.nix`, TPM2 UUIDs) | Smart Staged Boot (`nixos-rebuild boot` on kernel/GPU/WM diffs) + `balonix-boot-verify.service` |
| **Level 2** | `system/`, `profiles/` | `settings/modules/**/*.nix` | `system/core/compat.nix` ABI aliases + release channels (`stable`/`beta`/`alpha`) |
| **Level 3** | `configs/`, `experience/` | `settings/*.kdl`, `settings/overrides/` | **Class A** native include drop-ins + **Class B** 3-Way SHA-256 sync (`balonix_config_sync.py`) |

---

## Class A vs. Class B User-Space Config Policy

- **Class A — Native Include Drop-Ins:**
  OS defaults live read-only under `/etc/balonix/configs/` and end by sourcing external user overrides under `~/.config/balonix/overrides/` (linked to `~/balonix-personal/settings/overrides/`):
  - **Ghostty:** `config-file = ?~/.config/balonix/overrides/ghostty.conf`
  - **Niri:** `include "source/user-overrides.kdl"` (linked to `settings/overrides/niri.kdl`)
  - **Bash:** `source "$HOME/.config/balonix/overrides/bashrc"`
  - **Fish:** `source "$HOME/.config/balonix/overrides/config.fish"`
  - **AGS4 / Astal:** appends `~/.config/balonix/overrides/astal-override.css` after bundled stylesheet

- **Class B — 3-Way SHA-256 Config Sync (`balonix_config_sync.py`):**
  For tools lacking drop-in includes (`btop`, `yazi`, `starship.toml`, `fastfetch`, `qt5ct`, `qt6ct`, `waycorner`):
  1. Legacy symlinks into `/etc/balonix/configs/` or `/nix/store/` are materialized into writable user copies.
  2. Each file tracks the OS default's `base_sha256` in `~/.local/state/balonix/managed-configs.json`.
  3. On update:
     - `current_hash == base_sha256` (untouched by user) → safely updated to new OS default.
     - `current_hash != base_sha256` (modified by user) → user file is **never overwritten**; the new OS default is written alongside as `<file>.balonix-new`.

---

## Transactional Update Workflow (`balonix-update` v2)

1. **Pre-Update Snapshot (`~/.local/state/balonix/snapshots/pre-<timestamp>/`):**
   Saves `flake.lock`, `settings/`, `managed-configs.json`, and metadata (pruned to last 10) before mutating `flake.lock`; restorable via `--restore-snapshot <name>`.
2. **Scoped Flake Update + Unprivileged Pre-Build:**
   Updates `inputs.balonix` (or `--all`) with automatic `flake.lock` rollback if `nixos-rebuild build` fails.
3. **Smart Activation (`auto` / `--boot` / `--switch`):**
   Compares `/run/current-system` against the built `result` closure for kernel, initrd, NVIDIA, Niri, or systemd changes. Recommends staged `nixos-rebuild boot` on critical updates while allowing immediate `switch` for safe Level-3/app updates.
4. **Boot Verification (`balonix-boot-verify.service`):**
   Records `/run/balonix-boot-health.json` after boot to verify core system units and D-Bus availability.
