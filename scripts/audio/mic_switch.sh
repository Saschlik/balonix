#!/usr/bin/env bash
# BalonixOS Microphone Switcher (Delegated to unified balo-engine)
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_DIR="$(cd "$SCRIPT_DIR/../.." && pwd)"
exec "$REPO_DIR/scripts/desktop_apps/balo-engine" audio cycle-source "$@"
