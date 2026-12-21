#!/usr/bin/env bash
# Ultra-fast IPC client for the BalonixOS AGS/Astal shell.
#
# The shell uses the Astal GJS `App` (astal/gtk4), so IPC goes through the
# Astal IO client (`astal`), not the AGS 3.x `ags request` interface.
set -euo pipefail

ASTAL_BIN="${ASTAL_BIN:-$(command -v astal || true)}"
if [ -z "$ASTAL_BIN" ] && [ -x /run/current-system/sw/bin/astal ]; then
    ASTAL_BIN=/run/current-system/sw/bin/astal
fi
if [ -z "$ASTAL_BIN" ]; then
    echo "astal not found in PATH." >&2
    echo "Rebuild the system (nixos-rebuild) so the Astal IO client is installed." >&2
    exit 1
fi

exec "$ASTAL_BIN" -i balonix-shell "$@"
