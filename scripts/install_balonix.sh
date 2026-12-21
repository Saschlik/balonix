#!/usr/bin/env bash
# ==============================================================================
#  🌌 BALONIXOS — DISTRIBUTION & SETTINGS INITIALIZER (ISO-FIRST ARCHITECTURE)
#  Description: BalonixOS is a complete 4-Level Operating System distributed via
#               its bootable Live/Installer ISO (`nix build .#iso`) or as a
#               declarative NixOS Flake Module (`inputs.balonix.nixosModules.default`),
#               never as fragile standalone dotfiles.
# ==============================================================================

set -euo pipefail

readonly REPO_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
readonly SETTINGS_DIR="${REPO_DIR}/settings"
readonly TEMPLATES_DIR="${REPO_DIR}/config-templates"

cat << "EOF"
╔══════════════════════════════════════════════════════════════════════════╗
║  🌌  B A L O N I X O S  —  O S   D I S T R I B U T I O N   G U I D E     ║
║  Full-Stack 4-Level NixOS Operating System (ISO-First Architecture)      ║
╚══════════════════════════════════════════════════════════════════════════╝

BalonixOS ist kein Dotfiles-Repository, sondern ein verzahntes 4-Ebenen-Betriebssystem
(Level 0 Agenix Secrets, Level 1 LUKS2 + Btrfs CoW + TPM2, Level 2 Balo Rust-Orchestrator
& balo-immune, Level 3 Niri + AGS/Astal + Matugen).

Offizielle Installations-Wege:
  1. 💿 Offizielle BalonixOS Live- & Installer-ISO (Standard für neue Rechner):
     • ISO bauen:       nix build ~/balonixOS#iso
     • Vom USB-Stick:   sudo balonix-install
       (Richtet GPT, EFI, LUKS2, Btrfs @/@home/@nix/@log, TPM2, GPU & User automatisch ein)

  2. ❄️ Deklaratives NixOS-Flake-Modul (für bestehende NixOS-Systeme):
     • Binde `inputs.balonix.nixosModules.default` in deine `flake.nix` ein.

EOF

if [[ "${1:-}" == "--init-settings" ]]; then
    mkdir -p "$SETTINGS_DIR"
    for tpl in keybinds.kdl input.kdl monitors.kdl ai_persona.json tablet_mouse.json personal.nix; do
        if [[ ! -f "${SETTINGS_DIR}/${tpl}" ]] && [[ -f "${TEMPLATES_DIR}/${tpl}.example" ]]; then
            cp "${TEMPLATES_DIR}/${tpl}.example" "${SETTINGS_DIR}/${tpl}"
            echo "✓ Initialisiert: settings/${tpl}"
        fi
    done
    echo "✅ Lokale settings/-Dateien geprüft."
else
    echo "Tipp: Nutze './scripts/install_balonix.sh --init-settings', falls du fehlende"
    echo "      Dateien in settings/ aus config-templates/ wiederherstellen möchtest."
fi
