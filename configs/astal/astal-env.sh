#!/usr/bin/env bash
# Astal GTK4 Runner for BalonixOS
#
# The runtime (ags + Astal libraries + Astal GJS bindings) is provided
# declaratively by the NixOS module via `pkgs/balonix-shell`. This script is
# only a thin development runner around the `balonix-shell` wrapper.
set -euo pipefail

HERE="$(cd "$(dirname "$(readlink -f "$0")")" && pwd)"

# AGS 3.x resolves tsconfig.json relative to the current working directory.
# Without this, it falls back to `jsxImportSource: "ags/gtk4"` (gnim), which
# does not support the Astal `setup` prop and crashes the shell.
cd "$HERE"

AGS_BIN="${AGS_BIN:-$(command -v balonix-shell || command -v ags || true)}"
if [ -z "$AGS_BIN" ] && [ -x /run/current-system/sw/bin/balonix-shell ]; then
    AGS_BIN=/run/current-system/sw/bin/balonix-shell
fi

ASTAL_BIN="${ASTAL_BIN:-$(command -v astal || true)}"
if [ -z "$ASTAL_BIN" ] && [ -x /run/current-system/sw/bin/astal ]; then
    ASTAL_BIN=/run/current-system/sw/bin/astal
fi
if [ -z "$AGS_BIN" ]; then
    echo "balonix-shell/ags not found in PATH." >&2
    echo "Rebuild the system (nixos-rebuild) so the AGS/Astal runtime is installed." >&2
    exit 1
fi

# `ASTAL_GJS` points to the Astal GJS bindings that provide `astal/gtk4`,
# `astal`, etc. The `balonix-shell` wrapper exposes it via
# `--print-astal-gjs` so it is known before the AGS bundler starts.
if [ -z "${ASTAL_GJS:-}" ] && [ "${1:-run}" != "request" ]; then
    ASTAL_GJS="$("$AGS_BIN" --print-astal-gjs 2>/dev/null || true)"
fi
if [ -z "${ASTAL_GJS:-}" ] && [ "${1:-run}" != "request" ]; then
    echo "ASTAL_GJS is not set. Run this through the 'balonix-shell' wrapper." >&2
    exit 1
fi

ALIAS_ARGS=()
if [ -n "${ASTAL_GJS:-}" ]; then
    ALIAS_ARGS=(--alias "astal=${ASTAL_GJS}")
fi

case "${1:-run}" in
    bundle)
        echo "Bundling Astal application..."
        exec "$AGS_BIN" bundle "$HERE/app.ts" "$HERE/bundle.js" --gtk 4 "${ALIAS_ARGS[@]}"
        ;;
    request)
        if [ -z "$ASTAL_BIN" ]; then
            echo "astal not found in PATH." >&2
            exit 1
        fi
        exec "$ASTAL_BIN" -i balonix-shell "${@:2}"
        ;;
    run)
        echo "Starting Astal (GTK4)..."
        exec "$AGS_BIN" run "$HERE/app.ts" --gtk 4 "${ALIAS_ARGS[@]}" "${@:2}"
        ;;
    *)
        echo "Usage: $0 {run|bundle|request} [args...]" >&2
        exit 1
        ;;
esac
