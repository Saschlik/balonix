#!/usr/bin/env bash
# Wrapper for theme_ctl.sh (Legacy support)

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
exec "${SCRIPT_DIR}/theme_ctl.sh" random
