#!/usr/bin/env bash
# BalonixOS System Font Setter (Delegated to unified balo-engine)
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_DIR="$(dirname "$SCRIPT_DIR")"

case "${1:-}" in
    --get|-g)
        exec "$REPO_DIR/scripts/desktop_apps/balo-engine" theme status | jq -r '.font'
        ;;
    *)
        exec "$REPO_DIR/scripts/desktop_apps/balo-engine" theme font "$@"
        ;;
esac
