#!/usr/bin/env bash
#
# ddc_brightness_slider.sh - BalonixOS Hardware Monitor Brightness Launcher
# Directs to Balonix Settings (Displays page) or handles step increments.
#

set -euo pipefail

if [[ $# -gt 0 ]]; then
    # Step adjustment via settings backend
    exec python3 ~/balonixOS/scripts/desktop_apps/settings_backend.py action display_step_brightness "$@"
fi

# Launch Balonix Settings on Display page
if command -v uwsm >/dev/null 2>&1; then
    exec uwsm app -- balonix-settings
else
    exec balonix-settings
fi
